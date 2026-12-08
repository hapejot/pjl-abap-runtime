//! Übersetzt den Parser-AST (abapgit-inspect) in die typisierte IR für den Codegen.
//! Unbekannte Statements führen zu einem Übersetzungsfehler.

mod block;
mod create_data;
mod decl;
mod dref;
mod function;
mod ir;
mod screen;
mod sql;
mod stmt;
mod tokens;

use abap_rt::output::Conversion;
use abap_rt::types::catalog::builtin::BuiltinSource;
pub use ir::*;
use tokens::*;
use tracing::{error, trace};

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::dynpro::{FieldType, Phase};

use crate::inspect::abap::{
    parse_l1, ClassDef as AbapClass, ClassKind, FunctionGroup, Item, Kind, MemberKind, Program,
    Statement, Token, TopItem,
};

use crate::ast::{
    err, literal_content, parse_call_args, parse_cond, parse_expr, CompileError, Cond, Expr,
    NamedArg,
};
use crate::ddic::Ddic;
use crate::symbols::SymbolCatalog;
use crate::types::{AbapType, DirSource, Layout, NameKind, TypeCatalog};
use std::path::PathBuf;

/// Parst und übersetzt ein ABAP-Programm in die IR.
/// Alle Fehler der Übersetzung; leer heißt Erfolg. Fehler je Anweisung werden gesammelt.
pub fn parse_source(src: &str) -> Result<Ir, Vec<CompileError>> {
    let prog = parse_l1(src);
    for e in prog.errors.iter() {
        error!("L1 Error: {} {}", e.line, e.message);
    }
    lower_program(&prog)
}

/// Wie `parse_source`, aber mit DDIC-Definitionen (Datenelemente, Strukturen, Konvertierungsroutinen).
pub fn parse_source_with(src: &str, ddic: &Ddic) -> Result<Ir, Vec<CompileError>> {
    let prog = parse_l1(src);
    for e in prog.errors.iter() {
        error!("L1 Error: {} {}", e.line, e.message);
    }
    parse_l2_program(&prog, ddic, &[])
}

/// Wie `parse_source_with`, zusätzlich mit globalen Klassen und Interfaces aus dem Paket (FR-008 Stufe 1).
/// `globals` sind die ausgewählten Definitionen (siehe `project::referenced_definitions`), in der Reihenfolge,
/// in der sie definiert werden.
pub fn parse_source_with_globals(
    src: &str,
    ddic: &Ddic,
    globals: &[AbapClass],
) -> Result<Ir, Vec<CompileError>> {
    let prog = parse_l1(src);
    for e in prog.errors.iter() {
        error!("L1 Error: {} {}", e.line, e.message);
    }
    parse_l2_program(&prog, ddic, globals)
}

/// Wie `parse_source_with_globals`, zusätzlich mit den Funktionsgruppen eines Quellverzeichnisses (FR-024).
pub fn parse_source_with_groups(
    src: &str,
    ddic: &Ddic,
    globals: &[AbapClass],
    groups: Vec<FunctionGroup>,
) -> Result<Ir, Vec<CompileError>> {
    let mut prog = parse_l1(src);
    for e in prog.errors.iter() {
        error!("L1 Error: {} {}", e.line, e.message);
    }
    prog.function_groups = groups;
    parse_l2_program(&prog, ddic, globals)
}

/// Übersetzt ein bereits geparstes Programm (z.B. mit aufgelösten Includes) in die IR.
pub fn lower_program(prog: &Program) -> Result<Ir, Vec<CompileError>> {
    parse_l2_program(prog, &Ddic::default(), &[])
}

/// Wie `lower_program`, mit DDIC-Strukturen und Datenelementen aus dem Export.
pub fn lower_program_with(prog: &Program, ddic: &Ddic) -> Result<Ir, Vec<CompileError>> {
    parse_l2_program(prog, ddic, &[])
}

/// Wie `lower_program_with`, zusätzlich mit globalen Klassen und Interfaces aus dem Paket (FR-008 Stufe 1).
pub fn lower_program_with_globals(
    prog: &Program,
    ddic: &Ddic,
    globals: &[AbapClass],
) -> Result<Ir, Vec<CompileError>> {
    parse_l2_program(prog, ddic, globals)
}

/// Eine Anweisung im Ablauf: einfaches Statement oder Block mit Körper.
enum Node<'a> {
    S(&'a Statement),
    B(&'a Statement, &'a [Item]),
    C(&'a AbapClass),
}

fn nodes(items: &[Item]) -> Vec<Node<'_>> {
    items
        .iter()
        .map(|i| match i {
            Item::Statement(s) => Node::S(s),
            Item::Block { head, body } => Node::B(head, body),
        })
        .collect()
}

/// Erkennt `TYPES|DATA BEGIN OF name` und liefert den Namen.
fn struct_begin(s: &Statement) -> Option<(String, String)> {
    let kw = s.keyword();
    if (kw == "TYPES" || kw == "DATA")
        && s.tokens.len() >= 4
        && s.tokens[1].is_word("BEGIN")
        && s.tokens[2].is_word("OF")
    {
        Some((kw, word(&s.tokens[3])))
    } else {
        None
    }
}

/// Zustand während der Übersetzung: bekannte Typnamen und Strukturdefinitionen.
struct Lowerer {
    /// Typen, die per ASSIGN in Feldsymbole gelangen können
    dynamic_types: Vec<Ty>,
    /// Gesammelte Fehler; die Übersetzung läuft nach einem Fehler weiter.
    errors: Vec<CompileError>,
    structs: Vec<StructDef>,
    /// Typname (klein) -> Typ der Typen des Programms: Strukturen, Aliase und Klassen (als Ref). DDIC-Typen stehen
    /// nicht hier, sie kommen über `ddic_ty` aus dem Katalog.
    names: HashMap<String, Ty>,
    /// Katalog über den DDIC-Ordner des Projekts (FR-031). Die DDIC-Typen fragt der Übersetzer hier ab.
    ddic_catalog: TypeCatalog,
    /// Schlüsselfelder je DDIC-Tabelle, für das Satzlayout (siehe `table_layout`).
    ddic_keys: Vec<(String, Vec<String>)>,
    /// Aufgelöste DDIC-Typen (klein), nur die abbildbaren; Zwischenspeicher für `ddic_ty`.
    ddic_resolved: HashMap<String, Ty>,
    /// DDIC-Namen (klein), die `ddic_ty` schon bearbeitet hat. Verhindert Mehrfachauflösung und Zyklen.
    ddic_seen: HashSet<String>,
    classes: Vec<ClassDef>,
    /// Je Klassenindex: `true`, solange der Index nur für eine globale Klasse reserviert ist und ihre Definition
    /// noch fehlt (FR-008, Zyklen über `TYPE REF TO`). Der Platzhalter in `classes` darf dann nicht gelesen werden.
    class_reserved: Vec<bool>,
    /// Methodensignaturen je Klasse (Index in `classes`), aus der Definition
    sigs: Vec<HashMap<String, MethodSig>>,
    interfaces: HashMap<String, HashMap<String, MethodSig>>,
    /// Interfaces in Definitionsreihenfolge (siehe `Ir::interfaces`)
    iface_defs: Vec<InterfaceDef>,
    /// Name (klein) -> Index in `iface_defs`
    iface_index: HashMap<String, usize>,
    interface_fields: HashMap<String, HashMap<String, Ty>>,
    constants: HashMap<String, Expr>,
    external_types: Vec<String>,
    external_type_indices: HashMap<String, usize>,
    data_types: HashMap<String, Ty>,
    /// Konvertierungsroutinen der DDIC-Datenelemente (Element klein -> Routine groß, FR-005)
    ddic_conversions: HashMap<String, String>,
    /// Konvertierungsroutine je Variable (Name klein), für `WRITE` (FR-005). Nur Variablen mit
    /// `DATA ... TYPE <Datenelement>` und einer Domäne mit Routine.
    variable_conversions: HashMap<String, Routine>,
    /// Variablen mit Konvertierungsklasse (FR-005 Stufe 2), siehe `Ir::class_variables`
    class_variables: Vec<ClassVariable>,
    /// Klassenroutinen aus DATA, geprüft nach dem Lowering (die Klasse darf später im Programm stehen)
    pending_class_conversions: Vec<PendingClassConversion>,
    /// Startwerte statischer Attribute aus `VALUE` (CLASS-DATA und TOP-Include, FR-027): qualifizierter Name,
    /// Ausdruck, Zeile. Sie werden in `Ir::stmts` vor den Programmrumpf gestellt.
    static_values: Vec<(String, Expr, usize)>,
    scope: Option<String>,
    /// Externe Oberklasse je Klasse; ein nicht auflösbarer LIKE-Name ist ein Attribut dieser Oberklasse
    external_parents: HashMap<String, String>,
    /// Dynpro-Typ je deklarierter Variable (Kleinschreibung), für die `.dynp`-Prüfung
    field_types: HashMap<String, FieldType>,
    /// Dynpro-Typen der Komponenten je Struktur (siehe `Ir::struct_field_types`)
    struct_field_types: HashMap<usize, Vec<FieldType>>,
    /// Eingebaute Konvertierungsroutinen je globaler Variable (siehe `Ir::field_conversions`)
    field_conversions: HashMap<String, abap_rt::output::Conversion>,
    /// Eingebaute Konvertierungsroutinen je Struktur (siehe `Ir::struct_field_conversions`)
    struct_field_conversions: HashMap<usize, Vec<Option<abap_rt::output::Conversion>>>,
    /// DDIC-Datenelemente (Kleinschreibung) mit Dynpro-Typ, FR-007. Ein Element mit Konvertierungsroutine
    /// fehlt, weil das Dynpro die Routine nicht anwendet (FR-005).
    ddic_dynpro_types: HashMap<String, FieldType>,
    /// Nicht abbildbare DDIC-Typen (Kleinschreibung) mit der fertigen Fehlermeldung. Der Fehler kommt erst,
    /// wenn ein Programm den Typ benutzt (FR-007).
    ddic_unsupported: HashMap<String, String>,
    /// Satzlayout der DDIC-Tabellen für den Datei-Adapter (Kleinschreibung) mit dem Strukturindex, unter dem die
    /// Tabelle definiert ist. Eine lokale TYPES-Struktur mit gleichem Namen erhält kein Layout (`attach_layouts`).
    ddic_layouts: HashMap<String, (usize, abap_sql_ir::TableLayout)>,
    /// Schnittstellen der Remote-Bausteine aus dem DDIC-Ordner (FR-030, Stufe 1), Name in Großbuchstaben. Ein Fehler
    /// (fehlender Typ, nicht abbildbarer Typ) kommt erst, wenn ein Aufruf den Baustein nennt.
    ddic_remote: HashMap<String, Result<Vec<crate::rfc::RemoteParam>, String>>,
    /// MODULE-Blöcke des Programms
    modules: Vec<ModuleDef>,
    /// Verweise auf Dynpros und GUI-Status aus den Anweisungen
    screen_refs: Vec<ScreenRef>,
    /// SQL-Anweisungen (Phase 1); der Index ist die `id` der `Stmt::Sql`-Anweisungen
    sql_requests: Vec<abap_sql_ir::SqlRequest>,
    /// Tabellenkontrollen (`CONTROLS`, FR-017)
    controls: Vec<ControlDecl>,
    /// Namen aller Funktionsbausteine (Kleinschreibung), vorab gesammelt: ein `CALL FUNCTION` vor dem Baustein
    /// im Quelltext ist gültig (FR-021)
    function_names: BTreeSet<String>,
    /// Funktionsbausteine mit Kopf (Parameter, Ausnahmen); Rümpfe folgen nach den FORMs (FR-021)
    functions: Vec<FunctionDef>,
    /// Baustein, dessen Rumpf gerade übersetzt wird (Index in `functions`), für `RAISE` (FR-021)
    current_function: Option<usize>,
    /// Das Programm enthält `CREATE DATA` (FR-032)
    create_data: bool,
    /// Zähler der verborgenen Feldsymbole für `dref->*`, `dref->komp` und `<fs>-komp` (FR-032 Stufe 2, Teil 4)
    hidden_fs: usize,
    /// Das Programm greift über ein verborgenes Feldsymbol auf eine Komponente zu (Teil 4)
    component_access: bool,
    /// DDIC-Typnamen (Kleinschreibung), die als Typ übersetzt sind, für `CREATE DATA ... TYPE name` (FR-032)
    ddic_type_names: BTreeSet<String>,
}

/// DATA mit einem Datenelement, dessen Domäne eine Klasse als Konvertierungsroutine nennt (FR-005 Stufe 2).
struct PendingClassConversion {
    element: String,
    routine: String,
    ty: Ty,
    line: usize,
}

/// Signatur einer Methode aus der Klassendefinition.
#[derive(Clone)]
struct MethodSig {
    params: Vec<Param>,
    ret: Option<RetParam>,
    is_static: bool,
}

