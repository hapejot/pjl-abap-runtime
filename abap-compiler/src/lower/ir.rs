//! Typisierte Zwischendarstellung (IR) zwischen Parser und Codegen.

use super::*;
use crate::dynpro::{DynproFile, FieldType, Phase};
use abap_rt::output::Conversion;
use abap_sql_ir::SqlRequest;

/// Zeichenart eines Zeichenfelds. Sie bestimmt den Initialwert (FR-020): `c` Leerzeichen, `n` und `t` Nullen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharKind {
    /// `c`: Leerzeichen über die ganze Länge
    C,
    /// `n`: Ziffer `0` über die ganze Länge
    N,
    /// `t` (TIMS, Länge 6): `000000`
    T,
}

impl CharKind {
    /// Initialwert eines Feldes dieser Art und Länge in Zeichen. `c` ist ein Leertext, der beim
    /// Auffüllen mit Leerzeichen den Initialwert ergibt.
    pub fn initial_text(self, len: usize) -> String {
        match self {
            CharKind::C => String::new(),
            CharKind::N | CharKind::T => "0".repeat(len),
        }
    }
}

/// Speicherbreite einer Ganzzahl. `Int` (`TYPE i`) ist fest 4 Bytes; die schmaleren und breiteren Formate
/// (INT1, INT2, INT8) behalten im Speicher ihre Breite, rechnen intern aber in 64 Bit (Projektfestlegung,
/// siehe `doc/sprache.md`, Abschnitt Ganzzahlen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntWidth {
    /// INT1: 1 Byte, vorzeichenlos 0 bis 255
    I1,
    /// INT2: 2 Bytes, -32768 bis 32767
    I2,
    /// INT8: 8 Bytes, volle i64-Spanne
    I8,
}

impl IntWidth {
    /// Bytezahl im Speicher.
    pub fn bytes(self) -> usize {
        match self {
            IntWidth::I1 => 1,
            IntWidth::I2 => 2,
            IntWidth::I8 => 8,
        }
    }

    /// Kleinster und größter Wert, den das Format speichern kann.
    pub fn range(self) -> (i64, i64) {
        match self {
            IntWidth::I1 => (0, 255),
            IntWidth::I2 => (i16::MIN as i64, i16::MAX as i64),
            IntWidth::I8 => (i64::MIN, i64::MAX),
        }
    }

    /// ABAP-Name des Formats für Meldungen.
    pub fn abap_name(self) -> &'static str {
        match self {
            IntWidth::I1 => "INT1",
            IntWidth::I2 => "INT2",
            IntWidth::I8 => "INT8",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    Int,
    /// Bytefeld fester Länge `x LENGTH n` (in Bytes), FR-014. Der Initialwert sind Nullbytes.
    Bytes(usize),
    /// Bytestring variabler Länge `xstring` (FR-014). Speicher als Handle wie `Str`.
    XStr,
    /// INT1, INT2 oder INT8 (siehe `IntWidth`)
    IntN(IntWidth),
    /// Zeichenfeld fester Länge (in Zeichen) und Zeichenart
    Char(usize, CharKind),
    /// Datum `d` (DATS): 8 Zeichen im Speicher, Initialwert `00000000` (FR-011)
    Date,
    /// Variabel lange Zeichenkette
    Str,
    /// Interne Tabelle mit Zeilen dieses Typs
    Table(Elem),
    /// Struktur, Index in `Ir::structs`
    Struct(usize),
    /// Objektreferenz (`TYPE REF TO`), Index in `Ir::classes`
    Ref(usize),
    /// Interface-Referenz (`TYPE REF TO <interface>`), Index in `Ir::interfaces`. Zeigt auf ein Objekt,
    /// dessen Klasse das Interface implementiert.
    Iface(usize),
    /// Externer SAP-/DDIC-Typ, Index in `Ir::external_types`
    External(usize),
    /// Zur Übersetzungszeit unbekannt: untypisiertes oder `TYPE any` Feldsymbol, Typ erst zur Laufzeit
    Dynamic,
    /// Gepackte Dezimalzahl (DEC/P): Ziffernzahl (Stellen, LENG) und Nachkommastellen. Die Bytezahl im Speicher folgt
    /// aus den Stellen (`packed_bytes`), wo Codegen oder Laufzeit sie brauchen (FR-031, Festlegung b).
    Packed {
        digits: usize,
        scale: usize,
    },
}

/// Bytezahl einer gepackten Zahl mit `digits` Stellen: `digits / 2 + 1`. Zwei Stellen je Byte, das letzte Halbbyte
/// trägt das Vorzeichen. Die Übersetzung rechnet in Stellen; diese Funktion ist nur die lokale Rechnung dort, wo ein
/// Speicherbereich nötig ist (Codegen, Dynpro- und SQL-Layout). Für 10 und 11 Stellen ergibt das 6 Bytes, wie INTLEN
/// in der Messung (FR-031).
///
/// Ein gepacktes Feld ohne DDIC gibt seine Länge in Bytes an (`TYPE p LENGTH n`). Dort gilt die Umkehrung: `2 * n - 1`
/// Stellen, dann ergibt `packed_bytes` wieder `n` für `n >= 1`. Heute erzeugt der Übersetzer kein solches `Ty::Packed`.
/// Das Dynpro behält seine Länge in Bytes, weil die Laufzeit-ABI sie so erwartet (`dynpro/mod.rs`).
pub fn packed_bytes(digits: usize) -> usize {
    digits / 2 + 1
}

/// Operation mit Zeilenindex auf einer internen Tabelle (FR-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableIndexOp {
    Delete,
    Insert,
    Modify,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoopFilter {
    pub component: String,
    pub value: Expr,
}

/// Typ der Zeilen einer internen Tabelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elem {
    Int,
    /// INT1, INT2 oder INT8 als Zeilenfeld
    IntN(IntWidth),
    /// Bytefeld fester Länge als Zeilenfeld (FR-014)
    Bytes(usize),
    /// Bytestring als Zeilenfeld (FR-014)
    XStr,
    /// Gepackte Zahl `p` (FR-004/FR-032): Stellen und Nachkommastellen wie bei `Ty::Packed`
    Packed {
        digits: usize,
        scale: usize,
    },
    Char(usize, CharKind),
    /// Datum `d` (DATS), FR-011
    Date,
    Str,
    Struct(usize),
    External(usize),
}

