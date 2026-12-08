//! Tabellenkontrolle im Dynpro (FR-017 Stufe A): Zeilen einer internen Tabelle untereinander, Anzeige und
//! Übertragung je Zeile, Blättern.
//!
//! Ablauf je Dynpro (Compiler erzeugt die Aufrufe, Laufzeit führt sie aus):
//! - PBO: Die Schleife `LOOP AT tab INTO wa WITH CONTROL tc` ist ein Modul. `begin` liest die Zeilenzahl der
//!   Tabelle und `TOP_LINE`, normiert `TOP_LINE` und setzt `LINES`, `SY-LOOPC` und die Zahl der Zeilen mit Eintrag.
//!   Je Zeile: `step` setzt `SY-STEPL` und liefert den Tabellenindex, der Codegen kopiert die Zeile in den
//!   Arbeitsbereich, die Module laufen, `show` schreibt die Werte des Arbeitsbereichs in die Zellen der Zeile.
//! - Anzeige und Eingabe: Die Zellen sind Felder des Dynpros (`Dynpro::fields`), Eingabe und Cursor laufen wie bei
//!   allen Feldern. Leere Zeilen (ohne Tabelleneintrag) sind nicht eingabebereit.
//! - PAI: Die Schleife `LOOP AT tab` ohne `INTO` ist ein Modul. Je Zeile mit Eintrag: `step`, `read` (Eingaben der
//!   Zelle in den Arbeitsbereich), die Module. Vorher prüft der Editor die Pflichtfelder der Zeilen mit Eintrag.
//!
//! Projektfestlegungen (nicht SAP-belegt, siehe FR-017): Blättern ändert nur `TOP_LINE`; ungesicherte Eingaben
//! in den Zellen gehen beim Blättern verloren, weil die Anzeige neu aus der Tabelle kommt. Die Anzahl der
//! Zeilen ist `min(ROWS, LINES - TOP_LINE + 1)`. `TOP_LINE` wird so begrenzt, dass die letzte Seite voll bleibt.
//!
//! Der Zustand je Dynpro (`TcRun`) liegt im globalen `State`. Vor jedem Modulaufruf ist der Sperrzustand frei.

use std::sync::Arc;

use super::model::{Dynpro, TableCtl};
use super::value;
use super::{or_fatal, state};
use crate::RtTable;

/// Laufzeitzustand einer Tabellenkontrolle während einer Anzeige (je Dynpro-Nummer).
#[derive(Debug, Clone)]
pub(crate) struct TcRun {
    pub no: u32,
    /// Index (0-basiert) der ersten sichtbaren Tabellenzeile
    pub top0: usize,
    /// Zeilen der Tabelle (LINES) bei der letzten PBO-Schleife
    pub lines: usize,
    /// Sichtbare Zeilen mit Tabelleneintrag bei der letzten PBO-Schleife
    pub count: usize,
    /// Anzeigepuffer je Zelle (Zeile * Spalten + Spalte)
    pub bufs: Vec<Vec<char>>,
}

/// Dynpro, das gerade die Tabellenkontrolle hat. Fehler, wenn es fehlt (Aufruf außerhalb des Dynpros).
fn dynpro_of(no: u32) -> Result<Arc<Dynpro>, String> {
    let found = state().dynpros.iter().find(|d| d.no == no).cloned();
    let dynpro = found.ok_or_else(|| format!("Dynpro {no:04} is not defined"))?;
    if dynpro.table.is_none() {
        return Err(format!(
            "LOOP AT ... WITH CONTROL in dynpro {no:04} without TABLECONTROL"
        ));
    }
    Ok(dynpro)
}

fn table_of(d: &Dynpro) -> &TableCtl {
    // Vertrag: `dynpro_of` prüft, dass die Tabellenkontrolle da ist.
    d.table
        .as_ref()
        .expect("table control checked by dynpro_of")
}

/// Zahl der Zeilen einer internen Tabelle. Der Steckplatz zeigt auf den Tabellenhandle (oder ist leer).
///
/// # Safety
/// `tab` zeigt auf den Steckplatz der Tabellenvariable (Vertrag des Prologs).
unsafe fn table_lines(tab: super::model::VarPtr) -> usize {
    let handle = tab.0.cast::<*const RtTable>().read_unaligned();
    if handle.is_null() {
        return 0;
    }
    // SAFETY: ein gültiger Tabellenhandle des Programms.
    usize::try_from(crate::abap_rt_table_count(handle)).unwrap_or(0)
}

