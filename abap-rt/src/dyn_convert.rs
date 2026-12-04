//! Umwandlungsregeln für Daten aus `CREATE DATA`, deren Typ das Programm nicht kennt (FR-032, Stufe 2).
//!
//! Hat ein Laufzeit-Tag keinen Typ gleichen Aufbaus im Programm, übersetzt der Codegen die Anweisung nicht für einen
//! festen Typ. Er liest den Wert über die Laufzeit (`abap_rt_dyn_to_str`, `abap_rt_dyn_to_dec`) und schreibt ihn über
//! die Laufzeit zurück (`abap_rt_dyn_store_*`). Die Regeln dafür stehen hier, getrennt von den Regeln des Codegens.
//!
//! Quellen: ganze Zahl (`i`), Dezimalzahl (`p`), Text (`c`, `n`, `d`, `t`, `string`). Ziele: `c`, `n`, `d`, `t`,
//! `i`, `p`, `string`. Die Regeln folgen den Umwandlungsregeln von ABAP für elementare Daten; Annahmen, die nicht am
//! System geprüft sind, stehen in FR-032 (A4 bis A7). Eine Umwandlung, die ABAP mit einer Ausnahme abbricht
//! (Überlauf, Text ohne Zahl), ist hier ein Laufzeitfehler.

use crate::decimal::Dec;
use crate::typeinfo::TypeDesc;
use crate::{RtStr, BLANK};

const ZERO: u16 = b'0' as u16;
/// Sekunden eines Tages (Ziel `t` aus einer Zahl).
const DAY_SECONDS: i64 = 86_400;

/// Art eines zeichenartigen Werts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    /// Feld vom Typ `c` (auch Literale): nachgestellte Leerzeichen zählen bei einem String als Ziel nicht.
    Char,
    Num,
    Date,
    Time,
    Str,
}

/// Wert einer Quelle.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Dec(Dec),
    Text { units: Vec<u16>, kind: TextKind },
}

/// Bytezahl einer gepackten Zahl mit `digits` Stellen (wie im Codegen).
fn packed_bytes(digits: usize) -> usize {
    digits / 2 + 1
}

/// Liest den Wert eines Datenobjekts mit der Beschreibung `desc`.
///
/// # Safety
/// `data` zeigt auf ein Datenobjekt dieses Typs (Speicheranordnung wie in `dynamic`).
pub unsafe fn read(data: *const u8, desc: &TypeDesc) -> Result<Value, String> {
    let text = |count: usize, kind: TextKind| Value::Text {
        units: read_units(data, count),
        kind,
    };
    Ok(match desc {
        TypeDesc::Char { len } => text(*len, TextKind::Char),
        TypeDesc::Num { len } => text(*len, TextKind::Num),
        TypeDesc::Date => text(8, TextKind::Date),
        TypeDesc::Time => text(6, TextKind::Time),
        TypeDesc::Int4 => Value::Int(i64::from(std::ptr::read_unaligned(data as *const i32))),
        TypeDesc::Dec { digits, scale } => {
            let bytes = std::slice::from_raw_parts(data, packed_bytes(*digits));
            Value::Dec(Dec::unpack(bytes, *scale).map_err(|_| "invalid packed number".to_string())?)
        }
        TypeDesc::Str => {
            let handle = std::ptr::read_unaligned(data as *const *const RtStr);
            Value::Text {
                units: handle.as_ref().map(|s| s.data.clone()).unwrap_or_default(),
                kind: TextKind::Str,
            }
        }
        TypeDesc::Struct { .. } | TypeDesc::Table { .. } | TypeDesc::Ref { .. } => {
            return Err("structures, tables and references cannot be converted".into())
        }
    })
}