impl Elem {
    pub fn ty(self) -> Ty {
        match self {
            Elem::Int => Ty::Int,
            Elem::IntN(w) => Ty::IntN(w),
            Elem::Bytes(n) => Ty::Bytes(n),
            Elem::XStr => Ty::XStr,
            Elem::Packed { digits, scale } => Ty::Packed { digits, scale },
            Elem::Char(n, kind) => Ty::Char(n, kind),
            Elem::Date => Ty::Date,
            Elem::Str => Ty::Str,
            Elem::Struct(i) => Ty::Struct(i),
            Elem::External(i) => Ty::External(i),
        }
    }
}

/// Komponenten einer Struktur in Deklarationsreihenfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<(String, Ty)>,
}

/// Ziel einer LOOP-Schleife: Arbeitsbereich (INTO) oder Feldsymbol (ASSIGNING).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopTarget {
    Into(String),
    Assigning(String),
}

/// Schreibziel: ganzes Feld, Teilfeld `name+off(len)` oder Attribut `obj->attr`.
/// Komponenten `s-feld` sind Teil des Namens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Var(String),
    Slice {
        name: String,
        off: usize,
        len: usize,
    },
    Attr {
        obj: String,
        attr: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Data {
        name: String,
        ty: Ty,
        line: usize,
        /// Startwert aus `VALUE` (FR-027). Er wird beim Eintritt in den Rumpf gesetzt, in dem die Deklaration
        /// steht (Programm, FORM, Baustein, Methode), nicht an der Stelle der Anweisung.
        value: Option<Expr>,
    },
    Assign {
        target: Target,
        value: Expr,
        line: usize,
    },
    AssignComponent {
        component: String,
        structure: String,
        target: String,
        line: usize,
    },
    /// `ASSIGN COMPONENT comp OF STRUCTURE s TO <fs>` mit Name oder Position in einem Ausdruck (FR-032). Eine Zahl
    /// ist die Position (1 die erste Komponente), ein zeichenartiger Wert der Name. `SY-SUBRC` 0 oder 4.
    AssignComponentDyn {
        component: Expr,
        structure: String,
        target: String,
        line: usize,
    },
    /// `CREATE DATA dref TYPE (name)` oder `TYPE name` (FR-032). `name` ist der Ausdruck mit dem Typnamen; beim
    /// statischen Namen ein Literal. Die Laufzeit legt Speicher und Beschreibung an, ein unbekannter Name löst
    /// `CX_SY_CREATE_DATA_ERROR` aus.
    CreateData {
        dref: String,
        name: Expr,
        /// `TYPE [STANDARD] TABLE OF name`: Tabelle mit dem Zeilentyp `name` (Stufe 2)
        table: bool,
        /// Typ zur Übersetzungszeit (Programmtyp, `LIKE`, `LENGTH` mit Zahl, `REF TO`); dann gilt `name` nicht (Stufe 2)
        shape: Option<Ty>,
        /// `LENGTH` und `DECIMALS` aus Ausdrücken zur Laufzeit (Stufe 2)
        length: Option<Expr>,
        decimals: Option<Expr>,
        line: usize,
    },
    /// `ASSIGN dref->* TO <fs>` (FR-032). Initiale Referenz: `SY-SUBRC` 4, das Feldsymbol bleibt.
    AssignDeref {
        fs: String,
        dref: String,
        line: usize,
    },
    /// `GET REFERENCE OF source INTO dref` und `dref = REF #( source )` (FR-032 Stufe 2, Teil 4).
    GetReference {
        dref: String,
        source: String,
        line: usize,
    },
    /// Zugriff `dref->*`, `dref->komp` oder `<fs>-komp` in einer Anweisung (Teil 4): `inner` ist das `ASSIGN` in ein
    /// verborgenes Feldsymbol. Scheitert es (`SY-SUBRC` ungleich 0), folgt ein Laufzeitfehler; sonst bleibt `SY-SUBRC`
    /// unverändert. `kind` wie bei `abap_rt_dyn_access_error` (0 initiale Referenz, 1 Komponente fehlt).
    Guarded {
        inner: Box<Stmt>,
        kind: i32,
        line: usize,
    },
    ReadTable {
        table: String,
        target: String,
        index: Expr,
        line: usize,
    },
    /// `READ TABLE itab INDEX n INTO wa` (FR-033): kopiert die Zeile nach `wa`; `SY-SUBRC` und `SY-TABIX` werden gesetzt.
    ReadTableInto {
        table: String,
        target: String,
        index: Expr,
        line: usize,
    },
    /// `DELETE itab INDEX n`, `INSERT wa INTO itab INDEX n`, `MODIFY itab FROM wa INDEX n` (FR-033).
    /// `source` ist die Arbeitsbereichszeile für `INSERT` und `MODIFY`.
    TableIndex {
        op: TableIndexOp,
        table: String,
        source: Option<Expr>,
        index: Expr,
        line: usize,
    },
    Clear {
        target: Target,
        line: usize,
    },
    /// WRITE [/] [wert]. `newline`: `/` vor dem Wert beendet die aktuelle Zeile. `conversion`: Konvertierungs-
    /// routine der Domäne des Feldes (FR-005), wenn der Wert eine solche Variable ist.
    Write {
        newline: bool,
        value: Option<Expr>,
        conversion: Option<Routine>,
        line: usize,
    },
    If {
        branches: Vec<(Cond, Vec<Stmt>)>,
        otherwise: Vec<Stmt>,
        line: usize,
    },
    Case {
        subject: Expr,
        whens: Vec<(Vec<Expr>, Vec<Stmt>)>,
        other: Vec<Stmt>,
        line: usize,
    },
    /// `DO n TIMES` (times = Some) oder endlose `DO` (times = None)
    Do {
        times: Option<Expr>,
        body: Vec<Stmt>,
        line: usize,
    },
    While {
        cond: Cond,
        body: Vec<Stmt>,
        line: usize,
    },
    /// ASSIGN quelle TO <fs>: Feldsymbol zeigt auf die Quelle, Typ-Tag wird übernommen
    AssignFs {
        fs: String,
        source: String,
        line: usize,
    },
    FieldSymbol {
        name: String,
        ty: Ty,
        line: usize,
    },
    /// `APPEND wert TO tabelle`. Das Ziel ist eine lokale Tabelle (`Target::Var`) oder ein
    /// Tabellenattribut eines Objekts (`Target::Attr`, FR-006).
    /// `value` ist `None` bei `APPEND INITIAL LINE TO tabelle` (B-4): dann wird eine Zeile mit
    /// den Initialwerten des Zeilentyps angehängt.
    Append {
        table: Target,
        value: Option<Expr>,
        line: usize,
    },
    Loop {
        table: String,
        target: LoopTarget,
        filter: Option<LoopFilter>,
        body: Vec<Stmt>,
        line: usize,
    },
    Describe {
        table: String,
        target: String,
        line: usize,
    },
    Exit {
        line: usize,
    },
    Continue {
        line: usize,
    },
    Check {
        cond: Cond,
        line: usize,
    },
    Assert {
        cond: Cond,
        line: usize,
    },
    Perform {
        name: String,
        args: Vec<Arg>,
        line: usize,
    },
    /// RETURN: Ende der aktuellen FORM oder Methode
    Return {
        line: usize,
    },
    /// CREATE OBJECT name [TYPE klasse] [EXPORTING ...]. `class` ist der Klassenname in Kleinschreibung,
    /// Pflicht bei einer Interface-Referenz.
    Create {
        name: String,
        class: Option<String>,
        args: Vec<NamedArg>,
        line: usize,
    },
    /// obj->methode( args ). Empfänger `me` ist erlaubt.
    /// Methodenaufruf; `receiving` ist das RECEIVING-Ziel bei CALL METHOD
    MethodCall {
        recv: String,
        method: String,
        args: Vec<NamedArg>,
        receiving: Option<Target>,
        line: usize,
    },
    /// `CALL FUNCTION 'name' ...` gegen einen Baustein des Programms (FR-021). `name` in Kleinschreibung. Die
    /// Prüfung der Schnittstelle (Namen, Richtung, Pflichtparameter, Ausnahmen) erfolgt beim Codegen gegen
    /// `Ir::functions`; die Aktualparameter bleiben in Quellreihenfolge.
    CallFunction {
        name: String,
        params: Vec<FuncActual>,
        exceptions: Vec<FuncException>,
        line: usize,
    },
    /// `CALL FUNCTION lv_name ...` mit dem Namen in einem Ausdruck (FR-025, Stufe 1). Der Name wird zur Laufzeit
    /// gegen die Bausteine des Programms gesucht; die Schnittstelle prüft der Wrapper des Bausteins zur Laufzeit.
    /// Die Aktualparameter bleiben in Quellreihenfolge, `CHANGING` nur mit Variablen.
    CallFunctionDynamic {
        name: Expr,
        params: Vec<FuncActual>,
        exceptions: Vec<FuncException>,
        line: usize,
    },
    /// `CALL FUNCTION 'NAME' DESTINATION 'DEST' ...` (FR-023, Stufe 1). Der Baustein liegt in einem SAP-System
    /// (Destination aus `sapnwrfc.ini`), nicht in den Quellen. `name` ist in Großbuchstaben, wie SAP ihn führt.
    /// Die Schnittstelle wird zur Übersetzungszeit dort gelesen (siehe `rfc`). Liegt sie im DDIC-Ordner des Projekts
    /// (`<gruppe>.fugr.xml`, FR-030 Stufe 1), steht sie in `interface`, und der Codegen liest sie nicht am System.
    /// Ohne Eintrag (`None`) liest der Codegen sie über die Destination.
    CallFunctionRemote {
        name: String,
        destination: String,
        params: Vec<FuncActual>,
        exceptions: Vec<FuncException>,
        interface: Option<Vec<crate::rfc::RemoteParam>>,
        line: usize,
    },
    /// `RAISE name` im Rumpf eines Bausteins (FR-021). `code` ist die Position der Ausnahme in der
    /// EXCEPTIONS-Liste des Bausteins, 1-basiert. Der Baustein endet danach wie mit RETURN.
    RaiseFunction {
        code: i32,
        line: usize,
    },
    ExternalOperation {
        name: String,
        line: usize,
    },
    /// SQL-Anweisung ohne Cursor (`SELECT SINGLE`, `INTO TABLE`, `APPENDING TABLE`). `id` ist der Index in
    /// `Ir::sql_requests`, `params` die Hostvariablen in der Reihenfolge `SelectOp::params`, `target` das Ziel.
    Sql {
        id: u32,
        params: Vec<String>,
        target: String,
        line: usize,
    },
    /// `SELECT ... ENDSELECT`: Cursor, der Körper läuft je Zeile (siehe `Stmt::Sql` für die übrigen Felder)
    SqlLoop {
        id: u32,
        params: Vec<String>,
        target: String,
        body: Vec<Stmt>,
        line: usize,
    },
    /// Schreibende Open-SQL-Anweisung (`INSERT`, `UPDATE`, `DELETE`, `MODIFY`). `id` ist der Index in
    /// `Ir::sql_requests`, `params` die Hostvariablen der Anweisung in der Reihenfolge `params` der Anfrage.
    /// `target` ist der Arbeitsbereich bzw. die interne Tabelle der Zeilenquelle; leer heißt ohne Zeilenquelle.
    SqlWrite {
        id: u32,
        params: Vec<String>,
        target: String,
        line: usize,
    },
    /// `COMMIT WORK [AND WAIT]` (`rollback` false) bzw. `ROLLBACK WORK` (`rollback` true). `SY-SUBRC` wird gesetzt.
    SqlCommit {
        rollback: bool,
        line: usize,
    },
    /// Ausdrucksanweisung ohne Zuweisung, z.B. `a->m( )->n( x = 1 ).`
    ExprStmt {
        expr: Expr,
        line: usize,
    },
    Raise {
        exception: String,
        line: usize,
    },
    Try {
        body: Vec<Stmt>,
        catches: Vec<CatchClause>,
        cleanup: Vec<Stmt>,
        line: usize,
    },
    /// Dynpro-Anweisung (CALL/SET/LEAVE SCREEN, SET PF-STATUS, MESSAGE), siehe `ScreenOp`
    Screen {
        op: ScreenOp,
        line: usize,
    },
    NotSupported {
        tokens: Vec<Token>,
    },
}

