//! Datei-Adapter (`doc/sql-spezifikation.md`, Abschnitt 7.4, FR-022): eine Textdatei mit festem Satzaufbau für eine
//! DDIC-Tabelle. Der Satzaufbau (Felder, Breiten, Typarten, Schlüssel) kommt aus dem Übersetzungslauf und steht in
//! `SqlRequest::layout`. Der Adapter bildet ihn nicht selbst ab.
//!
//! Dateiformat (Festlegungen, Auftrag 2026-12-01):
//! - UTF-8. Breiten zählen Zeichen (Unicode-Skalarwerte), nicht Bytes.
//! - Jeder Satz endet mit LF. Die Datei hat keine anderen Steuerzeichen: kein CR, kein TAB, kein U+0000 bis U+001F
//!   außer LF und kein U+007F. Eine letzte Zeile ohne LF ist ein Fehler.
//! - Obergrenze der Dateigröße `max_bytes` (Standard 16 MiB). Sie wird vor dem Lesen per Metadaten geprüft.
//! - Felder: `c` rechts mit Leerzeichen, `n` links mit `0`, `d` (8) und `t` (6) links mit `0`. Nur Ziffern bei `n`, `d`, `t`.
//!
//! Ablauf:
//! - Die Datei wird beim ersten Zugriff (SELECT oder INSERT) gelesen und geprüft, dann im Speicher gehalten.
//! - `INSERT` legt Sätze in einen Puffer der Verbindung. `COMMIT WORK` prüft die Datei erneut, hängt die Sätze an
//!   und ruft `sync_all` auf. `ROLLBACK WORK` verwirft den Puffer. Ein Programmende ohne COMMIT verwirft ihn (Kern).
//! - `SELECT` sieht die Sätze der Datei und den Puffer derselben LUW. Die Reihenfolge ist die Dateireihenfolge, danach
//!   die gepufferten Sätze in der Reihenfolge des INSERT.
//! - Fehlt die Datei beim SELECT, ist das ein Laufzeitfehler mit Pfad. Ein `INSERT` legt die Datei beim COMMIT an
//!   (das Elternverzeichnis muss existieren).
//!
//! Vergleiche und Dubletten (Annahmen, nicht gegen den ABAP-Standard belegt, siehe Spezifikation, Abschnitt 18.2):
//! - Zeichenfelder: nachgestellte Leerzeichen werden ignoriert, der kürzere Operand wird mit Leerzeichen aufgefüllt.
//! - `n`, `d`, `t` im Vergleich: der andere Operand muss aus Ziffern bestehen und darf nicht länger als die Spalte sein.
//!   Er wird links mit `0` auf die Spaltenlänge gebracht. Sonst Fehler.
//! - Sortierung nach Unicode-Skalarwerten des gespeicherten Textes, stabil.
//! - Dublette: Vergleich der Schlüsselfelder nach Auffüllung, also `AB` und `AB ` sind gleich.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use abap_sql_ir::{
    CharType, CmpOp, Expr, InsertOp, LayoutField, RowField, SelectOp, SqlOp, SqlRequest,
    TableLayout, Value as IrValue,
};

use super::adapter::{
    operation_name, Capabilities, CursorId, Outcome, ParamValue, RawValue, SqlAdapter, SqlError,
};

/// Ein Satz: der Text je Feld des Layouts, in Reihenfolge des Layouts. Jeder Text hat genau die Breite des Feldes.
type Record = Vec<String>;

/// Datei-Adapter für eine Tabelle. Eine Datei-Verbindung bedient genau eine Tabelle (Konfiguration).
pub struct FileAdapter {
    path: PathBuf,
    /// DDIC-Name der Tabelle in Großbuchstaben
    table: String,
    max_bytes: u64,
    capabilities: Capabilities,
    /// Satzlayout, beim ersten Zugriff aus der IR übernommen. `None`: noch nicht gelesen.
    layout: Option<TableLayout>,
    /// Sätze der Datei. `None`: die Datei fehlt.
    committed: Option<Vec<Record>>,
    /// Schlüssel der Sätze in der Datei (nur bei Tabellen mit Schlüssel)
    committed_keys: HashSet<Vec<String>>,
    /// Gepufferte Sätze der laufenden LUW, in der Reihenfolge des INSERT
    pending: Vec<Record>,
    /// Schlüssel der gepufferten Sätze
    pending_keys: HashSet<Vec<String>>,
    cursors: HashMap<CursorId, VecDeque<Vec<RawValue>>>,
    next_cursor: CursorId,
}

impl FileAdapter {
    /// Adapter für die Datei `path` mit der DDIC-Tabelle `table`. Die Datei wird erst beim ersten Zugriff gelesen.
    pub fn open(path: &Path, table: &str, max_bytes: u64) -> FileAdapter {
        FileAdapter {
            path: path.to_path_buf(),
            table: table.to_uppercase(),
            max_bytes,
            capabilities: Capabilities::file(),
            layout: None,
            committed: None,
            committed_keys: HashSet::new(),
            pending: Vec::new(),
            pending_keys: HashSet::new(),
            cursors: HashMap::new(),
            next_cursor: 1,
        }
    }

    /// Das Layout der Anfrage übernehmen. Beim ersten Zugriff wird die Datei gelesen und geprüft. Spätere Anfragen
    /// müssen dasselbe Layout haben.
    fn load(&mut self, req: &SqlRequest) -> Result<(), SqlError> {
        let layout = self.layout_of(req)?;
        if let Some(loaded) = &self.layout {
            if *loaded == layout {
                return Ok(());
            }
            return Err(SqlError::invalid(format!(
                "layout of table {} differs between statements",
                self.table
            )));
        }
        let committed = read_records(&self.path, &layout, self.max_bytes)?;
        self.committed_keys = keys_of(&layout, committed.as_deref().unwrap_or(&[]));
        self.committed = committed;
        self.layout = Some(layout);
        Ok(())
    }

    /// Das Layout der Anfrage. Fehlt es, ist das ein Laufzeitfehler (`no DDIC layout`).
    fn layout_of(&self, req: &SqlRequest) -> Result<TableLayout, SqlError> {
        match &req.layout {
            Some(layout) if layout.table == self.table => Ok(layout.clone()),
            Some(layout) => Err(SqlError::invalid(format!(
                "table {} is not served by this file connection (table {})",
                layout.table, self.table
            ))),
            None => Err(SqlError::invalid(format!(
                "no DDIC layout for table {}",
                self.table
            ))),
        }
    }

