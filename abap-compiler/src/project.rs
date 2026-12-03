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

use tracing::info;
use zip::ZipArchive;

use crate::ddic::{self, Ddic};
use crate::fugr_xml;
use crate::inspect::abap::{
    interface_marks, parse_l1, ClassDef, ClassKind, FunctionGroup, Item, Kind, Program, Statement,
    TopItem,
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

/// Funktionsgruppen (FUGR) eines ZIP-Exports (FR-021, FR-024): je Gruppe das TOP-Include und die Bausteine.
/// Die Schnittstellen aus den `<gruppe>.fugr.xml`-Dateien werden angewendet (FR-026).
pub fn load_function_groups(zip_path: &Path) -> Result<Vec<FunctionGroup>, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    let mut groups = collect_function_groups(read_abap_files(&mut archive))?;
    let xml = fugr_xml_entries_zip(&mut archive)?;
    fugr_xml::apply_interfaces(&mut groups, &xml)?;
    Ok(groups)
}

/// Funktionsgruppen aus einem Quellverzeichnis (`--src`, FR-024). Gelesen werden die `.abap`-Dateien unmittelbar
/// in `dir`, wie im abapGit-Format. Die `<gruppe>.fugr.xml`-Dateien desselben Verzeichnisses liefern die
/// Schnittstellen der Bausteine (FR-026).
pub fn load_function_groups_dir(dir: &Path) -> Result<Vec<FunctionGroup>, String> {
    let mut files = Vec::new();
    for path in sorted_files_in(dir, |p| p.ends_with(".abap"))? {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        files.push((file, text));
    }
    let mut groups = collect_function_groups(files)?;
    let mut xml = Vec::new();
    for path in sorted_files_in(dir, |p| p.ends_with(".fugr.xml"))? {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = String::from_utf8(bytes).map_err(|_| format!("{file}: not valid UTF-8"))?;
        xml.push((file, text));
    }
    fugr_xml::apply_interfaces(&mut groups, &xml)?;
    Ok(groups)
}

/// Die `*.fugr.xml`-Dateien eines ZIP-Exports (FR-026): Eintragsname und Inhalt (UTF-8).
fn fugr_xml_entries_zip(archive: &mut ZipArchive<File>) -> Result<Vec<(String, String)>, String> {
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|e| e.name().to_string()))
        .filter(|n| n.to_ascii_lowercase().ends_with(".fugr.xml"))
        .collect();
    let mut out = Vec::new();
    for name in names {
        let mut bytes = Vec::new();
        let mut entry = archive.by_name(&name).map_err(|e| format!("{name}: {e}"))?;
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{name}: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|_| format!("{name}: not valid UTF-8"))?;
        out.push((name, text));
    }
    Ok(out)
}

/// Ordnet `(Dateiname, Quelltext)`-Paare den Funktionsgruppen zu (FR-024). Die Gruppe ist das abapGit-Objekt
/// (`<gruppe>.fugr.<include>.abap`). Das TOP-Include `l<gruppe>top` liefert die gruppenweiten Anweisungen, die
/// `FUNCTION`-Blöcke aller anderen Includes die Bausteine. Eine `FUNCTION-POOL`-Anweisung muss die Gruppe nennen,
/// ein zweites TOP-Include derselben Gruppe ist ein Fehler. Andere Anweisungen der übrigen Includes (z.B. im
/// Hauptinclude `saplgruppe`) werden nicht übernommen.
fn collect_function_groups(files: Vec<(String, String)>) -> Result<Vec<FunctionGroup>, String> {
    let mut groups: BTreeMap<String, FunctionGroup> = BTreeMap::new();
    let mut with_top: BTreeSet<String> = BTreeSet::new();
    for (path, src) in files {
        let Some((obj_type, name)) = object_key(&path) else {
            continue;
        };
        if obj_type != "FUGR" {
            continue;
        }
        let items = parse_l1(&src).items;
        for item in &items {
            let TopItem::Statement(s) = item else {
                continue;
            };
            if s.keyword() == "FUNCTION-POOL" {
                let declared = s.tokens.get(1).map(|t| t.text.to_lowercase());
                if declared.as_deref() != Some(name.as_str()) {
                    return Err(format!(
                        "{path}: FUNCTION-POOL '{}' does not match function group '{name}'",
                        declared.unwrap_or_default()
                    ));
                }
            }
        }
        let include = fugr_include(&path);
        let short = name.rsplit('/').next().unwrap_or(&name).to_string();
        let group = groups.entry(name.clone()).or_insert_with(|| FunctionGroup {
            name: name.clone(),
            ..FunctionGroup::default()
        });
        if include == format!("l{short}top") {
            if !with_top.insert(name.clone()) {
                return Err(format!(
                    "{path}: function group '{name}' has more than one TOP include"
                ));
            }
            group.top.extend(items);
        } else {
            // Angaben VALUE(x)/REFERENCE(x) im Kommentarblock der Bausteine (FR-028, Stufe 2)
            let marks =
                interface_marks(&src).map_err(|e| format!("{path}:{}: {}", e.line, e.message))?;
            for (function, function_marks) in marks {
                group.interface_marks.insert(function, function_marks);
            }
            group.functions.extend(items.into_iter().filter(
                |item| matches!(item, TopItem::Routine { kind, .. } if kind == "FUNCTION"),
            ));
        }
    }
    Ok(groups.into_values().collect())
}