/// Liest einen `i`-Wert aus der Steuerstruktur (Komponente `TOP_LINE`, `LINES` ...).
///
/// # Safety
/// `p` zeigt auf 4 Bytes der Programmvariablen (Vertrag des Prologs).
unsafe fn read_int(p: super::model::VarPtr) -> i64 {
    i64::from(p.0.cast::<i32>().read_unaligned())
}

/// # Safety
/// wie `read_int`.
unsafe fn write_int(p: super::model::VarPtr, v: i64) {
    p.0.cast::<i32>().write_unaligned(v as i32);
}

/// Index der Zelle (Zeile `i`, Spalte `k`) in `Dynpro::fields`.
fn cell(tc: &TableCtl, i: usize, k: usize) -> usize {
    tc.first + i * tc.ncols + k
}

/// Leere Anzeigepuffer für alle Zellen, in der Breite der Spalten.
fn blank_bufs(d: &Dynpro) -> Vec<Vec<char>> {
    let tc = table_of(d);
    (0..tc.rows as usize * tc.ncols)
        .map(|rel| vec![' '; d.fields[tc.first + rel].width])
        .collect()
}

/// Beginn der PBO-Schleife: liest `LINES` und `TOP_LINE`, normiert `TOP_LINE`, setzt `LINES` und `SY-LOOPC` und
/// liefert die Zahl der Zeilen, die diese Anzeige mit Eintrag zeigt.
pub(crate) fn begin(no: u32) -> Result<u32, String> {
    let d = dynpro_of(no)?;
    let tc = table_of(&d);
    let rows = tc.rows as usize;
    // SAFETY: Zeiger aus dem Prolog (siehe `abap_rt_screen_tc`).
    let (lines, top0) = unsafe {
        let lines = table_lines(tc.tab);
        let max_top0 = lines.saturating_sub(rows);
        let top0 = usize::try_from((read_int(tc.top) - 1).max(0))
            .unwrap_or(0)
            .min(max_top0);
        write_int(tc.top, top0 as i64 + 1);
        write_int(tc.lines, lines as i64);
        write_int(tc.loopc, rows as i64);
        (lines, top0)
    };
    let count = rows.min(lines - top0);
    // Neue Anzeigepuffer: Zeilen mit Eintrag füllt `show` je Zeile, leere Zeilen bleiben leer. Puffer der letzten
    // Anzeige würden sonst für Zeilen stehen bleiben, die es nicht mehr gibt (FR-017).
    let run = TcRun {
        no,
        top0,
        lines,
        count,
        bufs: blank_bufs(&d),
    };
    let mut st = state();
    match st.tc.iter_mut().find(|t| t.no == no) {
        Some(slot) => *slot = run,
        None => st.tc.push(run),
    }
    Ok(count as u32)
}

/// Anzahl der Zeilen, die die letzte Anzeige zeigte. Die PAI-Schleife läuft über dieselben Zeilen.
pub(crate) fn pai_begin(no: u32) -> Result<u32, String> {
    let st = state();
    let run = st
        .tc
        .iter()
        .find(|t| t.no == no)
        .ok_or_else(|| format!("table control of dynpro {no:04} was not displayed"))?;
    Ok(run.count as u32)
}

/// Schritt der Schleife: setzt `SY-STEPL` auf `i + 1` und liefert den Tabellenindex (0-basiert) der Zeile.
pub(crate) fn step(no: u32, i: u32) -> Result<u32, String> {
    let d = dynpro_of(no)?;
    let tc = table_of(&d);
    let top0 = state()
        .tc
        .iter()
        .find(|t| t.no == no)
        .map(|t| t.top0)
        .ok_or_else(|| format!("table control of dynpro {no:04} was not displayed"))?;
    // SAFETY: `stepl` zeigt auf `SY-STEPL` (Vertrag des Prologs).
    unsafe { write_int(tc.stepl, i64::from(i) + 1) };
    Ok((top0 + i as usize) as u32)
}

