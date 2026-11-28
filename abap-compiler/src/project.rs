//! Programme aus einem abapGit-ZIP laden und ihre INCLUDEs auflösen.
//!
//! Ein `INCLUDE name` wird durch den Inhalt von `name.prog.abap` aus demselben Export ersetzt.
//! Die Ersetzung passiert auf der Ebene des geparsten Programms, daher bleiben die Zeilennummern
//! der Include-Datei erhalten.
//!
//! Routinen (`FORM`, `MODULE`, Ereignisse) und Klassen sind deklarativ. Steht ein Include innerhalb
//! eines Blocks, werden sie auf die oberste Ebene gehoben, die ausführbaren Anweisungen bleiben an
//! ihrer Stelle. Nicht auflösbar bleiben `INCLUDE TYPE`/`STRUCTURE`, Feldsymbole und Includes ohne
//! Datei im Export.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use zip::ZipArchive;

use crate::ddic::{self, Ddic};
use crate::inspect::abap::{
    parse_l1, ClassDef, ClassKind, Item, Kind, Program, Statement, TopItem,
};
use crate::inspect::cli::read_abap_files;
use crate::inspect::objects::object_key;
use std::collections::BTreeSet;

/// Alle Programme (PROG-Objekte) eines ZIP-Exports: Name (klein) -> geparstes Programm.
pub fn load_programs(zip_path: &Path) -> Result<BTreeMap<String, Program>, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    let mut programs = BTreeMap::new();
    for (path, src) in read_abap_files(&mut archive) {
        if let Some((obj_type, name)) = object_key(&path) {
            if obj_type == "PROG" {
                programs.insert(name, parse_l1(&src));
            }
        }
    }
    Ok(programs)
}

fn has_report(prog: &Program) -> bool {
    prog.items
        .iter()
        .any(|i| matches!(i, TopItem::Statement(s) if s.keyword() == "REPORT"))
}