/// Name der Funktionsgruppe für Meldungen, ohne das interne Präfix der Klasse (`fugr:`).
fn group_name_of(lw: &Lowerer, group: Option<usize>) -> String {
    group
        .map(|g| lw.classes[g].name.trim_start_matches("fugr:").to_string())
        .unwrap_or_default()
}

fn parse_l2_program(
    prog: &Program,
    ddic: &Ddic,
    globals: &[AbapClass],
) -> Result<Ir, Vec<CompileError>> {
    let _symbols = SymbolCatalog::from_program(prog).map_err(|e| vec![e])?;
    // Ein Katalog für die ganze Übersetzung (FR-031, Stufe 2). Er liest das `Ddic` einmal.
    let ddic_catalog = TypeCatalog::new(Box::new(BuiltinSource::new(Box::new(DirSource::new(
        PathBuf::new(),
        ddic.clone(),
    )))));
    let mut lw = Lowerer {
        field_types: HashMap::new(),
        struct_field_types: HashMap::new(),
        field_conversions: HashMap::new(),
        struct_field_conversions: HashMap::new(),
        modules: Vec::new(),
        screen_refs: Vec::new(),
        sql_requests: Vec::new(),
        controls: Vec::new(),
        errors: Vec::new(),
        structs: Vec::new(),
        names: HashMap::new(),
        ddic_catalog,
        ddic_keys: ddic.keys.clone(),
        ddic_resolved: HashMap::new(),
        ddic_seen: HashSet::new(),
        classes: Vec::new(),
        class_reserved: Vec::new(),
        sigs: Vec::new(),
        interfaces: HashMap::new(),
        iface_defs: Vec::new(),
        iface_index: HashMap::new(),
        interface_fields: HashMap::new(),
        constants: HashMap::from([
            ("abap_true".to_string(), Expr::Lit("X".into())),
            ("abap_false".to_string(), Expr::Lit(String::new())),
        ]),
        external_types: Vec::new(),
        external_type_indices: HashMap::new(),
        data_types: HashMap::new(),
        ddic_conversions: HashMap::new(),
        ddic_dynpro_types: HashMap::new(),
        ddic_unsupported: HashMap::new(),
        ddic_layouts: HashMap::new(),
        ddic_remote: HashMap::new(),
        variable_conversions: HashMap::new(),
        class_variables: Vec::new(),
        pending_class_conversions: Vec::new(),
        static_values: Vec::new(),
        scope: None,
        external_parents: HashMap::new(),
        dynamic_types: Vec::new(),
        function_names: BTreeSet::new(),
        functions: Vec::new(),
        current_function: None,
        create_data: false,
        hidden_fs: 0,
        component_access: false,
        ddic_type_names: BTreeSet::new(),
    };
    trace!("preload ddic");
    lw.preload_ddic(ddic);
    // SY ist eine globale Variable vom Typ SYST (eingebauter Typ). Die Systemfelder `sy-...` sind ihre Komponenten.
    let Some(Ty::Struct(sy_struct)) = lw.ddic_ty("syst") else {
        unreachable!("SYST is a builtin type of the type catalog");
    };
    trace!("make sy known");
    lw.data_types
        .insert("sy".to_string(), Ty::Struct(sy_struct));
    // Eingebaute Ausnahmeklassen für `CREATE DATA` (FR-032), vor den globalen Klassen des Pakets
    let builtin = create_data::builtin_classes(prog, globals);
    let all_globals: Vec<AbapClass>;
    let globals: &[AbapClass] = if builtin.is_empty() {
        globals
    } else {
        all_globals = builtin.into_iter().chain(globals.iter().cloned()).collect();
        &all_globals
    };
    // Globale Definitionen aus dem Paket (FR-008): vor dem Programm. Zuerst werden die Indizes aller Klassen und
    // Interfaces reserviert, dann folgen Kopf, Typen und Attribute, danach die Rümpfe. So können sich Klassen per
    // `TYPE REF TO` gegenseitig nennen (FR-008, Zyklen). Rümpfe sehen alle Definitionen, auch die späteren.
    lw.reserve_global_slots(globals);
    let mut defined_globals: Vec<&AbapClass> = Vec::new();
    for def in globals {
        let result = match def.kind {
            ClassKind::Interface => lw.define_interface(def),
            _ => lw.define_class(def),
        };
        match result {
            Ok(()) => {
                if let Some(Ty::Ref(idx)) = lw.names.get(&def.name.to_lowercase()).copied() {
                    lw.classes[idx].global = true;
                }
                defined_globals.push(def);
            }
            Err(e) => {
                lw.scope = None;
                lw.errors.push(CompileError {
                    line: 0,
                    message: format!(
                        "Global object '{}', line {}: {}",
                        def.name, e.line, e.message
                    ),
                });
            }
        }
    }
    for def in defined_globals {
        if def.kind == ClassKind::Interface {
            continue;
        }
        if let Err(e) = lw.implement_global_class(def) {
            lw.errors.push(CompileError {
                line: 0,
                message: format!(
                    "Global object '{}', line {}: {}",
                    def.name, e.line, e.message
                ),
            });
            continue;
        }
        if let Some(Ty::Ref(idx)) = lw.names.get(&def.name.to_lowercase()).copied() {
            lw.mark_missing_global_methods(idx, def.head.line);
        }
    }
    tracing::trace!("globals defined");
    // Funktionsbausteine (FR-021, FR-024): Namen vorab, Köpfe nach dem Programmteil, Rümpfe nach den FORMs.
    // Bausteine ohne Gruppe stehen in `prog.items`, die der Funktionsgruppen in `prog.function_groups`.
    let ungrouped_functions: Vec<&TopItem> = prog
        .items
        .iter()
        .filter(|item| function::is_function_item(item))
        .collect();
    let grouped_functions = prog
        .function_groups
        .iter()
        .flat_map(|group| group.functions.iter());
    for item in ungrouped_functions.iter().copied().chain(grouped_functions) {
        if let TopItem::Routine { head, .. } = item {
            lw.function_names
                .insert(head.tokens.get(1).map(word).unwrap_or_default());
        }
    }
    let mut stmts = Vec::new();
    let mut form_items: Vec<&TopItem> = Vec::new();
    let mut inactive_events: Vec<InactiveEvent> = Vec::new();
    // Inaktive Ereignisse werden als FORM übersetzt, die niemand aufruft: Fehler bleiben sichtbar
    let mut inactive_forms: Vec<Form> = Vec::new();

    // Erst die Programmebene (Typen, Daten, START-OF-SELECTION), danach die FORMs.
    // Ablauf in ABAP: Anweisungen vor dem ersten Ereignis, dann INITIALIZATION, dann START-OF-SELECTION,
    // unabhängig von ihrer Reihenfolge im Quelltext.
    let mut top: Vec<Node> = Vec::new();
    let mut initialization: Vec<Node> = Vec::new();
    let mut start: Vec<Node> = Vec::new();
    for item in &prog.items {
        match item {
            TopItem::Statement(s) => top.push(Node::S(s)),
            TopItem::Block { head, body } => top.push(Node::B(head, body)),
            TopItem::Routine { kind, body, .. } if kind == "INITIALIZATION" => {
                initialization.extend(nodes(body));
            }
            TopItem::Routine { kind, body, .. } if kind == "START-OF-SELECTION" => {
                start.extend(nodes(body));
            }
            TopItem::Routine { kind, .. } if kind == "FORM" => form_items.push(item),
            TopItem::Routine {
                kind, head, body, ..
            } if kind == "AT" && head.tokens.iter().any(|t| t.is_word("SELECTION-SCREEN")) => {
                // Ereignisse der Selektionsmaske laufen nur mit einer Maske (SAP GUI). Im Ziel gibt es keine
                // Maske, daher werden sie nie ausgeführt. Der Code wird trotzdem übersetzt, damit Fehler
                // sichtbar bleiben; Variablen aus dem Block gelten nicht außerhalb.
                let saved_types = lw.data_types.clone();
                let mut event_body = Vec::new();
                if let Err(e) = lw.lower_nodes(&nodes(body), &mut event_body) {
                    lw.errors.push(e);
                }
                lw.data_types = saved_types;
                // Name mit Sonderzeichen: kein ABAP-Programm kann diese FORM aufrufen
                inactive_forms.push(Form {
                    name: format!("__inactive_event_{}", head.line),
                    params: Vec::new(),
                    body: event_body,
                    line: head.line,
                });
                inactive_events.push(InactiveEvent {
                    name: head.text(),
                    line: head.line,
                });
            }
            TopItem::Routine {
                kind, head, body, ..
            } if kind == "MODULE" => {
                // MODULE name OUTPUT|INPUT ... ENDMODULE: vom Ablauf des Dynpros aufgerufen (Spec 4.2).
                // DATA in einem MODULE ist programmglobal (Spec-Beleg: sap-specialist, Dialogmodule).
                let phase = if head.tokens.last().is_some_and(|t| t.is_word("OUTPUT")) {
                    Phase::Pbo
                } else {
                    Phase::Pai
                };
                let name = head.tokens.get(1).map(word).unwrap_or_default();
                let mut mbody = Vec::new();
                if let Err(e) = lw.lower_nodes(&nodes(body), &mut mbody) {
                    lw.errors.push(e);
                }
                if lw
                    .modules
                    .iter()
                    .any(|m| m.name == name && m.phase == phase)
                {
                    lw.errors.push(CompileError {
                        line: head.line,
                        message: format!("MODULE '{name}' is already defined for this phase"),
                    });
                }
                lw.modules.push(ModuleDef {
                    name,
                    phase,
                    body: mbody,
                    line: head.line,
                });
            }
            TopItem::Routine { kind, .. } if kind == "FUNCTION" => {}
            TopItem::Routine { kind, head, .. } => lw.errors.push(CompileError {
                line: head.line,
                message: format!("Unsupported event/routine: {kind}"),
            }),
            TopItem::Class(c) => top.push(Node::C(c)),
        }
    }
    top.extend(initialization);
    top.extend(start);
    if let Err(e) = lw.lower_nodes(&top, &mut stmts) {
        lw.errors.push(e);
    }
    if let Err(e) = lw.check_all_implemented() {
        lw.errors.push(e);
    }
    // Funktionsgruppen (FR-024): das TOP-Include wird zu statischen Attributen der Gruppe. Eine Gruppe mit
    // Fehler im TOP-Include übersetzt ihre Bausteine nicht.
    let mut group_classes: Vec<Option<usize>> = Vec::new();
    for group in &prog.function_groups {
        match lw.define_function_group(group) {
            Ok(index) => group_classes.push(Some(index)),
            Err(e) => {
                lw.errors.push(e);
                group_classes.push(None);
            }
        }
    }
    // Köpfe der Funktionsbausteine: nach dem Programmteil, damit LIKE/TYPE dessen Typen sehen. Ein doppelter
    // Name ist ein Fehler, auch über Gruppen hinweg; sein Rumpf wird nicht übersetzt. Ein Baustein ohne Gruppe
    // ist ein Fehler (FR-024).
    let mut function_defs: Vec<(usize, &TopItem, usize)> = Vec::new();
    for item in ungrouped_functions {
        if let TopItem::Routine { head, .. } = item {
            let name = head.tokens.get(1).map(word).unwrap_or_default();
            lw.errors.push(CompileError {
                line: head.line,
                message: format!(
                    "Function module '{name}' is not in a function group; FUNCTION is only allowed in a function group (*.fugr.*)"
                ),
            });
        }
    }
    for (group, class) in prog.function_groups.iter().zip(&group_classes) {
        let Some(class) = *class else {
            continue;
        };
        for item in &group.functions {
            let TopItem::Routine { head, .. } = item else {
                continue;
            };
            let name = head.tokens.get(1).map(word).unwrap_or_default();
            if let Some(first) = lw.functions.iter().find(|f| f.name == name) {
                let first_group = group_name_of(&lw, first.group);
                lw.errors.push(CompileError {
                    line: head.line,
                    message: format!(
                        "Function module '{name}' is already defined in function group '{first_group}', again in '{}'",
                        group.name
                    ),
                });
                continue;
            }
            // Typen des Kopfs (TYPE, LIKE) können Typen und Attribute der Gruppe nennen
            lw.scope = Some(lw.classes[class].name.clone());
            // Kommentarblock des Bausteins; ohne Block `None` (FR-028, Stufe 2)
            let block = group.interface_marks.get(&name).map(Vec::as_slice);
            let header = lw.parse_function_header(head, Some(class), block);
            lw.scope = None;
            match header {
                Ok(def) => {
                    function_defs.push((lw.functions.len(), item, class));
                    lw.functions.push(def);
                }
                Err(e) => lw.errors.push(e),
            }
        }
    }
    // MODULE-Blöcke werden vor den Ereignissen übersetzt; die Verweise wieder in Quellreihenfolge bringen
    lw.screen_refs.sort_by_key(|r| r.line);

    let mut forms = Vec::new();
    for item in form_items {
        let TopItem::Routine { head, body, .. } = item else {
            continue;
        };
        let params = match lw.parse_params(head.tokens.get(2..).unwrap_or(&[]), head.line) {
            Ok(params) => params,
            Err(e) => {
                lw.errors.push(e);
                continue;
            }
        };
        // Parameter der FORM sind im Rumpf als Variablen bekannt (Typ für Hostvariablen in SELECT)
        let saved: Vec<(String, Option<Ty>)> = params
            .iter()
            .map(|p| (p.name.clone(), lw.data_types.insert(p.name.clone(), p.ty)))
            .collect();
        let mut fbody = Vec::new();
        if let Err(e) = lw.lower_nodes(&nodes(body), &mut fbody) {
            lw.errors.push(e);
        }
        for (param, previous) in saved {
            match previous {
                Some(ty) => lw.data_types.insert(param, ty),
                None => lw.data_types.remove(&param),
            };
        }
        forms.push(Form {
            name: head.tokens.get(1).map(word).unwrap_or_default(),
            params,
            body: fbody,
            line: head.line,
        });
    }

    // Rümpfe der Funktionsbausteine: Parameter als Variablen wie bei FORM, RAISE prüft die Ausnahmen des Kopfs.
    // Der Rumpf sieht die statischen Attribute seiner Gruppe (FR-024); Parameter verdecken sie.
    for (index, item, class) in function_defs {
        let TopItem::Routine { body, .. } = item else {
            continue;
        };
        let params = lw.functions[index].params.clone();
        let mut bindings: Vec<(String, Ty)> = lw.classes[class].static_fields.clone();
        bindings.extend(params.iter().map(|p| (p.name.clone(), p.ty)));
        let saved: Vec<(String, Option<Ty>)> = bindings
            .into_iter()
            .map(|(name, ty)| {
                let previous = lw.data_types.insert(name.clone(), ty);
                (name, previous)
            })
            .collect();
        lw.scope = Some(lw.classes[class].name.clone());
        lw.current_function = Some(index);
        let mut fbody = Vec::new();
        if let Err(e) = lw.lower_nodes(&nodes(body), &mut fbody) {
            lw.errors.push(e);
        }
        lw.current_function = None;
        lw.scope = None;
        // IMPORTING ist schreibgeschützt, wie bei Methoden
        let formal: Vec<Param> = params
            .iter()
            .map(|p| Param {
                name: p.name.clone(),
                ty: p.ty,
                changing: p.kw == FuncKw::Changing,
                importing: p.kw == FuncKw::Importing,
                exporting: p.kw == FuncKw::Exporting,
                value: p.value,
            })
            .collect();
        if let Some((param, line)) = decl::importing_write(&formal, &fbody) {
            lw.errors.push(CompileError {
                line,
                message: format!(
                    "Importing parameter '{param}' is read-only and cannot be changed"
                ),
            });
        }
        // Rückwärts, damit ein Parameter, der ein Attribut verdeckt, das Attribut wiederherstellt
        for (param, previous) in saved.into_iter().rev() {
            match previous {
                Some(ty) => lw.data_types.insert(param, ty),
                None => lw.data_types.remove(&param),
            };
        }
        lw.functions[index].body = fbody;
    }

    lw.check_class_conversions();
    forms.extend(inactive_forms);
    if !lw.errors.is_empty() {
        return Err(lw.errors);
    }
    // Startwerte der statischen Attribute (CLASS-DATA und TOP-Include, FR-027) werden vor dem Programmrumpf gesetzt
    let initial = std::mem::take(&mut lw.static_values)
        .into_iter()
        .map(|(name, value, line)| Stmt::Assign {
            target: Target::Var(name),
            value,
            line,
        });
    let stmts: Vec<Stmt> = initial.chain(stmts).collect();
    if lw.component_access {
        lw.note_component_types();
    }
    // Die Typwelt von `CREATE DATA` zählt alle DDIC-Typen; sonst wird nur geholt, was das Programm braucht.
    if lw.create_data {
        lw.resolve_all_ddic(ddic);
    }
    // Satzlayout für die Tabellen der SQL-Anweisungen aus dem Katalog (siehe `attach_layouts`)
    let sql_tables: Vec<String> = lw
        .sql_requests
        .iter()
        .filter_map(|request| abap_rt::sql::adapter::table_of(request))
        .map(|table| table.to_lowercase())
        .collect();
    for table in &sql_tables {
        lw.ddic_ty(table);
    }
    let program_types = if lw.create_data {
        create_data::program_types(&lw.names, &lw.ddic_type_names)
    } else {
        Vec::new()
    };
    trace!("parse l2 done");
    Ok(Ir {
        program_types,
        inactive_events,
        sy_struct,
        stmts,
        forms,
        functions: lw.functions,
        structs: lw.structs,
        classes: lw.classes,
        interfaces: lw.iface_defs,
        constants: lw.constants,
        dependencies: lw.external_types,
        modules: lw.modules,
        field_types: lw.field_types,
        struct_field_types: lw.struct_field_types,
        field_conversions: lw.field_conversions,
        struct_field_conversions: lw.struct_field_conversions,
        screen_refs: lw.screen_refs,
        screens: None,
        sql_requests: attach_layouts(lw.sql_requests, &lw.ddic_layouts, &lw.names),
        controls: lw.controls,
        class_variables: lw.class_variables,
        type_table: crate::typetable::type_table(ddic),
    })
}

