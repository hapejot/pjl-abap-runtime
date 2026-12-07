//! abapc: übersetzt ein ABAP-Report-Programm in eine ausführbare Datei und untersucht abapGit-Exporte.
//!
//! Aufruf:
//!   abapc <prog.abap> -o <exe> [--emit-ir <datei.ll>] [--runtime <runtime-lib>]
//!   abapc inspect <export.zip> [--check|--objects|--deps|--external|--model|--tui|...]

use abap_compiler::{
    acceptance, analyze,
    ast::CompileError,
    codegen::Codegen,
    ddicfetch, dynpro, inspect, library,
    lower::{lower_program_with_globals, parse_source_with_groups, Ir},
    project, sqlcheck,
};
use abap_rt::sql::config::Config;
use clap::{Parser, Subcommand};
use inkwell::context::Context;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
};
use inkwell::OptimizationLevel;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use tracing::*;
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

#[derive(Debug, Parser)]
#[command(name = "abapc", args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Sub>,
    /// ABAP input file (translation)
    input: Option<PathBuf>,
    /// Output file
    #[clap(short = 'o', long = "output")]
    output: Option<PathBuf>,
    /// Optional: write the IR file
    #[clap(long = "emit-ir")]
    emit_ir: Option<PathBuf>,

    /// Optional: runtime library
    #[clap(long = "runtime")]
    runtime: Option<PathBuf>,
    /// For ZIP input: main program from the export (otherwise the only program with REPORT)
    #[clap(long = "program")]
    program: Option<String>,
    /// Dynpro description (.dynp). Without this option, <name>.dynp next to <name>.abap is searched for.
    #[clap(long = "dynp")]
    dynp: Option<PathBuf>,
    /// Translate only up to the SQL IR: prints the SQL requests as a JSON list to stdout (no codegen)
    #[clap(long = "dump-sql")]
    dump_sql: Option<PathBuf>,
    /// Database configuration (TOML): checks the SQL statements at translation time against tables,
    /// connections and capabilities. Without this option no check takes place.
    #[clap(long = "db-config")]
    db_config: Option<PathBuf>,
    /// DDIC directory with abapGit XML files (*.doma.xml, *.dtel.xml, *.tabl.xml, *.ttyp.xml) for a single ABAP file.
    /// Not used with a ZIP export, which carries its own DDIC.
    #[clap(long = "ddic")]
    ddic: Option<PathBuf>,
    /// Directory with abapGit source files (*.clas.abap, *.intf.abap) for a single ABAP file: global classes and
    /// interfaces of the package, definitions only (FR-008). Only the definitions the program reaches are used.
    /// Not used with a ZIP export, which carries its own sources.
    #[clap(long = "src")]
    src: Option<PathBuf>,
    /// Further source of types, DDIC and global classes (FR-009): a ZIP export or a directory with abapGit files.
    /// Repeatable; with a ZIP input the input is the first source. A name defined in two sources is an error.
    #[clap(long = "source", value_name = "ZIP-OR-DIR")]
    source: Vec<PathBuf>,
}
#[derive(Debug, Parser)]
struct TestArgs {
    /// Pattern to match test cases
    #[clap(default_value = "*")]
    pattern: String,
}
#[derive(Debug, Subcommand)]
enum Sub {
    /// Run the acceptance tests
    Test(TestArgs),
    /// Inspect an abapGit export: objects, dependencies, external requirements, TUI
    Inspect(inspect::cli::Options),
    /// Analyze translation errors: unknown names, presumed kind, compiler gaps
    Analyze(analyze::Options),
    /// Fetch DDIC definitions and function interfaces from an SAP system (read only) as abapGit XML into a DDIC folder (FR-030)
    DdicFetch(ddicfetch::Options),
    /// Read a function module's interface from an SAP system (read only) and print the CALL FUNCTION statement as ABAP
    RfcCall(ddicfetch::aufruf::Options),
    /// Manage external libraries
    #[command(subcommand)]
    Library(LibraryCmd),
}