/// Name des Hauptprogramms: der angegebene, sonst das einzige Programm mit REPORT.
pub fn main_program(
    programs: &BTreeMap<String, Program>,
    requested: Option<&str>,
) -> Result<String, String> {
    if let Some(name) = requested {
        let key = name.to_lowercase();
        return if programs.contains_key(&key) {
            Ok(key)
        } else {
            Err(format!("Program '{name}' not found in the export"))
        };
    }
    let reports: Vec<&String> = programs
        .iter()
        .filter(|(_, p)| has_report(p))
        .map(|(n, _)| n)
        .collect();
    match reports.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err("no program with REPORT in the export; specify --program".into()),
        many => Err(format!(
            "several programs with REPORT ({}); specify --program",
            many.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Name des Includes, falls die Anweisung ein auflösbarer `INCLUDE name` ist.
fn include_target(s: &Statement) -> Option<String> {
    if s.keyword() != "INCLUDE" {
        return None;
    }
    let t = s.tokens.get(1)?;
    if t.is_word("TYPE") || t.is_word("STRUCTURE") || t.text.starts_with('<') {
        return None;
    }
    Some(t.text.to_lowercase())
}

/// Löst alle INCLUDEs des Programms rekursiv auf. Zyklen werden nicht erneut eingesetzt.
pub fn expand_includes(main: &mut Program, programs: &BTreeMap<String, Program>) {
    let mut stack = Vec::new();
    expand_top(&mut main.items, programs, &mut stack);
}

/// Oberste Ebene: ein Include wird an seiner Stelle durch seine Elemente ersetzt.
fn expand_top(
    items: &mut Vec<TopItem>,
    programs: &BTreeMap<String, Program>,
    stack: &mut Vec<String>,
) {
    let mut out = Vec::with_capacity(items.len());
    for item in std::mem::take(items) {
        let target = match &item {
            TopItem::Statement(s) => include_target(s),
            _ => None,
        };
        if let Some(name) = target {
            if let Some(inc) = programs.get(&name).filter(|_| !stack.contains(&name)) {
                stack.push(name);
                let mut inner = inc.items.clone();
                expand_top(&mut inner, programs, stack);
                stack.pop();
                out.extend(inner);
                continue;
            }
        }
        let mut hoisted = Vec::new();
        out.push(expand_in_body(item, programs, stack, &mut hoisted));
        out.extend(hoisted);
    }
    *items = out;
}

/// Includes innerhalb von Routinen, Blöcken und Klassen-Implementierungen.
/// Herausgehobene Routinen und Klassen landen in `hoisted` und werden auf oberster Ebene eingefügt.
fn expand_in_body(
    item: TopItem,
    programs: &BTreeMap<String, Program>,
    stack: &mut Vec<String>,
    hoisted: &mut Vec<TopItem>,
) -> TopItem {
    match item {
        TopItem::Block { head, mut body } => {
            expand_items(&mut body, programs, stack, hoisted);
            TopItem::Block { head, body }
        }
        TopItem::Routine {
            kind,
            name,
            head,
            mut body,
        } => {
            expand_items(&mut body, programs, stack, hoisted);
            TopItem::Routine {
                kind,
                name,
                head,
                body,
            }
        }
        TopItem::Class(mut class) => {
            for method in class.methods.iter_mut() {
                expand_items(&mut method.body, programs, stack, hoisted);
            }
            expand_items(&mut class.other, programs, stack, hoisted);
            TopItem::Class(class)
        }
        other => other,
    }
}

/// Ersetzt INCLUDEs in einer Anweisungsfolge. Routinen und Klassen aus dem Include werden
/// nach `hoisted` verschoben, Anweisungen und Blöcke bleiben an der Stelle.
fn expand_items(
    items: &mut Vec<Item>,
    programs: &BTreeMap<String, Program>,
    stack: &mut Vec<String>,
    hoisted: &mut Vec<TopItem>,
) {
    let mut out = Vec::with_capacity(items.len());
    for item in std::mem::take(items) {
        let target = match &item {
            Item::Statement(s) => include_target(s),
            Item::Block { .. } => None,
        };
        if let Some(name) = target {
            if let Some(inc) = programs.get(&name).filter(|_| !stack.contains(&name)) {
                stack.push(name);
                let mut inner = inc.items.clone();
                expand_top(&mut inner, programs, stack);
                stack.pop();
                for top in inner {
                    match top {
                        TopItem::Statement(s) => out.push(Item::Statement(s)),
                        TopItem::Block { head, body } => out.push(Item::Block { head, body }),
                        other => hoisted.push(other),
                    }
                }
                continue;
            }
        }
        let item = match item {
            Item::Block { head, mut body } => {
                expand_items(&mut body, programs, stack, hoisted);
                Item::Block { head, body }
            }
            other => other,
        };
        out.push(item);
    }
    *items = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(src: &str) -> Program {
        parse_l1(src)
    }

    fn lib(files: &[(&str, &str)]) -> BTreeMap<String, Program> {
        files
            .iter()
            .map(|(n, s)| (n.to_string(), prog(s)))
            .collect()
    }

    #[test]
    fn top_level_include_is_replaced_by_its_items() {
        let libs = lib(&[("inc", "WRITE 'a'.\n")]);
        let mut main = prog("REPORT zt.\nINCLUDE inc.\nWRITE 'b'.\n");
        expand_includes(&mut main, &libs);
        let kinds: Vec<String> = main
            .items
            .iter()
            .map(|i| match i {
                TopItem::Statement(s) => s.text(),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(kinds, vec!["REPORT zt", "WRITE 'a'", "WRITE 'b'"]);
    }

    #[test]
    fn nested_include_keeps_statements_and_hoists_routines() {
        let libs = lib(&[(
            "dyn",
            "MODULE status OUTPUT.\n  WRITE 'x'.\nENDMODULE.\nWRITE 'y'.\n",
        )]);
        let mut main = prog("REPORT zt.\nSTART-OF-SELECTION.\n  INCLUDE dyn.\n  WRITE 'z'.\n");
        expand_includes(&mut main, &libs);
        // MODULE wandert auf die oberste Ebene, WRITE bleibt im Block
        assert!(main
            .items
            .iter()
            .any(|i| matches!(i, TopItem::Routine { kind, .. } if kind == "MODULE")));
        let block = main
            .items
            .iter()
            .find_map(|i| match i {
                TopItem::Routine { body, .. } => Some(body),
                _ => None,
            })
            .expect("START-OF-SELECTION");
        let texts: Vec<String> = block
            .iter()
            .map(|i| match i {
                Item::Statement(s) => s.text(),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(texts, vec!["WRITE 'y'", "WRITE 'z'"]);
    }

    #[test]
    fn cyclic_include_is_not_expanded_twice() {
        let libs = lib(&[("a", "INCLUDE a.\nWRITE 'a'.\n")]);
        let mut main = prog("REPORT zt.\nINCLUDE a.\n");
        expand_includes(&mut main, &libs);
        let writes = main
            .items
            .iter()
            .filter(|i| matches!(i, TopItem::Statement(s) if s.text() == "WRITE 'a'"))
            .count();
        assert_eq!(writes, 1);
        // der zyklische Include bleibt als unaufgelöste Anweisung stehen
        assert!(main
            .items
            .iter()
            .any(|i| matches!(i, TopItem::Statement(s) if s.keyword() == "INCLUDE")));
    }

    #[test]
    fn missing_include_stays_unresolved() {
        let libs = lib(&[]);
        let mut main = prog("REPORT zt.\nINCLUDE nichtda.\n");
        expand_includes(&mut main, &libs);
        assert!(main
            .items
            .iter()
            .any(|i| matches!(i, TopItem::Statement(s) if s.keyword() == "INCLUDE")));
    }
}

/// Definition einer globalen Klasse oder eines Interfaces (`<name>.clas.abap`, `<name>.intf.abap`) aus dem
/// Dateinamen und dem Quelltext. Nur die Hauptdatei zählt: `<name>.clas.locals_def.abap` und ähnliche
/// Dateien haben mehr Namensteile und werden übergangen. Der Rumpf (IMPLEMENTATION) bleibt unberührt.
fn global_definition(path: &str, src: &str) -> Option<ClassDef> {
    let file = path.rsplit('/').next().unwrap_or(path);
    if file.split('.').count() != 3 {
        return None;
    }
    let (kind, name) = object_key(path)?;
    if kind != "CLAS" && kind != "INTF" {
        return None;
    }
    parse_l1(src).items.into_iter().find_map(|item| match item {
        TopItem::Class(c)
            if c.kind != ClassKind::Implementation
                && c.name.eq_ignore_ascii_case(&name)
                && !c.head.has("DEFERRED")
                && !c.head.has("LOAD") =>
        {
            Some(c)
        }
        _ => None,
    })
}

/// Globale Klassen und Interfaces (CLAS, INTF) eines ZIP-Exports, nur die Definitionen (FR-008 Stufe 1).
pub fn load_global_definitions(zip_path: &Path) -> Result<Vec<ClassDef>, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    Ok(read_abap_files(&mut archive)
        .iter()
        .filter_map(|(path, src)| global_definition(path, src))
        .collect())
}

/// Globale Klassen und Interfaces aus einem Verzeichnis mit abapGit-Dateien (`--src`), nur die Definitionen
/// (FR-008 Stufe 1). Nur die Dateien unmittelbar in diesem Verzeichnis.
pub fn load_global_definitions_dir(dir: &Path) -> Result<Vec<ClassDef>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".abap"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Nur der Dateiname zählt; `object_key` trennt Pfade nur an `/`
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some(def) = global_definition(&file, &text) {
            out.push(def);
        }
    }
    Ok(out)
}

/// Alle Wörter (klein) einer Klassenbeschreibung: Kopf, Deklarationen, Methodenköpfe und -rümpfe.
fn class_words(c: &ClassDef, out: &mut BTreeSet<String>) {
    statement_words(&c.head, out);
    for m in &c.members {
        statement_words(&m.statement, out);
    }
    for method in &c.methods {
        statement_words(&method.head, out);
        items_words(&method.body, out);
    }
    items_words(&c.other, out);
}

fn statement_words(s: &Statement, out: &mut BTreeSet<String>) {
    for t in s.tokens.iter().filter(|t| t.kind == Kind::Word) {
        out.insert(t.text.to_lowercase());
    }
}

fn items_words(items: &[Item], out: &mut BTreeSet<String>) {
    for item in items {
        match item {
            Item::Statement(s) => statement_words(s, out),
            Item::Block { head, body } => {
                statement_words(head, out);
                items_words(body, out);
            }
        }
    }
}

/// Wörter des Hauptprogramms (nach Auflösung der INCLUDEs).
pub fn program_words(prog: &Program) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for item in &prog.items {
        match item {
            TopItem::Statement(s) => statement_words(s, &mut out),
            TopItem::Block { head, body } => {
                statement_words(head, &mut out);
                items_words(body, &mut out);
            }
            TopItem::Routine { head, body, .. } => {
                statement_words(head, &mut out);
                items_words(body, &mut out);
            }
            TopItem::Class(c) => class_words(c, &mut out),
        }
    }
    out
}

/// Wählt die globalen Definitionen aus, die das Programm erreicht: direkt über ein Wort im Programm oder
/// über eine andere ausgewählte Definition (Abschluss). Die Ergebnisliste ist so geordnet, dass jede
/// Definition nach den Definitionen steht, die sie braucht (Oberklassen, Interfaces, Typen).
/// Zyklische Verweise zwischen globalen Definitionen sind ein Fehler (Stufe 1, siehe FR-008).
pub fn referenced_definitions(
    objects: Vec<ClassDef>,
    prog: &Program,
) -> Result<Vec<ClassDef>, String> {
    let mut by_name: std::collections::BTreeMap<String, ClassDef> = Default::default();
    for def in objects {
        let key = def.name.to_lowercase();
        if by_name.insert(key.clone(), def).is_some() {
            return Err(format!("Global object '{key}' is defined twice"));
        }
    }
    // Abschluss: alle Namen, die das Programm oder eine ausgewählte Definition erreichen
    let mut selected: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = program_words(prog)
        .into_iter()
        .filter(|w| by_name.contains_key(w))
        .collect();
    while let Some(name) = stack.pop() {
        if !selected.insert(name.clone()) {
            continue;
        }
        let mut words = BTreeSet::new();
        class_words(&by_name[&name], &mut words);
        for w in words {
            if by_name.contains_key(&w) && w != name && !selected.contains(&w) {
                stack.push(w);
            }
        }
    }
    // Topologische Sortierung (Tiefensuche), Reihenfolge stabil nach Name
    let deps = |name: &str| -> Vec<String> {
        let mut words = BTreeSet::new();
        class_words(&by_name[name], &mut words);
        words
            .into_iter()
            .filter(|w| w != name && selected.contains(w))
            .collect()
    };
    let mut order: Vec<String> = Vec::new();
    let mut state: std::collections::BTreeMap<String, bool> = Default::default(); // false: in Arbeit
    fn visit(
        name: &str,
        deps: &dyn Fn(&str) -> Vec<String>,
        state: &mut std::collections::BTreeMap<String, bool>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        match state.get(name) {
            Some(true) => return Ok(()),
            Some(false) => {
                return Err(format!(
                    "Cyclic reference between global definitions involving '{name}' is not supported yet"
                ))
            }
            None => {}
        }
        state.insert(name.to_string(), false);
        for d in deps(name) {
            visit(&d, deps, state, order)?;
        }
        state.insert(name.to_string(), true);
        order.push(name.to_string());
        Ok(())
    }
    for name in &selected {
        visit(name, &deps, &mut state, &mut order)?;
    }
    Ok(order
        .into_iter()
        .filter_map(|name| by_name.remove(&name))
        .collect())
}

/// DDIC-Definitionen (TABL, DTEL, DOMA) aus einem Verzeichnis mit abapGit-XML-Dateien (`--ddic`).
/// Nur die Dateien unmittelbar in diesem Verzeichnis, sortiert nach Dateiname.
pub fn load_ddic_dir(dir: &Path) -> Result<Ddic, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.to_string_lossy();
            name.ends_with(".tabl.xml")
                || name.ends_with(".dtel.xml")
                || name.ends_with(".doma.xml")
                || name.ends_with(".ttyp.xml")
        })
        .collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((path.to_string_lossy().to_string(), text));
    }
    Ok(ddic::from_files(&files))
}