/// Abbildung eines Katalogtyps auf den Typ des Lowerers. `None` für Typen, die der DDIC-Lader nicht liefert (INT1,
/// INT2, INT8) und für Struktur und Tabelle, die hier keine Komponenten sind.
fn lowered_ty(t: &AbapType) -> Option<Ty> {
    Some(match t {
        AbapType::Char(n) => Ty::Char(*n, CharKind::C),
        AbapType::Num(n) => Ty::Char(*n, CharKind::N),
        AbapType::Time => Ty::Char(6, CharKind::T),
        AbapType::Date => Ty::Date,
        AbapType::Int4 => Ty::Int,
        AbapType::Dec { digits, scale } => Ty::Packed {
            digits: *digits,
            scale: *scale,
        },
        AbapType::Str => Ty::Str,
        AbapType::Raw(n) => Ty::Bytes(*n),
        AbapType::Int1 => Ty::IntN(ir::IntWidth::I1),
        AbapType::Int2 => Ty::IntN(ir::IntWidth::I2),
        AbapType::Int8 => Ty::IntN(ir::IntWidth::I8),
        AbapType::Struct(_) | AbapType::Table(_) => return None,
    })
}

/// Dynpro-Typ wie bei einer Deklaration mit dem ABAP-Basistyp (`c`, `n`, `d`, `t`, `i`, `p`, `string`). Die Länge
/// der gepackten Zahl ist in Bytes, wie die Laufzeit-ABI sie für das Dynpro erwartet; sie folgt aus den Stellen.
fn dynpro_of(t: &AbapType) -> Option<FieldType> {
    Some(match t {
        AbapType::Char(n) => FieldType::Char(*n),
        AbapType::Num(n) => FieldType::Numc(*n),
        AbapType::Date => FieldType::Date,
        AbapType::Time => FieldType::Time,
        AbapType::Int4 => FieldType::Int,
        AbapType::Dec { digits, scale } => FieldType::Packed {
            bytes: ir::packed_bytes(*digits),
            decimals: *scale,
        },
        AbapType::Str => FieldType::String,
        AbapType::Int1
        | AbapType::Int2
        | AbapType::Int8
        | AbapType::Raw(_)
        | AbapType::Struct(_)
        | AbapType::Table(_) => return None,
    })
}

/// Meldung für einen DDIC-Typ, den der Lowerer nicht führt (siehe `lowered_ty`). Der Katalog liefert diesen Fall nicht.
fn unlowered_message(name: &str) -> String {
    format!(
        "type '{name}' is not supported: the translator has no ABAP type for it",
        name = name.to_lowercase()
    )
}

/// Satzlayout einer DDIC-Tabelle für den Datei-Adapter (`doc/sql-spezifikation.md`, Abschnitt 7.4): die Felder in
/// DDIC-Reihenfolge mit Breite in Zeichen, Typart und Schlüssel-Kennzeichen. Felder, Reihenfolge und Breiten kommen aus
/// dem Katalog-Layout (`TypeCatalog::layout_of`, FR-031). Hier wird nur die Typart für den Adapter bestimmt.
/// Die Typ-Länge 0 bei Char- und Num-Feldern wird hier als ungültig betrachtet und darf nicht vorkommen.
/// Das sollte aber bereits vom Parser sichergestellt werden.
/// Die Typen `CLNT`, `LANG`, `CUKY` und `UNIT` sind im Katalog als Zeichenfeld `Char` abgebildet
/// und zählen hier als C. Die Versätze stehen nicht in `TableLayout`; die Laufzeit rechnet sie aus den Längen.
fn table_layout(
    name: &str,
    layout: &Layout,
    keys: &[(String, Vec<String>)],
) -> Option<abap_sql_ir::TableLayout> {
    let key_fields: &[String] = keys
        .iter()
        .find(|(table, _)| table == name)
        .map(|(_, key)| key.as_slice())
        .unwrap_or(&[]);
    let mut fields = Vec::with_capacity(layout.fields().len());
    for field in layout.fields() {
        let mut width = field.width;
        let kind = match &field.ty {
            AbapType::Char(n) if *n > 0 => abap_sql_ir::CharType::Char,
            AbapType::Num(n) if *n > 0 => abap_sql_ir::CharType::Numc,
            AbapType::Date => abap_sql_ir::CharType::Dats,
            AbapType::Time => abap_sql_ir::CharType::Tims,
            AbapType::Char(n) => panic!("Char field with length {n} is invalid"),
            AbapType::Num(n) => panic!("Num field with length {n} is invalid"),
            AbapType::Int1 => abap_sql_ir::CharType::Numc,
            AbapType::Int2 => abap_sql_ir::CharType::Numc,
            AbapType::Int4 => abap_sql_ir::CharType::Numc,
            AbapType::Int8 => abap_sql_ir::CharType::Numc,
            AbapType::Dec { digits, scale } => {
                let _ = digits;
                let _ = scale;
                width += 1;
                abap_sql_ir::CharType::Numc
            }
            AbapType::Raw(_) => todo!(),
            AbapType::Str => todo!(),
            AbapType::Struct(_layout) => todo!(),
            AbapType::Table(_abap_type) => todo!(),
        };
        fields.push(abap_sql_ir::LayoutField {
            name: field.name.clone(),
            length: width as u32,
            kind,
            key: key_fields.contains(&field.name),
        });
    }
    Some(abap_sql_ir::TableLayout {
        table: name.to_uppercase(),
        fields,
    })
}

/// Setzt das Satzlayout an alle Anfragen auf DDIC-Tabellen. Eine Tabelle, die im Programm nur per TYPES steht
/// oder deren Name lokal neu belegt ist, bekommt kein Layout (`layouts` führt den Strukturindex der DDIC-Definition).
fn attach_layouts(
    mut requests: Vec<abap_sql_ir::SqlRequest>,
    layouts: &HashMap<String, (usize, abap_sql_ir::TableLayout)>,
    names: &HashMap<String, Ty>,
) -> Vec<abap_sql_ir::SqlRequest> {
    for request in &mut requests {
        let Some(table) = abap_rt::sql::adapter::table_of(request) else {
            continue;
        };
        let key = table.to_lowercase();
        // Ein Programmtyp mit dem Namen der Tabelle (lokales TYPES) verdeckt die DDIC-Struktur.
        if let Some((_, layout)) = layouts.get(&key) {
            if !names.contains_key(&key) {
                request.layout = Some(layout.clone());
            }
        }
    }
    requests
}

