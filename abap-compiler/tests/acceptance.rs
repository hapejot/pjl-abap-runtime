//! Akzeptanztests: jedes Verzeichnis unter `tests/acceptance/` ist ein Fall. Die Fälle selbst beschreibt
//! `abap_compiler::acceptance` (`doc/sprache.md`, Belege).
//!
//! Aufruf: `cargo test -p abap-compiler --test acceptance`. Der Test liegt bewusst als Integrationstest, nicht als
//! Unit-Test der Bibliothek: Cargo baut die Binary `abapc` nur für Integrationstests mit, und `CARGO_BIN_EXE_abapc`
//! zeigt auf genau diese Binary. Mit `--features rfc` läuft derselbe Test, die RFC-Fälle werden dann nicht übersprungen.

use std::path::Path;

#[test]
fn acceptance_test() {
    abap_compiler::acceptance::acceptance(
        glob::Pattern::new("*").unwrap(),
        Path::new(env!("CARGO_BIN_EXE_abapc")),
    );
}