/// DDIC-Definitionen (TABL, DTEL, DOMA) eines ZIP-Exports.
pub fn load_ddic(zip_path: &Path) -> Result<Ddic, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("ZIP entry {i}: {e}"))?;
        let name = entry.name().to_string();
        if name.ends_with(".tabl.xml")
            || name.ends_with(".dtel.xml")
            || name.ends_with(".doma.xml")
            || name.ends_with(".ttyp.xml")
        {
            let mut text = String::new();
            entry
                .read_to_string(&mut text)
                .map_err(|e| format!("{name}: {e}"))?;
            files.push((name, text));
        }
    }
    Ok(ddic::from_files(&files))
}

#[cfg(test)]
mod global_definition_tests {
    //! Globale Klassen und Interfaces aus dem Paket: welche Dateien zählen, Auswahl und Reihenfolge (FR-008).
    use super::*;

    fn program(src: &str) -> Program {
        parse_l1(src)
    }

    fn names(defs: &[ClassDef]) -> Vec<String> {
        defs.iter().map(|d| d.name.to_lowercase()).collect()
    }

    #[test]
    fn only_the_main_file_of_a_class_is_a_global_definition() {
        let src = "CLASS zcl_x DEFINITION PUBLIC.\nENDCLASS.\n";
        assert!(global_definition("src/zcl_x.clas.locals_def.abap", src).is_none());
        let def = global_definition("src/zcl_x.clas.abap", src).expect("main file is a definition");
        assert_eq!(def.name.to_lowercase(), "zcl_x");
        assert_eq!(def.kind, ClassKind::Definition);
    }

