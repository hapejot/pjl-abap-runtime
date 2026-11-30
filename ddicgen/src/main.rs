//! Kommandozeile für `ddicgen`: liest eine Tabellenbeschreibung und schreibt die abapGit-Dateien
//! (TABL, DTEL, DOMA) und das SQL-Skript.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ddicgen::{abapgit_dateien, elemente_sammeln, parse, sql_skript};

const HILFE: &str = "\
Usage: ddicgen <INPUT> [--ddic <DIR>] [--sql <FILE>] [--force]

  <INPUT>        table definition file
  --ddic <DIR>   folder for the abapGit XML files (TABL, DTEL, DOMA), default: ddic
  --sql <FILE>   write the CREATE TABLE script to FILE, default: stdout
  --force        overwrite existing files
  -h, --help     show this help
";

/// Optionen eines Laufs.
struct Optionen {
    eingabe: PathBuf,
    ddic: PathBuf,
    sql: Option<PathBuf>,
    force: bool,
}

enum Aufruf {
    Hilfe,
    Lauf(Optionen),
}

fn argumente_lesen(args: impl Iterator<Item = String>) -> Result<Aufruf, String> {
    let mut args = args;
    let mut eingabe: Option<PathBuf> = None;
    let mut ddic: Option<PathBuf> = None;
    let mut sql: Option<PathBuf> = None;
    let mut force = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Aufruf::Hilfe),
            "--force" => force = true,
            "--ddic" => {
                let wert = args.next().ok_or("--ddic needs a folder")?;
                ddic = Some(PathBuf::from(wert));
            }
            "--sql" => {
                let wert = args.next().ok_or("--sql needs a file")?;
                sql = Some(PathBuf::from(wert));
            }
            andere if andere.starts_with('-') => {
                return Err(format!("unknown option '{andere}'"));
            }
            andere => {
                if eingabe.is_some() {
                    return Err("only one input file is allowed".to_string());
                }
                eingabe = Some(PathBuf::from(andere));
            }
        }
    }

    let eingabe = eingabe.ok_or("missing input file")?;
    Ok(Aufruf::Lauf(Optionen {
        eingabe,
        ddic: ddic.unwrap_or_else(|| PathBuf::from("ddic")),
        sql,
        force,
    }))
}

fn lauf(o: &Optionen) -> Result<(), String> {
    let text = fs::read_to_string(&o.eingabe)
        .map_err(|e| format!("cannot read {}: {e}", o.eingabe.display()))?;
    let tabellen = parse(&text).map_err(|e| format!("{}: {e}", o.eingabe.display()))?;
    let elemente =
        elemente_sammeln(&tabellen).map_err(|e| format!("{}: {e}", o.eingabe.display()))?;
    let dateien = abapgit_dateien(&tabellen, &elemente);
    let sql = sql_skript(&tabellen);

    // Alle Ziele prüfen, bevor etwas geschrieben wird. Vorhandene Dateien nur mit --force überschreiben.
    if !o.force {
        for datei in &dateien {
            let pfad = o.ddic.join(&datei.name);
            if pfad.exists() {
                return Err(format!(
                    "{} already exists, use --force to overwrite",
                    pfad.display()
                ));
            }
        }
        if let Some(pfad) = &o.sql {
            if pfad.exists() {
                return Err(format!(
                    "{} already exists, use --force to overwrite",
                    pfad.display()
                ));
            }
        }
    }

    fs::create_dir_all(&o.ddic).map_err(|e| format!("cannot create {}: {e}", o.ddic.display()))?;
    for datei in &dateien {
        let pfad = o.ddic.join(&datei.name);
        fs::write(&pfad, &datei.inhalt)
            .map_err(|e| format!("cannot write {}: {e}", pfad.display()))?;
        eprintln!("wrote {}", pfad.display());
    }

    match &o.sql {
        Some(pfad) => {
            fs::write(pfad, &sql).map_err(|e| format!("cannot write {}: {e}", pfad.display()))?;
            eprintln!("wrote {}", pfad.display());
        }
        None => print!("{sql}"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match argumente_lesen(std::env::args().skip(1)) {
        Ok(Aufruf::Hilfe) => {
            print!("{HILFE}");
            ExitCode::SUCCESS
        }
        Ok(Aufruf::Lauf(optionen)) => match lauf(&optionen) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("error: {e}\n\n{HILFE}");
            ExitCode::from(2)
        }
    }
}