#[derive(Debug, Subcommand)]
enum LibraryCmd {
    /// Build a library from source (folder or ZIP) as JSON
    Build(library::BuildOptions),
}

/// Argumente der Übersetzung, nachdem die Pflichtangaben geprüft sind.
struct Args {
    input: PathBuf,
    output: PathBuf,
    emit_ir: Option<PathBuf>,
    runtime: Option<PathBuf>,
    program: Option<String>,
    dynp: Option<PathBuf>,
    db_config: Option<PathBuf>,
    ddic: Option<PathBuf>,
    src: Option<PathBuf>,
    sources: Vec<PathBuf>,
}

/// Prüft die SQL-Anfragen des Programms gegen die Datenbank-Konfiguration (`--db-config`). Fehler gehen nach
/// Zeile sortiert nach stderr; ein Fehler beendet den Lauf.
fn check_database(ir: &Ir, path: &Path) {
    let config = Config::from_file(path).unwrap_or_else(|e| fail(e));
    let errors = sqlcheck::check_requests(
        &config,
        &ir.sql_requests,
        &sqlcheck::AdapterCapabilities::builtin(),
    );
    if !errors.is_empty() {
        fail_all(errors);
    }
}

/// Liest die Dynpro-Datei (`--dynp` oder `<name>.dynp` neben dem Programm), prüft sie gegen das Programm und
/// hängt sie an die IR. Fehler und Warnungen gehen nach stderr; ein Fehler beendet den Lauf.
fn attach_dynpro(ir: &mut Ir, input: &Path, dynp: Option<&Path>, is_zip: bool) {
    if is_zip {
        if dynp.is_some() {
            fail("--dynp is not supported with ZIP input");
        }
        if let Some(r) = ir.screen_refs.first() {
            fail(format!(
                "Line {}: {} is not supported with ZIP input (abapGit DYNP objects are not read)",
                r.line, r.what
            ));
        }
        return;
    }
    let path = match dynp {
        Some(p) => Some(p.to_path_buf()),
        None => Some(input.with_extension("dynp")).filter(|p| p.exists()),
    };
    let file = path.map(|p| {
        let src =
            std::fs::read_to_string(&p).unwrap_or_else(|e| fail(format!("{}: {e}", p.display())));
        dynpro::parse_dynp(&p.display().to_string(), &src).unwrap_or_else(|e| fail(e))
    });
    let abap = input.display().to_string();
    let diags = dynpro::check(file.as_ref(), ir, &abap);
    let mut errors = 0;
    for d in &diags {
        eprintln!("abapc: {d}");
        if !d.warning {
            errors += 1;
        }
    }
    if errors > 0 {
        fail(format!("{errors} error(s) found"));
    }
    ir.screens = file;
}

fn runtime_library_name() -> &'static str {
    if cfg!(target_env = "msvc") {
        "abap_rt.lib"
    } else {
        "libabap_rt.a"
    }
}

fn default_runtime() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(runtime_library_name())))
        .unwrap_or_else(|| PathBuf::from(runtime_library_name()))
}

/// Gibt alle gesammelten Fehler nach Zeile sortiert aus und beendet das Programm.
fn fail_all(mut errors: Vec<CompileError>) -> ! {
    errors.sort_by_key(|e| e.line);
    for e in &errors {
        eprintln!("abapc: {e}");
    }
    eprintln!("abapc: {} error(s) found", errors.len());
    process::exit(1);
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("abapc: {msg}");
    process::exit(1);
}