    #[test]
    fn interface_file_gives_an_interface_definition() {
        let src = "INTERFACE zif_x PUBLIC.\n  TYPES ty TYPE i.\nENDINTERFACE.\n";
        let def = global_definition("zif_x.intf.abap", src).expect("interface");
        assert_eq!(def.kind, ClassKind::Interface);
    }

    #[test]
    fn implementation_part_is_not_taken_as_definition() {
        let src = "CLASS zcl_x IMPLEMENTATION.\nENDCLASS.\n";
        assert!(global_definition("zcl_x.clas.abap", src).is_none());
    }

    #[test]
    fn selection_puts_dependencies_first() {
        // zcl_a erbt von zcl_z: zcl_z muss vor zcl_a stehen, obwohl der Name später sortiert ist
        let objects = vec![
            global_definition(
                "zcl_a.clas.abap",
                "CLASS zcl_a DEFINITION PUBLIC INHERITING FROM zcl_z.\nENDCLASS.\n",
            )
            .unwrap(),
            global_definition(
                "zcl_z.clas.abap",
                "CLASS zcl_z DEFINITION PUBLIC.\nENDCLASS.\n",
            )
            .unwrap(),
        ];
        let prog = program("DATA lo TYPE REF TO zcl_a.\n");
        let picked = referenced_definitions(objects, &prog).expect("no cycle");
        assert_eq!(names(&picked), vec!["zcl_z", "zcl_a"]);
    }