/// Include-Name eines FUGR-Dateinamens in Kleinschreibung, ohne Namensraum (`zfg.fugr.lzfgtop.abap` -> `lzfgtop`,
/// `zfg.fugr.#ns#lfgtop.abap` -> `lfgtop`).
fn fugr_include(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let raw = file.split('.').nth(2).unwrap_or_default();
    raw.replace('#', "/")
        .to_lowercase()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string()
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
/// Dateien haben mehr Namensteile und werden übergangen. Der Rumpf (IMPLEMENTATION) derselben Datei wird
/// übernommen (`methods`, `other`), damit die Methoden übersetzt werden können (FR-008 Stufe 2).
fn global_definition(path: &str, src: &str) -> Option<ClassDef> {
    let file = path.rsplit('/').next().unwrap_or(path);
    if file.split('.').count() != 3 {
        return None;
    }
    let (kind, name) = object_key(path)?;
    if kind != "CLAS" && kind != "INTF" {
        return None;
    }
    let items = parse_l1(src).items;
    let mut definition = items.iter().find_map(|item| match item {
        TopItem::Class(c)
            if c.kind != ClassKind::Implementation
                && c.name.eq_ignore_ascii_case(&name)
                && !c.head.has("DEFERRED")
                && !c.head.has("LOAD") =>
        {
            Some(c.clone())
        }
        _ => None,
    })?;
    // Rumpf (IMPLEMENTATION) derselben Datei zur Definition (FR-008 Stufe 2): Methoden und Sonstiges
    let implementation = items.iter().find_map(|item| match item {
        TopItem::Class(c)
            if c.kind == ClassKind::Implementation && c.name.eq_ignore_ascii_case(&name) =>
        {
            Some(c)
        }
        _ => None,
    });
    if let Some(implementation) = implementation {
        definition.methods = implementation.methods.clone();
        definition.other = implementation.other.clone();
    }
    Some(definition)
}

/// Globale Klassen und Interfaces (CLAS, INTF) eines ZIP-Exports, nur die Definitionen (FR-008 Stufe 1).
pub fn load_global_definitions(zip_path: &Path) -> Result<Vec<ClassDef>, String> {
    Ok(global_files_zip(zip_path)?
        .into_iter()
        .map(|(_, def)| def)
        .collect())
}

/// Globale Klassen und Interfaces aus einem Verzeichnis mit abapGit-Dateien (`--src`), nur die Definitionen
/// (FR-008 Stufe 1). Nur die Dateien unmittelbar in diesem Verzeichnis.
pub fn load_global_definitions_dir(dir: &Path) -> Result<Vec<ClassDef>, String> {
    Ok(global_files_dir(dir)?
        .into_iter()
        .map(|(_, def)| def)
        .collect())
}

/// Fundstelle einer Datei eines ZIP-Exports für Meldungen: `<zip>!<eintrag>` (FR-009).
fn origin_in_zip(zip_path: &Path, entry: &str) -> String {
    format!("{}!{entry}", zip_path.display())
}

/// Dateien unmittelbar in `dir`, deren Pfad `keep` erfüllt, sortiert. Unterverzeichnisse werden nicht gelesen.
fn sorted_files_in(dir: &Path, keep: fn(&str) -> bool) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| keep(&p.to_string_lossy()))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Globale Definitionen eines ZIP-Exports mit Fundstelle (FR-009).
fn global_files_zip(zip_path: &Path) -> Result<Vec<(String, ClassDef)>, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    Ok(read_abap_files(&mut archive)
        .into_iter()
        .filter_map(|(path, src)| {
            let def = global_definition(&path, &src)?;
            Some((origin_in_zip(zip_path, &path), def))
        })
        .collect())
}

