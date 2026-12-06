//! Akzeptanztests: jedes Verzeichnis unter `tests/acceptance/` ist ein Fall. Die Fälle selbst beschreibt
//! `abap_compiler::acceptance` (`doc/sprache.md`, Belege).
//!
//! Aufruf: `cargo test -p abap-compiler --test acceptance`, mit `--features rfc` die RFC-Variante.
//!
//! Der Test ist ein Integrationstest, kein Unit-Test der Bibliothek. Er braucht die gebaute Binary `abapc`
//! (`CARGO_BIN_EXE_abapc`) und die Laufzeit-Staticlib. Cargo kopiert die Staticlib nur für das gebaute Paket. Deshalb
//! baut der Test `abap-rt` mit den Features dieses Laufs in ein eigenes Target-Verzeichnis und übergibt den Pfad an
//! `abapc`. So stimmt die Laufzeit immer mit dem Feature-Stand überein, auch nach einem Wechsel zwischen den Läufen.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Baut `abap-rt` mit den Features dieses Laufs und liefert den Pfad der Staticlib. Das eigene Target-Verzeichnis
/// (`CARGO_TARGET_TMPDIR`) hält die Staticlib getrennt vom Build des Laufs, so entsteht keine Sperre gegen den äußeren
/// Cargo-Lauf.
fn build_runtime() -> PathBuf {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("abap-rt");
    let mut build = Command::new(env!("CARGO"));
    build
        .args(["build", "-q", "-p", "abap-rt", "--target-dir"])
        .arg(&target);
    if cfg!(feature = "rfc") {
        build.args(["--features", "rfc"]);
    }
    let status = build
        .status()
        .expect("cannot run cargo to build the runtime library");
    assert!(status.success(), "building abap-rt failed");
    let name = if cfg!(target_env = "msvc") {
        "abap_rt.lib"
    } else {
        "libabap_rt.a"
    };
    let lib = target.join("debug").join(name);
    assert!(lib.exists(), "runtime library missing: {}", lib.display());
    lib
}

#[test]
fn acceptance_test() {
    let runtime = build_runtime();
    abap_compiler::acceptance::acceptance(
        glob::Pattern::new("*").unwrap(),
        Path::new(env!("CARGO_BIN_EXE_abapc")),
        &runtime,
    );
}