    /// `SELECT` gegen die Sätze der Datei und den Puffer. Das Ergebnis ist eine Momentaufnahme.
    fn select_rows(
        &self,
        select: &SelectOp,
        params: &[ParamValue],
    ) -> Result<Vec<Vec<RawValue>>, SqlError> {
        let Some(committed) = &self.committed else {
            return Err(SqlError::db(format!(
                "file not found: {}",
                self.path.display()
            )));
        };
        let layout = self
            .layout
            .as_ref()
            .ok_or_else(|| SqlError::invalid(format!("no DDIC layout for table {}", self.table)))?;
        let scan = Scan { layout, params };
        let mut matching: Vec<&Record> = Vec::new();
        for record in committed.iter().chain(self.pending.iter()) {
            if let Some(filter) = &select.filter {
                if !scan.matches(filter, record)? {
                    continue;
                }
            }
            matching.push(record);
        }
        let mut order = Vec::with_capacity(select.order_by.len());
        for item in &select.order_by {
            order.push((scan.column_index(&item.column)?, item.descending));
        }
        // sort_by ist stabil: gleiche Schlüssel bleiben in Reihenfolge der Datei
        matching.sort_by(|a, b| {
            let a: &Record = a;
            let b: &Record = b;
            for (index, descending) in &order {
                let ord = a[*index].cmp(&b[*index]);
                let ord = if *descending { ord.reverse() } else { ord };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        });
        if let Some(limit) = select.up_to {
            matching.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        }
        let mut columns = Vec::with_capacity(select.columns.len());
        for column in &select.columns {
            columns.push(scan.column_index(&column.name)?);
        }
        Ok(matching
            .iter()
            .map(|record| {
                columns
                    .iter()
                    .map(|&index| RawValue::Text(record[index].clone()))
                    .collect()
            })
            .collect())
    }

    /// `INSERT` eines Satzes in den Puffer. Prüft Format und Dublette, ohne den Puffer vorher zu ändern.
    fn insert(&mut self, insert: &InsertOp, params: &[ParamValue]) -> Result<Outcome, SqlError> {
        let layout = self
            .layout
            .clone()
            .ok_or_else(|| SqlError::invalid(format!("no DDIC layout for table {}", self.table)))?;
        let record = record_of(&layout, &insert.rows.fields, params)?;
        let key = key_of(&layout, &record);
        if has_key(&layout) {
            if self.committed_keys.contains(&key) || self.pending_keys.contains(&key) {
                return Err(SqlError::duplicate("duplicate key"));
            }
            self.pending_keys.insert(key);
        }
        self.pending.push(record);
        Ok(Outcome {
            rows: Vec::new(),
            dbcnt: 1,
        })
    }
}

impl SqlAdapter for FileAdapter {
    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn check(&self, req: &SqlRequest) -> Result<(), SqlError> {
        self.layout_of(req).map(|_| ())
    }

    fn execute(&mut self, req: &SqlRequest, params: &[ParamValue]) -> Result<Outcome, SqlError> {
        match &req.op {
            SqlOp::Select(select) => {
                self.load(req)?;
                let rows = self.select_rows(select, params)?;
                Ok(Outcome { rows, dbcnt: 0 })
            }
            SqlOp::Insert(insert) => {
                self.load(req)?;
                self.insert(insert, params)
            }
            _ => Err(SqlError::capability(format!(
                "{} is not supported by the file adapter",
                operation_name(req)
            ))),
        }
    }

    fn open_cursor(
        &mut self,
        req: &SqlRequest,
        params: &[ParamValue],
    ) -> Result<CursorId, SqlError> {
        let SqlOp::Select(select) = &req.op else {
            return Err(SqlError::capability(format!(
                "{} is not supported by the file adapter",
                operation_name(req)
            )));
        };
        self.load(req)?;
        let rows = self.select_rows(select, params)?;
        let id = self.next_cursor;
        self.next_cursor += 1;
        self.cursors.insert(id, rows.into());
        Ok(id)
    }

    fn fetch(&mut self, cur: CursorId) -> Result<Option<Vec<RawValue>>, SqlError> {
        let rows = self
            .cursors
            .get_mut(&cur)
            .ok_or_else(|| SqlError::protocol(format!("unknown cursor {cur}")))?;
        Ok(rows.pop_front())
    }

    fn close_cursor(&mut self, cur: CursorId) {
        self.cursors.remove(&cur);
    }

    fn begin(&mut self) -> Result<(), SqlError> {
        // Der Puffer entsteht beim ersten INSERT. Eine LUW braucht keine Aktion am Dateisystem.
        Ok(())
    }

    fn commit(&mut self) -> Result<(), SqlError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let layout = self
            .layout
            .clone()
            .ok_or_else(|| SqlError::invalid(format!("no DDIC layout for table {}", self.table)))?;
        // Vor dem Anhängen erneut lesen und prüfen: die Datei kann sich seit dem letzten Lesen geändert haben.
        let fresh = read_records(&self.path, &layout, self.max_bytes)?;
        let existing = fresh.as_deref().unwrap_or(&[]);
        if has_key(&layout) {
            let existing_keys = keys_of(&layout, existing);
            for record in &self.pending {
                if existing_keys.contains(&key_of(&layout, record)) {
                    return Err(SqlError::db(format!(
                        "duplicate key in file {}",
                        self.path.display()
                    )));
                }
            }
        }
        let mut bytes = Vec::new();
        for record in &self.pending {
            bytes.extend_from_slice(record.concat().as_bytes());
            bytes.push(b'\n');
        }
        let current = match fs::metadata(&self.path) {
            Ok(meta) => meta.len(),
            Err(_) => 0,
        };
        if current + bytes.len() as u64 > self.max_bytes {
            return Err(SqlError::db(format!(
                "file {} would exceed the limit of {} bytes (max_bytes)",
                self.path.display(),
                self.max_bytes
            )));
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| SqlError::db(format!("cannot write file {}: {e}", self.path.display())))?;
        file.write_all(&bytes)
            .map_err(|e| SqlError::db(format!("cannot write file {}: {e}", self.path.display())))?;
        // Der Zustand folgt dem geschriebenen Inhalt, bevor der Plattenspeicher gesichert wird.
        let mut records = fresh.unwrap_or_default();
        records.append(&mut self.pending);
        self.committed_keys = keys_of(&layout, &records);
        self.committed = Some(records);
        self.pending_keys.clear();
        file.sync_all()
            .map_err(|e| SqlError::db(format!("cannot sync file {}: {e}", self.path.display())))
    }

    fn rollback(&mut self) -> Result<(), SqlError> {
        self.pending.clear();
        self.pending_keys.clear();
        Ok(())
    }
}

/// Liest die Datei und prüft sie gegen das Layout. `None`, wenn die Datei fehlt.
fn read_records(
    path: &Path,
    layout: &TableLayout,
    max_bytes: u64,
) -> Result<Option<Vec<Record>>, SqlError> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(SqlError::db(format!(
                "cannot read file {}: {e}",
                path.display()
            )))
        }
    };
    if meta.len() > max_bytes {
        return Err(size_error(path, meta.len(), max_bytes));
    }
    let bytes = fs::read(path)
        .map_err(|e| SqlError::db(format!("cannot read file {}: {e}", path.display())))?;
    if bytes.len() as u64 > max_bytes {
        return Err(size_error(path, bytes.len() as u64, max_bytes));
    }
    parse_records(&bytes, layout, path).map(Some)
}