/// Anzeige einer Zeile: die Werte des Arbeitsbereichs (in den Zellen der Zeile) werden formatiert.
pub(crate) fn show(no: u32, i: u32) -> Result<(), String> {
    let d = dynpro_of(no)?;
    let tc = table_of(&d);
    let i = i as usize;
    let mut texts = Vec::with_capacity(tc.ncols);
    for k in 0..tc.ncols {
        let field = &d.fields[cell(tc, i, k)];
        // SAFETY: `field.data` zeigt auf die Komponente im Arbeitsbereich (Vertrag des Prologs).
        let v = unsafe { value::read(field) }.map_err(String::from)?;
        let mut chars = value::display_chars(field, &v);
        chars.resize(field.width, ' ');
        texts.push(chars);
    }
    let mut st = state();
    if let Some(run) = st.tc.iter_mut().find(|t| t.no == no) {
        for (k, chars) in texts.into_iter().enumerate() {
            if let Some(slot) = run.bufs.get_mut(i * tc.ncols + k) {
                *slot = chars;
            }
        }
    }
    Ok(())
}

/// PAI einer Zeile: die Eingaben der Zellen werden in den Arbeitsbereich geschrieben. Zellen mit einem Fehler
/// bleiben unverändert; die Prüfung vor dem PAI hat sie bereits gemeldet.
pub(crate) fn read(no: u32, i: u32) -> Result<(), String> {
    let d = dynpro_of(no)?;
    let tc = table_of(&d);
    let i = i as usize;
    let bufs: Vec<Vec<char>> = {
        let st = state();
        let run = st
            .tc
            .iter()
            .find(|t| t.no == no)
            .ok_or_else(|| format!("table control of dynpro {no:04} was not displayed"))?;
        (0..tc.ncols)
            .map(|k| run.bufs.get(i * tc.ncols + k).cloned().unwrap_or_default())
            .collect()
    };
    for (k, buf) in bufs.iter().enumerate() {
        let field = &d.fields[cell(tc, i, k)];
        let Ok(v) = (unsafe { value::parse_visible(field, buf) }) else {
            continue;
        };
        // SAFETY: `field.data` zeigt auf die Komponente im Arbeitsbereich (Vertrag des Prologs).
        unsafe { value::write(field, &v) }.map_err(|e| format!("field {}: {e}", field.name))?;
    }
    Ok(())
}

/// Kopiert die Anzeigepuffer der Zellen aus dem Editor in den Zustand, vor der PAI-Schleife.
pub(crate) fn store_cells(no: u32, cells: &[Vec<char>]) {
    let mut st = state();
    if let Some(run) = st.tc.iter_mut().find(|t| t.no == no) {
        run.bufs = cells.to_vec();
    }
}

/// Anzahl der Zeilen mit Eintrag und die Anzeigepuffer der letzten Anzeige. `None`, wenn es keine gibt.
pub(crate) fn snapshot(no: u32) -> Option<(usize, Vec<Vec<char>>)> {
    let st = state();
    st.tc
        .iter()
        .find(|t| t.no == no)
        .map(|t| (t.count, t.bufs.clone()))
}

/// Blättern: verschiebt `TOP_LINE` um `delta` Zeilen, begrenzt auf den gültigen Bereich. Liefert `true`, wenn sich
/// die Lage geändert hat (dann muss das PBO laufen).
pub(crate) fn scroll(no: u32, delta: i64) -> Result<bool, String> {
    let d = dynpro_of(no)?;
    let tc = table_of(&d);
    let (top0, lines) = {
        let st = state();
        let run = st
            .tc
            .iter()
            .find(|t| t.no == no)
            .ok_or_else(|| format!("table control of dynpro {no:04} was not displayed"))?;
        (run.top0, run.lines)
    };
    let max_top0 = lines.saturating_sub(tc.rows as usize) as i64;
    let new_top0 = (top0 as i64 + delta).clamp(0, max_top0) as usize;
    if new_top0 == top0 {
        return Ok(false);
    }
    // SAFETY: `top` zeigt auf `TOP_LINE` (Vertrag des Prologs).
    unsafe { write_int(tc.top, new_top0 as i64 + 1) };
    Ok(true)
}

/// Setzt `CURRENT_LINE` (absolut, 1-basiert) auf die Zeile unter dem Cursor. Liegt der Cursor nicht in den
/// Datenzeilen, bleibt der Wert.
pub(crate) fn set_current(no: u32, cursor_row: u32) -> Result<(), String> {
    let Some(d) = state().dynpros.iter().find(|d| d.no == no).cloned() else {
        return Ok(());
    };
    let Some(tc) = d.table.as_ref() else {
        return Ok(());
    };
    let first = tc.row + 1;
    if cursor_row < first || cursor_row >= first + tc.rows {
        return Ok(());
    }
    let top0 = {
        let st = state();
        match st.tc.iter().find(|t| t.no == no) {
            Some(run) => run.top0,
            None => return Ok(()),
        }
    };
    let index = top0 + (cursor_row - first) as usize + 1;
    // SAFETY: `cur` zeigt auf `CURRENT_LINE` (Vertrag des Prologs).
    unsafe { write_int(tc.cur, index as i64) };
    Ok(())
}