/// Schreibt `value` nach den Umwandlungsregeln in das Datenobjekt mit der Beschreibung `desc`.
///
/// # Safety
/// `data` zeigt auf ein Datenobjekt dieses Typs (Speicheranordnung wie in `dynamic`).
pub unsafe fn write(data: *mut u8, desc: &TypeDesc, value: &Value) -> Result<(), String> {
    match desc {
        TypeDesc::Char { len } => put_units(data, &to_char(value, *len)?),
        TypeDesc::Num { len } => put_units(data, &to_num(value, *len)),
        TypeDesc::Date => put_units(data, &to_date(value)?),
        TypeDesc::Time => put_units(data, &to_time(value)?),
        TypeDesc::Int4 => std::ptr::write_unaligned(data as *mut i32, to_int(value)?),
        TypeDesc::Dec { digits, scale } => {
            let bytes = to_dec(value, *scale)?
                .pack(packed_bytes(*digits))
                .map_err(|_| format!("overflow in conversion to DEC {digits},{scale}"))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        }
        TypeDesc::Str => {
            // Strings sind unveränderlich und werden geteilt: neuer String statt Änderung des alten
            let handle = Box::into_raw(Box::new(RtStr {
                data: to_str(value),
            }));
            std::ptr::write_unaligned(data as *mut *mut RtStr, handle);
        }
        TypeDesc::Struct { .. } | TypeDesc::Table { .. } | TypeDesc::Ref { .. } => {
            return Err(
                "structures, tables and references cannot be assigned an elementary value".into(),
            )
        }
    }
    Ok(())
}

unsafe fn read_units(data: *const u8, count: usize) -> Vec<u16> {
    let source = data as *const u16;
    (0..count)
        .map(|i| std::ptr::read_unaligned(source.add(i)))
        .collect()
}