/// Globale Definitionen aus einem Verzeichnis mit Fundstelle (FR-009). Nur der Dateiname zählt; `object_key`
/// trennt Pfade nur an `/`.
fn global_files_dir(dir: &Path) -> Result<Vec<(String, ClassDef)>, String> {
    let mut out = Vec::new();
    for path in sorted_files_in(dir, |p| p.ends_with(".abap"))? {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some(def) = global_definition(&file, &text) {
            out.push((path.display().to_string(), def));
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

/// Wörter der Definition, die beim Anlegen einen Wert brauchen: Oberklasse, Interface, `Name=>typ`, `TYPE Name`.
/// Ein Name direkt nach `REF TO` braucht nur den Klassenindex (FR-008, Zyklen über Typverweise), daher zählt er hier
/// nicht als Abhängigkeit. Ein Name, der in einer anderen Stelle als Wert vorkommt, zählt.
fn definition_value_words(c: &ClassDef, out: &mut BTreeSet<String>) {
    let statements = std::iter::once(&c.head).chain(c.members.iter().map(|m| &m.statement));
    for s in statements {
        let tokens = &s.tokens;
        for (i, token) in tokens.iter().enumerate() {
            let after_ref_to =
                i >= 2 && tokens[i - 2].is_word("REF") && tokens[i - 1].is_word("TO");
            if token.kind == Kind::Word && !after_ref_to {
                out.insert(token.text.to_lowercase());
            }
        }
    }
}

/// Wörter des Hauptprogramms (nach Auflösung der INCLUDEs), einschließlich der Funktionsgruppen (FR-024), deren
/// Bausteine und TOP-Anweisungen das Programm mitbenutzt.
pub fn program_words(prog: &Program) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let group_items = prog
        .function_groups
        .iter()
        .flat_map(|group| group.top.iter().chain(group.functions.iter()));
    for item in prog.items.iter().chain(group_items) {
        top_item_words(item, &mut out);
    }
    out
}

fn top_item_words(item: &TopItem, out: &mut BTreeSet<String>) {
    match item {
        TopItem::Statement(s) => statement_words(s, out),
        TopItem::Block { head, body } => {
            statement_words(head, out);
            items_words(body, out);
        }
        TopItem::Routine { head, body, .. } => {
            statement_words(head, out);
            items_words(body, out);
        }
        TopItem::Class(c) => class_words(c, out),
    }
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
    // Topologische Sortierung (Tiefensuche), Reihenfolge stabil nach Name. Nur Wertverweise der Definitionen zählen:
    // Verweise aus Methodenrümpfen (auch gegenseitige Aufrufe) und `REF TO` verlangen keine Reihenfolge (FR-008).
    let deps = |name: &str| -> Vec<String> {
        let mut words = BTreeSet::new();
        definition_value_words(&by_name[name], &mut words);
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
                    "Cyclic reference between global definitions involving '{name}' (inheritance, interface or embedded type)"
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

/// Ist der Dateiname eine DDIC-Datei des abapGit-Exports (TABL, DTEL, DOMA, TTYP)?
fn is_ddic_file(name: &str) -> bool {
    name.ends_with(".tabl.xml")
        || name.ends_with(".dtel.xml")
        || name.ends_with(".doma.xml")
        || name.ends_with(".ttyp.xml")
}

/// Ist der Dateiname eine Schnittstelle von Remote-Bausteinen im DDIC-Ordner (`<gruppe>.fugr.xml`, FR-030, Stufe 1)?
fn is_remote_file(name: &str) -> bool {
    name.ends_with(".fugr.xml")
}

/// DDIC-XML-Dateien aus einem Verzeichnis mit Fundstelle (FR-009). Nur die Dateien unmittelbar in diesem
/// Verzeichnis, sortiert nach Dateiname.
fn ddic_files_dir(dir: &Path) -> Result<Vec<(String, String)>, String> {
    xml_files_dir(dir, is_ddic_file)
}

/// Schnittstellen von Remote-Bausteinen (`*.fugr.xml`) unmittelbar im DDIC-Ordner (`--ddic`, FR-030, Stufe 1). Nur dieser
/// Ordner: In einer `--source` liegen die Funktionsgruppen des Exports (`src/zfg.fugr.xml`), die keine Remote-Bausteine sind.
fn remote_files_dir(dir: &Path) -> Result<Vec<(String, String)>, String> {
    xml_files_dir(dir, is_remote_file)
}

/// XML-Dateien unmittelbar in einem Verzeichnis, die `keep` annimmt, mit Fundstelle. Sortiert nach Dateiname.
fn xml_files_dir(dir: &Path, keep: fn(&str) -> bool) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    for path in sorted_files_in(dir, keep)? {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((path.to_string_lossy().to_string(), text));
    }
    Ok(files)
}

/// DDIC-XML-Dateien eines ZIP-Exports mit Fundstelle (FR-009).
fn ddic_files_zip(zip_path: &Path) -> Result<Vec<(String, String)>, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("ZIP entry {i}: {e}"))?;
        let name = entry.name().to_string();
        if is_ddic_file(&name) {
            let mut text = String::new();
            entry
                .read_to_string(&mut text)
                .map_err(|e| format!("{name}: {e}"))?;
            files.push((origin_in_zip(zip_path, &name), text));
        }
    }
    Ok(files)
}

/// DDIC-Definitionen (TABL, DTEL, DOMA) aus einem Verzeichnis mit abapGit-XML-Dateien (`--ddic`).
/// Nur die Dateien unmittelbar in diesem Verzeichnis, sortiert nach Dateiname.
pub fn load_ddic_dir(dir: &Path) -> Result<Ddic, String> {
    Ok(ddic::from_files(&ddic_files_dir(dir)?))
}

/// DDIC-Definitionen (TABL, DTEL, DOMA) eines ZIP-Exports.
pub fn load_ddic(zip_path: &Path) -> Result<Ddic, String> {
    Ok(ddic::from_files(&ddic_files_zip(zip_path)?))
}

/// Was eine Quelle für Typen, DDIC und Klassen beiträgt (FR-009): DDIC-XML-Dateien und globale Definitionen,
/// jeweils mit Fundstelle (ZIP: `<zip>!<eintrag>`, Verzeichnis: Pfad der Datei).
#[derive(Debug, Default)]
pub struct SourceParts {
    pub ddic: Vec<(String, String)>,
    pub globals: Vec<(String, ClassDef)>,
    /// Schnittstellen von Remote-Bausteinen (`*.fugr.xml`, FR-030, Stufe 1), mit Fundstelle. Nur aus dem DDIC-Ordner
    /// (`--ddic`), nie aus einer `--source`.
    pub remote: Vec<(String, String)>,
}