#[no_mangle]
pub extern "C" fn abap_rt_screen_tc_begin(no: u32) -> u32 {
    or_fatal(begin(no))
}

#[no_mangle]
pub extern "C" fn abap_rt_screen_tc_pai_begin(no: u32) -> u32 {
    or_fatal(pai_begin(no))
}

#[no_mangle]
pub extern "C" fn abap_rt_screen_tc_step(no: u32, index: u32) -> u32 {
    or_fatal(step(no, index))
}

#[no_mangle]
pub extern "C" fn abap_rt_screen_tc_show(no: u32, index: u32) {
    or_fatal(show(no, index))
}

#[no_mangle]
pub extern "C" fn abap_rt_screen_tc_read(no: u32, index: u32) {
    or_fatal(read(no, index))
}

/// Kopfzeile: Titel der Spalte, abgeschnitten auf die Spaltenbreite (Zeichen).
pub(crate) fn header_text(column_header: &str, width: usize) -> String {
    column_header.chars().take(width).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::model::{AbapType, Field, TcColumn, VarPtr, INPUT};

    /// Eine Tabellenkontrolle mit Zeilen-Speicher. `lines` ist die Tabellengröße für den Test (ohne echte Tabelle).
    /// Einige Felder halten nur den Speicher, auf den die Zeiger im Dynpro zeigen; sie werden nicht gelesen.
    #[allow(dead_code)]
    struct Fixture {
        dynpro: Dynpro,
        top: Box<i32>,
        cur: Box<i32>,
        lines: Box<i32>,
        loopc: Box<i32>,
        stepl: Box<i32>,
        // Der Tabellenhandle ist für die Tests ein Steckplatz mit Nullzeiger; `table_lines` liefert dann 0.
        tab: Box<*const RtTable>,
    }

    fn char_cell(row: u32, col: u32, width: usize, data: *mut u8, attrs: u32) -> Field {
        Field {
            name: format!("c{row}{col}"),
            row,
            col,
            ty: AbapType::Char,
            length: width,
            decimals: 0,
            attrs,
            data: VarPtr(data),
            width,
            conversion: None,
        }
    }

    /// Dynpro mit einer Tabellenkontrolle: Kopf in Zeile 2, drei Datenzeilen, eine Spalte aus 10 Zeichen.
    fn fixture(rows: u32, mem: &mut [u16]) -> Fixture {
        let mut dynpro = Dynpro::new(100, false, 20, 80, String::new());
        let mut top = Box::new(1i32);
        let mut cur = Box::new(0i32);
        let mut lines = Box::new(0i32);
        let mut loopc = Box::new(0i32);
        let mut stepl = Box::new(0i32);
        let mut tab = Box::new(std::ptr::null::<RtTable>());
        let column = TcColumn {
            name: "GS_POS-MATNR".into(),
            header: "Material".into(),
            width: 12,
            data: VarPtr(mem.as_mut_ptr().cast()),
            ty: AbapType::Char,
            length: 10,
            decimals: 0,
            attrs: INPUT,
            conversion: None,
        };
        dynpro.table = Some(TableCtl {
            row: 2,
            col: 3,
            rows,
            columns: vec![column.clone()],
            first: 0,
            ncols: 1,
            tab: VarPtr((&mut *tab as *mut *const RtTable).cast()),
            top: VarPtr((&mut *top as *mut i32).cast()),
            cur: VarPtr((&mut *cur as *mut i32).cast()),
            lines: VarPtr((&mut *lines as *mut i32).cast()),
            loopc: VarPtr((&mut *loopc as *mut i32).cast()),
            stepl: VarPtr((&mut *stepl as *mut i32).cast()),
        });
        for i in 0..rows {
            dynpro
                .fields
                .push(char_cell(3 + i, 3, 12, mem.as_mut_ptr().cast(), INPUT));
        }
        if let Some(tc) = dynpro.table.as_mut() {
            tc.first = 0;
            tc.ncols = 1;
        }
        Fixture {
            dynpro,
            top,
            cur,
            lines,
            loopc,
            stepl,
            tab,
        }
    }

    #[test]
    fn table_cell_maps_row_major_cells_and_rejects_other_fields() {
        let mut mem = vec![0u16; 16];
        let mut f = fixture(3, &mut mem);
        f.dynpro
            .fields
            .insert(0, char_cell(1, 1, 4, std::ptr::null_mut(), INPUT));
        if let Some(tc) = f.dynpro.table.as_mut() {
            tc.first = 1;
        }
        assert_eq!(f.dynpro.table_cell(0), None);
        assert_eq!(f.dynpro.table_cell(1), Some(0));
        assert_eq!(f.dynpro.table_cell(3), Some(2));
        assert_eq!(f.dynpro.table_cell(4), None);
    }

    #[test]
    fn begin_without_table_entries_shows_no_rows() {
        let mut mem = vec![0u16; 16];
        let f = fixture(3, &mut mem);
        let no = f.dynpro.no;
        let _guard = crate::screen::test_support::exclusive();
        state().dynpros.push(Arc::new(f.dynpro));
        // Der Tabellenhandle ist null: 0 Zeilen, TOP_LINE 1, LINES 0, SY-LOOPC 3
        assert_eq!(begin(no), Ok(0));
        assert_eq!(*f.top, 1);
        assert_eq!(*f.lines, 0);
        assert_eq!(*f.loopc, 3);
    }

    #[test]
    fn begin_blanks_cells_of_a_previous_display_that_have_no_entry_any_more() {
        let mut mem = vec![0u16; 16];
        let f = fixture(3, &mut mem);
        let no = f.dynpro.no;
        let _guard = crate::screen::test_support::exclusive();
        state().dynpros.push(Arc::new(f.dynpro));
        // Anzeige davor: drei Zellen mit Inhalt; die Tabelle hat jetzt keine Zeile (Handle null)
        state().tc.push(TcRun {
            no,
            top0: 0,
            lines: 3,
            count: 3,
            bufs: vec![vec!['X'; 12]; 3],
        });
        assert_eq!(begin(no), Ok(0));
        let bufs = snapshot(no).expect("run").1;
        assert!(bufs.iter().all(|b| b.iter().all(|&c| c == ' ')), "{bufs:?}");
    }

    #[test]
    fn scroll_is_clamped_to_the_table_and_reports_change() {
        let mut mem = vec![0u16; 16];
        let f = fixture(3, &mut mem);
        let no = f.dynpro.no;
        let _guard = crate::screen::test_support::exclusive();
        state().dynpros.push(Arc::new(f.dynpro));
        state().tc.push(TcRun {
            no,
            top0: 0,
            lines: 5,
            count: 3,
            bufs: vec![vec![' '; 12]; 3],
        });
        // 5 Zeilen, 3 sichtbar: die letzte volle Seite beginnt bei Index 2 (TOP_LINE 3). Der Zustand
        // `top0` bleibt in diesem Test 0, weil nur `scroll` ihn hier nicht fortschreibt.
        assert_eq!(scroll(no, -1), Ok(false));
        assert_eq!(scroll(no, 1), Ok(true));
        assert_eq!(*f.top, 2);
        assert_eq!(scroll(no, 10), Ok(true));
        assert_eq!(*f.top, 3);
    }

    #[test]
    fn set_current_writes_absolute_line_of_the_cursor_row() {
        let mut mem = vec![0u16; 16];
        let f = fixture(3, &mut mem);
        let no = f.dynpro.no;
        let cur_ptr = f.dynpro.table.as_ref().map(|t| t.cur);
        let _guard = crate::screen::test_support::exclusive();
        state().dynpros.push(Arc::new(f.dynpro));
        state().tc.push(TcRun {
            no,
            top0: 4,
            lines: 9,
            count: 3,
            bufs: vec![vec![' '; 12]; 3],
        });
        // Cursor in Zeile 4 (erste Datenzeile ist 3): absolut TOP_LINE-Index 4 + (4 - 3) + 1 = 6
        set_current(no, 4).expect("set current");
        assert_eq!(cur_ptr.map(|p| unsafe { *(p.0 as *const i32) }), Some(6));
        // Cursor in der Kopfzeile: unverändert
        set_current(no, 2).expect("set current");
        assert_eq!(cur_ptr.map(|p| unsafe { *(p.0 as *const i32) }), Some(6));
    }

    #[test]
    fn header_text_is_cut_to_the_column_width() {
        assert_eq!(header_text("Material", 4), "Mate");
        assert_eq!(header_text("Ok", 10), "Ok");
    }
}