    #[test]
    fn selection_leaves_out_objects_the_program_does_not_reach() {
        let objects = vec![
            global_definition("zcl_x.clas.abap", "CLASS zcl_x DEFINITION.\nENDCLASS.\n").unwrap(),
            global_definition("zcl_y.clas.abap", "CLASS zcl_y DEFINITION.\nENDCLASS.\n").unwrap(),
        ];
        let prog = program("DATA lv TYPE zcl_x=>ty.\n");
        let picked = referenced_definitions(objects, &prog).expect("no cycle");
        assert_eq!(names(&picked), vec!["zcl_x"]);
    }

    #[test]
    fn selection_reports_a_cycle_between_definitions() {
        let objects = vec![
            global_definition(
                "zcl_a.clas.abap",
                "CLASS zcl_a DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    TYPES t TYPE REF TO zcl_b.\nENDCLASS.\n",
            )
            .unwrap(),
            global_definition(
                "zcl_b.clas.abap",
                "CLASS zcl_b DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    TYPES t TYPE REF TO zcl_a.\nENDCLASS.\n",
            )
            .unwrap(),
        ];
        let prog = program("DATA lv TYPE zcl_a=>t.\n");
        let error = referenced_definitions(objects, &prog).expect_err("cycle");
        assert!(error.contains("Cyclic reference"), "{error}");
    }

