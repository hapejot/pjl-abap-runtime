//! LLVM-IR-Erzeugung über inkwell.
//!
//! Aufbau von `main`:
//!   entry  -- Allokation und Initialisierung aller Variablen, endet mit `br body`
//!   body   -- Programmcode
//!   exit   -- `ret 0`
//!
//! Werte: Ganzzahl (`i32`), Zeichenfeld (Zeiger + Länge in Zeichen), String (Handle der Runtime).
//! Interne Tabellen sind Handles auf `RtTable`; Feldsymbole sind Zeiger auf Zeilen oder Felder.

mod arith;
mod create_data;
mod data;
mod decl;
mod emit;
mod expr;
mod function;
mod iface;
mod layout;
mod packed;
mod routines;
mod screen;
mod sql;
mod stmt;

use std::collections::HashMap;
use std::fmt::Display;

use crate::dynpro::{Phase, UCOMM_LENGTH};

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::types::{ArrayType, BasicMetadataTypeEnum, IntType, PointerType};
use inkwell::values::{
    ArrayValue, BasicMetadataValueEnum, BasicValueEnum, FunctionValue, GlobalValue, IntValue,
    PointerValue,
};
use inkwell::{AddressSpace, IntPredicate};
use tracing::trace;

use crate::ast::{err, BinOp, CmpOp, CompileError, Cond, Expr, NamedArg};
use crate::lower::{
    packed_bytes, Arg, CatchClause, CharKind, Elem, Form, IntWidth, Ir, LoopFilter, LoopTarget,
    Stmt, Target, Ty,
};

type CResult<T> = Result<T, CompileError>;

/// Fehler aus LLVM (Builder) in einen Übersetzungsfehler umwandeln.
fn llvm<T, E: Display>(r: Result<T, E>) -> CResult<T> {
    r.map_err(|e| CompileError {
        line: 0,
        message: format!("LLVM error: {e}"),
    })
}

/// Layout einer Struktur: gepackte LLVM-Struktur mit den Komponenten in Reihenfolge.
#[derive(Clone)]
struct Layout<'ctx> {
    st: inkwell::types::StructType<'ctx>,
    fields: Vec<(String, Ty)>,
}

/// Methode einer Klasse: LLVM-Funktion und (Typ, CHANGING) je Parameter.
#[derive(Clone)]
struct MethodInfo<'ctx> {
    name: String,
    is_static: bool,
    f: FunctionValue<'ctx>,
    /// Formalparametername je Position
    pnames: Vec<String>,
    params: Vec<(Ty, bool)>,
    /// Rückgabetyp (RETURNING); der Rückgabewert wird über einen zusätzlichen Zeiger übergeben
    ret: Option<Ty>,
    /// Klassenindex, in dem die Methode definiert ist (bei geerbten Methoden die Oberklasse)
    owner: usize,
    /// Grund, warum die Methode einer globalen Klasse nicht übersetzt werden kann (FR-008 Stufe 2)
    unsupported: Option<String>,
}

/// Klasse zur Laufzeit: Attribut-Layout und Methoden.
#[derive(Clone)]
struct ClassInfo<'ctx> {
    name: String,
    struct_idx: usize,
    parent: Option<usize>,
    external_parent: Option<String>,
    methods: Vec<MethodInfo<'ctx>>,
    aliases: HashMap<String, String>,
    /// Sichtbarkeit der eigenen Instanzattribute (kleingeschrieben); fehlende Einträge sind öffentlich
    attr_visibility: Vec<(String, crate::inspect::abap::Visibility)>,
    is_abstract: bool,
    /// Indizes aller Interfaces, die die Klasse implementiert (auch geerbt und über Unter-Interfaces)
    implements: Vec<usize>,
    /// Globale Klasse aus dem Paket (FR-008): ihre Methoden werden nur erzeugt, wenn ein Aufruf sie erreicht
    global: bool,
    /// Namen der statischen Attribute (`klasse=>name`), für Funktionsgruppen (FR-024) und CLASS-DATA
    static_fields: Vec<String>,
}

/// Speicherlänge eines Datums `d` in Zeichen (FR-011).
const DATE_LEN: usize = 8;
/// Initialwert eines Datums `d` (FR-011).
const DATE_INITIAL: &str = "00000000";