impl Lowerer {
    /// Übersetzt eine Folge von Anweisungen. Strukturdefinitionen (BEGIN OF ... END OF) werden
    /// über mehrere Statements hinweg zusammengefasst, Typaliase registriert.
    pub(super) fn lower_nodes(
        &mut self,
        seq: &[Node],
        out: &mut Vec<Stmt>,
    ) -> Result<(), CompileError> {
        let mut i = 0;
        while i < seq.len() {
            if let Node::S(s) = seq[i] {
                if let Some((kw, name)) = struct_begin(s) {
                    let line = s.line;
                    let mut fields = Vec::new();
                    // Dynpro-Typ je Komponente, parallel zu `fields`
                    let mut dynpro_types = Vec::new();
                    // Eingebaute Konvertierungsroutine je Komponente, parallel zu `dynpro_types`
                    let mut dynpro_convs = Vec::new();
                    let mut j = i + 1;
                    loop {
                        let Some(node) = seq.get(j) else {
                            return err(line, format!("END OF {name} missing"));
                        };
                        match node {
                            Node::S(f)
                                if f.keyword() == kw
                                    && f.tokens.get(1).is_some_and(|t| t.is_word("END")) =>
                            {
                                break
                            }
                            Node::S(f)
                                if f.keyword() == kw
                                    && f.tokens
                                        .get(1)
                                        .is_some_and(|token| token.is_word("BEGIN")) =>
                            {
                                let mut depth = 1usize;
                                j += 1;
                                while j < seq.len() && depth > 0 {
                                    if let Node::S(nested) = &seq[j] {
                                        if nested.keyword() == kw
                                            && nested
                                                .tokens
                                                .get(1)
                                                .is_some_and(|token| token.is_word("BEGIN"))
                                        {
                                            depth += 1;
                                        } else if nested.keyword() == kw
                                            && nested
                                                .tokens
                                                .get(1)
                                                .is_some_and(|token| token.is_word("END"))
                                        {
                                            depth -= 1;
                                        }
                                    }
                                    j += 1;
                                }
                                continue;
                            }
                            Node::S(f) if f.keyword() == "INCLUDE" => {
                                let included = self.include_type_fields(f)?.unwrap_or_default();
                                // Typ der eingebundenen Komponenten ist dem Dynpro nicht bekannt
                                for _ in &included {
                                    dynpro_types.push(FieldType::Other);
                                    dynpro_convs.push(None);
                                }
                                fields.extend(included);
                            }
                            Node::S(f) if f.keyword() == kw => {
                                fields.push(self.field(f)?);
                                let tokens = screen::component_type_tokens(f);
                                let dynpro_type = tokens
                                    .map_or(FieldType::Other, |toks| self.dynpro_field_type(toks));
                                let conversion =
                                    tokens.and_then(|toks| self.dynpro_conversion(toks));
                                dynpro_types.push(dynpro_type);
                                dynpro_convs.push(conversion);
                            }
                            Node::S(f) => return err(f.line, "Structure incomplete"),
                            Node::B(h, _) => {
                                return err(h.line, "Blocks in structures are not supported")
                            }
                            Node::C(c) => {
                                return err(c.head.line, "Classes in structures are not supported")
                            }
                        }
                        j += 1;
                    }
                    let idx = self.define_struct(&name, fields, line)?;
                    self.struct_field_types.insert(idx, dynpro_types);
                    self.struct_field_conversions.insert(idx, dynpro_convs);
                    if kw == "TYPES" {
                        self.names.insert(name.to_lowercase(), Ty::Struct(idx));
                    } else {
                        out.push(Stmt::Data {
                            name: name.to_lowercase(),
                            ty: Ty::Struct(idx),
                            line,
                            value: None,
                        });
                    }
                    i = j + 1;
                    continue;
                }
                if s.keyword() == "TYPES" && s.tokens.len() >= 4 && s.tokens[2].is_word("TYPE") {
                    // Alias: TYPES name TYPE <typ>.
                    let ty = self.ty_of(&s.tokens[3..], s.line)?;
                    self.names.insert(word(&s.tokens[1]), ty);
                    i += 1;
                    continue;
                }
            }

            // Ein fehlerhaftes Statement wird gesammelt; die Folge läuft weiter.
            let result = match seq[i] {
                Node::S(s) => self.lower_stmt(s, out),
                Node::B(h, b) => self.lower_block(h, b, out),
                Node::C(c) => match c.kind {
                    ClassKind::Definition => self.define_class(c),
                    ClassKind::Implementation => self.implement_class(c),
                    ClassKind::Interface => self.define_interface(c),
                },
            };
            if let Err(e) = result {
                self.errors.push(e);
            }
            i += 1;
        }
        Ok(())
    }

    /// Prüft nach dem Lowering die Klassenroutinen der Datenelemente (FR-005 Stufe 2): Klasse im Programm,
    /// Methoden `output` und `input` statisch, Typen passend zum Datenelement. Abweichungen sind
    /// Übersetzungsfehler mit Zeile und Name.
    fn check_class_conversions(&mut self) {
        for pending in std::mem::take(&mut self.pending_class_conversions) {
            if let Err(e) = self.check_class_conversion(&pending) {
                self.errors.push(e);
            }
        }
    }

    fn check_class_conversion(&self, p: &PendingClassConversion) -> Result<(), CompileError> {
        let fail = |detail: String| CompileError {
            line: p.line,
            message: format!(
                "Conversion routine '{}' of data element '{}' is not supported: {detail}",
                p.routine, p.element
            ),
        };
        let class = p.routine.to_lowercase();
        let Some(Ty::Ref(idx)) = self.names.get(&class).copied() else {
            return Err(fail(format!("no class {} in the program", p.routine)));
        };
        let Ty::Char(len, _) = p.ty else {
            return Err(fail("only c and n data elements are supported".into()));
        };
        let methods = self.sigs.get(idx).cloned().unwrap_or_default();
        let display = Ty::Char(len, CharKind::C);
        let describe = |ty: Ty| match ty {
            Ty::Char(n, kind) => format!(
                "{} LENGTH {n}",
                match kind {
                    CharKind::C => "c",
                    CharKind::N => "n",
                    CharKind::T => "t",
                }
            ),
            other => format!("{other:?}"),
        };
        let Some(out) = methods.get("output") else {
            return Err(fail(format!("method 'output' is missing in class {class}")));
        };
        if !out.is_static {
            return Err(fail(
                "method 'output' must be static (CLASS-METHODS)".into(),
            ));
        }
        let out_ok = matches!(
            (out.params.as_slice(), &out.ret),
            ([param], Some(ret)) if param.importing && param.ty == p.ty && ret.ty == display
        );
        if !out_ok {
            return Err(fail(format!(
                "method 'output' must have IMPORTING of the data element type and RETURNING of {}",
                describe(display)
            )));
        }
        let Some(inp) = methods.get("input") else {
            return Err(fail(format!("method 'input' is missing in class {class}")));
        };
        if !inp.is_static {
            return Err(fail("method 'input' must be static (CLASS-METHODS)".into()));
        }
        let in_ok = matches!(
            (inp.params.as_slice(), &inp.ret),
            ([param], Some(ret)) if param.importing && param.ty == display && ret.ty == p.ty
        );
        if !in_ok {
            return Err(fail(format!(
                "method 'input' must have IMPORTING of {} and RETURNING of the data element type",
                describe(display)
            )));
        }
        Ok(())
    }

    fn qualified_type(&self, name: &str) -> String {
        self.scope
            .as_ref()
            .map(|scope| format!("{scope}=>{}", name.to_lowercase()))
            .unwrap_or_else(|| name.to_lowercase())
    }

    fn external_type(&mut self, name: &str) -> Ty {
        Ty::External(self.external_type_index(name))
    }

    /// Trägt DDIC-Datenelemente, -Strukturen und -Tabellentypen als bekannte Typen ein (FR-007).
    /// Nicht abbildbare Typen kommen in `ddic_unsupported` und werden beim Gebrauch gemeldet.
    fn preload_ddic(&mut self, ddic: &Ddic) {
        // Schnittstellen der Remote-Bausteine aus dem DDIC-Ordner (FR-030, Stufe 1): ohne Verbindung zum System
        for function in &ddic.functions {
            let result = crate::rfc::interface_from_catalog(function, &self.ddic_catalog);
            self.ddic_remote
                .insert(function.name.to_uppercase(), result);
        }
        for (name, routine) in &ddic.conversions {
            self.ddic_conversions.insert(name.clone(), routine.clone());
        }
    }

    /// Typ eines einfachen Namens: zuerst die Typen des Programms, dann der DDIC über den Katalog. Ein Programmtyp
    /// geht vor, wie ein lokales TYPES über einen DDIC-Namen.
    fn named_ty(&mut self, name: &str) -> Option<Ty> {
        match self.names.get(name) {
            Some(ty) => Some(*ty),
            None => self.ddic_ty(name),
        }
    }

    /// Typ eines DDIC-Namens über den Katalog (FR-031). Der Name wird klein geschrieben. Ein aufgelöster Typ wird
    /// gemerkt. `None` für Namen, die der DDIC nicht kennt, und für nicht abbildbare Typen; deren Meldung steht dann
    /// in `ddic_unsupported`.
    fn ddic_ty(&mut self, name: &str) -> Option<Ty> {
        trace!("ddic ty: {name}");
        let key = name.to_lowercase();
        if let Some(ty) = self.ddic_resolved.get(&key) {
            return Some(*ty);
        }
        // Jeder Name wird nur einmal bearbeitet. Das verhindert auch Endlosschleifen bei Tabellentypen mit sich selbst
        // als Zeile.
        if !self.ddic_seen.insert(key.clone()) {
            return None;
        }
        let ty = self.build_ddic_ty(&key)?;
        self.ddic_resolved.insert(key, ty);
        Some(ty)
    }

    /// Baut den Typ eines DDIC-Namens aus der Art, die der Katalog meldet (Datenelement, Struktur, Tabellentyp).
    fn build_ddic_ty(&mut self, key: &str) -> Option<Ty> {
        match self.ddic_catalog.kind_of(key) {
            Ok(None) => None,
            Ok(Some(NameKind::Element)) => self.build_ddic_element(key),
            Ok(Some(NameKind::Struct)) => self.build_ddic_struct(key),
            Ok(Some(NameKind::TableType)) => self.build_ddic_table(key),
            Err(e) => {
                self.ddic_unsupported.insert(key.to_string(), e.to_string());
                None
            }
        }
    }

    fn build_ddic_element(&mut self, key: &str) -> Option<Ty> {
        match self.ddic_catalog.element_type(key) {
            Ok(abap) => match lowered_ty(&abap) {
                Some(ty) => {
                    // Ohne Dynpro-Typ (RAW) gilt im Dynpro FieldType::Other, wie bei fehlender Zuordnung.
                    if let Some(field) = dynpro_of(&abap) {
                        self.ddic_dynpro_types.insert(key.to_string(), field);
                    }
                    self.ddic_type_names.insert(key.to_string());
                    Some(ty)
                }
                None => {
                    self.ddic_unsupported
                        .insert(key.to_string(), unlowered_message(key));
                    None
                }
            },
            Err(e) => {
                self.ddic_unsupported.insert(key.to_string(), e.to_string());
                None
            }
        }
    }

    /// Struktur aus dem DDIC: die Komponenten aus dem Katalog, mit Layout für den Datei-Adapter, wenn das Layout
    /// möglich ist (STRG, INT1 ... haben keins, bleiben aber als Struktur definiert). Eine nicht abbildbare
    /// Komponente macht die ganze Struktur unbrauchbar; die Meldung nennt `typ-feld`.
    fn build_ddic_struct(&mut self, key: &str) -> Option<Ty> {
        let components = match self.ddic_catalog.components(key) {
            Ok(components) => components,
            Err(e) => {
                self.ddic_unsupported.insert(key.to_string(), e.to_string());
                return None;
            }
        };
        let mut out: Vec<(String, Ty)> = Vec::with_capacity(components.len());
        for (f, t) in &components {
            match lowered_ty(t) {
                Some(ty) => out.push((f.clone(), ty)),
                None => {
                    let msg = unlowered_message(&format!("{key}-{f}"));
                    self.ddic_unsupported.insert(key.to_string(), msg);
                    return None;
                }
            }
        }
        // Das Layout kommt aus dem Katalog (Felder, Reihenfolge, Breite). Scheitert der Katalog, gibt es kein Layout.
        let layout = self
            .ddic_catalog
            .layout_of(key)
            .ok()
            .and_then(|flat| table_layout(key, &flat, &self.ddic_keys));
        let index = self.define_struct(key, out, 0).ok()?;
        self.ddic_type_names.insert(key.to_string());
        if let Some(layout) = layout {
            self.ddic_layouts.insert(key.to_string(), (index, layout));
        }
        Some(Ty::Struct(index))
    }

    /// Standardtabelle aus dem DDIC: der Zeilentyp muss ein DDIC-Datenelement oder eine Struktur sein, die als
    /// Zeile abbildbar ist.
    fn build_ddic_table(&mut self, key: &str) -> Option<Ty> {
        let row = match self.ddic_catalog.table_row(key) {
            Ok(row) => row,
            Err(e) => {
                self.ddic_unsupported.insert(key.to_string(), e.to_string());
                return None;
            }
        };
        let elem = match self.ddic_ty(&row) {
            Some(Ty::Struct(i)) => Some(Elem::Struct(i)),
            Some(Ty::Char(n, k)) => Some(Elem::Char(n, k)),
            Some(Ty::Int) => Some(Elem::Int),
            Some(Ty::Date) => Some(Elem::Date),
            Some(Ty::Str) => Some(Elem::Str),
            _ => None,
        };
        match elem {
            Some(elem) => {
                self.ddic_type_names.insert(key.to_string());
                Some(Ty::Table(elem))
            }
            None => {
                let msg = format!(
                    "Type '{}' has row type '{}', which is not supported as a table row",
                    key.to_uppercase(),
                    row.to_uppercase()
                );
                self.ddic_unsupported.insert(key.to_string(), msg);
                None
            }
        }
    }