/// Dynpro-Anweisung mit ihren Argumenten. Abbildung auf die Laufzeit: Spec 5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenOp {
    /// CALL SCREEN n
    Call(u32),
    /// CALL SCREEN n STARTING AT x y [ENDING AT x2 y2] (Spec 12c). Spalte x, Zeile y der linken oberen
    /// Rahmenecke; `x2`, `y2` die rechte untere Ecke. Ohne ENDING AT sind `x2` und `y2` 0 (Größe aus SIZE).
    CallModal {
        no: u32,
        x: u32,
        y: u32,
        x2: u32,
        y2: u32,
    },
    /// SET SCREEN n (n > 0)
    Set(u32),
    /// LEAVE SCREEN, auch LEAVE TO SCREEN 0
    Leave,
    /// LEAVE TO SCREEN n (n > 0)
    LeaveTo(u32),
    /// LEAVE PROGRAM
    LeaveProgram,
    /// SET PF-STATUS 'name' (Großbuchstaben; gleicher Schlüssel wie der Name im GUISTATUS-Aufruf der Laufzeit)
    PfStatus(String),
    /// MESSAGE 'text' TYPE t; `kind` ist der Großbuchstabe des Typs
    Message { kind: char, text: String },
    /// SET CURSOR FIELD f (Großbuchstaben, wie an die Laufzeit übergeben)
    SetCursor(String),
    /// GET CURSOR FIELD f: Ziel ist eine Zeichenvariable, die der Codegen über ihre Adresse übergibt
    GetCursor(Target),
    /// SET TITLEBAR 'text' (nur Literal ohne WITH)
    SetTitlebar(String),
    /// Schleife über die sichtbaren Zeilen einer Tabellenkontrolle (FR-017 Stufe A). Erzeugt der Codegen aus
    /// `LOOP AT tab [INTO wa WITH CONTROL tc]` in der Ablauflogik der `.dynp`. Die Module laufen je Zeile.
    /// PBO: `wa` ist die Arbeitsbereichsvariable, die Zeile wird hineinkopiert und danach angezeigt.
    /// PAI: `wa` ist `None`, die Eingaben stehen im Arbeitsbereich der PBO-Schleife (Spalten).
    TcLoop {
        no: u32,
        phase: Phase,
        table: String,
        wa: Option<String>,
        modules: Vec<String>,
    },
}