    #[test]
    fn selection_rejects_the_same_object_twice() {
        let objects = vec![
            global_definition("zcl_x.clas.abap", "CLASS zcl_x DEFINITION.\nENDCLASS.\n").unwrap(),
            global_definition("zcl_x.clas.abap", "CLASS zcl_x DEFINITION.\nENDCLASS.\n").unwrap(),
        ];
        let prog = program("DATA lv TYPE zcl_x=>ty.\n");
        let error = referenced_definitions(objects, &prog).expect_err("duplicate");
        assert!(error.contains("defined twice"), "{error}");
    }

    #[test]
    fn selection_ignores_a_self_reference() {
        // Eine Klasse darf sich selbst als Typ nennen (Factory-Parameter), das ist kein Zyklus
        let objects = vec![global_definition(
            "zcl_x.clas.abap",
            "CLASS zcl_x DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    TYPES t TYPE REF TO zcl_x.\nENDCLASS.\n",
        )
        .unwrap()];
        let prog = program("DATA lv TYPE zcl_x=>t.\n");
        let picked = referenced_definitions(objects, &prog).expect("no cycle");
        assert_eq!(names(&picked), vec!["zcl_x"]);
    }

    fn temp_dir_for(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("abapc-global-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn directory_loader_reads_class_and_interface_main_files_only() {
        let dir = temp_dir_for("dir");
        std::fs::write(
            dir.join("zcl_x.clas.abap"),
            "CLASS zcl_x DEFINITION PUBLIC.\nENDCLASS.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("zcl_x.clas.locals_def.abap"),
            "CLASS lcl DEFINITION.\nENDCLASS.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("zif_y.intf.abap"),
            "INTERFACE zif_y PUBLIC.\nENDINTERFACE.\n",
        )
        .unwrap();
        let defs = load_global_definitions_dir(&dir).expect("directory readable");
        assert_eq!(names(&defs), vec!["zcl_x", "zif_y"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_loader_reads_class_and_interface_main_files_only() {
        let dir = temp_dir_for("zip");
        let path = dir.join("export.zip");
        {
            let file = File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            for (name, text) in [
                (
                    "src/zcl_x.clas.abap",
                    "CLASS zcl_x DEFINITION PUBLIC.\nENDCLASS.\n",
                ),
                (
                    "src/zcl_x.clas.locals_def.abap",
                    "CLASS lcl DEFINITION.\nENDCLASS.\n",
                ),
                (
                    "src/zif_y.intf.abap",
                    "INTERFACE zif_y PUBLIC.\nENDINTERFACE.\n",
                ),
                ("src/zprog.prog.abap", "REPORT zprog.\n"),
            ] {
                zip.start_file(name, options).unwrap();
                std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        let defs = load_global_definitions(&path).expect("zip readable");
        assert_eq!(names(&defs), vec!["zcl_x", "zif_y"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