    /// Löst alle DDIC-Typen des Projekts über den Katalog auf. Nur für `CREATE DATA` nötig, weil die Typwelt alle
    /// Typnamen zählt.
    fn resolve_all_ddic(&mut self, ddic: &Ddic) {
        let names: Vec<String> = ddic
            .elements
            .iter()
            .map(|(name, _)| name.clone())
            .chain(ddic.structs.iter().map(|(name, _)| name.clone()))
            .chain(ddic.table_types.iter().map(|(name, _)| name.clone()))
            .collect();
        for name in names {
            self.ddic_ty(&name);
        }
    }

    /// Dynpro-Typ aus den Tokens nach `TYPE` (FR-007). Ein ABAP-Basistyp wie bisher. Ein einzelner Name, der ein
    /// DDIC-Datenelement ist, bekommt den Dynpro-Typ seines Basistyps. Eine eingebaute Konvertierungsroutine
    /// (ALPHA auf c und n, DATUM auf d) wird vom Dynpro wie bei WRITE angewendet (siehe `dynpro_conversion`), der
    /// Typ bleibt der Basistyp. Klassenroutinen und andere Fälle sind `Other`.
    fn dynpro_field_type(&mut self, toks: &[Token]) -> FieldType {
        match screen::field_type_of(toks) {
            FieldType::Other => match toks {
                [token] => {
                    let name = word(token);
                    self.ddic_ty(&name);
                    let basic = self.ddic_dynpro_types.get(&name).copied();
                    match (self.dynpro_routine(&name), basic) {
                        (None, Some(field)) => field,
                        (
                            Some(Conversion::Alpha),
                            Some(field @ (FieldType::Char(_) | FieldType::Numc(_))),
                        ) => field,
                        (Some(Conversion::Datum), Some(FieldType::Date)) => FieldType::Date,
                        _ => FieldType::Other,
                    }
                }
                _ => FieldType::Other,
            },
            ty => ty,
        }
    }

    /// Eingebaute Konvertierungsroutine des Datenelements `name` (ein einzelner DDIC-Name). `None` ohne Routine und
    /// bei Klassenroutinen, die das Dynpro nicht anwendet.
    fn dynpro_routine(&self, name: &str) -> Option<Conversion> {
        let routine = self.ddic_conversions.get(name)?;
        match Routine::from_name(routine) {
            Routine::Builtin(conversion) => Some(conversion),
            Routine::Class(_) => None,
        }
    }

    /// Konvertierungsroutine des Dynpro-Feldes aus den Tokens nach `TYPE`, siehe `dynpro_field_type`.
    fn dynpro_conversion(&self, toks: &[Token]) -> Option<Conversion> {
        match toks {
            [token] => self.dynpro_routine(&word(token)),
            _ => None,
        }
    }

    fn external_type_index(&mut self, name: &str) -> usize {
        let name = name.to_lowercase();
        *self
            .external_type_indices
            .entry(name.clone())
            .or_insert_with(|| {
                let index = self.external_types.len();
                self.external_types.push(name);
                index
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{lower_program, parse_source};
    use crate::dynpro::FieldType;
    use crate::inspect::abap::{parse_l1, FunctionGroup};
    use crate::lower::{ClassParent, Elem, InterfaceRef, Stmt, Target, Ty};
    use crate::types::AbapType;

    #[test]
    fn lowers_initialization_before_start_of_selection() {
        let ir = parse_source(
            "START-OF-SELECTION.\n\
             WRITE 'gestartet'.\n\
             INITIALIZATION.\n\
             WRITE 'initialisiert'.",
        )
        .unwrap();

        // Reihenfolge im Programm ist unabhängig von der Quelltext-Reihenfolge der Ereignisse
        let text = format!("{:?}", ir.stmts);
        assert_eq!(ir.stmts.len(), 2);
        assert!(text.find("initialisiert").unwrap() < text.find("gestartet").unwrap());
    }

    #[test]
    fn models_selection_screen_events_as_inactive() {
        let ir = parse_source(
            "AT SELECTION-SCREEN OUTPUT.
             WRITE screen.
             START-OF-SELECTION.
             WRITE run.",
        )
        .expect("Selection screen events must be translatable");

        assert_eq!(ir.inactive_events.len(), 1);
        assert_eq!(ir.inactive_events[0].line, 1);
        // Der Code des Ereignisses landet nicht im Programm
        let text = format!("{:?}", ir.stmts);
        assert!(!text.contains("screen"));
        assert!(text.contains("run"));
    }

    #[test]
    fn errors_inside_selection_screen_events_are_still_reported() {
        let errors = parse_source(
            "AT SELECTION-SCREEN.
             DATA x LIKE unbekannt_typ.
             START-OF-SELECTION.
             WRITE run.",
        )
        .err()
        .expect("Error in event must be reported");
        assert!(errors.iter().any(|e| e.message.contains("unbekannt_typ")));
    }

    #[test]
    fn inactive_event_is_translated_as_uncalled_form() {
        let ir = parse_source(
            "AT SELECTION-SCREEN.
             WRITE eingabe.
             START-OF-SELECTION.
             WRITE run.",
        )
        .unwrap();
        assert!(ir.forms.iter().any(|f| f.name == "__inactive_event_1"));
    }

    #[test]
    fn inherits_internal_parent_layout_and_metadata() {
        let ir = parse_source(
            "CLASS base DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA id TYPE i.\n\
             ENDCLASS.\n\
             CLASS base IMPLEMENTATION.\n\
             ENDCLASS.\n\
             CLASS child DEFINITION INHERITING FROM base.\n\
               PUBLIC SECTION.\n\
                 DATA name TYPE string.\n\
             ENDCLASS.\n\
             CLASS child IMPLEMENTATION.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(ir.classes[1].parent, Some(ClassParent::Internal(0)));
        assert_eq!(ir.structs[ir.classes[1].struct_idx].fields.len(), 2);
        assert_eq!(ir.structs[ir.classes[1].struct_idx].fields[0].0, "id");
    }

    #[test]
    fn records_external_parent_as_kernel_symbol() {
        let ir = parse_source(
            "CLASS child DEFINITION INHERITING FROM cx_static_check.\n\
             ENDCLASS.\n\
             CLASS child IMPLEMENTATION.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(
            ir.classes[0].parent,
            Some(ClassParent::External("cx_static_check".into()))
        );
    }

    #[test]
    fn registers_internal_and_external_interfaces() {
        let ir = parse_source(
            "INTERFACE if_contract.\n\
               METHODS load IMPORTING value TYPE i.\n\
             ENDINTERFACE.\n\
             CLASS consumer DEFINITION.\n\
               PUBLIC SECTION.\n\
                 INTERFACES if_contract.\n\
                 INTERFACES if_kernel.\n\
             ENDCLASS.\n\
             CLASS consumer IMPLEMENTATION.\n\
               METHOD if_contract~load.\n\
                 WRITE value.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(
            ir.classes[0].interfaces,
            vec![
                InterfaceRef::Internal("if_contract".into()),
                InterfaceRef::External("if_kernel".into()),
            ]
        );
        assert_eq!(ir.classes[0].methods[0].name, "if_contract~load");
    }

    #[test]
    fn resolves_class_and_interface_types() {
        let ir = parse_source(
            "INTERFACE if_types.\n\
               TYPES ty_id TYPE i.\n\
               TYPES: BEGIN OF ty_pair,\n\
                 left TYPE i,\n\
                 right TYPE i,\n\
               END OF ty_pair.\n\
             ENDINTERFACE.\n\
             CLASS consumer DEFINITION.\n\
               PUBLIC SECTION.\n\
                 TYPES ty_alias TYPE if_types=>ty_id.\n\
                 DATA number TYPE if_types=>ty_id.\n\
                 METHODS get IMPORTING value TYPE ty_alias.\n\
             ENDCLASS.\n\
             CLASS consumer IMPLEMENTATION.\n\
               METHOD get.\n\
                 number = value.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        let class_struct = ir.classes[0].struct_idx;
        assert_eq!(ir.structs[class_struct].fields.len(), 1);
        assert_eq!(ir.structs[class_struct].fields[0].0, "number");
        assert!(ir
            .structs
            .iter()
            .any(|structure| structure.name == "if_types=>ty_pair"));
        assert_eq!(ir.classes[0].methods[0].params[0].name, "value");
    }

    #[test]
    fn resolves_like_class_attribute_in_local_structure() {
        let ir = parse_source(
            "CLASS holder DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA text TYPE string.\n\
               PRIVATE SECTION.\n\
                 TYPES: BEGIN OF state,\n\
                   copy LIKE text,\n\
                 END OF state.\n\
             ENDCLASS.\n\
             CLASS holder IMPLEMENTATION.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert!(ir.structs.iter().any(|structure| {
            structure.name == "holder=>state"
                && structure
                    .fields
                    .iter()
                    .any(|(name, ty)| name == "copy" && matches!(ty, crate::lower::Ty::Str))
        }));
    }

    #[test]
    fn registers_scalar_and_structured_constants() {
        let ir = parse_source(
            "CLASS settings DEFINITION.\n\
               PUBLIC SECTION.\n\
                 CONSTANTS limit TYPE i VALUE 4.\n\
                 CONSTANTS: BEGIN OF message,\n\
                   id TYPE string VALUE '42',\n\
                   text TYPE string VALUE 'answer',\n\
                 END OF message.\n\
             ENDCLASS.\n\
             CLASS settings IMPLEMENTATION.\n\
             ENDCLASS.\n\
             WRITE settings=>limit.\n\
             WRITE settings=>message-text.",
        )
        .unwrap();

        assert_eq!(ir.constants["settings=>limit"], crate::ast::Expr::Int(4));
        assert_eq!(
            ir.constants["settings=>message-text"],
            crate::ast::Expr::Lit("answer".into())
        );
    }

    #[test]
    fn ignores_escaped_parameter_names() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run IMPORTING !VALUE TYPE i.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD run.\n\
                 WRITE value.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(ir.classes[0].methods[0].params[0].name, "value");
    }

    #[test]
    fn parses_is_initial_and_is_not_initial() {
        let ir = parse_source(
            "DATA value TYPE i.\n\
             IF value IS INITIAL.\n\
               value = 1.\n\
             ENDIF.\n\
             IF value IS NOT INITIAL.\n\
               value = 2.\n\
             ENDIF.",
        )
        .unwrap();

        let ifs = ir
            .stmts
            .iter()
            .filter(|s| matches!(s, crate::lower::Stmt::If { .. }))
            .count();
        assert_eq!(ifs, 2);
    }

    #[test]
    fn accepts_exporting_table_parameter_as_table_type() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS load EXPORTING et TYPE TABLE OF i.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD load.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        let param = &ir.classes[0].methods[0].params[0];
        assert_eq!(param.name, "et");
        assert!(matches!(param.ty, Ty::Table(Elem::Int)), "{param:?}");
    }

    #[test]
    fn accepts_importing_table_parameter_as_table_type() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run IMPORTING it TYPE STANDARD TABLE OF i WITH DEFAULT KEY.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        let param = &ir.classes[0].methods[0].params[0];
        assert_eq!(param.name, "it");
        assert!(matches!(param.ty, Ty::Table(Elem::Int)), "{param:?}");
    }

    #[test]
    fn accepts_table_form_parameter_as_table_type() {
        let ir = parse_source(
            "FORM show USING it TYPE TABLE OF i.\n\
             ENDFORM.",
        )
        .unwrap();

        let param = &ir.forms[0].params[0];
        assert_eq!(param.name, "it");
        assert!(matches!(param.ty, Ty::Table(Elem::Int)), "{param:?}");
    }