fn size_error(path: &Path, size: u64, max_bytes: u64) -> SqlError {
    SqlError::db(format!(
        "file {} has {size} bytes, the limit is {max_bytes} bytes (max_bytes)",
        path.display()
    ))
}

/// Meldung zu einer Stelle der Datei: Pfad und Zeilennummer (ab 1).
fn data_error(path: &Path, line: usize, reason: impl AsRef<str>) -> SqlError {
    SqlError::db(format!(
        "invalid data in {} at line {line}: {}",
        path.display(),
        reason.as_ref()
    ))
}

/// Zeilennummer (ab 1) der Byte-Position `pos` in `bytes`: Zahl der LF davor plus eins.
fn line_of(bytes: &[u8], pos: usize) -> usize {
    1 + bytes[..pos.min(bytes.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
}

/// Prüft den Inhalt einer Datei und zerlegt ihn in Sätze. Jede Meldung nennt Pfad und Zeilennummer.
fn parse_records(bytes: &[u8], layout: &TableLayout, path: &Path) -> Result<Vec<Record>, SqlError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| data_error(path, line_of(bytes, e.valid_up_to()), "not valid UTF-8"))?;
    let mut line = 1;
    for c in text.chars() {
        if c == '\n' {
            line += 1;
        } else if (c as u32) < 0x20 || c as u32 == 0x7f {
            return Err(data_error(
                path,
                line,
                format!(
                    "control character U+{:04X} is not allowed (only LF ends a record)",
                    c as u32
                ),
            ));
        }
    }
    let total: usize = layout.fields.iter().map(|f| f.length as usize).sum();
    let mut records = Vec::new();
    for (index, piece) in text.split_inclusive('\n').enumerate() {
        let line = index + 1;
        let Some(body) = piece.strip_suffix('\n') else {
            return Err(data_error(
                path,
                line,
                "the last record has no LF at its end",
            ));
        };
        let chars: Vec<char> = body.chars().collect();
        if chars.len() != total {
            return Err(data_error(
                path,
                line,
                format!("record has {} characters, expected {total}", chars.len()),
            ));
        }
        records.push(split_fields(&chars, layout, path, line)?);
    }
    Ok(records)
}

/// Zerlegt einen Satz in die Felder des Layouts. Numerische Felder müssen aus Ziffern bestehen.
fn split_fields(
    chars: &[char],
    layout: &TableLayout,
    path: &Path,
    line: usize,
) -> Result<Record, SqlError> {
    let mut record = Vec::with_capacity(layout.fields.len());
    let mut start = 0;
    for field in &layout.fields {
        let end = start + field.length as usize;
        let value: String = chars[start..end].iter().collect();
        if is_numeric(field.kind) && !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(data_error(
                path,
                line,
                format!("field {} is not numeric", field.name),
            ));
        }
        record.push(value);
        start = end;
    }
    Ok(record)
}

/// Typarten mit Ziffern: `n`, `d`, `t`.
fn is_numeric(kind: CharType) -> bool {
    matches!(kind, CharType::Numc | CharType::Dats | CharType::Tims)
}

/// Zeichen, die in der Datei nicht vorkommen dürfen: U+0000 bis U+001F und U+007F.
fn is_control(c: char) -> bool {
    (c as u32) < 0x20 || c as u32 == 0x7f
}

/// Der Satz für einen INSERT. Jedes Feld des Layouts bekommt den Wert aus der Zeilenquelle. Fehlt die Spalte in
/// der Zeile, gilt der Initialwert. Der Wert `params[j]` gehört zum Feld `fields[j]` der Zeilenquelle.
fn record_of(
    layout: &TableLayout,
    fields: &[RowField],
    params: &[ParamValue],
) -> Result<Record, SqlError> {
    let mut record = Vec::with_capacity(layout.fields.len());
    for field in &layout.fields {
        let position = fields
            .iter()
            .position(|f| f.column.eq_ignore_ascii_case(&field.name));
        let text = match position {
            Some(j) => Some(match params.get(j) {
                Some(ParamValue::Text(text)) => text.clone(),
                Some(ParamValue::Int(value)) => value.to_string(),
                None => {
                    return Err(SqlError::invalid(format!(
                        "missing value for field {}",
                        field.name
                    )))
                }
            }),
            None => None,
        };
        record.push(format_field(field, text.as_deref())?);
    }
    Ok(record)
}

/// Der Feldtext für eine Schreibanweisung nach den Regeln der Typart. `None` ist der Initialwert.
fn format_field(field: &LayoutField, value: Option<&str>) -> Result<String, SqlError> {
    let width = field.length as usize;
    let Some(value) = value else {
        return Ok(initial_field(field));
    };
    if let Some(c) = value.chars().find(|c| is_control(*c)) {
        return Err(SqlError::db(format!(
            "value of field {} contains the control character U+{:04X}",
            field.name, c as u32
        )));
    }
    let text = value.trim_end_matches(' ');
    match field.kind {
        CharType::Char => {
            let count = text.chars().count();
            if count > width {
                return Err(SqlError::db(format!(
                    "value of field {} is {count} characters long, the field holds {width}",
                    field.name
                )));
            }
            Ok(format!("{text}{}", " ".repeat(width - count)))
        }
        CharType::Numc => {
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(SqlError::db(format!(
                    "value of field {} is not numeric: '{text}'",
                    field.name
                )));
            }
            digits_padded(field, text, width)
        }
        CharType::Dats | CharType::Tims => {
            if text.is_empty() {
                return Ok(initial_field(field));
            }
            if !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(SqlError::db(format!(
                    "value of field {} is not numeric: '{text}'",
                    field.name
                )));
            }
            digits_padded(field, text, width)
        }
    }
}

/// Ziffernfeld mit Länge `width`, links mit `0` aufgefüllt. Ein längerer Wert ist ein Fehler.
fn digits_padded(field: &LayoutField, text: &str, width: usize) -> Result<String, SqlError> {
    let count = text.chars().count();
    if count > width {
        return Err(SqlError::db(format!(
            "value of field {} is {count} characters long, the field holds {width}",
            field.name
        )));
    }
    Ok(format!("{text:0>width$}"))
}

/// Initialwert eines Feldes: `c` aus Leerzeichen, `n`, `d` und `t` aus Nullen.
fn initial_field(field: &LayoutField) -> String {
    let width = field.length as usize;
    match field.kind {
        CharType::Char => " ".repeat(width),
        CharType::Numc | CharType::Dats | CharType::Tims => "0".repeat(width),
    }
}

/// Ob die Tabelle Schlüsselfelder hat. Ohne Schlüssel gibt es keine Dublettenprüfung.
fn has_key(layout: &TableLayout) -> bool {
    layout.fields.iter().any(|f| f.key)
}