/// Ausgewerteter Ausdruck.
#[derive(Clone, Copy)]
enum Val<'ctx> {
    /// Objektreferenz: Zeiger auf das Objekt und Klassenindex
    Ref(PointerValue<'ctx>, usize),
    /// Interface-Referenz: Zeiger auf das Objekt und Index des Interface
    Iface(PointerValue<'ctx>, usize),
    Table(PointerValue<'ctx>),
    /// Struktur: Zeiger auf den Speicher und Index des Strukturtyps
    Mem(PointerValue<'ctx>, usize),
    /// Ganzzahl. Die Rechnung läuft immer in i64 (Festlegung: Zwischenergebnisse dürfen 64 Bit breit sein);
    /// die Bereichsprüfung beim Speichern bestimmt die Breite des Ziels.
    Int(IntValue<'ctx>),
    /// Gepackte Zahl: Handle auf einen Laufzeitwert `Dec`
    Dec(PointerValue<'ctx>),
    /// Zeiger auf Zeichen und deren Länge
    Chars(PointerValue<'ctx>, usize),
    /// Handle auf einen Runtime-String
    Str(PointerValue<'ctx>),
    /// Bytefeld (FR-014): Zeiger auf die Bytes und Länge in Bytes
    Bytes(PointerValue<'ctx>, usize),
    /// Handle auf einen `xstring` (FR-014)
    XStr(PointerValue<'ctx>),
}

/// Speicherort eines Schreibziels.
#[derive(Clone, Copy)]
enum Dest<'ctx> {
    /// Objektreferenz-Speicherplatz und Klassenindex
    Ref(PointerValue<'ctx>, usize),
    /// Interface-Referenz-Speicherplatz und Index des Interface
    Iface(PointerValue<'ctx>, usize),
    Mem(PointerValue<'ctx>, usize),
    Int(PointerValue<'ctx>),
    /// INT1, INT2 oder INT8: Speicherplatz und Format (Breite im Speicher, Bereichsprüfung beim Schreiben)
    IntN(PointerValue<'ctx>, IntWidth),
    /// Gepackte Zahl: Speicherplatz, Bytezahl, Nachkommastellen
    Packed(PointerValue<'ctx>, usize, usize),
    /// Zeichenfeld fester Länge mit Zeichenart (`n` braucht bei Zahlen eine eigene Regel)
    Chars(PointerValue<'ctx>, usize, CharKind),
    /// Datum `d` (8 Zeichen): Zuweisung wie Zeichen, danach Regel für Leerzeichen (FR-011)
    Date(PointerValue<'ctx>),
    /// Slot, der das String-Handle hält
    Str(PointerValue<'ctx>),
    /// Bytefeld fester Länge (FR-014): Speicherplatz und Länge in Bytes
    Bytes(PointerValue<'ctx>, usize),
    /// Slot, der das `xstring`-Handle hält (FR-014)
    XStr(PointerValue<'ctx>),
}

/// Signatur einer FORM: LLVM-Funktion und (Typ, CHANGING) je Parameter.
#[derive(Clone)]
struct FormSig<'ctx> {
    f: FunctionValue<'ctx>,
    params: Vec<(Ty, bool)>,
}

/// Signatur eines Funktionsbausteins (FR-021): LLVM-Funktion, Kopf und Ausnahmen in Deklarationsreihenfolge.
/// Die Funktion nimmt je Parameter einen Zeiger und zuletzt einen Zeiger auf den Ausnahmecode (i32, 0 = keine).
#[derive(Clone)]
struct FunctionSig<'ctx> {
    f: FunctionValue<'ctx>,
    params: Vec<crate::lower::FuncParam>,
    exceptions: Vec<String>,
}

/// Laufzeitteile eines Bausteins für `CALL FUNCTION lv_name` (FR-025): Wrapper, Formaltabelle, Ausnahmeliste.
#[derive(Clone, Copy)]
struct DynEntry<'ctx> {
    wrapper: FunctionValue<'ctx>,
    formals: GlobalValue<'ctx>,
    exceptions: GlobalValue<'ctx>,
}

#[derive(Clone)]
struct Var<'ctx> {
    /// Speicherplatz der Variablen; bei Feldsymbolen der Zeiger auf das Ziel
    slot: PointerValue<'ctx>,
    ty: Ty,
    fs: bool,
    /// Typ-Tag (Zeiger auf den Typdeskriptor); nur bei Feldsymbolen
    tag: Option<PointerValue<'ctx>>,
}

/// Sprungziele einer Schleife: EXIT springt nach `exit`, CHECK nach `next`.
#[derive(Clone, Copy)]
struct LoopCtx<'ctx> {
    exit: BasicBlock<'ctx>,
    next: BasicBlock<'ctx>,
    /// Speicherplatz des Cursor-Handles bei `SELECT ... ENDSELECT`; beim Verlassen ohne `exit` zu schließen
    cursor: Option<PointerValue<'ctx>>,
}

/// Deklarierte Runtime-Funktionen.
struct Rt<'ctx> {
    write_int: FunctionValue<'ctx>,
    dec_unpack: FunctionValue<'ctx>,
    dec_pack: FunctionValue<'ctx>,
    dec_from_int: FunctionValue<'ctx>,
    dec_add: FunctionValue<'ctx>,
    dec_sub: FunctionValue<'ctx>,
    dec_mul: FunctionValue<'ctx>,
    dec_div: FunctionValue<'ctx>,
    dec_mod: FunctionValue<'ctx>,
    dec_mark: FunctionValue<'ctx>,
    arith_error: FunctionValue<'ctx>,
    dec_release: FunctionValue<'ctx>,
    dec_neg: FunctionValue<'ctx>,
    dec_cmp: FunctionValue<'ctx>,
    dec_to_int: FunctionValue<'ctx>,
    dec_write: FunctionValue<'ctx>,
    /// WRITE eines zeichenartigen Werts, Konvertierung als Code (`abap_rt::output::Conversion::abi_code`, FR-005/FR-011)
    write_chars: FunctionValue<'ctx>,
    /// Zuweisung an ein Datum: Leerzeichen im Wert ergeben den Initialwert (FR-011)
    date_normalize: FunctionValue<'ctx>,
    /// `IS INITIAL` für ein Datum (FR-011)
    is_initial_date: FunctionValue<'ctx>,
    write_str: FunctionValue<'ctx>,
    newline: FunctionValue<'ctx>,
    newfield: FunctionValue<'ctx>,
    finish: FunctionValue<'ctx>,
    chars_move: FunctionValue<'ctx>,
    int_to_chars: FunctionValue<'ctx>,
    /// i → n: Betrag mit führenden Nullen
    int_to_num: FunctionValue<'ctx>,
    chars_cmp: FunctionValue<'ctx>,
    str_new: FunctionValue<'ctx>,
    str_from_chars: FunctionValue<'ctx>,
    str_to_chars: FunctionValue<'ctx>,
    str_concat: FunctionValue<'ctx>,
    str_cmp: FunctionValue<'ctx>,
    int_to_str: FunctionValue<'ctx>,
    table_new: FunctionValue<'ctx>,
    table_append: FunctionValue<'ctx>,
    table_count: FunctionValue<'ctx>,
    table_row: FunctionValue<'ctx>,
    table_clear: FunctionValue<'ctx>,
    table_assign: FunctionValue<'ctx>,
    table_read_index: FunctionValue<'ctx>,
    table_insert_index: FunctionValue<'ctx>,
    table_modify_index: FunctionValue<'ctx>,
    table_delete_index: FunctionValue<'ctx>,
    fs_unassigned: FunctionValue<'ctx>,
    type_mismatch: FunctionValue<'ctx>,
    obj_new: FunctionValue<'ctx>,
    unbound: FunctionValue<'ctx>,
    exception_raise: FunctionValue<'ctx>,
    exception_pending: FunctionValue<'ctx>,
    exception_class: FunctionValue<'ctx>,
    exception_object: FunctionValue<'ctx>,
    exception_clear: FunctionValue<'ctx>,
    exception_unhandled: FunctionValue<'ctx>,
    /// Registrierung der eingebetteten Typtabelle im Prolog (FR-030, Stufe 3a)
    type_register: FunctionValue<'ctx>,
    /// Dynamisch angelegte Daten (FR-032), siehe `abap_rt::dynamic`
    data_create: FunctionValue<'ctx>,
    data_create_str: FunctionValue<'ctx>,
    dyn_kind: FunctionValue<'ctx>,
    dyn_tag: FunctionValue<'ctx>,
    dyn_matches: FunctionValue<'ctx>,
    dyn_component: FunctionValue<'ctx>,
    dyn_write: FunctionValue<'ctx>,
    dyn_clear: FunctionValue<'ctx>,
    dyn_unsupported: FunctionValue<'ctx>,
    /// Umwandlungsregeln der Laufzeit für Laufzeit-Tags ohne gleichen Typ (FR-032, Stufe 2)
    dyn_to_str: FunctionValue<'ctx>,
    dyn_to_dec: FunctionValue<'ctx>,
    dyn_store_int: FunctionValue<'ctx>,
    dyn_store_dec: FunctionValue<'ctx>,
    dyn_store_chars: FunctionValue<'ctx>,
    dyn_store_str: FunctionValue<'ctx>,
    /// Tabellen aus `CREATE DATA` (FR-032, Stufe 2)
    data_create_table: FunctionValue<'ctx>,
    data_create_table_str: FunctionValue<'ctx>,
    dyn_row_tag: FunctionValue<'ctx>,
    dyn_table_append_initial: FunctionValue<'ctx>,
    /// Programmtypen, `LIKE`, `LENGTH` (FR-032, Stufe 2)
    data_create_shape: FunctionValue<'ctx>,
    data_create_sized: FunctionValue<'ctx>,
    /// Datenreferenzen auf vorhandene Daten und Zugriffsfehler (FR-032, Stufe 2, Teil 4)
    data_wrap: FunctionValue<'ctx>,
    data_wrap_tag: FunctionValue<'ctx>,
    dyn_access_error: FunctionValue<'ctx>,
    dyn_name_eq: FunctionValue<'ctx>,
    str_units: FunctionValue<'ctx>,
    external_call: FunctionValue<'ctx>,
    function_exception_unhandled: FunctionValue<'ctx>,
    /// Dynamischer Funktionsaufruf (FR-025): Argumentprüfung im Wrapper, Suche und Aufruf
    dyn_bind: FunctionValue<'ctx>,
    dyn_call: FunctionValue<'ctx>,
    /// Entfernter Aufruf (FR-023): `abap_rt_rfc_call(dest, dest_len, name, name_len, args, nargs, excs, nexcs) -> SY-SUBRC`
    rfc_call: FunctionValue<'ctx>,
    pattern_match: FunctionValue<'ctx>,
    str_contains: FunctionValue<'ctx>,
    str_contains_any: FunctionValue<'ctx>,
    str_contains_only: FunctionValue<'ctx>,
    str_length: FunctionValue<'ctx>,
    // Bytetypen (FR-014): Bytefelder und xstring
    bytes_move: FunctionValue<'ctx>,
    bytes_cmp: FunctionValue<'ctx>,
    bytes_is_zero: FunctionValue<'ctx>,
    bytes_write: FunctionValue<'ctx>,
    xstr_new: FunctionValue<'ctx>,
    xstr_len: FunctionValue<'ctx>,
    xstr_data: FunctionValue<'ctx>,
    xstr_write: FunctionValue<'ctx>,
    str_slice: FunctionValue<'ctx>,
    screen_sy: FunctionValue<'ctx>,
    /// Anzahl der Kommandozeilenargumente (`SY-ARGC`), `abap_rt_sy_argc() -> i32`
    sy_argc: FunctionValue<'ctx>,
    /// Ein Argument in ein Feld (`SY-ARGn`), `abap_rt_sy_arg(index, ziel, len)`
    sy_arg: FunctionValue<'ctx>,
    /// Systemdatum und Systemuhrzeit (`SY-DATUM`, `SY-UZEIT`), `abap_rt_sy_now(datum, len, uzeit, len)`
    sy_now: FunctionValue<'ctx>,
    screen_begin: FunctionValue<'ctx>,
    screen_text: FunctionValue<'ctx>,
    screen_field: FunctionValue<'ctx>,
    screen_button: FunctionValue<'ctx>,
    screen_frame: FunctionValue<'ctx>,
    screen_module: FunctionValue<'ctx>,
    /// PAI-Feldeintrag (Spec 12a): `abap_rt_screen_pai_field(no, name, len, func, cond, chain)`
    screen_pai_field: FunctionValue<'ctx>,
    /// Kettenmodul (Spec 12a): `abap_rt_screen_pai_chain(no, chain, func, cond)`
    screen_pai_chain: FunctionValue<'ctx>,
    /// Wertehilfe-Eintrag (Spec 12b): `abap_rt_screen_pov_field(no, name, len, func)`
    screen_pov_field: FunctionValue<'ctx>,
    /// Tabellenkontrolle (FR-017): `abap_rt_screen_tc(no, row, col, rows, tab, top, cur, lines, loopc, stepl)`
    screen_tc: FunctionValue<'ctx>,
    /// Spalte der Tabellenkontrolle: `abap_rt_screen_tc_column(no, name, len, header, hlen, width, data, type,
    /// length, decimals, attrs, conversion)`; `data` ist die Adresse der Komponente im Arbeitsbereich
    screen_tc_column: FunctionValue<'ctx>,
    /// PBO-Schleife beginnt: `abap_rt_screen_tc_begin(no) -> sichtbare Zeilen mit Eintrag`
    screen_tc_begin: FunctionValue<'ctx>,
    /// PAI-Schleife beginnt: `abap_rt_screen_tc_pai_begin(no) -> Zeilen der letzten Anzeige`
    screen_tc_pai_begin: FunctionValue<'ctx>,
    /// Schleifenschritt: `abap_rt_screen_tc_step(no, i) -> Tabellenindex (0-basiert)`, setzt SY-STEPL
    screen_tc_step: FunctionValue<'ctx>,
    /// PBO je Zeile nach den Modulen: `abap_rt_screen_tc_show(no, i)`
    screen_tc_show: FunctionValue<'ctx>,
    /// PAI je Zeile vor den Modulen: `abap_rt_screen_tc_read(no, i)`
    screen_tc_read: FunctionValue<'ctx>,
    screen_end: FunctionValue<'ctx>,
    status_begin: FunctionValue<'ctx>,
    status_fkey: FunctionValue<'ctx>,
    status_end: FunctionValue<'ctx>,
    status_exclude: FunctionValue<'ctx>,
    set_cursor: FunctionValue<'ctx>,
    get_cursor: FunctionValue<'ctx>,
    set_titlebar: FunctionValue<'ctx>,
    call_screen: FunctionValue<'ctx>,
    /// `CALL SCREEN n STARTING AT x y ENDING AT x2 y2` (Spec 8.2): `abap_rt_call_screen_modal(no, x, y, x2, y2)`
    call_screen_modal: FunctionValue<'ctx>,
    set_screen: FunctionValue<'ctx>,
    leave_screen: FunctionValue<'ctx>,
    leave_to_screen: FunctionValue<'ctx>,
    leave_program: FunctionValue<'ctx>,
    set_pf_status: FunctionValue<'ctx>,
    message: FunctionValue<'ctx>,
    /// `abap_rt_sql_select(id, ir, len, params, n, target, dbcnt) -> SY-SUBRC`
    sql_select: FunctionValue<'ctx>,
    /// `abap_rt_sql_cursor_open(id, ir, len, params, n) -> Cursor`
    sql_cursor_open: FunctionValue<'ctx>,
    /// `abap_rt_sql_cursor_fetch(cursor, target, dbcnt) -> 1 (Zeile) | 0 (Ende)`
    sql_cursor_fetch: FunctionValue<'ctx>,
    /// `abap_rt_sql_cursor_close(cursor) -> SY-SUBRC`
    sql_cursor_close: FunctionValue<'ctx>,
    /// `abap_rt_sql_execute(id, ir, len, params, n, target, dbcnt) -> SY-SUBRC` (INSERT, UPDATE, DELETE, MODIFY)
    sql_execute: FunctionValue<'ctx>,
    /// `abap_rt_sql_commit() -> 0`: `COMMIT WORK`
    sql_commit: FunctionValue<'ctx>,
    /// `abap_rt_sql_rollback() -> 0`: `ROLLBACK WORK`
    sql_rollback: FunctionValue<'ctx>,
    /// `abap_rt_sql_finish()`: Programmende, rollt offene LUWs zurück
    sql_finish: FunctionValue<'ctx>,
}

pub struct Codegen<'ctx> {
    /// Aktuell festgelegter Typ dynamischer Feldsymbole innerhalb einer spezialisierten Anweisung
    fs_override: HashMap<String, Ty>,
    /// Gelesener Wert eines Feldsymbols mit Laufzeit-Tag ohne gleichen Typ (FR-032, Stufe 2): Innerhalb der Anweisung
    /// liefert `eval` diesen Wert statt eines Speicherzugriffs.
    fs_values: HashMap<String, Val<'ctx>>,
    /// Handle einer Laufzeit-Tabelle in einem Feldsymbol ohne gleichen Typ, für `lines( <fs> )` (FR-032, Stufe 2)
    fs_tables: HashMap<String, PointerValue<'ctx>>,
    /// Namen der externen Typen (`Ir::dependencies`), für `TYPE REF TO data` (FR-032)
    external_names: Vec<String>,
    ctx: &'ctx Context,
    pub module: Module<'ctx>,
    builder: Builder<'ctx>,
    /// Builder für Allokationen; positioniert am Ende von `entry`
    alloca: Builder<'ctx>,
    i32t: IntType<'ctx>,
    i64t: IntType<'ctx>,
    ptrt: PointerType<'ctx>,
    /// Programmvariablen (LLVM-Globals), in Routinen sichtbar
    globals: HashMap<String, Var<'ctx>>,
    /// Lokale Variablen der gerade erzeugten FORM
    vars: HashMap<String, Var<'ctx>>,
    in_form: bool,
    /// Initialisierung von Globals (Strings, Tabellen), vor `body` ausgeführt
    pending_init: Vec<(PointerValue<'ctx>, Ty)>,
    /// Startwerte (`VALUE`, FR-027) der Deklarationen des Rumpfs, der gerade übersetzt wird: Name, Ausdruck, Zeile.
    /// `hoist` füllt die Liste, `emit_pending_values` setzt die Werte am Eintritt in den Rumpf.
    pending_values: Vec<(String, Expr, usize)>,
    forms: HashMap<String, FormSig<'ctx>>,
    /// Funktionsbausteine (Kleinschreibung), FR-021
    functions: HashMap<String, FunctionSig<'ctx>>,
    /// Laufzeitteile der Bausteine (FR-025), Schlüssel: Name in Kleinschreibung
    dyn_entries: HashMap<String, DynEntry<'ctx>>,
    /// Tabelle aller Bausteine für `abap_rt_dyn_call` und ihre Anzahl (FR-025)
    dyn_table: Option<(GlobalValue<'ctx>, u64)>,
    layouts: Vec<Layout<'ctx>>,
    classes: Vec<ClassInfo<'ctx>>,
    /// Interfaces des Programms (Index wie in `Ty::Iface`)
    ifaces: Vec<crate::lower::InterfaceDef>,
    /// Offset jedes Interface in der Methodentabelle einer Klasse (Index wie in `ifaces`)
    iface_offsets: Vec<usize>,
    /// Methodentabelle je Klasse (Index wie in `classes`): Zeiger auf die Funktionen je Slot
    vtables: Vec<GlobalValue<'ctx>>,
    constants: HashMap<String, Expr>,
    /// Im Methodenrumpf: Speicherplatz des Objektzeigers (`me`) und Klassenindex
    self_ctx: Option<(PointerValue<'ctx>, usize)>,
    /// Klasse des gerade übersetzten Methodenrumpfs, auch für statische Methoden (für die Sichtbarkeit)
    routine_class: Option<usize>,
    loops: Vec<LoopCtx<'ctx>>,
    /// Marken der gerade übersetzten Anweisungen (innen zuletzt): Grundlage für die Freigabe bei Sprüngen.
    stmt_marks: Vec<IntValue<'ctx>>,
    exception_target: Option<BasicBlock<'ctx>>,
    /// Ziel von CHECK außerhalb von Schleifen (Ende des Programms)
    exit_fn: Option<BasicBlock<'ctx>>,
    /// Austritt einer FORM, Methode oder eines Bausteins bei einer Ausnahme, die den Rumpf verlässt (FR-028).
    /// Er kopiert keine `VALUE`-Parameter zurück; der normale Austritt `exit_fn` tut das.
    exception_exit_fn: Option<BasicBlock<'ctx>>,
    body: Option<BasicBlock<'ctx>>,
    rt: Rt<'ctx>,
    /// Gesammelte Fehler; die Erzeugung läuft nach einem Fehler weiter.
    errors: Vec<CompileError>,
    /// MODULE-Funktionen je Phase und Name (Kleinschreibung), für `abap_rt_screen_module`
    module_fns: HashMap<(Phase, String), FunctionValue<'ctx>>,
    /// JSON-Text je SQL-Anfrage; der Index ist die `id` in `Stmt::Sql` und `Stmt::SqlLoop`
    sql_texts: Vec<String>,
    /// Schleifentiefe am Beginn des umgebenden TRY-Blocks (0 ohne TRY). RAISE schließt Cursor ab dieser Tiefe.
    exception_loop_depth: usize,
    /// Im Rumpf einer FORM oder Methode: eine nicht behandelte Ausnahme beendet den Rumpf und geht an den
    /// Aufrufer. Im Hauptprogramm und in MODULEn ist sie ein Laufzeitfehler (Spec 8.2, Ausnahmen).
    routine_exit: bool,
    /// Methoden globaler Klassen, deren Rumpf noch zu erzeugen ist (Klassenindex, Name). Eine Methode wird
    /// erst erzeugt, wenn ein Aufruf sie erreicht (FR-008 Stufe 2, siehe `request_method`).
    global_queue: Vec<(usize, String)>,
    /// Bereits angeforderte Methoden globaler Klassen (Klassenindex, Name)
    global_requested: std::collections::HashSet<(usize, String)>,
}

impl<'ctx> Codegen<'ctx> {
    pub fn new(ctx: &'ctx Context) -> Self {
        let module = ctx.create_module("abap_main");
        let builder = ctx.create_builder();
        let alloca = ctx.create_builder();
        let void = ctx.void_type();
        let i32t = ctx.i32_type();
        let i64t = ctx.i64_type();
        let ptrt = ctx.ptr_type(AddressSpace::default());

        let f = |name: &str, ty| module.add_function(name, ty, Some(Linkage::External));
        let rt = Rt {
            write_int: f("abap_rt_write_int", void.fn_type(&[i64t.into()], false)),
            dec_unpack: f(
                "abap_rt_dec_unpack",
                ptrt.fn_type(&[ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            dec_pack: f(
                "abap_rt_dec_pack",
                void.fn_type(&[ptrt.into(), ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            dec_from_int: f("abap_rt_dec_from_int", ptrt.fn_type(&[i64t.into()], false)),
            dec_add: f(
                "abap_rt_dec_add",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_sub: f(
                "abap_rt_dec_sub",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_mul: f(
                "abap_rt_dec_mul",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_div: f(
                "abap_rt_dec_div",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_mod: f(
                "abap_rt_dec_mod",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_mark: f("abap_rt_dec_mark", i64t.fn_type(&[], false)),
            arith_error: f("abap_rt_arith_error", void.fn_type(&[i32t.into()], false)),
            dec_release: f("abap_rt_dec_release", void.fn_type(&[i64t.into()], false)),
            dec_neg: f("abap_rt_dec_neg", ptrt.fn_type(&[ptrt.into()], false)),
            dec_cmp: f(
                "abap_rt_dec_cmp",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dec_to_int: f("abap_rt_dec_to_int", i64t.fn_type(&[ptrt.into()], false)),
            dec_write: f(
                "abap_rt_dec_write",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            write_chars: f(
                "abap_rt_write_chars",
                void.fn_type(&[ptrt.into(), i64t.into(), i32t.into()], false),
            ),
            date_normalize: f(
                "abap_rt_date_normalize",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            is_initial_date: f(
                "abap_rt_is_initial_date",
                i32t.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            write_str: f("abap_rt_write_str", void.fn_type(&[ptrt.into()], false)),
            newline: f("abap_rt_newline", void.fn_type(&[], false)),
            newfield: f("abap_rt_newfield", void.fn_type(&[], false)),
            finish: f("abap_rt_finish", void.fn_type(&[], false)),
            chars_move: f(
                "abap_rt_chars_move",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            int_to_chars: f(
                "abap_rt_int_to_chars",
                void.fn_type(&[ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            int_to_num: f(
                "abap_rt_int_to_num",
                void.fn_type(&[ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            chars_cmp: f(
                "abap_rt_chars_cmp",
                i32t.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            str_new: f(
                "abap_rt_str_new",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            str_from_chars: f(
                "abap_rt_str_from_chars",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            str_to_chars: f(
                "abap_rt_str_to_chars",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into()], false),
            ),
            str_concat: f(
                "abap_rt_str_concat",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            str_cmp: f(
                "abap_rt_str_cmp",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            int_to_str: f("abap_rt_int_to_str", ptrt.fn_type(&[i64t.into()], false)),
            table_new: f("abap_rt_table_new", ptrt.fn_type(&[i64t.into()], false)),
            table_append: f(
                "abap_rt_table_append",
                void.fn_type(&[ptrt.into(), ptrt.into(), i64t.into()], false),
            ),
            table_count: f("abap_rt_table_count", i64t.fn_type(&[ptrt.into()], false)),
            table_row: f(
                "abap_rt_table_row",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            table_clear: f("abap_rt_table_clear", void.fn_type(&[ptrt.into()], false)),
            table_assign: f(
                "abap_rt_table_assign",
                void.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            // Rückgabe ist SY-SUBRC (0 erfolgreich, 4 Index außerhalb), FR-033
            table_read_index: f(
                "abap_rt_table_read_index",
                i64t.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            table_insert_index: f(
                "abap_rt_table_insert_index",
                i64t.fn_type(&[ptrt.into(), ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            table_modify_index: f(
                "abap_rt_table_modify_index",
                i64t.fn_type(&[ptrt.into(), ptrt.into(), i64t.into(), i64t.into()], false),
            ),
            table_delete_index: f(
                "abap_rt_table_delete_index",
                i64t.fn_type(&[ptrt.into(), i64t.into()], false),
            ),

            fs_unassigned: f("abap_rt_fs_unassigned", void.fn_type(&[], false)),
            type_mismatch: f("abap_rt_type_mismatch", void.fn_type(&[], false)),
            obj_new: f("abap_rt_obj_new", ptrt.fn_type(&[i64t.into()], false)),
            unbound: f("abap_rt_unbound", void.fn_type(&[], false)),
            exception_raise: f(
                "abap_rt_exception_raise",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            exception_pending: f("abap_rt_exception_pending", i32t.fn_type(&[], false)),
            exception_class: f("abap_rt_exception_class", i64t.fn_type(&[], false)),
            exception_object: f("abap_rt_exception_object", ptrt.fn_type(&[], false)),
            exception_clear: f("abap_rt_exception_clear", void.fn_type(&[], false)),
            exception_unhandled: f("abap_rt_exception_unhandled", void.fn_type(&[], false)),
            type_register: f(
                "abap_rt_type_register",
                i32t.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            data_create: f(
                "abap_rt_data_create",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            data_create_str: f(
                "abap_rt_data_create_str",
                ptrt.fn_type(&[ptrt.into()], false),
            ),
            dyn_kind: f("abap_rt_dyn_kind", i32t.fn_type(&[ptrt.into()], false)),
            dyn_tag: f(
                "abap_rt_dyn_tag",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            dyn_matches: f(
                "abap_rt_dyn_matches",
                i32t.fn_type(&[ptrt.into(), ptrt.into(), i64t.into()], false),
            ),
            dyn_component: f(
                "abap_rt_dyn_component",
                i32t.fn_type(
                    &[
                        ptrt.into(),
                        ptrt.into(),
                        ptrt.into(),
                        i64t.into(),
                        i64t.into(),
                        ptrt.into(),
                        ptrt.into(),
                    ],
                    false,
                ),
            ),
            dyn_write: f(
                "abap_rt_dyn_write",
                void.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dyn_clear: f(
                "abap_rt_dyn_clear",
                void.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dyn_unsupported: f(
                "abap_rt_dyn_unsupported",
                void.fn_type(&[ptrt.into()], false),
            ),
            dyn_to_str: f(
                "abap_rt_dyn_to_str",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dyn_to_dec: f(
                "abap_rt_dyn_to_dec",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dyn_store_int: f(
                "abap_rt_dyn_store_int",
                void.fn_type(&[ptrt.into(), ptrt.into(), i64t.into()], false),
            ),
            dyn_store_dec: f(
                "abap_rt_dyn_store_dec",
                void.fn_type(&[ptrt.into(), ptrt.into(), ptrt.into()], false),
            ),
            dyn_store_chars: f(
                "abap_rt_dyn_store_chars",
                void.fn_type(&[ptrt.into(), ptrt.into(), ptrt.into(), i64t.into()], false),
            ),
            dyn_store_str: f(
                "abap_rt_dyn_store_str",
                void.fn_type(&[ptrt.into(), ptrt.into(), ptrt.into()], false),
            ),
            data_create_table: f(
                "abap_rt_data_create_table",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            data_create_table_str: f(
                "abap_rt_data_create_table_str",
                ptrt.fn_type(&[ptrt.into()], false),
            ),
            dyn_row_tag: f("abap_rt_dyn_row_tag", ptrt.fn_type(&[ptrt.into()], false)),
            dyn_table_append_initial: f(
                "abap_rt_dyn_table_append_initial",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            data_create_shape: f(
                "abap_rt_data_create_shape",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            data_create_sized: f(
                "abap_rt_data_create_sized",
                ptrt.fn_type(&[ptrt.into(), i64t.into(), i64t.into(), i64t.into()], false),
            ),
            data_wrap: f(
                "abap_rt_data_wrap",
                ptrt.fn_type(&[ptrt.into(), ptrt.into(), i64t.into()], false),
            ),
            data_wrap_tag: f(
                "abap_rt_data_wrap_tag",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            dyn_access_error: f(
                "abap_rt_dyn_access_error",
                void.fn_type(&[i32t.into()], false),
            ),
            dyn_name_eq: f(
                "abap_rt_dyn_name_eq",
                i32t.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            str_units: f(
                "abap_rt_str_units",
                ptrt.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            external_call: f(
                "abap_rt_external_call",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            function_exception_unhandled: f(
                "abap_rt_function_exception_unhandled",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            dyn_bind: f(
                "abap_rt_dyn_bind",
                void.fn_type(
                    &[
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                    ],
                    false,
                ),
            ),
            dyn_call: f(
                "abap_rt_dyn_call",
                i32t.fn_type(
                    &[
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                    ],
                    false,
                ),
            ),
            rfc_call: f(
                "abap_rt_rfc_call",
                i32t.fn_type(
                    &[
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                    ],
                    false,
                ),
            ),
            pattern_match: f(
                "abap_rt_pattern_match",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            str_contains: f(
                "abap_rt_str_contains",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            str_contains_any: f(
                "abap_rt_str_contains_any",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            str_contains_only: f(
                "abap_rt_str_contains_only",
                i32t.fn_type(&[ptrt.into(), ptrt.into()], false),
            ),
            str_length: f("abap_rt_str_length", i64t.fn_type(&[ptrt.into()], false)),
            bytes_move: f(
                "abap_rt_bytes_move",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            bytes_cmp: f(
                "abap_rt_bytes_cmp",
                i32t.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            bytes_is_zero: f(
                "abap_rt_bytes_is_zero",
                i32t.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            bytes_write: f(
                "abap_rt_bytes_write",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            xstr_new: f(
                "abap_rt_xstr_new",
                ptrt.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            xstr_len: f("abap_rt_xstr_len", i64t.fn_type(&[ptrt.into()], false)),
            xstr_data: f("abap_rt_xstr_data", ptrt.fn_type(&[ptrt.into()], false)),
            xstr_write: f("abap_rt_xstr_write", void.fn_type(&[ptrt.into()], false)),
            str_slice: f(
                "abap_rt_str_slice",
                ptrt.fn_type(&[ptrt.into(), i32t.into(), i32t.into()], false),
            ),
            // Dynpro-Laufzeit (Spec 8.2): Prolog und Screen-Anweisungen
            screen_sy: f(
                "abap_rt_screen_sy",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            // Kommandozeilenargumente (SY-ARGC, SY-ARG0 bis SY-ARG9), Prolog von `main`
            sy_argc: f("abap_rt_sy_argc", i32t.fn_type(&[], false)),
            sy_arg: f(
                "abap_rt_sy_arg",
                void.fn_type(&[i32t.into(), ptrt.into(), i64t.into()], false),
            ),
            sy_now: f(
                "abap_rt_sy_now",
                void.fn_type(&[ptrt.into(), i64t.into(), ptrt.into(), i64t.into()], false),
            ),
            screen_begin: f(
                "abap_rt_screen_begin",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                    ],
                    false,
                ),
            ),
            screen_text: f(
                "abap_rt_screen_text",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            screen_field: f(
                "abap_rt_screen_field",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            screen_button: f(
                "abap_rt_screen_button",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            screen_frame: f(
                "abap_rt_screen_frame",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                    ],
                    false,
                ),
            ),
            screen_module: f(
                "abap_rt_screen_module",
                void.fn_type(&[i32t.into(), i32t.into(), ptrt.into(), i32t.into()], false),
            ),
            screen_pai_field: f(
                "abap_rt_screen_pai_field",
                void.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i32t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            screen_pai_chain: f(
                "abap_rt_screen_pai_chain",
                void.fn_type(&[i32t.into(), i32t.into(), ptrt.into(), i32t.into()], false),
            ),
            screen_pov_field: f(
                "abap_rt_screen_pov_field",
                void.fn_type(&[i32t.into(), ptrt.into(), i64t.into(), ptrt.into()], false),
            ),
            screen_tc: f(
                "abap_rt_screen_tc",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        ptrt.into(),
                        ptrt.into(),
                        ptrt.into(),
                        ptrt.into(),
                        ptrt.into(),
                        ptrt.into(),
                    ],
                    false,
                ),
            ),
            screen_tc_column: f(
                "abap_rt_screen_tc_column",
                void.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        i32t.into(),
                        ptrt.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            screen_tc_begin: f(
                "abap_rt_screen_tc_begin",
                i32t.fn_type(&[i32t.into()], false),
            ),
            screen_tc_pai_begin: f(
                "abap_rt_screen_tc_pai_begin",
                i32t.fn_type(&[i32t.into()], false),
            ),
            screen_tc_step: f(
                "abap_rt_screen_tc_step",
                i32t.fn_type(&[i32t.into(), i32t.into()], false),
            ),
            screen_tc_show: f(
                "abap_rt_screen_tc_show",
                void.fn_type(&[i32t.into(), i32t.into()], false),
            ),
            screen_tc_read: f(
                "abap_rt_screen_tc_read",
                void.fn_type(&[i32t.into(), i32t.into()], false),
            ),
            screen_end: f("abap_rt_screen_end", void.fn_type(&[i32t.into()], false)),
            status_begin: f(
                "abap_rt_status_begin",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            status_fkey: f(
                "abap_rt_status_fkey",
                void.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            status_end: f("abap_rt_status_end", void.fn_type(&[], false)),
            status_exclude: f(
                "abap_rt_status_exclude",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            set_cursor: f(
                "abap_rt_set_cursor",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            get_cursor: f(
                "abap_rt_get_cursor",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            set_titlebar: f(
                "abap_rt_set_titlebar",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            call_screen: f("abap_rt_call_screen", void.fn_type(&[i32t.into()], false)),
            call_screen_modal: f(
                "abap_rt_call_screen_modal",
                void.fn_type(
                    &[
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                        i32t.into(),
                    ],
                    false,
                ),
            ),
            set_screen: f("abap_rt_set_screen", void.fn_type(&[i32t.into()], false)),
            leave_screen: f("abap_rt_leave_screen", void.fn_type(&[], false)),
            leave_to_screen: f(
                "abap_rt_leave_to_screen",
                void.fn_type(&[i32t.into()], false),
            ),
            leave_program: f("abap_rt_leave_program", void.fn_type(&[], false)),
            set_pf_status: f(
                "abap_rt_set_pf_status",
                void.fn_type(&[ptrt.into(), i64t.into()], false),
            ),
            message: f(
                "abap_rt_message",
                void.fn_type(&[i32t.into(), ptrt.into(), i64t.into()], false),
            ),
            sql_select: f(
                "abap_rt_sql_select",
                i32t.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        ptrt.into(),
                    ],
                    false,
                ),
            ),
            sql_cursor_open: f(
                "abap_rt_sql_cursor_open",
                ptrt.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                    ],
                    false,
                ),
            ),
            sql_cursor_fetch: f(
                "abap_rt_sql_cursor_fetch",
                i32t.fn_type(&[ptrt.into(), ptrt.into(), ptrt.into()], false),
            ),
            sql_cursor_close: f(
                "abap_rt_sql_cursor_close",
                i32t.fn_type(&[ptrt.into()], false),
            ),
            sql_execute: f(
                "abap_rt_sql_execute",
                i32t.fn_type(
                    &[
                        i32t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        i64t.into(),
                        ptrt.into(),
                        ptrt.into(),
                    ],
                    false,
                ),
            ),
            sql_commit: f("abap_rt_sql_commit", i32t.fn_type(&[], false)),
            sql_rollback: f("abap_rt_sql_rollback", i32t.fn_type(&[], false)),
            sql_finish: f("abap_rt_sql_finish", void.fn_type(&[], false)),
        };

        Codegen {
            ctx,
            module,
            builder,
            alloca,
            i32t,
            i64t,
            ptrt,
            globals: HashMap::new(),
            vars: HashMap::new(),
            in_form: false,
            pending_init: Vec::new(),
            pending_values: Vec::new(),
            forms: HashMap::new(),
            functions: HashMap::new(),
            dyn_entries: HashMap::new(),
            dyn_table: None,
            layouts: Vec::new(),
            classes: Vec::new(),
            ifaces: Vec::new(),
            iface_offsets: Vec::new(),
            vtables: Vec::new(),
            constants: HashMap::new(),
            self_ctx: None,
            routine_class: None,
            loops: Vec::new(),
            stmt_marks: Vec::new(),
            exception_target: None,
            exit_fn: None,
            exception_exit_fn: None,
            body: None,
            rt,
            errors: Vec::new(),
            external_names: Vec::new(),
            fs_override: HashMap::new(),
            fs_values: HashMap::new(),
            fs_tables: HashMap::new(),
            module_fns: HashMap::new(),
            sql_texts: Vec::new(),
            exception_loop_depth: 0,
            routine_exit: false,
            global_queue: Vec::new(),
            global_requested: std::collections::HashSet::new(),
        }
    }

    /// Merkt einen Fehler, statt die Erzeugung abzubrechen.
    fn collect(&mut self, result: CResult<()>) {
        if let Err(e) = result {
            self.errors.push(e);
        }
    }

    /// Erzeugt `main` mit allen Statements und die FORMs als eigene Funktionen.
    /// Liefert alle gesammelten Fehler; leer heißt Erfolg.
    /// Typtabelle des Projekts (FR-030, Stufe 3a): konstante Bytes im Datensegment, beim Start an die Laufzeit übergeben.
    /// Ohne Typtabelle entsteht nichts. Die Laufzeit meldet eine ungültige Tabelle selbst auf stderr; der Rückgabewert
    /// wird hier nicht ausgewertet, weil keine ABAP-Anweisung die Tabelle nutzt.
    /// Prolog: `SY-DATUM` und `SY-UZEIT` aus der Systemuhr (`doc/sprache.md`, 2a), `SY-ARGC` und `SY-ARG0` bis
    /// `SY-ARG9` aus den Kommandozeilenargumenten (`doc/sprache.md`, 5y).
    fn emit_sy_args(&self) -> CResult<()> {
        let datum = self.sy_slot("sy-datum")?;
        let uzeit = self.sy_slot("sy-uzeit")?;
        self.call_void(
            self.rt.sy_now,
            &[
                datum.into(),
                self.len(abap_rt::clock::DATE_LEN).into(),
                uzeit.into(),
                self.len(abap_rt::clock::TIME_LEN).into(),
            ],
        )?;
        let argc = self.call_int(self.rt.sy_argc, &[])?;
        let slot = self.sy_slot("sy-argc")?;
        llvm(self.builder.build_store(slot, argc))?;
        for index in 0..abap_rt::args::SY_ARG_COUNT {
            let slot = self.sy_slot(&format!("sy-arg{index}"))?;
            let index = self.i32t.const_int(index as u64, false);
            self.call_void(
                self.rt.sy_arg,
                &[
                    index.into(),
                    slot.into(),
                    self.len(abap_rt::args::SY_ARG_LENGTH).into(),
                ],
            )?;
        }
        Ok(())
    }

    fn emit_type_table(&self, ir: &Ir) -> CResult<()> {
        let Some(table) = &ir.type_table else {
            return Ok(());
        };
        let bytes = table.as_bytes();
        let constant = self.ctx.const_string(bytes, false);
        let global = self
            .module
            .add_global(constant.get_type(), None, "abap_type_table");
        global.set_initializer(&constant);
        global.set_constant(true);
        let len = self.i64t.const_int(bytes.len() as u64, false);
        self.call_void(
            self.rt.type_register,
            &[global.as_pointer_value().into(), len.into()],
        )
    }

    pub fn emit_program(&mut self, ir: &Ir) -> Result<(), Vec<CompileError>> {
        let result = self.emit_program_body(ir);
        trace!("collect result");
        self.collect(result);
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(std::mem::take(&mut self.errors))
        }
    }

    fn emit_program_body(&mut self, ir: &Ir) -> CResult<()> {
        self.constants = ir.constants.clone();
        self.external_names = ir.dependencies.clone();
        self.sql_texts = ir.sql_requests.iter().map(abap_sql_ir::encode).collect();
        self.build_layouts(&ir.structs);
        // Klassen: Methoden als Funktionen deklarieren (Objektzeiger als erster Parameter)
        let void = self.ctx.void_type();
        for c in &ir.classes {
            let mut methods = Vec::new();
            for m in &c.methods {
                let mut ps: Vec<BasicMetadataTypeEnum<'ctx>> = if m.is_static {
                    Vec::new()
                } else {
                    vec![self.ptrt.into()]
                };
                ps.extend(
                    m.params
                        .iter()
                        .map(|_| BasicMetadataTypeEnum::from(self.ptrt)),
                );
                if m.ret.is_some() {
                    ps.push(self.ptrt.into());
                }
                let f = self.module.add_function(
                    &format!("abap_m_{}_{}", c.name, m.name),
                    void.fn_type(&ps, false),
                    None,
                );
                methods.push(MethodInfo {
                    name: m.name.clone(),
                    is_static: m.is_static,
                    f,
                    pnames: m.params.iter().map(|p| p.name.clone()).collect(),
                    params: m.params.iter().map(|p| (p.ty, p.changing)).collect(),
                    ret: m.ret.as_ref().map(|r| r.ty),
                    owner: self.classes.len(),
                    unsupported: m.unsupported.clone(),
                });
            }
            let parent = match c.parent {
                Some(crate::lower::ClassParent::Internal(index)) => Some(index),
                _ => None,
            };
            let external_parent = match &c.parent {
                Some(crate::lower::ClassParent::External(name)) => Some(name.clone()),
                _ => None,
            };
            self.classes.push(ClassInfo {
                name: c.name.clone(),
                struct_idx: c.struct_idx,
                parent,
                external_parent,
                methods,
                aliases: c.aliases.iter().cloned().collect(),
                attr_visibility: c.attr_visibility.clone(),
                is_abstract: c.is_abstract,
                implements: Vec::new(),
                global: c.global,
                static_fields: c
                    .static_fields
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect(),
            });
        }
        // Methodentabellen (Interfaces): Offsets je Interface und Tabelle je Klasse
        self.build_vtables(ir)?;
        // Formen zuerst deklarieren, damit PERFORM auch vorwärts aufrufen kann
        for f in &ir.forms {
            if self.forms.contains_key(&f.name) {
                return err(f.line, format!("FORM '{}' is already defined", f.name));
            }
            let params: Vec<BasicMetadataTypeEnum<'ctx>> =
                f.params.iter().map(|_| self.ptrt.into()).collect();
            let fun = self.module.add_function(
                &format!("abap_form_{}", f.name),
                void.fn_type(&params, false),
                None,
            );
            let sig = f.params.iter().map(|p| (p.ty, p.changing)).collect();
            self.forms.insert(
                f.name.clone(),
                FormSig {
                    f: fun,
                    params: sig,
                },
            );
        }
        // Funktionsbausteine (FR-021): je Parameter ein Zeiger, zuletzt der Zeiger auf den Ausnahmecode
        for f in &ir.functions {
            if self.functions.contains_key(&f.name) {
                return err(
                    f.line,
                    format!("Function module '{}' is already defined", f.name),
                );
            }
            let mut params: Vec<BasicMetadataTypeEnum<'ctx>> =
                f.params.iter().map(|_| self.ptrt.into()).collect();
            params.push(self.ptrt.into());
            let fun = self.module.add_function(
                &format!("abap_function_{}", f.name),
                void.fn_type(&params, false),
                None,
            );
            self.functions.insert(
                f.name.clone(),
                FunctionSig {
                    f: fun,
                    params: f.params.clone(),
                    exceptions: f.exceptions.clone(),
                },
            );
        }

        // Laufzeitteile für `CALL FUNCTION lv_name` (FR-025): Wrapper und Tabellen je Baustein, Tabelle aller Bausteine
        let result = self.declare_dyn_functions(ir);
        self.collect(result);
        // MODULE-Funktionen (Spec 8.2), Signatur extern "C" fn(). Deklariert vor dem Prolog, der sie referenziert.
        // Tabellenschleifen (FR-017) sind synthetische Module, je eines pro LOOP in der Ablauflogik.
        let tc_modules = screen::table_loop_modules(ir.screens.as_ref());
        // Konvertierungsmodule der Dynpro-Felder mit Klassenroutine (FR-005 Stufe 2)
        let conv_modules = screen::conversion_modules(ir);
        for m in ir
            .modules
            .iter()
            .chain(tc_modules.iter())
            .chain(conv_modules.iter())
        {
            let key = (m.phase, m.name.clone());
            if self.module_fns.contains_key(&key) {
                return err(
                    m.line,
                    format!("MODULE '{}' is already defined for this phase", m.name),
                );
            }
            let prefix = match m.phase {
                Phase::Pbo => "pbo",
                Phase::Pai => "pai",
            };
            let fun = self.module.add_function(
                &format!("abap_module_{prefix}_{}", m.name),
                void.fn_type(&[], false),
                None,
            );
            self.module_fns.insert(key, fun);
        }

        let fn_type = self.i32t.fn_type(&[], false);
        let main = self.module.add_function("main", fn_type, None);
        let entry = self.ctx.append_basic_block(main, "entry");
        let body = self.ctx.append_basic_block(main, "body");
        let exit = self.ctx.append_basic_block(main, "exit");
        self.body = Some(body);
        self.exit_fn = Some(exit);
        self.exception_exit_fn = None;
        self.routine_exit = false;

        self.alloca.position_at_end(entry);
        // SY ist eine globale Variable vom Typ SYST (eingebauter Typ, FR-031). Die Systemfelder `sy-...` sind ihre
        // Komponenten; sie werden über `sy_slot` adressiert, nicht als eigene Globals registriert. Dynpros lesen die
        // Felder über den Namen (Spec 8.2), die Laufzeit setzt SY-SUBRC und SY-DBCNT nach SQL-Anweisungen, SY-ARGC
        // und SY-ARG0 bis SY-ARG9 zeigen die Kommandozeilenargumente (`abap_rt::args`, `doc/sprache.md` 5y).
        // Tabellenkontrolle: SY-LOOPC, SY-STEPL.
        let sy_ty = Ty::Struct(ir.sy_struct);
        let sy = self.global_slot("sy", sy_ty);
        self.pending_init.push((sy, sy_ty));
        self.globals.insert(
            "sy".to_string(),
            Var {
                slot: sy,
                ty: sy_ty,
                fs: false,
                tag: None,
            },
        );
        for class in &ir.classes {
            for (name, ty) in &class.static_fields {
                let qualified = format!("{}=>{}", class.name, name);
                let slot = self.global_slot(&qualified, *ty);
                self.pending_init.push((slot, *ty));
                self.globals.insert(
                    qualified.clone(),
                    Var {
                        slot,
                        ty: *ty,
                        fs: false,
                        tag: None,
                    },
                );
            }
        }
        // Anzeigepuffer der Variablen mit Klassenroutine (FR-005 Stufe 2): Dynpro-Felder zeigen darauf
        for cv in &ir.class_variables {
            let Ty::Char(len, _) = cv.ty else {
                continue;
            };
            let name = screen::display_name(&cv.name);
            let ty = Ty::Char(len, CharKind::C);
            let slot = self.global_slot(&name, ty);
            self.pending_init.push((slot, ty));
            self.globals.insert(
                name,
                Var {
                    slot,
                    ty,
                    fs: false,
                    tag: None,
                },
            );
        }
        self.hoist(&ir.stmts)?;
        // DATA in MODULE-Blöcken ist programmglobal: wie oben im Einstieg angelegt
        for m in &ir.modules {
            self.hoist(&m.body)?;
        }
        self.flush_inits()?;
        trace!("inits flushed");
        self.builder.position_at_end(body);
        // Typtabellen vor allen anderen Prolog-Schritten, damit die Laufzeit sie beim Start kennt (FR-030, Stufe 3a).
        // Programmtypen zuerst: dynamische Namen finden lokale Typen vor dem DDIC (FR-032, Stufe 2)
        trace!("emit program types");
        self.emit_program_types(&ir.program_types)?;
        trace!("emit type table");
        self.emit_type_table(ir)?;
        trace!("emit pending values");
        self.emit_pending_values()?;
        trace!("emity sy args");
        self.emit_sy_args()?;
        trace!("emit screens");
        if let Some(file) = &ir.screens {
            self.emit_screen_prolog(file, ir)?;
        }
        trace!("block");
        self.emit_block(&ir.stmts)?;
        trace!("open?");
        self.br_if_open(exit)?;

        self.builder.position_at_end(exit);
        // Offene LUWs zurückrollen. Ohne SQL-Anfrage kann keine LUW offen sein; dann bleibt das Programm unverändert.
        if !ir.sql_requests.is_empty() {
            self.call_void(self.rt.sql_finish, &[])?;
        }
        self.call_void(self.rt.finish, &[])?;
        llvm(self.builder.build_return(Some(&self.i32t.const_zero())))?;
        llvm(self.alloca.build_unconditional_branch(body))?;

        trace!("forms");
        for f in &ir.forms {
            let result = self.emit_form(f);
            self.collect(result);
        }
        trace!("functions 1st");
        for f in &ir.functions {
            let result = self.emit_function(f);
            self.collect(result);
        }
        trace!("modules");
        for m in ir
            .modules
            .iter()
            .chain(tc_modules.iter())
            .chain(conv_modules.iter())
        {
            let func = self.module_fns[&(m.phase, m.name.clone())];
            let result = self.emit_module(func, &m.body);
            self.collect(result);
        }
        // Lokale Klassen: alle Methoden. Globale Klassen (FR-008 Stufe 2): nur die angeforderten, siehe `request_method`
        trace!("classes first round");
        for (ci, c) in ir.classes.iter().enumerate() {
            if c.global {
                continue;
            }
            for m in &c.methods {
                let result = self.emit_method(ci, m);
                self.collect(result);
            }
        }
        trace!("global queue");
        while let Some((ci, name)) = self.global_queue.pop() {
            let Some(m) = ir.classes[ci].methods.iter().find(|m| m.name == name) else {
                continue;
            };
            let result = self.emit_method(ci, m);
            self.collect(result);
        }
        // Nicht angeforderte Methoden globaler Klassen: nur die Funktion für die Methodentabelle (`build_vtables`).
        // Jeder Aufruf über eine Interface-Referenz fordert alle Implementierungen seines Slots an (`emit_iface_call`),
        // daher ist dieser Rumpf nie erreichbar.
        trace!("classes");
        for (ci, class) in self.classes.clone().iter().enumerate() {
            if !class.global {
                continue;
            }
            for method in &class.methods {
                if !self.global_requested.contains(&(ci, method.name.clone())) {
                    let entry = self.ctx.append_basic_block(method.f, "stub");
                    self.builder.position_at_end(entry);
                    llvm(self.builder.build_unreachable())?;
                }
            }
        }
        // Wrapper und Tabelle der Bausteine (FR-025), nach allen Rümpfen: sie brauchen die fertigen Typdeskriptoren
        trace!("functions");
        for f in &ir.functions {
            let result = self.emit_function_wrapper(f);
            self.collect(result);
        }
        let result = self.finish_dyn_functions(ir);
        self.collect(result);
        // Mit gemeldeten Fehlern ist der Kontrollfluss unvollständig; der Prüfer würde nur Folgefehler melden.
        if self.errors.is_empty() {
            llvm(self.module.verify().map_err(|e| e.to_string()))
        } else {
            Ok(())
        }
    }
}