unsafe fn put_units(data: *mut u8, units: &[u16]) {
    let target = data as *mut u16;
    for (i, unit) in units.iter().enumerate() {
        std::ptr::write_unaligned(target.add(i), *unit);
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Linksbündig auf `len` Zeichen: abschneiden oder mit Leerzeichen auffüllen.
fn left(units: &[u16], len: usize) -> Vec<u16> {
    (0..len)
        .map(|i| units.get(i).copied().unwrap_or(BLANK))
        .collect()
}

/// Ziffern rechtsbündig auf `len` Stellen, links mit Nullen aufgefüllt oder links abgeschnitten (Ziel `n`).
fn right_digits(digits: &[u16], len: usize) -> Vec<u16> {
    let skip = digits.len().saturating_sub(len);
    let kept = &digits[skip..];
    let mut out = vec![ZERO; len - kept.len()];
    out.extend_from_slice(kept);
    out
}

/// Ziffern des Betrags einer ganzzahligen Dezimalzahl.
fn magnitude(d: &Dec) -> Vec<u16> {
    d.digits.iter().map(|digit| ZERO + *digit as u16).collect()
}

/// Kaufmännisch gerundet (Hälfte vom Betrag weg) auf `scale` Nachkommastellen.
pub fn round(d: &Dec, scale: usize) -> Dec {
    if d.scale <= scale {
        return d.rescale(scale);
    }
    let next = d.rescale(scale + 1).digits.last().copied().unwrap_or(0);
    let truncated = d.rescale(scale);
    if next >= 5 {
        let unit = Dec {
            neg: d.neg,
            digits: vec![1],
            scale,
        };
        truncated.add(&unit)
    } else {
        truncated
    }
}

/// Zahl als Text mit Vorzeichenstelle am Ende: `-` bei negativen Zahlen, sonst ein Leerzeichen (Annahme A4/A5).
fn signed_text(d: &Dec) -> String {
    let mut text = d.format();
    if !d.neg {
        text.push(' ');
    }
    text
}

/// Text als Zahl: Leerzeichen am Rand, Vorzeichen vor oder nach den Ziffern, `.` als Dezimaltrennzeichen. Nur
/// Leerzeichen ergeben 0.
pub fn parse_number(units: &[u16]) -> Result<Dec, String> {
    let text = String::from_utf16_lossy(units);
    let trimmed = text.trim_matches(' ');
    if trimmed.is_empty() {
        return Ok(Dec::zero(0));
    }
    let (neg, body) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = trimmed.strip_suffix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_suffix('+') {
        (false, rest)
    } else {
        (false, trimmed)
    };
    let body = body.trim_matches(' ');
    let (int_part, frac_part) = body.split_once('.').unwrap_or((body, ""));
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (int_part.is_empty() && frac_part.is_empty())
        || !all_digits(int_part)
        || !all_digits(frac_part)
    {
        return Err(format!("'{trimmed}' cannot be interpreted as a number"));
    }
    let digits: Vec<u8> = int_part
        .bytes()
        .chain(frac_part.bytes())
        .map(|b| b - b'0')
        .collect();
    let scale = frac_part.len();
    let digits = if digits.is_empty() { vec![0] } else { digits };
    Ok(Dec { neg, digits, scale }.rescale(scale))
}

/// Zahl aus einem Wert, ohne Rundung. Datum und Zeit sind als Zahl nicht unterstützt.
pub fn number(value: &Value) -> Result<Dec, String> {
    match value {
        Value::Int(i) => Ok(Dec {
            neg: *i < 0,
            digits: i
                .unsigned_abs()
                .to_string()
                .bytes()
                .map(|b| b - b'0')
                .collect(),
            scale: 0,
        }
        .rescale(0)),
        Value::Dec(d) => Ok(d.clone()),
        Value::Text {
            kind: TextKind::Date | TextKind::Time,
            ..
        } => Err("conversion of a date or time to a number is not supported".into()),
        Value::Text { units, .. } => parse_number(units),
    }
}

/// Ziel `c` der Länge `len`.
pub fn to_char(value: &Value, len: usize) -> Result<Vec<u16>, String> {
    match value {
        // Regel aus FR-004
        Value::Int(i) => Ok(crate::int_to_char_field(*i, len)),
        Value::Dec(d) => dec_to_char(d, len),
        Value::Text { units, .. } => Ok(left(units, len)),
    }
}

/// Dezimalzahl in ein Zeichenfeld: rechtsbündig, Vorzeichenstelle am Ende. Reicht die Länge nicht, werden
/// Nachkommastellen kaufmännisch gerundet; reicht sie auch ohne Nachkommastellen nicht, ist das ein Überlauf
/// (Annahme A4 in FR-032).
fn dec_to_char(d: &Dec, len: usize) -> Result<Vec<u16>, String> {
    let mut current = d.clone();
    loop {
        let text = utf16(&signed_text(&current));
        if text.len() <= len {
            let mut out = vec![BLANK; len - text.len()];
            out.extend(text);
            return Ok(out);
        }
        if current.scale == 0 {
            return Err(format!(
                "overflow in conversion of {} to CHAR {len}",
                d.format()
            ));
        }
        current = round(&current, current.scale - 1);
    }
}

/// Ziel `n` der Länge `len`: Betrag als ganze Zahl (Dezimalzahlen gerundet), aus Text nur die Ziffern.
pub fn to_num(value: &Value, len: usize) -> Vec<u16> {
    let digits = match value {
        Value::Int(i) => utf16(&i.unsigned_abs().to_string()),
        Value::Dec(d) => magnitude(&round(d, 0)),
        Value::Text { units, .. } => units
            .iter()
            .copied()
            .filter(|u| (ZERO..=ZERO + 9).contains(u))
            .collect(),
    };
    right_digits(&digits, len)
}

/// Ziel `d`: Text wird linksbündig übernommen. Zahlen (Tage seit 01.01.0001) sind nicht unterstützt.
pub fn to_date(value: &Value) -> Result<Vec<u16>, String> {
    match value {
        Value::Text { units, .. } => Ok(left(units, 8)),
        _ => Err("conversion of a number to a date is not supported".into()),
    }
}

/// Ziel `t`: Text wird linksbündig übernommen, eine Zahl ist die Anzahl Sekunden seit Mitternacht (modulo 24 Stunden).
pub fn to_time(value: &Value) -> Result<Vec<u16>, String> {
    let seconds = match value {
        Value::Text { units, .. } => return Ok(left(units, 6)),
        Value::Int(i) => *i,
        Value::Dec(d) => to_int(&Value::Dec(d.clone()))? as i64,
    };
    let s = seconds.rem_euclid(DAY_SECONDS);
    Ok(utf16(&format!(
        "{:02}{:02}{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60
    )))
}

/// Ziel `i`: kaufmännisch gerundet, außerhalb des Wertebereichs ein Überlauf.
pub fn to_int(value: &Value) -> Result<i32, String> {
    if let Value::Int(i) = value {
        return i32::try_from(*i).map_err(|_| format!("overflow in conversion of {i} to INT4"));
    }
    let d = round(&number(value)?, 0);
    let text: String = d
        .digits
        .iter()
        .map(|digit| (b'0' + digit) as char)
        .collect();
    let magnitude: i64 = if d.digits.len() > 10 {
        i64::MAX
    } else {
        text.parse().unwrap_or(i64::MAX)
    };
    let signed = if d.neg { -magnitude } else { magnitude };
    i32::try_from(signed).map_err(|_| format!("overflow in conversion of {} to INT4", d.format()))
}

/// Ziel `p` mit `scale` Nachkommastellen: kaufmännisch gerundet. Die Stellenzahl prüft der Aufrufer beim Packen.
pub fn to_dec(value: &Value, scale: usize) -> Result<Dec, String> {
    Ok(round(&number(value)?, scale))
}

/// Ziel `string`: Text vom Typ `c` ohne nachgestellte Leerzeichen, anderer Text unverändert; Zahlen ohne führende
/// Leerzeichen mit Vorzeichenstelle am Ende (Annahme A5 in FR-032).
pub fn to_str(value: &Value) -> Vec<u16> {
    match value {
        Value::Int(i) => {
            let sign = if *i < 0 { '-' } else { ' ' };
            utf16(&format!("{}{sign}", i.unsigned_abs()))
        }
        Value::Dec(d) => utf16(&signed_text(d)),
        Value::Text {
            units,
            kind: TextKind::Char,
        } => {
            let end = units.iter().rposition(|u| *u != BLANK).map_or(0, |p| p + 1);
            units[..end].to_vec()
        }
        Value::Text { units, .. } => units.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Value {
        Value::Text {
            units: utf16(s),
            kind: TextKind::Char,
        }
    }

    fn dec(s: &str) -> Dec {
        parse_number(&utf16(s)).unwrap()
    }

    fn s(units: &[u16]) -> String {
        String::from_utf16_lossy(units)
    }

    #[test]
    fn rounding_is_commercial() {
        assert_eq!(round(&dec("1.25"), 1).format(), "1.3");
        assert_eq!(round(&dec("1.24"), 1).format(), "1.2");
        assert_eq!(round(&dec("-1.25"), 1).format(), "1.3-");
        assert_eq!(round(&dec("-0.006"), 2).format(), "0.01-");
        assert_eq!(round(&dec("9.95"), 1).format(), "10.0");
        assert_eq!(round(&dec("2"), 2).format(), "2.00");
    }

    #[test]
    fn numbers_are_parsed_with_sign_before_or_after() {
        assert_eq!(dec(" 12.50 ").format(), "12.50");
        assert_eq!(dec("12-").format(), "12-");
        assert_eq!(dec("-12").format(), "12-");
        assert_eq!(dec("+7").format(), "7");
        assert_eq!(dec(".5").format(), "0.5");
        assert_eq!(parse_number(&utf16("   ")).unwrap().format(), "0");
        assert!(parse_number(&utf16("12a")).is_err());
        assert!(parse_number(&utf16("1,5")).is_err());
    }

    #[test]
    fn char_target() {
        assert_eq!(s(&to_char(&text("abc"), 5).unwrap()), "abc  ");
        assert_eq!(s(&to_char(&text("abcdef"), 3).unwrap()), "abc");
        assert_eq!(s(&to_char(&Value::Int(42), 5).unwrap()), "  42 ");
        assert_eq!(s(&to_char(&Value::Int(-42), 5).unwrap()), "  42-");
        assert_eq!(s(&to_char(&Value::Dec(dec("1.50")), 7).unwrap()), "  1.50 ");
        assert_eq!(s(&to_char(&Value::Dec(dec("-1.50")), 6).unwrap()), " 1.50-");
        // zu kurz: Nachkommastellen werden gerundet
        assert_eq!(s(&to_char(&Value::Dec(dec("1.55")), 4).unwrap()), "1.6 ");
        assert_eq!(s(&to_char(&Value::Dec(dec("12.5")), 3).unwrap()), "13 ");
        assert!(to_char(&Value::Dec(dec("1234")), 4).is_err());
    }

    #[test]
    fn num_target() {
        assert_eq!(s(&to_num(&Value::Int(42), 4)), "0042");
        assert_eq!(s(&to_num(&Value::Int(-42), 4)), "0042");
        assert_eq!(s(&to_num(&Value::Int(12345), 3)), "345");
        assert_eq!(s(&to_num(&Value::Dec(dec("41.5")), 4)), "0042");
        assert_eq!(s(&to_num(&text("a1b2 3"), 5)), "00123");
        assert_eq!(s(&to_num(&text(""), 2)), "00");
    }

    #[test]
    fn int_target() {
        assert_eq!(to_int(&text(" 42 ")).unwrap(), 42);
        assert_eq!(to_int(&text("42-")).unwrap(), -42);
        assert_eq!(to_int(&Value::Dec(dec("2.5"))).unwrap(), 3);
        assert_eq!(to_int(&Value::Dec(dec("-2.5"))).unwrap(), -3);
        assert_eq!(to_int(&text("")).unwrap(), 0);
        assert!(to_int(&text("x")).is_err());
        assert!(to_int(&text("3000000000")).is_err());
        assert_eq!(to_int(&text("-2147483648")).unwrap(), i32::MIN);
        let date = Value::Text {
            units: utf16("20240101"),
            kind: TextKind::Date,
        };
        assert!(to_int(&date).is_err());
    }

    #[test]
    fn dec_target_rounds_to_the_scale() {
        assert_eq!(to_dec(&text("1.005"), 2).unwrap().format(), "1.01");
        assert_eq!(to_dec(&Value::Int(7), 2).unwrap().format(), "7.00");
        let numc = Value::Text {
            units: utf16("0042"),
            kind: TextKind::Num,
        };
        assert_eq!(to_dec(&numc, 0).unwrap().format(), "42");
    }

    #[test]
    fn string_target() {
        assert_eq!(s(&to_str(&text("ab  "))), "ab");
        let string = Value::Text {
            units: utf16("ab  "),
            kind: TextKind::Str,
        };
        assert_eq!(s(&to_str(&string)), "ab  ");
        assert_eq!(s(&to_str(&Value::Int(5))), "5 ");
        assert_eq!(s(&to_str(&Value::Int(-5))), "5-");
        assert_eq!(s(&to_str(&Value::Dec(dec("-1.50")))), "1.50-");
    }

    #[test]
    fn time_and_date_targets() {
        assert_eq!(s(&to_time(&Value::Int(3661)).unwrap()), "010101");
        assert_eq!(s(&to_time(&Value::Int(-1)).unwrap()), "235959");
        assert_eq!(s(&to_time(&text("1230")).unwrap()), "1230  ");
        assert_eq!(s(&to_date(&text("20240131")).unwrap()), "20240131");
        assert!(to_date(&Value::Int(1)).is_err());
    }

    #[test]
    fn values_round_trip_through_memory() {
        let mut buffer = [0u8; 16];
        let desc = TypeDesc::Dec {
            digits: 7,
            scale: 2,
        };
        // SAFETY: 16 Bytes reichen für DEC 7,2 (4 Bytes).
        unsafe {
            write(buffer.as_mut_ptr(), &desc, &text("-12.345")).unwrap();
            assert_eq!(
                read(buffer.as_ptr(), &desc).unwrap(),
                Value::Dec(dec("-12.35"))
            );
            assert!(write(buffer.as_mut_ptr(), &desc, &Value::Int(123_456_789)).is_err());
        }
    }
}