/// `CONTROLS name TYPE TABLEVIEW USING SCREEN n.` (FR-017). Die Steuerstruktur ist eine globale Struktur gleichen
/// Namens mit den Komponenten `top_line`, `current_line`, `lines`, `left_col`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlDecl {
    /// Name in Kleinschreibung
    pub name: String,
    pub screen: u32,
    pub line: usize,
}

/// Ziel eines Dynpro-Verweises aus dem Programm; für die Prüfung gegen die `.dynp`-Datei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenTarget {
    /// Dynpro-Nummer
    Dynpro(u32),
    /// Name des GUI-Status (Kleinschreibung)
    Status(String),
    /// Name eines Dynpro-Feldes in `SET CURSOR FIELD` (Kleinschreibung)
    Field(String),
}

/// Bezeichnung von `CALL SCREEN ... STARTING AT` in `ScreenRef::what` und Meldungen (Modalfenster, Spec 12c).
pub const MODAL_CALL: &str = "CALL SCREEN ... STARTING AT";

/// Verweis auf ein Dynpro oder einen GUI-Status aus einer Anweisung (`what`, z. B. "CALL SCREEN").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenRef {
    pub target: ScreenTarget,
    pub what: &'static str,
    pub line: usize,
}

/// Ablaufphase eines MODULE-Blocks: OUTPUT (PBO) oder INPUT (PAI).
/// `MODULE name OUTPUT ... ENDMODULE`: PBO; `MODULE name INPUT ... ENDMODULE`: PAI.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleDef {
    /// Name in Kleinschreibung
    pub name: String,
    pub phase: Phase,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatchClause {
    pub class: String,
    pub target: Option<String>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

/// Methode einer Klasse mit übersetzter Implementierung.
#[derive(Debug, Clone, PartialEq)]
pub struct RetParam {
    pub name: String,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassMethod {
    pub name: String,
    pub is_static: bool,
    pub params: Vec<Param>,
    /// RETURNING-Parameter, falls vorhanden
    pub ret: Option<RetParam>,
    pub body: Vec<Stmt>,
    pub line: usize,
    /// Methode einer globalen Klasse, die nicht übersetzt werden kann (FR-008 Stufe 2): Grund mit Zeile.
    /// Der Fehler kommt erst beim ersten Aufruf (Regel in `doc/feature-requests/FR-008-*.md`). Dann ist `body` leer.
    pub unsupported: Option<String>,
}

/// Klasse: Attribute liegen in `Ir::structs[struct_idx]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassDef {
    pub name: String,
    pub struct_idx: usize,
    pub parent: Option<ClassParent>,
    pub interfaces: Vec<InterfaceRef>,
    pub aliases: Vec<(String, String)>,
    pub is_abstract: bool,
    pub static_fields: Vec<(String, Ty)>,
    /// Sichtbarkeit der in dieser Klasse deklarierten Instanzattribute (kleingeschrieben).
    /// Attribute ohne Eintrag gelten als öffentlich, auch Interface-Attribute.
    pub attr_visibility: Vec<(String, crate::inspect::abap::Visibility)>,
    pub methods: Vec<ClassMethod>,
    /// Globale Klasse aus dem Paket (FR-008). Ihre Methoden werden nur erzeugt, wenn ein Aufruf sie erreicht.
    pub global: bool,
}

/// Interface im Programm. Die Reihenfolge in `Ir::interfaces` bestimmt die Offsets in den Methodentabellen.
#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceDef {
    /// Name in Kleinschreibung
    pub name: String,
    /// Alle Methoden einschließlich der aus Unter-Interfaces übernommenen, Name qualifiziert (`iface~methode`),
    /// sortiert nach dem qualifizierten Namen. Die Position ist der Index in der Methodentabelle.
    pub methods: Vec<InterfaceMethod>,
    /// Index der mit `INTERFACES` eingebundenen Interfaces (in `Ir::interfaces`)
    pub parents: Vec<usize>,
}