fn emit_object(module: &inkwell::module::Module, path: &Path) -> Result<(), String> {
    Target::initialize_native(&InitializationConfig::default()).map_err(|e| e.to_string())?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let cpu = TargetMachine::get_host_cpu_name();
    let features = TargetMachine::get_host_cpu_features();
    let tm = target
        .create_target_machine(
            &triple,
            cpu.to_str().unwrap_or("generic"),
            features.to_str().unwrap_or(""),
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or("Could not create target machine")?;
    module.set_triple(&triple);
    module.set_data_layout(&tm.get_target_data().get_data_layout());
    tm.write_to_file(module, FileType::Object, path)
        .map_err(|e| e.to_string())
}

/// Sucht link.exe samt LIB/PATH über die Visual-Studio-Installation,
/// sodass keine Developer-Shell nötig ist; Fallback ist link.exe im PATH.
#[cfg(target_env = "msvc")]
fn msvc_linker() -> Command {
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64-pc-windows-msvc"
    } else {
        "x86_64-pc-windows-msvc"
    };
    cc::windows_registry::find(arch, "link.exe")
        .map(Command::from)
        .unwrap_or_else(|| Command::new("link.exe"))
}

/// Zusätzliche Bibliotheken für `CALL FUNCTION ... DESTINATION` (FR-023, Feature `rfc`): `sapnwrfc.lib` aus dem
/// SDK-Verzeichnis, das beim Bau von `abapc` in `SAPNWRFCSDK` stand. Die Laufzeit `sapnwrfc.dll` muss zur Laufzeit
/// im Suchpfad liegen.
#[cfg(all(feature = "rfc", target_env = "msvc"))]
fn rfc_link_args() -> Vec<String> {
    match option_env!("SAPNWRFCSDK") {
        Some(dir) => vec![
            format!("/LIBPATH:{}", Path::new(dir).join("lib").display()),
            "sapnwrfc.lib".to_string(),
        ],
        None => vec!["sapnwrfc.lib".to_string()],
    }
}

#[cfg(all(not(feature = "rfc"), target_env = "msvc"))]
fn rfc_link_args() -> Vec<String> {
    Vec::new()
}