impl SourceParts {
    /// Alles aus einer Quelle (`--source`): ZIP-Export oder Verzeichnis. Ein Pfad, der kein Verzeichnis ist,
    /// wird als ZIP gelesen. Schnittstellen von Remote-Bausteinen kommen nur über `--ddic`.
    pub fn read(path: &Path) -> Result<Self, String> {
        if path.is_dir() {
            Ok(Self {
                ddic: ddic_files_dir(path)?,
                globals: global_files_dir(path)?,
                remote: Vec::new(),
            })
        } else {
            Ok(Self {
                ddic: ddic_files_zip(path)?,
                globals: global_files_zip(path)?,
                remote: Vec::new(),
            })
        }
    }

    /// Nur die DDIC-Dateien eines Verzeichnisses (`--ddic`), dazu die Schnittstellen der Remote-Bausteine (FR-030).
    pub fn ddic_dir(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            ddic: ddic_files_dir(dir)?,
            globals: Vec::new(),
            remote: remote_files_dir(dir)?,
        })
    }

    /// Nur die globalen Definitionen eines Verzeichnisses (`--src`).
    pub fn src_dir(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            ddic: Vec::new(),
            globals: global_files_dir(dir)?,
            remote: Vec::new(),
        })
    }
}

/// Dateiname am Ende einer Fundstelle (`/` oder `\` als Trenner).
fn file_name_of(origin: &str) -> &str {
    origin.rsplit(['/', '\\']).next().unwrap_or(origin)
}

/// Merkt sich den Schlüssel einer Quelle (`index`) und meldet ihn, wenn eine andere Quelle ihn schon hat.
fn claim_key(
    seen: &mut BTreeMap<String, (usize, String)>,
    key: String,
    index: usize,
    origin: &str,
    what: &str,
) -> Result<(), String> {
    use std::collections::btree_map::Entry;
    match seen.entry(key) {
        Entry::Occupied(e) if e.get().0 != index => Err(format!(
            "{what} '{}' is defined in two sources: {} and {origin}",
            e.key(),
            e.get().1
        )),
        Entry::Occupied(_) => Ok(()),
        Entry::Vacant(v) => {
            v.insert((index, origin.to_string()));
            Ok(())
        }
    }
}