/// Methode eines Interface (Signatur wie in der Interface-Definition).
#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceMethod {
    /// Qualifizierter Name, z. B. `lif_calc~run`
    pub name: String,
    pub is_static: bool,
    pub params: Vec<Param>,
    pub ret: Option<RetParam>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceRef {
    Internal(String),
    External(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassParent {
    Internal(usize),
    External(String),
}

/// Formalparameter einer FORM. Übergabe immer per Referenz.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Ty,
    pub changing: bool,
    /// `IMPORTING`-Parameter einer Methode: schreibgeschützt, Zuweisung im Rumpf ist ein Fehler.
    pub importing: bool,
    /// `EXPORTING`-Parameter einer Methode (oder Baustein): wird mit `VALUE` beim normalen Ende zurückkopiert (FR-028).
    pub exporting: bool,
    /// `VALUE(x)`: der Rumpf arbeitet auf einer Kopie des Aktualparameters (FR-028, R1 und R2).
    pub value: bool,
}

/// Aktualparameter eines PERFORM.
#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub expr: Expr,
    pub changing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub name: String,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

/// Schlüsselwort einer Schnittstelle: im Kopf eines Bausteins (formal) oder beim `CALL FUNCTION` (aktual).
/// Formal `IMPORTING` gehört zu aktual `EXPORTING`, formal `EXPORTING` zu aktual `IMPORTING` (FR-021).
/// `TABLES` (FR-021 Stufe 2) gehört zu `TABLES` auf beiden Seiten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuncKw {
    Importing,
    Exporting,
    Changing,
    Tables,
}