fn link(obj: &Path, runtime: &Path, exe: &Path) -> Result<(), String> {
    #[cfg(target_env = "msvc")]
    let output = msvc_linker()
        .arg("/NOLOGO")
        .arg("/SUBSYSTEM:CONSOLE")
        .arg(format!("/OUT:{}", exe.display()))
        .arg(obj)
        .arg(runtime)
        .args([
            "kernel32.lib",
            "ntdll.lib",
            "userenv.lib",
            "ws2_32.lib",
            "dbghelp.lib",
            "user32.lib",
            "/DEFAULTLIB:msvcrt",
        ])
        .args(rfc_link_args())
        .output()
        .map_err(|e| format!("Cannot start linker 'link.exe': {e}"))?;

    #[cfg(not(target_env = "msvc"))]
    let output = Command::new("cc")
        .arg(obj)
        .arg(runtime)
        .arg("-o")
        .arg(exe)
        .args(["-lpthread", "-ldl", "-lm", "-lgcc_s"])
        .output()
        .map_err(|e| format!("Cannot start linker 'cc': {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Linking failed:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// Übersetzt die Eingabe bis zur IR: Hauptprogramm aus einem ZIP-Export mit DDIC, sonst eine ABAP-Datei.
/// Übersetzt die Eingabe bis zur IR. Quellen für Typen, DDIC und Klassen (FR-009): bei einem ZIP-Export der
/// Export selbst, bei einer ABAP-Datei `--ddic` und `--src` (je nur eine Art); dazu jede `--source`. Alle Quellen
/// werden zusammengeführt, ein doppelter Name über Quellen hinweg ist ein Fehler.
fn lower_input(
    input: &Path,
    is_zip: bool,
    program: Option<&str>,
    ddic: Option<&Path>,
    src: Option<&Path>,
    sources: &[PathBuf],
) -> Ir {
    if is_zip && ddic.is_some() {
        fail("--ddic is not used with a ZIP export (the export carries its own DDIC)");
    }
    if is_zip && src.is_some() {
        fail("--src is not used with a ZIP export (the export carries its own sources)");
    }
    let mut parts = Vec::new();
    // Funktionsgruppen (FR-021, FR-024): Bausteine und TOP-Include aus dem Export oder dem Quellverzeichnis
    let mut groups = Vec::new();
    // ZIP-Eingabe: Hauptprogramm aus dem Export, INCLUDEs aus demselben Export aufgelöst
    let zip_program = if is_zip {
        let mut programs = project::load_programs(input).unwrap_or_else(|e| fail(e));
        let name = project::main_program(&programs, program).unwrap_or_else(|e| fail(e));
        let mut prog = programs
            .remove(&name)
            .expect("main program is present in the export");
        project::expand_includes(&mut prog, &programs);
        groups = project::load_function_groups(input).unwrap_or_else(|e| fail(e));
        parts.push(project::SourceParts::read(input).unwrap_or_else(|e| fail(e)));
        Some(prog)
    } else {
        if let Some(dir) = ddic {
            parts.push(project::SourceParts::ddic_dir(dir).unwrap_or_else(|e| fail(e)));
        }
        if let Some(dir) = src {
            parts.push(project::SourceParts::src_dir(dir).unwrap_or_else(|e| fail(e)));
            groups = project::load_function_groups_dir(dir).unwrap_or_else(|e| fail(e));
        }
        None
    };
    for source in sources {
        parts.push(project::SourceParts::read(source).unwrap_or_else(|e| fail(e)));
    }
    let (ddic, objects) = project::merge_sources(parts).unwrap_or_else(|e| fail(e));
    for skipped in &ddic.skipped {
        eprintln!("abapc: note: DDIC object skipped: {skipped}");
    }
    if let Some(prog) = zip_program {
        info!("loading from zip");
        let mut prog = prog;
        prog.function_groups = groups;
        let globals = project::referenced_definitions(objects, &prog).unwrap_or_else(|e| fail(e));

        match lower_program_with_globals(&prog, &ddic, &globals) {
            Ok(ir) => ir,
            Err(errors) => fail_all(errors),
        }
    } else {
        info!("loading from dir");
        let text = std::fs::read_to_string(input)
            .unwrap_or_else(|e| fail(format!("{}: {e}", input.display())));
        let globals = if objects.is_empty() {
            Vec::new()
        } else {
            let prog = inspect::abap::parse_l1(&text);
            project::referenced_definitions(objects, &prog).unwrap_or_else(|e| fail(e))
        };
        // info!("globals: {:#?}", globals);
        // info!("ddic: {:#?}", ddic);
        match parse_source_with_groups(&text, &ddic, &globals, groups) {
            Ok(ir) => ir,
            Err(errors) => fail_all(errors),
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let env_filter = if matches!(cli.command, Some(Sub::Test(_))) {
        EnvFilter::new("info")
    } else {
        EnvFilter::from_default_env()
    };
    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(env_filter)
        .init();
    if let Some(path) = &cli.dump_sql {
        // Nur bis zur IR übersetzen und die SQL-Anfragen als JSON ausgeben (kein Codegen, kein Linken)
        let is_zip = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        let ir = lower_input(
            path,
            is_zip,
            cli.program.as_deref(),
            cli.ddic.as_deref(),
            cli.src.as_deref(),
            &cli.source,
        );
        let json = serde_json::to_string_pretty(&ir.sql_requests).unwrap_or_else(|e| fail(e));
        println!("{json}");
        return;
    }
    match cli.command {
        Some(Sub::Test(args)) => {
            let abapc = std::env::current_exe().unwrap_or_else(|e| fail(e));
            acceptance::acceptance(
                glob::Pattern::new(&args.pattern).unwrap(),
                &abapc,
                &default_runtime(),
            );
            return;
        }
        Some(Sub::Inspect(opts)) => {
            inspect::cli::run(opts);
            return;
        }
        Some(Sub::Analyze(opts)) => {
            analyze::run(opts);
            return;
        }
        Some(Sub::DdicFetch(opts)) => {
            if let Err(e) = ddicfetch::run(opts) {
                fail(e);
            }
            return;
        }
        Some(Sub::RfcCall(opts)) => {
            if let Err(e) = ddicfetch::aufruf::run(opts) {
                fail(e);
            }
            return;
        }
        Some(Sub::Library(LibraryCmd::Build(opts))) => {
            if let Err(e) = library::build(opts) {
                fail(e);
            }
            return;
        }
        None => {}
    }
    let (Some(input), Some(output)) = (cli.input, cli.output) else {
        fail("Specify input file and -o <output> (analysis: abapc inspect <zip>)")
    };
    let is_zip = input
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let args = Args {
        input,
        output,
        emit_ir: cli.emit_ir,
        runtime: cli.runtime,
        program: cli.program,
        dynp: cli.dynp,
        db_config: cli.db_config,
        ddic: cli.ddic,
        src: cli.src,
        sources: cli.source,
    };
    info!("ABAPC starting");
    info!(
        "Translating {} into {}",
        args.input.display(),
        args.output.display()
    );
    let mut ir = lower_input(
        &args.input,
        is_zip,
        args.program.as_deref(),
        args.ddic.as_deref(),
        args.src.as_deref(),
        &args.sources,
    );

    if let Some(path) = &args.db_config {
        trace!("check database");
        check_database(&ir, path);
    }
    trace!("attach dynpro");
    attach_dynpro(&mut ir, &args.input, args.dynp.as_deref(), is_zip);

    let ctx = Context::create();
    let mut cg = Codegen::new(&ctx);
    trace!("emit programm");
    if let Err(errors) = cg.emit_program(&ir) {
        fail_all(errors);
    }
    if let Some(ll) = &args.emit_ir {
        if let Err(e) = cg.module.print_to_file(ll) {
            fail(format!("IR file not writable: {e}"));
        }
    }

    let obj = args.output.with_extension("o");
    trace!("emit object");
    if let Err(e) = emit_object(&cg.module, &obj) {
        fail(format!("Object file: {e}"));
    }
    let runtime = args.runtime.clone().unwrap_or_else(default_runtime);
    if !runtime.exists() {
        fail(format!("runtime library not found: {}", runtime.display()));
    }
    if let Err(e) = link(&obj, &runtime, &args.output) {
        fail(e);
    }
    let _ = std::fs::remove_file(&obj);
    if let Err(e) = copy_rfc_runtime(&args.output) {
        fail(e);
    }
    info!("Compilation successful");
}

/// Laufzeit-DLLs des SAP NW RFC SDK (FR-023): neben das erzeugte Programm kopieren, damit es ohne PATH-Eintrag läuft.
/// Quelle ist das Verzeichnis `lib` des SDK, das beim Bau von `abapc` in `SAPNWRFCSDK` stand.
#[cfg(all(feature = "rfc", target_env = "msvc"))]
fn copy_rfc_runtime(exe: &Path) -> Result<(), String> {
    const RUNTIME_DLLS: [&str; 5] = [
        "sapnwrfc.dll",
        "icudt57.dll",
        "icuin57.dll",
        "icuuc57.dll",
        "libsapucum.dll",
    ];
    let Some(dir) = option_env!("SAPNWRFCSDK") else {
        return Err(
            "SAPNWRFCSDK was not set at build time; cannot copy the RFC runtime DLLs".to_string(),
        );
    };
    let lib = Path::new(dir).join("lib");
    let target = exe.parent().unwrap_or(Path::new("."));
    for dll in RUNTIME_DLLS {
        let from = lib.join(dll);
        let to = target.join(dll);
        std::fs::copy(&from, &to).map_err(|e| {
            format!(
                "Cannot copy '{}' to '{}': {e}",
                from.display(),
                to.display()
            )
        })?;
    }
    Ok(())
}

#[cfg(not(all(feature = "rfc", target_env = "msvc")))]
fn copy_rfc_runtime(_exe: &Path) -> Result<(), String> {
    Ok(())
}