/// Führt die Quellen zusammen (FR-009): DDIC-Definitionen und globale Definitionen. Ein Name, der in zwei
/// verschiedenen Quellen steht, ist ein Fehler, und die Meldung nennt beide Fundstellen. Innerhalb einer Quelle
/// gilt weiter die bisherige Regel. Schlüssel: bei DDIC der Dateiname (abapGit `<name>.<art>.xml`, also nur
/// gleiche Art und gleicher Name), bei globalen Definitionen der Objektname (Klassen und Interfaces).
pub fn merge_sources(parts: Vec<SourceParts>) -> Result<(Ddic, Vec<ClassDef>), String> {
    info!("merge sources");
    let mut ddic_seen = BTreeMap::new();
    let mut global_seen = BTreeMap::new();
    for (index, part) in parts.iter().enumerate() {
        for (origin, _) in &part.ddic {
            let key = file_name_of(origin).to_lowercase();
            claim_key(&mut ddic_seen, key, index, origin, "DDIC file")?;
        }
        for (origin, def) in &part.globals {
            let key = def.name.to_lowercase();
            claim_key(&mut global_seen, key, index, origin, "Global object")?;
        }
    }
    // Schnittstellen der Remote-Bausteine (FR-030, Stufe 1): jeder Baustein nur einmal, über alle Quellen. Die Datei
    // muss lesbar sein, auch wenn der Baustein nie aufgerufen wird (wie bei den übrigen DDIC-Dateien).
    let mut remote_seen: BTreeMap<String, String> = BTreeMap::new();
    let mut functions = Vec::new();
    for part in &parts {
        for (origin, text) in &part.remote {
            for function in crate::fugr_xml::read_functions(origin, text)? {
                let key = function.name.to_uppercase();
                if let Some(first) = remote_seen.get(&key) {
                    return Err(format!(
                        "Remote function module '{key}' is defined more than once: {first} and {origin}"
                    ));
                }
                remote_seen.insert(key, origin.clone());
                functions.push(function);
            }
        }
    }
    let mut ddic_files = Vec::new();
    let mut globals = Vec::new();
    for part in parts {
        ddic_files.extend(part.ddic);
        globals.extend(part.globals.into_iter().map(|(_, def)| def));
    }
    let mut ddic = ddic::from_files(&ddic_files);
    ddic.functions = functions;
    Ok((ddic, globals))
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
    fn implementation_of_the_same_file_is_attached_to_the_definition() {
        let src = "CLASS zcl_x DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    METHODS run.\nENDCLASS.\n\nCLASS zcl_x IMPLEMENTATION.\n  METHOD run.\n  ENDMETHOD.\nENDCLASS.\n";
        let def = global_definition("src/zcl_x.clas.abap", src).expect("definition");
        assert_eq!(def.kind, ClassKind::Definition);
        assert_eq!(def.methods.len(), 1);
        assert_eq!(def.methods[0].name.to_lowercase(), "run");
    }

    #[test]
    fn method_bodies_that_call_each_other_are_no_cycle() {
        // Gegenseitige Aufrufe in den Rümpfen verlangen keine Reihenfolge der Definitionen (FR-008 Stufe 2)
        let a = "CLASS zcl_a DEFINITION PUBLIC.\nENDCLASS.\nCLASS zcl_a IMPLEMENTATION.\n  METHOD m.\n    zcl_b=>n( ).\n  ENDMETHOD.\nENDCLASS.\n";
        let b = "CLASS zcl_b DEFINITION PUBLIC.\nENDCLASS.\nCLASS zcl_b IMPLEMENTATION.\n  METHOD n.\n    zcl_a=>m( ).\n  ENDMETHOD.\nENDCLASS.\n";
        let objects = vec![
            global_definition("src/zcl_a.clas.abap", a).expect("a"),
            global_definition("src/zcl_b.clas.abap", b).expect("b"),
        ];
        let prog = program("DATA lo TYPE REF TO zcl_a.\n");
        let picked = referenced_definitions(objects, &prog).expect("no cycle");
        assert_eq!(names(&picked), vec!["zcl_a", "zcl_b"]);
    }

    #[test]
    fn selection_reports_a_cycle_between_value_references() {
        // Beide Verweise sind Wertverweise (`Name=>typ`): zcl_a braucht zcl_b und umgekehrt
        let objects = vec![
            global_definition(
                "zcl_a.clas.abap",
                "CLASS zcl_a DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    TYPES t TYPE zcl_b=>u.\nENDCLASS.\n",
            )
            .unwrap(),
            global_definition(
                "zcl_b.clas.abap",
                "CLASS zcl_b DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    TYPES u TYPE zcl_a=>t.\nENDCLASS.\n",
            )
            .unwrap(),
        ];
        let prog = program("DATA lv TYPE zcl_a=>t.\n");
        let error = referenced_definitions(objects, &prog).expect_err("cycle");
        assert!(error.contains("Cyclic reference"), "{error}");
    }

    #[test]
    fn selection_allows_a_cycle_through_ref_to() {
        // `TYPE REF TO` braucht nur den Klassenindex: zyklisch erlaubt (FR-008, Zyklen über Typverweise)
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
        let picked = referenced_definitions(objects, &prog).expect("no cycle over REF TO");
        assert_eq!(names(&picked).len(), 2);
    }

    #[test]
    fn selection_reports_an_inheritance_cycle() {
        let objects = vec![
            global_definition(
                "zcl_a.clas.abap",
                "CLASS zcl_a DEFINITION PUBLIC INHERITING FROM zcl_b.\nENDCLASS.\n",
            )
            .unwrap(),
            global_definition(
                "zcl_b.clas.abap",
                "CLASS zcl_b DEFINITION PUBLIC INHERITING FROM zcl_a.\nENDCLASS.\n",
            )
            .unwrap(),
        ];
        let prog = program("DATA lo TYPE REF TO zcl_a.\n");
        let error = referenced_definitions(objects, &prog).expect_err("cycle");
        assert!(error.contains("Cyclic reference"), "{error}");
    }

    #[test]
    fn selection_reports_a_cycle_through_interface_and_value_type() {
        // zcl_y implementiert zif_x (Wertabhängigkeit y -> x), zif_x verweist als Wert auf zcl_y (x -> y): Zyklus.
        let objects = vec![
            global_definition(
                "zif_x.intf.abap",
                "INTERFACE zif_x PUBLIC.\n  TYPES t TYPE zcl_y=>u.\nENDINTERFACE.\n",
            )
            .unwrap(),
            global_definition(
                "zcl_y.clas.abap",
                "CLASS zcl_y DEFINITION PUBLIC.\n  PUBLIC SECTION.\n    INTERFACES zif_x.\n    TYPES u TYPE i.\nENDCLASS.\n",
            )
            .unwrap(),
        ];
        let prog = program("DATA lv TYPE zif_x=>t.\n");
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

#[cfg(test)]
mod source_merge_tests {
    //! Mehrere Quellen für Typen, DDIC und Klassen (FR-009): Zusammenführung, doppelte Namen und Fundstellen.
    use super::*;

    fn dtel(name: &str, leng: &str) -> String {
        format!(
            "<DD04V><ROLLNAME>{name}</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>{leng}</LENG></DD04V>"
        )
    }

    fn class(name: &str) -> String {
        format!("CLASS {name} DEFINITION PUBLIC.\nENDCLASS.\n")
    }

    fn temp_dir_for(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("abapc-source-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_zip(path: &Path, entries: &[(&str, &str)]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, text) in entries {
            zip.start_file(*name, options).unwrap();
            std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn element_names(ddic: &Ddic) -> Vec<String> {
        ddic.elements.iter().map(|(n, _)| n.clone()).collect()
    }

    fn global_names(defs: &[ClassDef]) -> Vec<String> {
        defs.iter().map(|d| d.name.to_lowercase()).collect()
    }

    #[test]
    fn types_and_classes_of_a_directory_and_a_zip_are_merged() {
        let dir = temp_dir_for("merge");
        let folder = dir.join("verzeichnis");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("zn_nr.dtel.xml"), dtel("ZN_NR", "000004")).unwrap();
        let zip = dir.join("export.zip");
        write_zip(
            &zip,
            &[
                ("src/zn_fremd.dtel.xml", &dtel("ZN_FREMD", "000006")),
                ("src/zcl_x.clas.abap", &class("zcl_x")),
            ],
        );
        let parts = vec![
            SourceParts::read(&zip).expect("zip readable"),
            SourceParts::read(&folder).expect("directory readable"),
        ];
        let (ddic, globals) = merge_sources(parts).expect("no duplicate names");
        assert_eq!(element_names(&ddic), vec!["zn_fremd", "zn_nr"]);
        assert_eq!(global_names(&globals), vec!["zcl_x"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_ddic_file_in_two_sources_is_an_error_naming_both_places() {
        let dir = temp_dir_for("dup-ddic");
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("zn_nr.dtel.xml"), dtel("ZN_NR", "000004")).unwrap();
        std::fs::write(b.join("zn_nr.dtel.xml"), dtel("ZN_NR", "000006")).unwrap();
        let parts = vec![
            SourceParts::read(&a).expect("readable"),
            SourceParts::read(&b).expect("readable"),
        ];
        let err = merge_sources(parts).expect_err("duplicate DDIC file");
        assert!(
            err.starts_with("DDIC file 'zn_nr.dtel.xml' is defined in two sources: "),
            "{err}"
        );
        assert!(
            err.contains(&a.join("zn_nr.dtel.xml").display().to_string()),
            "{err}"
        );
        assert!(
            err.contains(&b.join("zn_nr.dtel.xml").display().to_string()),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_class_in_a_zip_and_a_directory_is_an_error_naming_both_places() {
        let dir = temp_dir_for("dup-class");
        let folder = dir.join("verzeichnis");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("zcl_x.clas.abap"), class("zcl_x")).unwrap();
        let zip = dir.join("export.zip");
        write_zip(&zip, &[("src/zcl_x.clas.abap", &class("zcl_x"))]);
        let parts = vec![
            SourceParts::read(&zip).expect("zip readable"),
            SourceParts::read(&folder).expect("directory readable"),
        ];
        let err = merge_sources(parts).expect_err("duplicate class");
        assert!(
            err.starts_with("Global object 'zcl_x' is defined in two sources: "),
            "{err}"
        );
        assert!(
            err.contains(&format!("{}!src/zcl_x.clas.abap", zip.display())),
            "{err}"
        );
        assert!(
            err.contains(&folder.join("zcl_x.clas.abap").display().to_string()),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Eine `*.fugr.xml`-Datei mit einem Baustein `name` und einem Parameter `IMPORTING p TYPE zn`.
    fn remote_fugr(name: &str) -> String {
        format!(
            "<abapGit><asx:abap xmlns:asx=\"http://www.sap.com/abapxml\"><asx:values><FUNCTIONS><item><FUNCNAME>{name}</FUNCNAME>\
             <IMPORT><RSIMP><PARAMETER>P</PARAMETER><TYP>ZN</TYP></RSIMP></IMPORT>\
             </item></FUNCTIONS></asx:values></asx:abap></abapGit>"
        )
    }

    #[test]
    fn duplicate_inside_one_source_is_not_checked_across_sources() {
        let part = SourceParts {
            ddic: vec![
                ("a/zn.dtel.xml".to_string(), dtel("ZN", "000004")),
                ("b/zn.dtel.xml".to_string(), dtel("ZN", "000006")),
            ],
            globals: Vec::new(),
            remote: Vec::new(),
        };
        assert!(merge_sources(vec![part]).is_ok());
    }

    #[test]
    fn same_name_of_another_ddic_kind_in_another_source_is_not_a_duplicate() {
        let a = SourceParts {
            ddic: vec![("a/zn.dtel.xml".to_string(), dtel("ZN", "000004"))],
            globals: Vec::new(),
            remote: Vec::new(),
        };
        let b = SourceParts {
            ddic: vec![(
                "b/zn.tabl.xml".to_string(),
                "<DD02V><TABNAME>ZN</TABNAME></DD02V>".to_string(),
            )],
            globals: Vec::new(),
            remote: Vec::new(),
        };
        assert!(merge_sources(vec![a, b]).is_ok());
    }

    #[test]
    fn remote_interface_file_of_the_ddic_folder_is_read_into_the_ddic() {
        let part = SourceParts {
            remote: vec![("ddic/zf.fugr.xml".to_string(), remote_fugr("RFC_X"))],
            ..SourceParts::default()
        };
        let (ddic, _) = merge_sources(vec![part]).expect("merges");
        let names: Vec<&str> = ddic.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["RFC_X"]);
        assert_eq!(ddic.functions[0].params.len(), 1);
    }

    #[test]
    fn remote_function_in_two_sources_is_an_error_naming_both() {
        let a = SourceParts {
            remote: vec![("a/zf.fugr.xml".to_string(), remote_fugr("RFC_X"))],
            ..SourceParts::default()
        };
        let b = SourceParts {
            remote: vec![("b/zg.fugr.xml".to_string(), remote_fugr("rfc_x"))],
            ..SourceParts::default()
        };
        let err = merge_sources(vec![a, b]).expect_err("duplicate");
        assert_eq!(
            err,
            "Remote function module 'RFC_X' is defined more than once: a/zf.fugr.xml and b/zg.fugr.xml"
        );
    }

    #[test]
    fn remote_interface_file_with_a_bad_xml_is_an_error_naming_the_file() {
        let part = SourceParts {
            remote: vec![("ddic/zf.fugr.xml".to_string(), "<a>\n</b>".to_string())],
            ..SourceParts::default()
        };
        let err = merge_sources(vec![part]).expect_err("bad XML");
        assert!(err.starts_with("ddic/zf.fugr.xml:2: "), "{err}");
    }

    #[test]
    fn fugr_files_are_not_ddic_files_so_a_zip_export_keeps_its_function_groups_out() {
        assert!(is_remote_file("zf.fugr.xml"));
        assert!(!is_ddic_file("zf.fugr.xml"));
        assert!(!is_remote_file("zn.dtel.xml"));
    }

    #[test]
    fn file_name_of_origin_takes_the_last_part_after_slash_or_backslash() {
        assert_eq!(file_name_of("C:\\x\\y\\zn.dtel.xml"), "zn.dtel.xml");
        assert_eq!(file_name_of("export.zip!src/zn.tabl.xml"), "zn.tabl.xml");
        assert_eq!(file_name_of("zn.doma.xml"), "zn.doma.xml");
    }

    #[test]
    fn missing_source_is_an_error_naming_the_path() {
        let missing = std::env::temp_dir().join("abapc-source-missing-does-not-exist");
        let err = SourceParts::read(&missing).expect_err("missing source");
        assert!(err.contains("abapc-source-missing-does-not-exist"), "{err}");
    }
}

#[cfg(test)]
mod function_group_tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect()
    }

    #[test]
    fn top_include_and_functions_are_split_by_include_file() {
        let groups = collect_function_groups(files(&[
            (
                "zfg.fugr.saplzfg.abap",
                "FUNCTION-POOL zfg.\nINCLUDE lzfgtop.\n",
            ),
            ("zfg.fugr.lzfgtop.abap", "DATA gv_count TYPE i.\n"),
            ("zfg.fugr.zfg_fm.abap", "FUNCTION zf_a.\nENDFUNCTION.\n"),
        ]))
        .expect("groups");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "zfg");
        assert_eq!(groups[0].top.len(), 1);
        assert_eq!(groups[0].functions.len(), 1);
    }

    #[test]
    fn function_pool_naming_another_group_is_an_error() {
        let err =
            collect_function_groups(files(&[("zfg.fugr.saplzfg.abap", "FUNCTION-POOL zab.\n")]))
                .expect_err("FUNCTION-POOL must name the group");
        assert!(err.contains("does not match function group 'zfg'"), "{err}");
    }

    #[test]
    fn second_top_include_of_a_group_is_an_error() {
        let err = collect_function_groups(files(&[
            ("a/zfg.fugr.lzfgtop.abap", "DATA a TYPE i.\n"),
            ("b/zfg.fugr.lzfgtop.abap", "DATA b TYPE i.\n"),
        ]))
        .expect_err("two TOP includes of one group");
        assert!(err.contains("more than one TOP include"), "{err}");
    }

    #[test]
    fn namespaced_group_finds_its_top_include() {
        let groups = collect_function_groups(files(&[
            ("#ns#fg.fugr.#ns#lfgtop.abap", "DATA gv TYPE i.\n"),
            (
                "#ns#fg.fugr.#ns#fg_fm.abap",
                "FUNCTION zf_a.\nENDFUNCTION.\n",
            ),
        ]))
        .expect("groups");
        assert_eq!(groups[0].name, "/ns/fg");
        assert_eq!(groups[0].top.len(), 1);
        assert_eq!(groups[0].functions.len(), 1);
    }

    #[test]
    fn block_in_top_include_is_ignored() {
        // Nur die Nicht-TOP-Includes liefern Kommentarblöcke der Bausteine (FR-028, Stufe 2)
        let groups = collect_function_groups(files(&[
            (
                "zfg.fugr.saplzfg.abap",
                "FUNCTION-POOL zfg.\nINCLUDE lzfgtop.\n",
            ),
            (
                "zfg.fugr.lzfgtop.abap",
                "FUNCTION zf_a EXPORTING EA TYPE i.\n*\"     VALUE(EA) TYPE  I\nENDFUNCTION.\n",
            ),
        ]))
        .expect("groups");
        assert!(groups[0].interface_marks.is_empty());
    }

    #[test]
    fn block_after_statement_with_trailing_comment_is_taken_over() {
        // Probefall F1 über den Dateiweg: Kommentar nach dem Punkt, VALUE bleibt VALUE
        let groups = collect_function_groups(files(&[
            (
                "zfg.fugr.saplzfg.abap",
                "FUNCTION-POOL zfg.\nINCLUDE lzfgtop.\n",
            ),
            (
                "zfg.fugr.zfg_fm.abap",
                "FUNCTION zf_a\n  EXPORTING EA TYPE i EB TYPE i. \"x\n*\"  EXPORTING\n*\"     VALUE(EA) TYPE  I\n*\"     REFERENCE(EB) TYPE  I\nENDFUNCTION.\n",
            ),
        ]))
        .expect("groups");
        let marks: Vec<(&str, bool, usize)> = groups[0].interface_marks["zf_a"]
            .iter()
            .map(|m| (m.name.as_str(), m.value, m.line))
            .collect();
        assert_eq!(marks, vec![("ea", true, 4), ("eb", false, 5)]);
        assert_eq!(groups[0].functions.len(), 1);
    }

    #[test]
    fn program_words_include_the_functions_of_its_groups() {
        let mut prog = parse_l1("");
        prog.function_groups = vec![FunctionGroup {
            name: "zfg".into(),
            top: Vec::new(),
            functions: parse_l1("FUNCTION zf_a.\n  zcl_x=>run( ).\nENDFUNCTION.\n").items,
            ..FunctionGroup::default()
        }];
        assert!(program_words(&prog).contains("zcl_x"));
    }

    #[test]
    fn directory_loader_reads_function_groups_of_the_source_directory() {
        let dir = std::env::temp_dir().join(format!("abapc-fugr-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zfg.fugr.lzfgtop.abap"), "DATA gv_count TYPE i.\n").unwrap();
        std::fs::write(
            dir.join("zfg.fugr.zfg_fm.abap"),
            "FUNCTION zf_a.\nENDFUNCTION.\n",
        )
        .unwrap();
        let groups = load_function_groups_dir(&dir).expect("directory readable");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].top.len(), 1);
        assert_eq!(groups[0].functions.len(), 1);
    }

    /// Verzeichnis mit `zfg.fugr.xml` (mit `xml`-Inhalt), TOP-Include und einem Baustein `zf_a` mit leerem Kopf.
    fn fugr_dir(name: &str, xml: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("abapc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zfg.fugr.xml"), xml).unwrap();
        std::fs::write(dir.join("zfg.fugr.lzfgtop.abap"), "DATA gv TYPE i.\n").unwrap();
        std::fs::write(
            dir.join("zfg.fugr.zf_a.abap"),
            "FUNCTION zf_a .\nENDFUNCTION.\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn directory_loader_applies_the_interface_of_the_fugr_xml_with_bom() {
        // Mit BOM, wie ein Editor die Datei schreiben kann (FR-026)
        let xml = "\u{feff}<abapGit><asx:abap><asx:values><FUNCTIONS><item><FUNCNAME>ZF_A</FUNCNAME><IMPORT><RSIMP><PARAMETER>A</PARAMETER><TYP>I</TYP></RSIMP></IMPORT></item></FUNCTIONS></asx:values></asx:abap></abapGit>";
        let dir = fugr_dir("fugr-xml-bom", xml);
        let groups = load_function_groups_dir(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let groups = groups.expect("the interface is applied");
        let TopItem::Routine { head, .. } = &groups[0].functions[0] else {
            panic!("a FUNCTION block");
        };
        assert!(
            head.tokens.iter().any(|t| t.is_word("IMPORTING")),
            "the header takes the parameter from the XML"
        );
    }

    #[test]
    fn directory_loader_reports_a_broken_fugr_xml_with_file_and_line() {
        let dir = fugr_dir("fugr-xml-broken", "<a>\n</b>");
        let err = load_function_groups_dir(&dir).expect_err("broken XML must fail");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.starts_with("zfg.fugr.xml:2: "), "{err}");
    }
}

/// Fehlender UXX-Include (FR-027, Festlegung 5): SAP exportiert `L<gruppe>UXX` nicht. Die Gruppe lädt trotzdem.
#[cfg(test)]
mod missing_uxx_tests {
    use super::*;

    const SAPL: &str = "INCLUDE LZFGTOP.\nINCLUDE LZFGUXX.\n";

    #[test]
    fn missing_uxx_include_is_not_an_error_for_the_zip_path() {
        let files = vec![
            ("zfg.fugr.saplzfg.abap".to_string(), SAPL.to_string()),
            (
                "zfg.fugr.lzfgtop.abap".to_string(),
                "DATA gv TYPE i.\n".to_string(),
            ),
            (
                "zfg.fugr.zf_a.abap".to_string(),
                "FUNCTION zf_a.\nENDFUNCTION.\n".to_string(),
            ),
        ];
        let groups = collect_function_groups(files).expect("a missing UXX include is not an error");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].functions.len(), 1);
    }

    #[test]
    fn missing_uxx_include_is_not_an_error_for_the_directory_path() {
        let dir = std::env::temp_dir().join(format!("abapc-no-uxx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zfg.fugr.saplzfg.abap"), SAPL).unwrap();
        std::fs::write(dir.join("zfg.fugr.lzfgtop.abap"), "DATA gv TYPE i.\n").unwrap();
        std::fs::write(
            dir.join("zfg.fugr.zf_a.abap"),
            "FUNCTION zf_a.\nENDFUNCTION.\n",
        )
        .unwrap();
        let groups = load_function_groups_dir(&dir).expect("a missing UXX include is not an error");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].functions.len(), 1);
    }
}