impl FuncKw {
    /// Schlüsselwort in Großbuchstaben, für Meldungen.
    pub fn keyword(self) -> &'static str {
        match self {
            FuncKw::Importing => "IMPORTING",
            FuncKw::Exporting => "EXPORTING",
            FuncKw::Changing => "CHANGING",
            FuncKw::Tables => "TABLES",
        }
    }
}

/// Formalparameter eines Funktionsbausteins (FR-021 Stufe 1). `name` in Kleinschreibung.
#[derive(Debug, Clone, PartialEq)]
pub struct FuncParam {
    pub name: String,
    pub ty: Ty,
    pub kw: FuncKw,
    /// `OPTIONAL`: darf beim Aufruf fehlen. Ohne Angabe ist der Parameter Pflicht.
    pub optional: bool,
    /// `VALUE(x)` in der Kopfzeile (Altform, FR-028): der Rumpf arbeitet auf einer Kopie.
    pub value: bool,
    /// `DEFAULT literal` (FR-029, Stufe 1): Wert, den der Parameter erhält, wenn der Aufrufer ihn nicht übergibt.
    /// Nur Literale, nur bei `IMPORTING` mit `OPTIONAL`. `None`: Initialwert des Typs.
    pub default: Option<Expr>,
}

/// Aktualparameter eines `CALL FUNCTION`: Name (Kleinschreibung), Schlüsselwort des Aufrufs und Ausdruck.
#[derive(Debug, Clone, PartialEq)]
pub struct FuncActual {
    pub name: String,
    pub kw: FuncKw,
    pub expr: Expr,
}

