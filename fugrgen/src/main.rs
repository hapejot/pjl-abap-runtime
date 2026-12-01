//! Kommandozeile für `fugrgen`: liest eine Funktionsgruppen-Beschreibung und schreibt die abapGit-Dateien
//! (FUGR-XML, Include-Dateien, Bausteinrümpfe). Entwicklungswerkzeug, kein Teil der Laufzeit.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use fugrgen::{dateien, parse, schreibe_dateien};

const HILFE: &str = "\
Usage: fugrgen <INPUT> [--out <DIR>] [--force]

  <INPUT>       function group description (text file)
  --out <DIR>   folder for the abapGit files, default: fugr
  --force       overwrite existing files, including function module bodies.
                WARNING: the bodies you filled in are lost. Without this option
                nothing is written when a target file already exists.
  -h, --help    show this help
";

/// Optionen eines Laufs.
struct Optionen {
    eingabe: PathBuf,
    out: PathBuf,
    force: bool,
}

enum Aufruf {
    Hilfe,
    Lauf(Optionen),
}

fn argumente_lesen(args: impl Iterator<Item = String>) -> Result<Aufruf, String> {
    let mut args = args;
    let mut eingabe: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut force = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Aufruf::Hilfe),
            "--force" => force = true,
            "--out" => {
                let wert = args.next().ok_or("--out needs a folder")?;
                out = Some(PathBuf::from(wert));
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
        out: out.unwrap_or_else(|| PathBuf::from("fugr")),
        force,
    }))
}

fn lauf(o: &Optionen) -> Result<(), String> {
    let text = fs::read_to_string(&o.eingabe)
        .map_err(|e| format!("cannot read {}: {e}", o.eingabe.display()))?;
    let gruppen = parse(&text).map_err(|e| format!("{}: {e}", o.eingabe.display()))?;
    let dateien = dateien(&gruppen);
    let geschrieben = schreibe_dateien(&o.out, &dateien, o.force)?;
    for pfad in geschrieben {
        eprintln!("wrote {}", pfad.display());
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