    #[test]
    fn accepts_table_return_value_as_table_type() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS load RETURNING VALUE(rt) TYPE TABLE OF i.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD load.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        let ret = ir.classes[0].methods[0].ret.as_ref().unwrap();
        assert_eq!(ret.name, "rt");
        assert_eq!(ret.ty, Ty::Table(Elem::Int));
    }

    #[test]
    fn system_field_type_is_the_same_for_parameter_and_declaration() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS check IMPORTING iv TYPE sy-ucomm.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD check.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             DATA ok_code TYPE sy-ucomm.",
        )
        .unwrap();

        assert_eq!(
            ir.classes[0].methods[0].params[0].ty,
            crate::lower::Ty::Char(crate::dynpro::UCOMM_LENGTH, crate::lower::CharKind::C)
        );
        assert!(ir.stmts.iter().any(|s| matches!(
            s,
            crate::lower::Stmt::Data { name, ty: crate::lower::Ty::Char(70, _), .. }
                if name == "ok_code"
        )));
    }

    #[test]
    fn accepts_like_parameter_as_external_type() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run IMPORTING !TEXTID LIKE if_t100_message=>t100key OPTIONAL.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert!(matches!(
            ir.classes[0].methods[0].params[0].ty,
            crate::lower::Ty::External(_)
        ));
        assert_eq!(
            ir.dependencies,
            vec!["if_t100_message=>t100key".to_string()]
        );
    }

    #[test]
    fn accepts_like_inherited_attribute_as_external_type() {
        let ir = parse_source(
            "CLASS child DEFINITION INHERITING FROM cx_root.\n\
               PUBLIC SECTION.\n\
                 METHODS constructor IMPORTING previous LIKE previous OPTIONAL.\n\
             ENDCLASS.\n\
             CLASS child IMPLEMENTATION.\n\
               METHOD constructor.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        // previous ist Attribut der externen Oberklasse, nicht der Klasse selbst
        assert_eq!(ir.dependencies, vec!["cx_root=>previous".to_string()]);
    }

    #[test]
    fn rejects_unqualified_like_without_external_parent() {
        let errors = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run IMPORTING value LIKE unknown_thing.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .err()
        .expect("Error expected");

        assert!(errors
            .iter()
            .any(|e| e.message.contains("LIKE unknown_thing")));
    }

    #[test]
    fn lowers_static_class_data_and_method() {
        let ir = parse_source(
            "CLASS counter DEFINITION.\n\
               PUBLIC SECTION.\n\
                 CLASS-DATA value TYPE i.\n\
                 CLASS-METHODS add IMPORTING amount TYPE i.\n\
             ENDCLASS.\n\
             CLASS counter IMPLEMENTATION.\n\
               METHOD add.\n\
                 counter=>value = counter=>value + amount.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(ir.classes[0].static_fields[0].0, "value");
        assert!(ir.classes[0].methods[0].is_static);
    }

    #[test]
    fn includes_interface_attributes_in_class_layout() {
        let ir = parse_source(
            "INTERFACE if_contract.\n\
               DATA value TYPE i.\n\
             ENDINTERFACE.\n\
             CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 INTERFACES if_contract.\n\
                 METHODS set_value.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD set_value.\n\
                 if_contract~value = 3.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert!(ir.structs[ir.classes[0].struct_idx]
            .fields
            .iter()
            .any(|(name, _)| name == "if_contract~value"));
    }

    #[test]
    fn lowers_constructor_arguments() {
        let ir = parse_source(
            "CLASS item DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS constructor IMPORTING value TYPE i.\n\
             ENDCLASS.\n\
             CLASS item IMPLEMENTATION.\n\
               METHOD constructor.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             DATA object TYPE REF TO item.\n\
             CREATE OBJECT object EXPORTING value = 4.",
        )
        .unwrap();

        assert!(ir.stmts.iter().any(|statement| matches!(
            statement,
            crate::lower::Stmt::Create { name, args, .. }
                if name == "object" && args.len() == 1
        )));
    }

    #[test]
    fn interface_methods_are_qualified_and_sorted_with_sub_interfaces() {
        let ir = parse_source(
            "INTERFACE if_base.\n\
               METHODS zeta.\n\
               METHODS alpha.\n\
             ENDINTERFACE.\n\
             INTERFACE if_top.\n\
               INTERFACES if_base.\n\
               METHODS mid.\n\
             ENDINTERFACE.",
        )
        .unwrap();

        let names = |i: usize| -> Vec<String> {
            ir.interfaces[i]
                .methods
                .iter()
                .map(|m| m.name.clone())
                .collect()
        };
        assert_eq!(ir.interfaces[0].name, "if_base");
        assert_eq!(names(0), ["if_base~alpha", "if_base~zeta"]);
        assert_eq!(ir.interfaces[1].name, "if_top");
        assert_eq!(names(1), ["if_base~alpha", "if_base~zeta", "if_top~mid"]);
        assert_eq!(ir.interfaces[1].parents, vec![0]);
    }

    #[test]
    fn lowers_create_with_type_clause_and_arguments() {
        let ir = parse_source(
            "CLASS item DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS constructor IMPORTING value TYPE i.\n\
             ENDCLASS.\n\
             CLASS item IMPLEMENTATION.\n\
               METHOD constructor.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             DATA object TYPE REF TO item.\n\
             CREATE OBJECT object TYPE Item EXPORTING value = 4.\n\
             CREATE OBJECT object.",
        )
        .unwrap();

        let creates: Vec<(Option<String>, usize)> = ir
            .stmts
            .iter()
            .filter_map(|statement| match statement {
                crate::lower::Stmt::Create { class, args, .. } => Some((class.clone(), args.len())),
                _ => None,
            })
            .collect();
        assert_eq!(creates, vec![(Some("item".to_string()), 1), (None, 0)]);
    }

    #[test]
    fn lowers_try_catch_raise() {
        let ir = parse_source(
            "CLASS failure DEFINITION INHERITING FROM cx_static_check.\n\
             ENDCLASS.\n\
             CLASS failure IMPLEMENTATION.\n\
             ENDCLASS.\n\
             DATA exception TYPE REF TO failure.\n\
             TRY.\n\
               CREATE OBJECT exception.\n\
               RAISE EXCEPTION exception.\n\
             CATCH cx_static_check INTO exception.\n\
               WRITE 'caught'.\n\
             CLEANUP.\n\
               WRITE 'cleanup'.\n\
             ENDTRY.",
        )
        .unwrap();

        assert!(ir.stmts.iter().any(|statement| matches!(
            statement,
            crate::lower::Stmt::Try { catches, cleanup, .. }
                if catches.len() == 1 && cleanup.len() == 1
        )));
    }

    #[test]
    fn lowers_assign_component_of_known_structure() {
        let ir = parse_source(
            "TYPES: BEGIN OF state,\n\
               value TYPE i,\n\
             END OF state.\n\
             DATA record TYPE state.\n\
             FIELD-SYMBOLS <value> TYPE i.\n\
             ASSIGN COMPONENT 'VALUE' OF STRUCTURE record TO <value>.",
        )
        .unwrap();

        assert!(ir.stmts.iter().any(|statement| matches!(
            statement,
            crate::lower::Stmt::AssignComponent { component, structure, .. }
                if component == "value" && structure == "record"
        )));
    }

    #[test]
    fn parses_is_assigned() {
        let ir = parse_source(
            "TYPES: BEGIN OF state, value TYPE i, END OF state.\n\
             DATA record TYPE state.\n\
             FIELD-SYMBOLS <value> TYPE i.\n\
             ASSIGN COMPONENT 'VALUE' OF STRUCTURE record TO <value>.\n\
             IF <value> IS ASSIGNED.\n\
               <value> = 1.\n\
             ENDIF.",
        )
        .unwrap();

        assert!(ir
            .stmts
            .iter()
            .any(|s| matches!(s, crate::lower::Stmt::If { .. })));
        assert!(ir
            .stmts
            .iter()
            .any(|s| matches!(s, crate::lower::Stmt::AssignComponent { .. })));
    }

    #[test]
    fn parses_string_templates() {
        let ir = parse_source(
            "DATA count TYPE i.\n\
             count = 42.\n\
             DATA text TYPE string.\n\
             text = |There are { count } items.|.",
        )
        .unwrap();

        assert!(ir.stmts.iter().any(|statement| matches!(
            statement,
            crate::lower::Stmt::Assign {
                value: crate::ast::Expr::Template(parts),
                ..
            } if parts.len() == 3
        )));
    }

    #[test]
    fn resolves_like_qualified_class_attribute_of_known_type() {
        // progname ist kein Objekt des Exports; ohne Definition wäre es ein Fehler (FR-010)
        let ir = parse_source(
            "TYPES progname TYPE c LENGTH 40.\n\
             CLASS source DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA program TYPE progname.\n\
             ENDCLASS.\n\
             CLASS source IMPLEMENTATION.\n\
             ENDCLASS.\n\
             CLASS consumer DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA copy LIKE source=>program.\n\
             ENDCLASS.\n\
             CLASS consumer IMPLEMENTATION.\n\
             ENDCLASS.",
        )
        .unwrap();

        // Der Typ ist bekannt, daher bleibt keine externe Abhängigkeit übrig
        assert!(ir.dependencies.is_empty());
    }

    #[test]
    fn rejects_unknown_interface_reference() {
        // Ein Kundeninterface ohne Definition in Quelle oder Export ist ein Fehler (FR-010)
        let errors = parse_source("DATA log TYPE REF TO zif_external_log.").unwrap_err();

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 1);
        assert!(errors[0]
            .message
            .contains("Class 'zif_external_log' not defined"));
    }

    #[test]
    fn rejects_unknown_simple_type_with_line_and_name() {
        let errors = parse_source("WRITE 'x'.\nDATA x TYPE zfoo.").unwrap_err();

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 2);
        assert_eq!(errors[0].message, "Unknown type 'zfoo'");
    }

    #[test]
    fn rejects_unknown_qualified_type() {
        let errors = parse_source("DATA x TYPE zcl_nix=>ty_foo.").unwrap_err();

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 1);
        assert_eq!(errors[0].message, "Type 'zcl_nix=>ty_foo' is not defined");
    }

    #[test]
    fn rejects_unknown_element_type_of_table() {
        let errors =
            parse_source("DATA t TYPE STANDARD TABLE OF zfoo WITH DEFAULT KEY.").unwrap_err();

        assert_eq!(errors[0].message, "Unknown type 'zfoo'");
    }

    #[test]
    fn rejects_unknown_line_of_source() {
        let errors = parse_source("DATA t TYPE LINE OF zfoo.").unwrap_err();

        assert_eq!(errors[0].message, "Unknown type 'zfoo'");
    }

    #[test]
    fn accepts_type_declared_in_source_and_class_type() {
        let ir = parse_source(
            "TYPES zfoo TYPE c LENGTH 3.\n\
             CLASS zcl_known DEFINITION.\n\
               PUBLIC SECTION.\n\
                 TYPES ty_foo TYPE i.\n\
             ENDCLASS.\n\
             CLASS zcl_known IMPLEMENTATION.\n\
             ENDCLASS.\n\
             DATA x TYPE zfoo.\n\
             DATA y TYPE zcl_known=>ty_foo.",
        )
        .unwrap();

        assert!(ir.dependencies.is_empty());
    }

    #[test]
    fn accepts_builtins_declared_system_fields_and_sap_system_types() {
        let ir = parse_source(
            "DATA a TYPE string.\n\
             DATA b TYPE xstring.\n\
             DATA c TYPE abap_bool.\n\
             DATA e TYPE sy-ucomm.\n\
             DATA f TYPE REF TO cx_root.\n\
             DATA g TYPE cl_abap_char_utilities=>newline.",
        )
        .unwrap();

        // Systemklasse und SAP-Systemtyp bleiben extern; Builtins und deklarierte Systemfelder sind bekannt
        assert_eq!(
            ir.dependencies,
            vec![
                "cx_root".to_string(),
                "cl_abap_char_utilities=>newline".to_string(),
            ]
        );
    }

    #[test]
    fn system_field_that_syst_does_not_declare_is_an_error() {
        let errors =
            parse_source("DATA d TYPE sy-zzfeld.\n").expect_err("sy-zzfeld is not in SYST");
        assert!(
            errors
                .iter()
                .any(|e| e.message == "Field 'sy-zzfeld' is not declared"),
            "{errors:?}"
        );
    }

    #[test]
    fn sy_datum_and_sy_uzeit_are_declared_in_syst() {
        let src = "REPORT zt.\nDATA d TYPE sy-datum.\nDATA t TYPE sy-uzeit.\nSTART-OF-SELECTION.\n  d = sy-datum.\n  t = sy-uzeit.\n";
        assert!(parse_source(src).is_ok());
    }

    #[test]
    fn allows_structured_class_attributes() {
        let ir = parse_source(
            "TYPES: BEGIN OF state, value TYPE i, END OF state.\n\
             CLASS holder DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA current TYPE state.\n\
             ENDCLASS.\n\
             CLASS holder IMPLEMENTATION.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert!(matches!(
            ir.structs[ir.classes[0].struct_idx].fields[0].1,
            crate::lower::Ty::Struct(_)
        ));
    }

    #[test]
    fn ignores_redefinition_modifier_in_method_signature() {
        let ir = parse_source(
            "CLASS base DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run.\n\
             ENDCLASS.\n\
             CLASS base IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             CLASS child DEFINITION INHERITING FROM base.\n\
               PUBLIC SECTION.\n\
                 METHODS run REDEFINITION.\n\
             ENDCLASS.\n\
             CLASS child IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert_eq!(ir.classes[1].methods[0].name, "run");
    }

    #[test]
    fn lowers_unqualified_instance_method_call() {
        let ir = parse_source(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run.\n\
                 METHODS helper.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD run.\n\
                 helper( ).\n\
               ENDMETHOD.\n\
               METHOD helper.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();

        assert!(matches!(
            ir.classes[0].methods[0].body[0],
            crate::lower::Stmt::MethodCall { ref recv, ref method, .. }
                if recv == "me" && method == "helper"
        ));
    }

    #[test]
    fn lowers_field_symbol_like_line_of_table() {
        let ir = parse_source(
            "TYPES: BEGIN OF row, value TYPE i, END OF row.\n\
             DATA rows TYPE TABLE OF row.\n\
             FIELD-SYMBOLS <row> LIKE LINE OF rows.",
        )
        .unwrap();

        assert!(ir.stmts.iter().any(|statement| matches!(
            statement,
            crate::lower::Stmt::FieldSymbol {
                ty: crate::lower::Ty::Struct(_),
                ..
            }
        )));
    }

    #[test]
    fn lowers_read_table_assigning_index() {
        let ir = parse_source(
            "TYPES: BEGIN OF row, value TYPE i, END OF row.\n\
             DATA rows TYPE TABLE OF row.\n\
             FIELD-SYMBOLS <row> LIKE LINE OF rows.\n\
             READ TABLE rows ASSIGNING <row> INDEX 1.",
        )
        .unwrap();

        match ir.stmts.last() {
            Some(crate::lower::Stmt::ReadTable {
                table,
                target,
                index,
                ..
            }) => {
                assert_eq!(table, "rows");
                assert_eq!(target, "<row>");
                assert_eq!(*index, crate::ast::Expr::Int(1));
            }
            other => panic!("ReadTable expected, got: {other:?}"),
        }
    }

    /// FR-021: `CALL FUNCTION` ohne Baustein im Quelltext ist ein Übersetzungsfehler (vorher Laufzeit-Exit 78).
    /// Der Test verwendet dieselbe Form wie zuvor, jetzt mit passender Definition.
    #[test]
    fn call_function_of_docu_get_needs_a_definition_in_the_sources() {
        let errors = parse_source("CALL FUNCTION 'DOCU_GET' EXPORTING id = 'NA'.")
            .expect_err("missing function module is a translation error");
        assert!(
            errors.iter().any(|e| e
                .message
                .contains("Function module 'docu_get' is not defined")),
            "{errors:?}"
        );
        // Der Baustein gehört zu einer Funktionsgruppe (FR-024); ohne Gruppe wäre er ein Fehler
        let mut prog = parse_l1("CALL FUNCTION 'DOCU_GET' EXPORTING id = 'NA'.\n");
        prog.function_groups = vec![FunctionGroup {
            name: "zdocu".into(),
            top: Vec::new(),
            functions: parse_l1("FUNCTION docu_get IMPORTING id TYPE c.\nENDFUNCTION.\n").items,
            ..FunctionGroup::default()
        }];
        let ir = lower_program(&prog).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(matches!(
            ir.stmts[0],
            crate::lower::Stmt::CallFunction { ref name, .. } if name == "docu_get"
        ));
    }

    #[test]
    fn include_if_found_without_file_is_not_an_error() {
        assert!(parse_source(
            "REPORT zt.
INCLUDE zinc IF FOUND.
"
        )
        .is_ok());
    }

    #[test]
    fn include_without_if_found_without_file_is_an_error() {
        assert!(parse_source(
            "REPORT zt.
INCLUDE zinc.
"
        )
        .is_err());
    }

    #[test]
    fn like_inherited_through_internal_parent_resolves_to_external_root() {
        let ir = parse_source(
            "CLASS base DEFINITION INHERITING FROM cx_root.
             ENDCLASS.
             CLASS base IMPLEMENTATION.
             ENDCLASS.
             CLASS child DEFINITION INHERITING FROM base.
               PUBLIC SECTION.
                 METHODS constructor IMPORTING previous LIKE previous OPTIONAL.
             ENDCLASS.
             CLASS child IMPLEMENTATION.
               METHOD constructor.
               ENDMETHOD.
             ENDCLASS.",
        )
        .expect("LIKE on inherited attribute must be resolvable");
        assert_eq!(ir.dependencies, vec!["cx_root=>previous".to_string()]);
    }

    #[test]
    fn like_resolves_class_attribute_and_its_component_in_method() {
        parse_source(
            "TYPES: BEGIN OF state, value TYPE i, END OF state.
             CLASS holder DEFINITION.
               PUBLIC SECTION.
                 DATA current TYPE state.
                 METHODS run.
             ENDCLASS.
             CLASS holder IMPLEMENTATION.
               METHOD run.
                 DATA copy LIKE current-value.
                 DATA whole LIKE current.
               ENDMETHOD.
             ENDCLASS.",
        )
        .expect("LIKE on attribute and component of own class must be resolvable");
    }

    #[test]
    fn include_type_in_structure_contributes_fields() {
        let ir = parse_source(
            "TYPES: BEGIN OF base, obj_name TYPE c LENGTH 30, END OF base.
             TYPES: BEGIN OF item.
               INCLUDE TYPE base.
             TYPES: inactive TYPE c LENGTH 1, END OF item.
             DATA ls TYPE item.
             DATA name LIKE ls-obj_name.",
        )
        .expect("Fields from INCLUDE TYPE must be known");
        assert!(ir
            .structs
            .iter()
            .any(|st| st.name == "item" && st.fields.iter().any(|(f, _)| f == "obj_name")));
    }

    #[test]
    fn field_named_include_is_not_an_include_statement() {
        assert!(parse_source(
            "TYPES: BEGIN OF s,
               program TYPE c LENGTH 10,
               include TYPE c LENGTH 10,
             END OF s.
",
        )
        .is_ok());
    }

    #[test]
    fn like_resolves_field_symbol_type() {
        parse_source(
            "DATA values TYPE TABLE OF i.
             FIELD-SYMBOLS <value> TYPE i.
             DATA copy LIKE <value>.
             LOOP AT values ASSIGNING <value>.
             ENDLOOP.",
        )
        .expect("LIKE on field symbol must be resolvable");
    }

    /// DDIC mit einem Datenelement, dessen Domäne die Routine ALPHA hat (synthetisch, FR-005).
    fn alpha_ddic(routine: &str) -> crate::ddic::Ddic {
        crate::ddic::Ddic {
            structs: Vec::new(),
            keys: Vec::new(),
            elements: vec![("zkonv_nr".into(), crate::ddic::DdicType::Char(18))],
            conversions: vec![("zkonv_nr".into(), routine.into())],
            table_types: Vec::new(),
            skipped: Vec::new(),
            functions: Vec::new(),
        }
    }

    #[test]
    fn write_of_variable_typed_by_domain_with_routine_carries_the_routine() {
        let src = "REPORT zt.\nDATA lv TYPE zkonv_nr.\nSTART-OF-SELECTION.\n  WRITE lv.\n";
        let ir = super::parse_source_with(src, &alpha_ddic("ALPHA")).expect("ALPHA translates");
        assert!(format!("{:?}", ir.stmts).contains("conversion: Some(Builtin(Alpha))"));
    }

    #[test]
    fn write_of_variable_without_domain_routine_has_no_conversion() {
        let src = "REPORT zt.\nDATA lv TYPE c LENGTH 18.\nSTART-OF-SELECTION.\n  WRITE lv.\n";
        let ir =
            super::parse_source_with(src, &alpha_ddic("ALPHA")).expect("plain char translates");
        assert!(format!("{:?}", ir.stmts).contains("conversion: None"));
    }

    #[test]
    fn unknown_conversion_routine_of_domain_is_a_translation_error() {
        let src = "REPORT zt.\nDATA lv TYPE zkonv_nr.\n";
        let Err(errors) = super::parse_source_with(src, &alpha_ddic("ZZUNBEKANNT")) else {
            panic!("unknown conversion routine must not translate");
        };
        assert!(
            errors.iter().any(|e| e.to_string().contains(
                "Conversion routine 'ZZUNBEKANNT' of data element 'zkonv_nr' is not supported"
            )),
            "{errors:?}"
        );
    }

    #[test]
    fn datum_domain_routine_gives_dynpro_date_component() {
        let mut ddic = alpha_ddic("DATUM");
        ddic.elements = vec![("zdat_datum".into(), crate::ddic::DdicType::Date)];
        ddic.conversions = vec![("zdat_datum".into(), "DATUM".into())];
        let src = "REPORT zt.\nDATA: BEGIN OF zs,\n  d TYPE zdat_datum,\nEND OF zs.\n";
        let ir = super::parse_source_with(src, &ddic).expect("DATUM translates");
        let idx = ir
            .stmts
            .iter()
            .find_map(|s| match s {
                crate::lower::Stmt::Data {
                    ty: crate::lower::Ty::Struct(i),
                    ..
                } => Some(*i),
                _ => None,
            })
            .expect("struct ZS");
        assert_eq!(
            ir.struct_field_types.get(&idx),
            Some(&vec![FieldType::Date])
        );
    }

    #[test]
    fn alpha_domain_routine_gives_dynpro_char_component_with_conversion() {
        let src = "REPORT zt.\nDATA: BEGIN OF zs,\n  nr TYPE zkonv_nr,\nEND OF zs.\n";
        let ir = super::parse_source_with(src, &alpha_ddic("ALPHA")).expect("ALPHA translates");
        let idx = ir
            .stmts
            .iter()
            .find_map(|s| match s {
                crate::lower::Stmt::Data {
                    ty: crate::lower::Ty::Struct(i),
                    ..
                } => Some(*i),
                _ => None,
            })
            .expect("struct ZS");
        assert_eq!(
            ir.struct_field_types.get(&idx),
            Some(&vec![FieldType::Char(18)])
        );
        assert_eq!(
            ir.struct_field_conversions.get(&idx),
            Some(&vec![Some(abap_rt::output::Conversion::Alpha)])
        );
    }

    #[test]
    fn append_to_object_attribute_has_attribute_target() {
        let ir = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA mt TYPE TABLE OF i.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
             ENDCLASS.\n\
             DATA o TYPE REF TO lcl.\n\
             DATA lv TYPE i.\n\
             START-OF-SELECTION.\n\
               APPEND lv TO o->mt.",
        )
        .unwrap();

        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::Append { table: Target::Attr { obj, attr }, .. } if obj == "o" && attr == "mt"
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn append_with_object_attribute_as_value_keeps_local_table_target() {
        let ir = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA mv TYPE i.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
             ENDCLASS.\n\
             DATA o TYPE REF TO lcl.\n\
             DATA lt TYPE TABLE OF i.\n\
             START-OF-SELECTION.\n\
               APPEND o->mv TO lt.",
        )
        .unwrap();

        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::Append { table: Target::Var(name), .. } if name == "lt"
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn append_initial_line_to_object_attribute_is_a_translation_error() {
        let Err(errors) = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA mt TYPE TABLE OF i.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
             ENDCLASS.\n\
             DATA o TYPE REF TO lcl.\n\
             START-OF-SELECTION.\n\
               APPEND INITIAL LINE TO o->mt.",
        ) else {
            panic!("APPEND INITIAL LINE to an object attribute must not translate");
        };
        assert!(
            errors.iter().any(|e| e
                .to_string()
                .contains("APPEND INITIAL LINE to an object attribute is not supported yet")),
            "{errors:?}"
        );
    }

    #[test]
    fn append_initial_line_to_local_table_has_no_value() {
        let ir = parse_source(
            "REPORT zt.\n\
             DATA t TYPE TABLE OF i.\n\
             START-OF-SELECTION.\n\
               APPEND INITIAL LINE TO t.",
        )
        .unwrap();

        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::Append { table: Target::Var(name), value: None, .. } if name == "t"
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn append_initial_line_with_extra_tokens_is_a_translation_error() {
        let Err(errors) = parse_source(
            "REPORT zt.\n\
             DATA t TYPE TABLE OF i.\n\
             START-OF-SELECTION.\n\
               APPEND INITIAL LINE TO t extra.",
        ) else {
            panic!("APPEND INITIAL LINE with extra tokens must not translate");
        };
        assert!(
            errors.iter().any(|e| e
                .to_string()
                .contains("APPEND INITIAL LINE expects 'APPEND INITIAL LINE TO table.'")),
            "{errors:?}"
        );
    }

    #[test]
    fn self_attribute_by_value_without_ref_to_is_a_translation_error() {
        let Err(errors) = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 DATA me_value TYPE lcl.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
             ENDCLASS.",
        ) else {
            panic!("a class containing itself by value must not translate");
        };
        assert!(
            errors.iter().any(|e| e
                .to_string()
                .contains("Class 'lcl' cannot contain itself by value")),
            "{errors:?}"
        );
    }

    #[test]
    fn self_parameter_by_value_without_ref_to_is_a_translation_error() {
        let Err(errors) = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run IMPORTING io TYPE lcl.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        ) else {
            panic!("a parameter of the own class by value must not translate");
        };
        assert!(
            errors.iter().any(|e| e
                .to_string()
                .contains("Class 'lcl' cannot contain itself by value")),
            "{errors:?}"
        );
    }

    #[test]
    fn self_reference_with_ref_to_is_allowed() {
        let ir = parse_source(
            "REPORT zt.\n\
             CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 TYPES t TYPE REF TO lcl.\n\
                 DATA next TYPE REF TO lcl.\n\
                 DATA other TYPE lcl=>t.\n\
                 METHODS run IMPORTING io TYPE REF TO lcl.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        );
        assert!(ir.is_ok(), "{:?}", ir.err());
    }

    /// Fehlermeldungen einer Übersetzung als ein Text (FR-028 Tests).
    fn source_errors(src: &str) -> String {
        match parse_source(src) {
            Ok(_) => panic!("translation must fail: {src}"),
            Err(errors) => errors
                .iter()
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    #[test]
    fn form_value_parameters_are_copies_with_their_kind() {
        let ir = parse_source(
            "FORM using_value USING VALUE(x) TYPE i.\nENDFORM.\n\
             FORM changing_value CHANGING VALUE(y) TYPE i.\nENDFORM.\n\
             FORM by_reference USING z TYPE i.\nENDFORM.",
        )
        .unwrap();
        let param = |form: &str| {
            let f = ir.forms.iter().find(|f| f.name == form).expect("form");
            f.params[0].clone()
        };
        let using = param("using_value");
        assert_eq!(
            (using.name.as_str(), using.value, using.changing),
            ("x", true, false)
        );
        let changing = param("changing_value");
        assert_eq!(
            (changing.name.as_str(), changing.value, changing.changing),
            ("y", true, true)
        );
        assert!(
            !param("by_reference").value,
            "a parameter without VALUE stays by reference"
        );
    }

    #[test]
    fn method_export_value_is_a_copy_and_bang_value_is_a_name() {
        let ir = parse_source(
            "CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run EXPORTING VALUE(ev) TYPE i IMPORTING !VALUE TYPE i.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        )
        .unwrap();
        let params = &ir.classes[0].methods[0].params;
        let export = params.iter().find(|p| p.name == "ev").expect("ev");
        assert!(export.value && export.exporting && !export.importing);
        // Namen sind in Kleinschreibung abgelegt (`word`), `!VALUE` ergibt also `value`
        let import = params.iter().find(|p| p.name == "value").expect("!VALUE");
        assert!(
            !import.value && import.importing,
            "`!VALUE TYPE i` is an ordinary parameter"
        );
    }

    #[test]
    fn value_without_parentheses_is_a_translation_error() {
        let message = source_errors("FORM f USING VALUE x TYPE i.\nENDFORM.");
        assert!(
            message.contains("VALUE expects the form VALUE(name) TYPE type"),
            "{message}"
        );
    }

    #[test]
    fn returning_together_with_exporting_is_a_translation_error() {
        let message = source_errors(
            "CLASS lcl DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS run EXPORTING ev TYPE i RETURNING VALUE(r) TYPE i.\n\
             ENDCLASS.\n\
             CLASS lcl IMPLEMENTATION.\n\
               METHOD run.\n\
               ENDMETHOD.\n\
             ENDCLASS.",
        );
        assert!(
            message.contains("RETURNING cannot be combined with EXPORTING or CHANGING"),
            "{message}"
        );
    }

    fn ddic_with(
        elements: Vec<(&str, crate::ddic::DdicType)>,
        structs: Vec<(&str, Vec<(&str, crate::ddic::DdicType)>)>,
    ) -> crate::ddic::Ddic {
        crate::ddic::Ddic {
            structs: structs
                .into_iter()
                .map(|(n, f)| {
                    (
                        n.to_string(),
                        f.into_iter().map(|(c, t)| (c.to_string(), t)).collect(),
                    )
                })
                .collect(),
            keys: Vec::new(),
            elements: elements
                .into_iter()
                .map(|(n, t)| (n.to_string(), t))
                .collect(),
            conversions: Vec::new(),
            table_types: Vec::new(),
            skipped: Vec::new(),
            functions: Vec::new(),
        }
    }

    #[test]
    fn ddic_structure_is_taken_from_the_catalog_when_the_program_uses_it() {
        let ddic = ddic_with(
            Vec::new(),
            vec![("zs", vec![("a", crate::ddic::DdicType::Char(2))])],
        );
        let src = "REPORT zt.\nDATA ls TYPE zs.\nSTART-OF-SELECTION.\n  WRITE ls-a.\n";
        super::parse_source_with(src, &ddic).expect("DDIC structure resolves");
    }

    #[test]
    fn syst_is_a_builtin_type_without_dictionary_entry() {
        let ddic = ddic_with(Vec::new(), Vec::new());
        let src = "REPORT zt.\nDATA ls TYPE syst.\nSTART-OF-SELECTION.\n  WRITE ls-argc.\n";
        super::parse_source_with(src, &ddic).expect("SYST resolves from the builtin source");
    }

    #[test]
    fn table_type_with_itself_as_row_is_an_error_and_does_not_loop() {
        let mut ddic = ddic_with(Vec::new(), Vec::new());
        ddic.table_types = vec![(
            "ztt".to_string(),
            crate::ddic::TableType::Standard { row: "ztt".into() },
        )];
        let src = "REPORT zt.\nDATA lt TYPE ztt.\nSTART-OF-SELECTION.\n  WRITE 'x'.\n";
        let errors = super::parse_source_with(src, &ddic).expect_err("row type is not usable");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("has row type 'ZTT'")),
            "{errors:?}"
        );
    }

    #[test]
    fn unsupported_element_message_is_the_catalog_text_with_the_lowercase_name() {
        let ddic = ddic_with(
            vec![(
                "ze_float",
                crate::ddic::DdicType::Unsupported(
                    "has DDIC type FLTP, which is not supported yet".into(),
                ),
            )],
            Vec::new(),
        );
        let src = "REPORT zt.\nDATA lv TYPE ze_float.\nSTART-OF-SELECTION.\n  WRITE lv.\n";
        let errors = super::parse_source_with(src, &ddic).expect_err("FLTP is refused");
        assert!(
            errors.iter().any(|e| e.message
                == "type 'ze_float' is not supported: has DDIC type FLTP, which is not supported yet"),
            "{errors:?}"
        );
    }

    #[test]
    fn dec_element_keeps_its_digits_and_its_dynpro_length_is_in_bytes() {
        // Stellen 11, Nachkommastellen 2: 6 Bytes für das Dynpro (Laufzeit-ABI), Ty trägt die 11 Stellen.
        let dec = AbapType::Dec {
            digits: 11,
            scale: 2,
        };
        assert_eq!(
            super::lowered_ty(&dec),
            Some(Ty::Packed {
                digits: 11,
                scale: 2
            })
        );
        assert_eq!(
            super::dynpro_of(&dec),
            Some(FieldType::Packed {
                bytes: 6,
                decimals: 2
            })
        );
    }

    #[test]
    fn raw_lowers_to_bytes_without_a_dynpro_type() {
        assert_eq!(super::lowered_ty(&AbapType::Raw(16)), Some(Ty::Bytes(16)));
        assert_eq!(super::dynpro_of(&AbapType::Raw(16)), None);
    }

    #[test]
    fn int1_int2_and_int8_lower_to_their_widths() {
        assert_eq!(
            super::lowered_ty(&AbapType::Int1),
            Some(Ty::IntN(crate::lower::IntWidth::I1))
        );
        assert_eq!(
            super::lowered_ty(&AbapType::Int2),
            Some(Ty::IntN(crate::lower::IntWidth::I2))
        );
        assert_eq!(
            super::lowered_ty(&AbapType::Int8),
            Some(Ty::IntN(crate::lower::IntWidth::I8))
        );
        for ty in [AbapType::Int1, AbapType::Int2, AbapType::Int8] {
            assert_eq!(super::dynpro_of(&ty), None, "{}", ty.describe());
        }
    }

    #[test]
    fn struct_with_string_and_dec_components_still_translates() {
        // Eine Struktur mit STRG bekommt kein Layout in Zeichen, bleibt aber übersetzbar (wie vor dem Katalog).
        let ddic = ddic_with(
            Vec::new(),
            vec![(
                "zs_mix",
                vec![
                    ("txt", crate::ddic::DdicType::Str),
                    (
                        "betr",
                        crate::ddic::DdicType::Packed {
                            bytes: 6,
                            digits: 11,
                            scale: 2,
                        },
                    ),
                ],
            )],
        );
        let src = "REPORT zt.\nDATA ls TYPE zs_mix.\nSTART-OF-SELECTION.\n  WRITE ls-txt.\n";
        super::parse_source_with(src, &ddic).expect("struct with STRING and DEC translates");
    }

    /// Katalog-Layout aus Feldern mit Typ. Breiten und Versätze kommen aus `Layout::from_fields`.
    fn flat(fields: Vec<(&str, AbapType)>) -> crate::types::Layout {
        crate::types::Layout::from_fields(
            fields
                .into_iter()
                .map(|(n, t)| (n.to_string(), t))
                .collect(),
        )
        .expect("flat layout")
    }

    /// DDIC-Tabelle ZFILE mit den Feldern `fields` und dem Schlüssel CARRID.
    fn file_ddic(fields: Vec<(&str, crate::ddic::DdicType)>) -> crate::ddic::Ddic {
        let mut ddic = ddic_with(Vec::new(), vec![("zfile", fields)]);
        ddic.keys = vec![("zfile".into(), vec!["carrid".into()])];
        ddic
    }

    #[test]
    fn file_layout_takes_c_n_d_and_t_fields_from_the_catalog_layout() {
        use abap_sql_ir::CharType;
        let layout = flat(vec![
            ("carrid", AbapType::Char(3)),
            ("connid", AbapType::Num(4)),
            ("fldate", AbapType::Date),
            ("fltime", AbapType::Time),
        ]);
        let keys = vec![(
            "zfile".to_string(),
            vec!["carrid".to_string(), "connid".to_string()],
        )];
        let table = super::table_layout("zfile", &layout, &keys).expect("layout");
        assert_eq!(table.table, "ZFILE");
        let fields: Vec<(&str, u32, CharType, bool)> = table
            .fields
            .iter()
            .map(|f| (f.name.as_str(), f.length, f.kind, f.key))
            .collect();
        assert_eq!(
            fields,
            vec![
                ("carrid", 3, CharType::Char, true),
                ("connid", 4, CharType::Numc, true),
                ("fldate", 8, CharType::Dats, false),
                ("fltime", 6, CharType::Tims, false),
            ]
        );
    }

    #[test]
    fn file_layout_lengths_add_up_to_the_catalog_offsets() {
        let layout = flat(vec![
            ("a", AbapType::Char(2)),
            ("b", AbapType::Num(3)),
            ("c", AbapType::Date),
            ("d", AbapType::Time),
        ]);
        let table = super::table_layout("zoffsets", &layout, &[]).expect("layout");
        // Die Laufzeit rechnet die Versätze kumulativ aus den Längen. Das muss den Versätzen des Katalogs entsprechen.
        let mut start = 0;
        for field in &table.fields {
            let catalog = layout.field(&field.name).expect("catalog field");
            assert_eq!(start, catalog.offset, "offset of {}", field.name);
            let width = field.length as usize;
            assert_eq!(width, catalog.width, "width of {}", field.name);
            start += width;
        }
        assert_eq!(start, layout.width());
        assert_eq!(start, 19);
    }

    #[test]
    fn file_layout_for_int_dec() {
        let with_int = flat(vec![("menge", AbapType::Int4)]);
        let with_dec = flat(vec![(
            "preis",
            AbapType::Dec {
                digits: 9,
                scale: 2,
            },
        )]);
        assert_eq!(
            super::table_layout("zt", &with_int, &[]).unwrap().fields[0].length,
            10
        );
        // Breite soll Anzahl der Ziffern inklusive Vorzeichen sein.
        assert_eq!(
            super::table_layout("zt", &with_dec, &[]).unwrap().fields[0].length,
            10
        );
    }

    #[test]
    fn file_table_with_c_n_d_and_t_gets_its_layout_through_the_translation() {
        use crate::ddic::DdicType;
        let ddic = file_ddic(vec![
            ("carrid", DdicType::Char(3)),
            ("connid", DdicType::Numc(4)),
            ("fldate", DdicType::Date),
            ("fltime", DdicType::Time),
        ]);
        let src = "DATA ls TYPE zfile.\nSTART-OF-SELECTION.\n\
                   SELECT SINGLE * FROM zfile INTO ls WHERE carrid = 'LH'.\n";
        let ir = super::parse_source_with(src, &ddic).expect("translates");
        let layout = ir.sql_requests[0].layout.as_ref().expect("file layout");
        let widths: Vec<(&str, u32)> = layout
            .fields
            .iter()
            .map(|f| (f.name.as_str(), f.length))
            .collect();
        assert_eq!(
            widths,
            vec![("carrid", 3), ("connid", 4), ("fldate", 8), ("fltime", 6)]
        );
        assert!(layout.fields[0].key && !layout.fields[1].key);
    }

    #[test]
    fn file_table_with_string_component_gets_no_layout_through_the_translation() {
        use crate::ddic::DdicType;
        // `SELECT *` in eine Struktur mit STRING lehnt der Übersetzer schon vorher ab. Gelesen wird deshalb nur CARRID.
        let ddic = file_ddic(vec![("carrid", DdicType::Char(3)), ("txt", DdicType::Str)]);
        let src = "DATA lv TYPE c LENGTH 3.\nSTART-OF-SELECTION.\n\
                   SELECT SINGLE carrid FROM zfile INTO lv WHERE carrid = 'LH'.\n";
        let ir = super::parse_source_with(src, &ddic).expect("translates");
        assert!(ir.sql_requests[0].layout.is_none());
    }
}