/// Eintrag der EXCEPTIONS-Liste eines `CALL FUNCTION`: `name = number`, `OTHERS = number` mit `name` `others`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuncException {
    pub name: String,
    pub number: i32,
}

/// Funktionsbaustein einer Funktionsgruppe oder des Programms (FR-021 Stufe 1). Die Ausnahmen aus der Kopfzeile
/// (`EXCEPTIONS`) stehen in Deklarationsreihenfolge; ihre Position + 1 ist der Code, den `RAISE` setzt.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDef {
    /// Name in Kleinschreibung
    pub name: String,
    pub params: Vec<FuncParam>,
    /// Ausnahmen in Kleinschreibung
    pub exceptions: Vec<String>,
    pub body: Vec<Stmt>,
    pub line: usize,
    /// Funktionsgruppe des Bausteins als Index in `Ir::classes` (FR-024). Ihre statischen Attribute (TOP-Include)
    /// sieht der Rumpf unqualifiziert.
    pub group: Option<usize>,
}

/// Ereignis, das im Ziel nie ausgeführt wird (z.B. AT SELECTION-SCREEN ohne Selektionsmaske).
/// Der Code wird übersetzt und geprüft, aber nicht in das Programm übernommen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InactiveEvent {
    pub name: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Ir {
    pub stmts: Vec<Stmt>,
    pub inactive_events: Vec<InactiveEvent>,
    pub forms: Vec<Form>,
    /// Funktionsbausteine (FR-021) in Quellreihenfolge
    pub functions: Vec<FunctionDef>,
    pub structs: Vec<StructDef>,
    /// Index der Struktur `SYST` in `structs`. Die globale Variable `SY` hat diesen Typ, die Systemfelder `sy-...`
    /// sind ihre Komponenten.
    pub sy_struct: usize,
    pub classes: Vec<ClassDef>,
    /// Interfaces des Programms in Definitionsreihenfolge
    pub interfaces: Vec<InterfaceDef>,
    pub constants: HashMap<String, Expr>,
    pub dependencies: Vec<String>,
    /// MODULE-Blöcke (OUTPUT und INPUT) in Quellreihenfolge
    pub modules: Vec<ModuleDef>,
    /// Abbildung auf die Dynpro-Typen je Variablenname (Kleinschreibung), für `.dynp`-Prüfungen
    pub field_types: HashMap<String, FieldType>,
    /// Dynpro-Typen der Komponenten einer Struktur (Index in `structs`), in Komponentenreihenfolge.
    /// Fehlt eine Struktur, ist ihr Typ dem Dynpro nicht bekannt.
    pub struct_field_types: HashMap<usize, Vec<FieldType>>,
    /// Eingebaute Konvertierungsroutine (ALPHA, DATUM) je globaler Variable (Kleinschreibung), für Dynpro-Felder.
    pub field_conversions: HashMap<String, Conversion>,
    /// Eingebaute Konvertierungsroutinen der Komponenten je Struktur, in Komponentenreihenfolge (siehe
    /// `struct_field_types`).
    pub struct_field_conversions: HashMap<usize, Vec<Option<Conversion>>>,
    /// Verweise auf Dynpros und GUI-Status aus den Anweisungen des Programms
    pub screen_refs: Vec<ScreenRef>,
    /// Inhalt der `.dynp`-Datei; `None`, wenn keine Datei gehört. Wird nach der Prüfung gesetzt.
    pub screens: Option<DynproFile>,
    /// SQL-Anweisungen des Programms (Phase 1). Der Index ist die `id` in `Stmt::Sql` und `Stmt::SqlLoop`.
    pub sql_requests: Vec<SqlRequest>,
    /// Tabellenkontrollen des Programms (`CONTROLS ... TYPE TABLEVIEW`), in Quellreihenfolge (FR-017)
    pub controls: Vec<ControlDecl>,
    /// Variablen, deren Datenelement eine Konvertierungsklasse nennt (FR-005 Stufe 2), in Deklarationsreihenfolge
    pub class_variables: Vec<ClassVariable>,
    /// Typtabelle des Projekt-DDIC als JSON (FR-030, Stufe 3a). `None`, wenn das Projekt keinen abbildbaren Typ hat.
    /// Der Codegen legt sie als Konstante ab und registriert sie im Prolog.
    pub type_table: Option<String>,
    /// Typen des Programms (`TYPES`) für dynamische Namen in `CREATE DATA` (FR-032, Stufe 2): Name in Kleinbuchstaben
    /// (bei Klassen `klasse=>typ`) und Typ. Der Codegen registriert sie vor der Typtabelle des Projekts. Leer ohne
    /// `CREATE DATA`.
    pub program_types: Vec<(String, Ty)>,
}