/// Schlüssel eines Satzes: die Schlüsselfelder, bei `c` ohne nachgestellte Leerzeichen.
fn key_of(layout: &TableLayout, record: &[String]) -> Vec<String> {
    layout
        .fields
        .iter()
        .zip(record)
        .filter(|(field, _)| field.key)
        .map(|(field, value)| match field.kind {
            CharType::Char => value.trim_end_matches(' ').to_string(),
            _ => value.clone(),
        })
        .collect()
}

/// Die Schlüssel aller Sätze. Ohne Schlüsselfelder bleibt die Menge leer.
fn keys_of(layout: &TableLayout, records: &[Record]) -> HashSet<Vec<String>> {
    if !has_key(layout) {
        return HashSet::new();
    }
    records.iter().map(|r| key_of(layout, r)).collect()
}

/// Auswertung der Bedingungen gegen einen Satz.
struct Scan<'a> {
    layout: &'a TableLayout,
    params: &'a [ParamValue],
}

/// Ein Operand eines Vergleichs. `kind` ist Typart und Breite, wenn der Wert aus einer Spalte kommt.
struct Operand {
    text: String,
    kind: Option<(CharType, usize)>,
}

impl Scan<'_> {
    /// Position einer Spalte im Layout (ohne Unterschied der Groß- und Kleinschreibung).
    fn column_index(&self, name: &str) -> Result<usize, SqlError> {
        self.layout
            .fields
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                SqlError::invalid(format!(
                    "unknown column {name} in table {}",
                    self.layout.table
                ))
            })
    }

    /// Wert eines Ausdrucks für den Vergleich: Spalte, Hostvariable oder Konstante.
    fn operand(&self, expr: &Expr, record: &Record) -> Result<Operand, SqlError> {
        match expr {
            Expr::Column { name } => {
                let index = self.column_index(name)?;
                let field = &self.layout.fields[index];
                Ok(Operand {
                    text: record[index].clone(),
                    kind: Some((field.kind, field.length as usize)),
                })
            }
            Expr::Param { index } => match self.params.get(*index as usize) {
                Some(ParamValue::Text(text)) => Ok(Operand {
                    text: text.clone(),
                    kind: None,
                }),
                Some(ParamValue::Int(value)) => Ok(Operand {
                    text: value.to_string(),
                    kind: None,
                }),
                None => Err(SqlError::invalid(format!(
                    "host variable index {index} is out of range"
                ))),
            },
            Expr::Literal { value } => Ok(Operand {
                text: match value {
                    IrValue::Int { value } => value.to_string(),
                    IrValue::Char { value } => value.clone(),
                },
                kind: None,
            }),
            _ => Err(SqlError::invalid("expression is not a value")),
        }
    }

    /// Ob ein Satz die Bedingung erfüllt.
    fn matches(&self, expr: &Expr, record: &Record) -> Result<bool, SqlError> {
        match expr {
            Expr::Compare { op, left, right } => {
                let ord = compare(&self.operand(left, record)?, &self.operand(right, record)?)?;
                Ok(match op {
                    CmpOp::Eq => ord == Ordering::Equal,
                    CmpOp::Ne => ord != Ordering::Equal,
                    CmpOp::Lt => ord == Ordering::Less,
                    CmpOp::Le => ord != Ordering::Greater,
                    CmpOp::Gt => ord == Ordering::Greater,
                    CmpOp::Ge => ord != Ordering::Less,
                })
            }
            Expr::Between { value, low, high } => {
                let value = self.operand(value, record)?;
                let low = compare(&value, &self.operand(low, record)?)?;
                let high = compare(&value, &self.operand(high, record)?)?;
                Ok(low != Ordering::Less && high != Ordering::Greater)
            }
            Expr::In { value, list } => {
                let value = self.operand(value, record)?;
                for item in list {
                    if compare(&value, &self.operand(item, record)?)? == Ordering::Equal {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Expr::And { left, right } => {
                Ok(self.matches(left, record)? && self.matches(right, record)?)
            }
            Expr::Or { left, right } => {
                Ok(self.matches(left, record)? || self.matches(right, record)?)
            }
            Expr::Not { operand } => Ok(!self.matches(operand, record)?),
            Expr::Like { .. } => Err(SqlError::capability(
                "LIKE is not supported by the file adapter",
            )),
            Expr::Column { .. } | Expr::Param { .. } | Expr::Literal { .. } => {
                Err(SqlError::invalid("a value is used as a condition"))
            }
        }
    }
}

/// Vergleich zweier Operanden (Annahmen, Abschnitt 18.2 der Spezifikation). Ist ein Operand `n`, `d` oder `t`,
/// vergleichen beide Ziffernwerte auf der Breite des Feldes. Sonst gilt der Zeichenvergleich mit Auffüllung.
fn compare(left: &Operand, right: &Operand) -> Result<Ordering, SqlError> {
    let numeric = [left.kind, right.kind]
        .into_iter()
        .flatten()
        .filter(|(kind, _)| is_numeric(*kind))
        .max_by_key(|(_, width)| *width);
    match numeric {
        Some((kind, width)) => {
            let l = numeric_text(left, kind, width)?;
            let r = numeric_text(right, kind, width)?;
            Ok(l.cmp(&r))
        }
        None => Ok(compare_padded(&left.text, &right.text)),
    }
}

/// Ziffernwert eines Operanden auf der Breite `width`, links mit `0` aufgefüllt. Nachgestellte Leerzeichen zählen
/// nicht. Sonst (keine Ziffern oder zu lang) ist der Vergleich nicht definiert.
fn numeric_text(operand: &Operand, kind: CharType, width: usize) -> Result<String, SqlError> {
    let text = operand.text.trim_end_matches(' ');
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || text.chars().count() > width {
        return Err(SqlError::invalid(format!(
            "comparison of '{text}' with {} of length {width} is not defined for the file adapter (digits only, at most {width} characters)",
            kind_name(kind)
        )));
    }
    Ok(format!("{text:0>width$}"))
}

/// Name der Typart für Meldungen.
fn kind_name(kind: CharType) -> &'static str {
    match kind {
        CharType::Char => "CHAR",
        CharType::Numc => "NUMC",
        CharType::Dats => "DATS",
        CharType::Tims => "TIMS",
    }
}

/// Zeichenvergleich mit Auffüllung: der kürzere Text wird rechts mit Leerzeichen ergänzt. Verglichen wird nach
/// Unicode-Skalarwerten.
fn compare_padded(a: &str, b: &str) -> Ordering {
    let mut left = a.chars();
    let mut right = b.chars();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (x, y) => {
                let ord = x.unwrap_or(' ').cmp(&y.unwrap_or(' '));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use abap_sql_ir::{
        AbapType, CmpOp, Expr, InsertOp, LayoutField, OrderItem, Param, ResultColumn, ResultMode,
        RowField, RowMode, RowSource, SelectOp, Value as IrValue, IR_VERSION,
    };

    use super::*;

    fn field(name: &str, length: u32, kind: CharType, key: bool) -> LayoutField {
        LayoutField {
            name: name.into(),
            length,
            kind,
            key,
        }
    }

    /// ZFLUG: CARRID c(3) Schlüssel, CONNID n(4) Schlüssel, FLDATE d(8), TEXT c(5)
    fn layout() -> TableLayout {
        TableLayout {
            table: "ZFLUG".into(),
            fields: vec![
                field("carrid", 3, CharType::Char, true),
                field("connid", 4, CharType::Numc, true),
                field("fldate", 8, CharType::Dats, false),
                field("text", 5, CharType::Char, false),
            ],
        }
    }

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("abap-rt-file-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn lines(records: &[&str]) -> String {
        records.iter().map(|r| format!("{r}\n")).collect()
    }

    fn parse(text: &str, layout: &TableLayout) -> Result<Vec<Record>, SqlError> {
        parse_records(text.as_bytes(), layout, Path::new("zflug.txt"))
    }

    fn message(result: Result<Vec<Record>, SqlError>) -> String {
        result.expect_err("must fail").message
    }

    #[test]
    fn records_are_split_into_fields_by_character_offsets() {
        let records = parse(&lines(&["LH 040020261201ABCDE"]), &layout()).expect("parses");
        assert_eq!(
            records,
            vec![vec![
                "LH ".to_string(),
                "0400".to_string(),
                "20261201".to_string(),
                "ABCDE".to_string()
            ]]
        );
    }

    #[test]
    fn umlaut_counts_as_one_character_not_two_bytes() {
        // Feld carrid c(3): "ÄÖÜ" ist drei Zeichen, aber sechs Bytes.
        let layout = TableLayout {
            table: "ZT".into(),
            fields: vec![field("carrid", 3, CharType::Char, false)],
        };
        let records = parse("ÄÖÜ\n", &layout).expect("three characters fit");
        assert_eq!(records, vec![vec!["ÄÖÜ".to_string()]]);
    }

    #[test]
    fn record_with_bytes_of_the_right_count_but_fewer_characters_is_rejected() {
        // "ÄÖ" hat vier Bytes, aber zwei Zeichen; die Breite 3 wird nicht erreicht.
        let layout = TableLayout {
            table: "ZT".into(),
            fields: vec![field("carrid", 3, CharType::Char, false)],
        };
        let err = message(parse("ÄÖ\n", &layout));
        assert!(err.contains("record has 2 characters, expected 3"), "{err}");
    }

    #[test]
    fn carriage_return_is_rejected_with_line_number() {
        let err = message(parse("LH 040020261201ABCDE\r\n", &layout()));
        assert!(err.contains("U+000D"), "{err}");
        assert!(err.contains("at line 1"), "{err}");
    }

    #[test]
    fn tab_is_rejected_with_line_number() {
        let text = format!("{}\n{}\n", "LH 040020261201ABCDE", "LH\t40020261201ABCDE");
        let err = message(parse(&text, &layout()));
        assert!(err.contains("U+0009"), "{err}");
        assert!(err.contains("at line 2"), "{err}");
    }

    #[test]
    fn nul_byte_is_rejected_as_binary_content() {
        let mut bytes = b"LH 040020261201ABCDE\n".to_vec();
        bytes[2] = 0;
        let err = parse_records(&bytes, &layout(), Path::new("zflug.txt")).unwrap_err();
        assert!(err.message.contains("U+0000"), "{}", err.message);
    }

    #[test]
    fn delete_character_is_rejected() {
        let err = message(parse("LH\u{7f}0400 20261201ABCDE\n", &layout()));
        assert!(err.contains("U+007F"), "{err}");
    }

    #[test]
    fn invalid_utf8_is_rejected_with_line_of_the_bad_byte() {
        let mut bytes = b"LH 040020261201ABCDE\n".to_vec();
        bytes.extend_from_slice(b"LH 04002026120");
        bytes.push(0xff);
        bytes.extend_from_slice(b"1ABCDE\n");
        let err = parse_records(&bytes, &layout(), Path::new("zflug.txt")).unwrap_err();
        assert!(err.message.contains("not valid UTF-8"), "{}", err.message);
        assert!(err.message.contains("at line 2"), "{}", err.message);
    }

    #[test]
    fn last_record_without_lf_is_rejected() {
        let text = "LH 040020261201ABCDE\nLH 040020261201ABCDE";
        let err = message(parse(text, &layout()));
        assert!(err.contains("no LF at its end"), "{err}");
        assert!(err.contains("at line 2"), "{err}");
    }

    #[test]
    fn short_record_is_a_length_error_with_line_number() {
        let text = lines(&["LH 040020261201ABCDE", "LH 04002026120"]);
        let err = message(parse(&text, &layout()));
        assert!(err.contains("at line 2"), "{err}");
        assert!(
            err.contains("record has 14 characters, expected 20"),
            "{err}"
        );
    }

    #[test]
    fn long_record_is_a_length_error() {
        let err = message(parse(&lines(&["LH 040020261201ABCDEF"]), &layout()));
        assert!(
            err.contains("record has 21 characters, expected 20"),
            "{err}"
        );
    }

    #[test]
    fn non_digit_in_numeric_field_of_a_record_is_rejected() {
        let err = message(parse(&lines(&["LH 04X020261201ABCDE"]), &layout()));
        assert!(err.contains("field connid is not numeric"), "{err}");
    }

    #[test]
    fn empty_file_has_no_records() {
        assert!(parse("", &layout()).expect("empty file").is_empty());
    }

    #[test]
    fn char_value_is_padded_with_blanks_on_the_right() {
        let f = field("carrid", 3, CharType::Char, false);
        assert_eq!(format_field(&f, Some("LH")).unwrap(), "LH ");
        assert_eq!(format_field(&f, Some("")).unwrap(), "   ");
        assert_eq!(format_field(&f, None).unwrap(), "   ");
    }

    #[test]
    fn numc_value_is_padded_with_zeros_on_the_left() {
        let f = field("connid", 4, CharType::Numc, false);
        assert_eq!(format_field(&f, Some("400")).unwrap(), "0400");
        assert_eq!(format_field(&f, None).unwrap(), "0000");
    }

    #[test]
    fn numc_empty_value_is_an_error() {
        let f = field("connid", 4, CharType::Numc, false);
        let err = format_field(&f, Some("")).unwrap_err();
        assert!(err.message.contains("is not numeric"), "{}", err.message);
    }

    #[test]
    fn date_is_padded_with_zeros_and_empty_gives_the_initial_value() {
        let f = field("fldate", 8, CharType::Dats, false);
        assert_eq!(format_field(&f, Some("20261201")).unwrap(), "20261201");
        assert_eq!(format_field(&f, Some("1201")).unwrap(), "00001201");
        assert_eq!(format_field(&f, Some("")).unwrap(), "00000000");
        assert_eq!(format_field(&f, None).unwrap(), "00000000");
    }

    #[test]
    fn time_is_padded_with_zeros_and_empty_gives_the_initial_value() {
        let f = field("uzeit", 6, CharType::Tims, false);
        assert_eq!(format_field(&f, Some("930")).unwrap(), "000930");
        assert_eq!(format_field(&f, Some("")).unwrap(), "000000");
    }

    #[test]
    fn date_with_letters_is_rejected() {
        let f = field("fldate", 8, CharType::Dats, false);
        let err = format_field(&f, Some("2026-12")).unwrap_err();
        assert!(err.message.contains("is not numeric"), "{}", err.message);
    }

    #[test]
    fn value_longer_than_the_field_is_rejected_for_each_type() {
        let c = field("carrid", 3, CharType::Char, false);
        let n = field("connid", 4, CharType::Numc, false);
        let d = field("fldate", 8, CharType::Dats, false);
        let t = field("uzeit", 6, CharType::Tims, false);
        assert!(format_field(&c, Some("ABCD")).is_err());
        assert!(format_field(&n, Some("12345")).is_err());
        assert!(format_field(&d, Some("202612011")).is_err());
        assert!(format_field(&t, Some("1234567")).is_err());
    }

    #[test]
    fn value_with_control_character_is_rejected_so_the_file_stays_valid() {
        let c = field("text", 5, CharType::Char, false);
        let err = format_field(&c, Some("A\tB")).unwrap_err();
        assert!(err.message.contains("U+0009"), "{}", err.message);
    }

    #[test]
    fn trailing_blanks_of_a_value_do_not_count_as_overflow() {
        let c = field("carrid", 3, CharType::Char, false);
        assert_eq!(format_field(&c, Some("LH    ")).unwrap(), "LH ");
    }

    #[test]
    fn key_ignores_trailing_blanks_of_char_fields() {
        let key_a = key_of(
            &layout(),
            &[
                "AB ".into(),
                "0001".into(),
                "00000000".into(),
                "     ".into(),
            ],
        );
        let key_b = key_of(
            &layout(),
            &[
                "AB".into(),
                "0001".into(),
                "00000000".into(),
                "     ".into(),
            ],
        );
        assert_eq!(key_a, key_b);
    }

    #[test]
    fn char_comparison_ignores_trailing_blanks_and_pads_the_shorter_side() {
        assert_eq!(compare_padded("AB", "AB "), Ordering::Equal);
        assert_eq!(compare_padded("AB", "AB!"), Ordering::Less);
        assert_eq!(compare_padded("AB", "AB\u{1}"), Ordering::Greater);
        assert_eq!(compare_padded("ÄB", "ÄC"), Ordering::Less);
    }

    #[test]
    fn numeric_comparison_pads_with_zeros_and_requires_digits() {
        let numc = Operand {
            text: "0400".into(),
            kind: Some((CharType::Numc, 4)),
        };
        let host = Operand {
            text: "400".into(),
            kind: None,
        };
        assert_eq!(compare(&numc, &host).unwrap(), Ordering::Equal);
        let bad = Operand {
            text: "4A".into(),
            kind: None,
        };
        let err = compare(&numc, &bad).unwrap_err();
        assert!(
            err.message.contains(
                "comparison of '4A' with NUMC of length 4 is not defined for the file adapter"
            ),
            "{}",
            err.message
        );
        let too_long = Operand {
            text: "04000".into(),
            kind: None,
        };
        assert!(compare(&numc, &too_long).is_err());
    }

    fn request(op: SqlOp, layout: Option<TableLayout>) -> SqlRequest {
        SqlRequest {
            ir_version: IR_VERSION,
            line: 3,
            connection: "DEFAULT".into(),
            layout,
            op,
        }
    }

    fn select(filter: Option<Expr>, order: Vec<OrderItem>, up_to: Option<u64>) -> SelectOp {
        SelectOp {
            table: "ZFLUG".into(),
            columns: vec![
                ResultColumn {
                    name: "carrid".into(),
                    source: AbapType::Char {
                        length: 3,
                        dtype: CharType::Char,
                    },
                    target: AbapType::Char {
                        length: 3,
                        dtype: CharType::Char,
                    },
                    offset: 0,
                },
                ResultColumn {
                    name: "connid".into(),
                    source: AbapType::Char {
                        length: 4,
                        dtype: CharType::Numc,
                    },
                    target: AbapType::Char {
                        length: 4,
                        dtype: CharType::Numc,
                    },
                    offset: 6,
                },
            ],
            filter,
            order_by: order,
            up_to,
            result: ResultMode::Table,
            target_size: 10,
            target_fields: vec![],
            params: vec![Param {
                name: "lv".into(),
                ty: AbapType::Char {
                    length: 3,
                    dtype: CharType::Char,
                },
            }],
        }
    }

    fn col(name: &str) -> Expr {
        Expr::Column { name: name.into() }
    }

    fn text(value: &str) -> Expr {
        Expr::Literal {
            value: IrValue::Char {
                value: value.into(),
            },
        }
    }

    fn insert_request(fields: &[(&str, AbapType)], accepting: bool) -> SqlRequest {
        request(
            SqlOp::Insert(InsertOp {
                table: "ZFLUG".into(),
                rows: RowSource {
                    mode: RowMode::Single,
                    fields: fields
                        .iter()
                        .enumerate()
                        .map(|(k, (name, ty))| RowField {
                            column: (*name).into(),
                            ty: ty.clone(),
                            offset: k as u64,
                        })
                        .collect(),
                    size: 0,
                },
                accepting_duplicate_keys: accepting,
            }),
            Some(layout()),
        )
    }

    fn char_ty(length: u32) -> AbapType {
        AbapType::Char {
            length,
            dtype: CharType::Char,
        }
    }

    fn row(carrid: &str, connid: &str) -> Vec<ParamValue> {
        vec![
            ParamValue::Text(carrid.into()),
            ParamValue::Text(connid.into()),
            ParamValue::Text("20261201".into()),
            ParamValue::Text("".into()),
        ]
    }

    fn insert_fields() -> Vec<(&'static str, AbapType)> {
        vec![
            ("carrid", char_ty(3)),
            ("connid", char_ty(4)),
            (
                "fldate",
                AbapType::Char {
                    length: 8,
                    dtype: CharType::Dats,
                },
            ),
            ("text", char_ty(5)),
        ]
    }

    /// Adapter für eine Datei im Testverzeichnis mit dem Layout ZFLUG.
    fn adapter_for(dir: &Path, content: Option<&str>) -> FileAdapter {
        let path = dir.join("zflug.txt");
        if let Some(content) = content {
            fs::write(&path, content).expect("write fixture");
        }
        FileAdapter::open(&path, "ZFLUG", DEFAULT_TEST_MAX)
    }

    const DEFAULT_TEST_MAX: u64 = 16 * 1024 * 1024;

    fn select_all(order: Vec<OrderItem>, filter: Option<Expr>) -> SqlRequest {
        request(SqlOp::Select(select(filter, order, None)), Some(layout()))
    }

    fn texts(outcome: &Outcome) -> Vec<Vec<String>> {
        outcome
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        RawValue::Text(t) => t.clone(),
                        other => panic!("unexpected value {other:?}"),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn select_reads_the_file_and_projects_the_columns() {
        let dir = unique_dir("select");
        let mut adapter = adapter_for(
            &dir,
            Some(&lines(&["LH 040020261201ABCDE", "AF 010020261202FGHIJ"])),
        );
        let req = select_all(vec![], None);
        let outcome = adapter.execute(&req, &[]).expect("select");
        assert_eq!(
            texts(&outcome),
            vec![
                vec!["LH ".to_string(), "0400".to_string()],
                vec!["AF ".to_string(), "0100".to_string()],
            ]
        );
    }

    #[test]
    fn select_with_where_and_order_by_descending_uses_the_stored_text() {
        let dir = unique_dir("order");
        let mut adapter = adapter_for(
            &dir,
            Some(&lines(&[
                "LH 040020261201ABCDE",
                "AF 010020261202FGHIJ",
                "LH 020020261203KLMNO",
            ])),
        );
        let filter = Expr::Compare {
            op: CmpOp::Eq,
            left: Box::new(col("carrid")),
            right: Box::new(text("LH")),
        };
        let req = select_all(
            vec![OrderItem {
                column: "connid".into(),
                descending: true,
            }],
            Some(filter),
        );
        let outcome = adapter.execute(&req, &[]).expect("select");
        assert_eq!(
            texts(&outcome),
            vec![
                vec!["LH ".to_string(), "0400".to_string()],
                vec!["LH ".to_string(), "0200".to_string()],
            ]
        );
    }

    #[test]
    fn order_by_is_stable_for_equal_keys() {
        let dir = unique_dir("stable");
        let mut adapter = adapter_for(
            &dir,
            Some(&lines(&[
                "LH 040020261201ABCDE",
                "AF 040020261202FGHIJ",
                "UA 040020261203KLMNO",
            ])),
        );
        let req = select_all(
            vec![OrderItem {
                column: "connid".into(),
                descending: false,
            }],
            None,
        );
        let outcome = adapter.execute(&req, &[]).expect("select");
        let carriers: Vec<String> = texts(&outcome).into_iter().map(|r| r[0].clone()).collect();
        assert_eq!(carriers, vec!["LH ", "AF ", "UA "]);
    }

    #[test]
    fn missing_file_on_select_is_a_db_error_with_path() {
        let dir = unique_dir("missing");
        let mut adapter = adapter_for(&dir, None);
        let err = adapter.execute(&select_all(vec![], None), &[]).unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Db);
        assert!(
            err.message.starts_with("file not found: "),
            "{}",
            err.message
        );
        assert!(err.message.ends_with("zflug.txt"), "{}", err.message);
    }

    #[test]
    fn statement_without_layout_is_an_error_naming_the_table() {
        let dir = unique_dir("nolayout");
        let adapter = adapter_for(&dir, Some(""));
        let req = request(SqlOp::Select(select(None, vec![], None)), None);
        let err = adapter.check(&req).unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Invalid);
        assert_eq!(err.message, "no DDIC layout for table ZFLUG");
    }

    #[test]
    fn file_larger_than_max_bytes_is_rejected_before_reading() {
        let dir = unique_dir("size");
        let path = dir.join("zflug.txt");
        fs::write(&path, lines(&["LH 040020261201ABCDE"])).unwrap();
        let mut adapter = FileAdapter::open(&path, "ZFLUG", 10);
        let err = adapter.execute(&select_all(vec![], None), &[]).unwrap_err();
        assert!(err.message.contains("limit is 10 bytes"), "{}", err.message);
        assert!(err.message.contains("zflug.txt"), "{}", err.message);
    }

    #[test]
    fn insert_is_buffered_until_commit_and_select_sees_it_first() {
        let dir = unique_dir("buffer");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, Some(""));
        let req = insert_request(&insert_fields(), false);
        let outcome = adapter.execute(&req, &row("LH", "400")).expect("insert");
        assert_eq!(outcome.dbcnt, 1);
        assert!(!path.exists() || fs::read_to_string(&path).unwrap().is_empty());
        let rows = adapter
            .execute(&select_all(vec![], None), &[])
            .expect("select");
        assert_eq!(
            texts(&rows),
            vec![vec!["LH ".to_string(), "0400".to_string()]]
        );
        adapter.commit().expect("commit");
        let content = fs::read_to_string(&path).expect("file written");
        assert_eq!(content, "LH 040020261201     \n");
    }

    #[test]
    fn rollback_discards_the_buffer_and_leaves_the_file_unchanged() {
        let dir = unique_dir("rollback");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, Some("AF 010020261202FGHIJ\n"));
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .expect("insert");
        adapter.rollback().expect("rollback");
        let rows = adapter
            .execute(&select_all(vec![], None), &[])
            .expect("select");
        assert_eq!(texts(&rows).len(), 1);
        adapter.commit().expect("commit without buffer");
        assert_eq!(fs::read_to_string(&path).unwrap(), "AF 010020261202FGHIJ\n");
    }

    #[test]
    fn duplicate_key_in_buffer_is_detected_for_a_second_insert() {
        let dir = unique_dir("dup-buffer");
        let mut adapter = adapter_for(&dir, Some(""));
        let req = insert_request(&insert_fields(), false);
        adapter
            .execute(&req, &row("LH", "400"))
            .expect("first insert");
        let err = adapter.execute(&req, &row("LH ", "0400")).unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Duplicate);
    }

    #[test]
    fn duplicate_key_in_file_is_detected_for_an_insert() {
        let dir = unique_dir("dup-file");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        let err = adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Duplicate);
    }

    #[test]
    fn commit_creates_a_missing_file_and_appends_to_an_existing_one() {
        let dir = unique_dir("create");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, None);
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .expect("insert");
        adapter.commit().expect("commit creates the file");
        assert!(path.exists());
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("AF", "100"))
            .expect("second insert");
        adapter.commit().expect("commit appends");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "LH 040020261201     \nAF 010020261201     \n"
        );
    }

    #[test]
    fn commit_fails_when_the_parent_directory_is_missing() {
        let dir = unique_dir("no-parent");
        let path = dir.join("fehlt").join("zflug.txt");
        let mut adapter = FileAdapter::open(&path, "ZFLUG", DEFAULT_TEST_MAX);
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .expect("insert");
        let err = adapter.commit().unwrap_err();
        assert!(err.message.contains("cannot write file"), "{}", err.message);
        assert!(err.message.contains("zflug.txt"), "{}", err.message);
    }

    #[test]
    fn commit_rechecks_the_file_and_rejects_a_key_added_meanwhile() {
        let dir = unique_dir("recheck");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, Some(""));
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .expect("insert");
        // Ein anderer Prozess legt den Schlüssel in der Zwischenzeit an.
        fs::write(&path, "LH 040020261201     \n").unwrap();
        let err = adapter.commit().unwrap_err();
        assert!(err.message.contains("duplicate key"), "{}", err.message);
    }

    #[test]
    fn commit_rejects_a_file_that_became_invalid_meanwhile() {
        let dir = unique_dir("recheck-invalid");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, Some(""));
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "400"))
            .expect("insert");
        fs::write(&path, "LH\tbroken\n").unwrap();
        let err = adapter.commit().unwrap_err();
        assert!(err.message.contains("U+0009"), "{}", err.message);
    }

    #[test]
    fn insert_of_a_missing_column_uses_the_initial_value() {
        let dir = unique_dir("initial");
        let path = dir.join("zflug.txt");
        let mut adapter = adapter_for(&dir, Some(""));
        // Nur CARRID und CONNID in der Zeile; die übrigen Felder sind initial.
        let req = insert_request(&[("carrid", char_ty(3)), ("connid", char_ty(4))], false);
        adapter
            .execute(
                &req,
                &[
                    ParamValue::Text("LH".into()),
                    ParamValue::Text("400".into()),
                ],
            )
            .expect("insert");
        adapter.commit().expect("commit");
        assert_eq!(fs::read_to_string(&path).unwrap(), "LH 040000000000     \n");
    }

    #[test]
    fn insert_without_key_fields_allows_duplicates() {
        let dir = unique_dir("nokey");
        let path = dir.join("zflug.txt");
        let mut adapter = FileAdapter::open(&path, "ZFLUG", DEFAULT_TEST_MAX);
        let mut req = insert_request(&insert_fields(), false);
        req.layout = Some(plain_layout_for_insert());
        adapter.execute(&req, &row("LH", "400")).expect("first");
        adapter.execute(&req, &row("LH", "400")).expect("second");
    }

    fn plain_layout_for_insert() -> TableLayout {
        TableLayout {
            table: "ZFLUG".into(),
            fields: vec![
                field("carrid", 3, CharType::Char, false),
                field("connid", 4, CharType::Numc, false),
                field("fldate", 8, CharType::Dats, false),
                field("text", 5, CharType::Char, false),
            ],
        }
    }

    #[test]
    fn update_is_a_capability_error_without_touching_the_file() {
        let dir = unique_dir("update");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        let req = request(
            SqlOp::Delete(abap_sql_ir::DeleteOp {
                table: "ZFLUG".into(),
                filter: None,
                rows: None,
                params: vec![],
            }),
            Some(layout()),
        );
        let err = adapter.execute(&req, &[]).unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Capability);
        assert_eq!(
            err.message,
            "delete_by_set is not supported by the file adapter"
        );
    }

    #[test]
    fn like_in_a_condition_is_a_capability_error() {
        let dir = unique_dir("like");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        let filter = Expr::Like {
            value: Box::new(col("carrid")),
            pattern: Box::new(text("L%")),
        };
        let err = adapter
            .execute(&select_all(vec![], Some(filter)), &[])
            .unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Capability);
    }

    #[test]
    fn between_and_in_include_both_bounds_and_list_items() {
        let dir = unique_dir("between");
        let mut adapter = adapter_for(
            &dir,
            Some(&lines(&[
                "LH 010020261201     ",
                "AF 020020261201     ",
                "UA 030020261201     ",
            ])),
        );
        let between = Expr::Between {
            value: Box::new(col("connid")),
            low: Box::new(text("0100")),
            high: Box::new(text("0200")),
        };
        let rows = adapter
            .execute(&select_all(vec![], Some(between)), &[])
            .expect("between");
        assert_eq!(rows.rows.len(), 2);
        let inlist = Expr::In {
            value: Box::new(col("carrid")),
            list: vec![text("UA"), text("XX")],
        };
        let rows = adapter
            .execute(&select_all(vec![], Some(inlist)), &[])
            .expect("in");
        assert_eq!(
            texts(&rows),
            vec![vec!["UA ".to_string(), "0300".to_string()]]
        );
    }

    #[test]
    fn numeric_comparison_with_non_digit_host_value_is_an_error() {
        let dir = unique_dir("numeric-host");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        let filter = Expr::Compare {
            op: CmpOp::Eq,
            left: Box::new(col("connid")),
            right: Box::new(Expr::Param { index: 0 }),
        };
        let mut req = select_all(vec![], Some(filter));
        if let SqlOp::Select(select) = &mut req.op {
            select.params = vec![Param {
                name: "lv".into(),
                ty: char_ty(3),
            }];
        }
        let err = adapter
            .execute(&req, &[ParamValue::Text("4X".into())])
            .unwrap_err();
        assert_eq!(err.kind, super::super::adapter::SqlErrorKind::Invalid);
        assert!(
            err.message.contains("is not defined for the file adapter"),
            "{}",
            err.message
        );
    }

    #[test]
    fn single_select_takes_the_first_match_in_file_order_then_buffer() {
        let dir = unique_dir("single");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("LH", "500"))
            .expect("insert");
        let mut req = select_all(vec![], None);
        if let SqlOp::Select(select) = &mut req.op {
            select.result = ResultMode::Single;
            select.up_to = Some(1);
        }
        let outcome = adapter.execute(&req, &[]).expect("select");
        assert_eq!(
            texts(&outcome),
            vec![vec!["LH ".to_string(), "0400".to_string()]]
        );
    }

    #[test]
    fn cursor_is_a_snapshot_taken_at_open() {
        let dir = unique_dir("cursor");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        let req = select_all(vec![], None);
        let cursor = adapter.open_cursor(&req, &[]).expect("open");
        adapter
            .execute(&insert_request(&insert_fields(), false), &row("AF", "100"))
            .expect("insert");
        assert!(adapter.fetch(cursor).expect("fetch").is_some());
        assert!(adapter.fetch(cursor).expect("fetch").is_none());
        adapter.close_cursor(cursor);
    }

    #[test]
    fn layout_of_a_later_statement_must_match_the_first() {
        let dir = unique_dir("layout-change");
        let mut adapter = adapter_for(&dir, Some("LH 040020261201     \n"));
        adapter
            .execute(&select_all(vec![], None), &[])
            .expect("first");
        let mut other = layout();
        other.fields[3].length = 6;
        let req = request(SqlOp::Select(select(None, vec![], None)), Some(other));
        let err = adapter.execute(&req, &[]).unwrap_err();
        assert!(
            err.message.contains("differs between statements"),
            "{}",
            err.message
        );
    }

    #[test]
    fn adapter_reports_the_file_capability_matrix() {
        // Die vollständige Matrix ist in adapter.rs getestet; hier nur der Bezug zum Adapter.
        let dir = unique_dir("caps");
        let adapter = adapter_for(&dir, Some(""));
        assert!(!adapter.capabilities().limit);
        assert!(adapter.capabilities().insert);
    }
}