/// Variable mit einer Konvertierungsklasse aus der Domäne (FR-005 Stufe 2). `name` und `class` in Kleinschreibung.
/// `ty` ist der Typ der Variablen (= Typ des Datenelements); die Dynpro-Anzeige hat dieselbe Länge.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassVariable {
    pub name: String,
    pub class: String,
    pub ty: Ty,
}

/// Konvertierungsroutine einer Domäne (FR-005): eingebaut (`ALPHA`, `DATUM`, Laufzeit in `abap_rt::output`) oder
/// Klassenroutine (Stufe 2, Name der Klasse). Erkannt wird nur in `Routine::from_name`, alle Stellen nutzen das.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routine {
    Builtin(Conversion),
    Class(String),
}

impl Routine {
    /// Routine zu dem Namen aus dem Data Dictionary. Ein Name, der keine eingebaute Routine ist, ist eine Klasse.
    pub fn from_name(name: &str) -> Self {
        match Conversion::from_routine(name) {
            Some(conversion) => Routine::Builtin(conversion),
            None => Routine::Class(name.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_bytes_of_ten_and_eleven_digits_is_six_bytes() {
        assert_eq!(packed_bytes(10), 6);
        assert_eq!(packed_bytes(11), 6);
    }

    #[test]
    fn packed_bytes_counts_two_digits_per_byte_and_a_sign_nibble() {
        assert_eq!(packed_bytes(1), 1);
        assert_eq!(packed_bytes(3), 2);
        assert_eq!(packed_bytes(15), 8);
    }

    #[test]
    fn byte_length_of_a_non_ddic_packed_field_round_trips_through_digits() {
        // `TYPE p LENGTH n` mit n Bytes hat 2n - 1 Stellen; packed_bytes führt zurück auf n.
        for n in 1..=16 {
            assert_eq!(packed_bytes(2 * n - 1), n, "LENGTH {n}");
        }
    }
}
