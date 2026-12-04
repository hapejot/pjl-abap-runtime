//! Bytetypen (FR-014): `x LENGTH n` als Bytefeld fester Länge und `xstring` als Bytestring variabler Länge.
//!
//! Festlegungen des Projekts (siehe `doc/sprache.md`, Abschnitt 5z-2):
//! - Ein Bytefeld ist ein Speicherbereich aus `n` Bytes. Der Initialwert sind Nullbytes.
//! - Zuweisung zwischen Bytefeldern: rechts abschneiden, rechts mit `X'00'` auffüllen.
//! - Vergleich: die kürzere Seite wird rechts mit `X'00'` aufgefüllt, dann byteweise verglichen.
//! - Ausgabe: je Byte zwei Großbuchstaben (Hex), kein Trennzeichen.
//! - Ein `xstring` ist ein Handle. Die Werte sind unveränderlich, wie bei `string`.

use crate::out;

/// Opaker Handle für `TYPE xstring`.
pub struct RtBytes {
    data: Vec<u8>,
}

/// Bytes aus einem Zeiger, auch für die Länge 0 (Zeiger darf dann null sein).
///
/// # Safety
/// `p` muss auf `len` gültige Bytes zeigen, oder `len` ist 0.
unsafe fn slice_of<'a>(p: *const u8, len: u64) -> &'a [u8] {
    if len == 0 || p.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(p, len as usize)
    }
}

/// Zuweisung eines Bytefelds: `min(dlen, slen)` Bytes kopieren, der Rest des Ziels wird mit `X'00'` aufgefüllt.
///
/// # Safety
/// `dst` muss auf `dlen` beschreibbare Bytes zeigen, `src` auf `slen` lesbare Bytes (oder `dlen`/`slen` ist 0).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_bytes_move(dst: *mut u8, dlen: u64, src: *const u8, slen: u64) {
    if dlen == 0 || dst.is_null() {
        return;
    }
    let target = std::slice::from_raw_parts_mut(dst, dlen as usize);
    let source = slice_of(src, slen);
    let n = target.len().min(source.len());
    target[..n].copy_from_slice(&source[..n]);
    target[n..].fill(0);
}

/// Vergleich zweier Bytefolgen mit Auffüllung durch `X'00'`: -1, 0 oder 1.
///
/// # Safety
/// Wie `abap_rt_bytes_move` für beide Seiten.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_bytes_cmp(
    a: *const u8,
    alen: u64,
    b: *const u8,
    blen: u64,
) -> i32 {
    let (x, y) = (slice_of(a, alen), slice_of(b, blen));
    compare_padded(x, y)
}

/// Vergleich mit Auffüllung durch `X'00'`. Die Funktion ist auch ohne Laufzeitumgebung nutzbar (Tests).
pub fn compare_padded(x: &[u8], y: &[u8]) -> i32 {
    let n = x.len().max(y.len());
    for i in 0..n {
        let a = x.get(i).copied().unwrap_or(0);
        let b = y.get(i).copied().unwrap_or(0);
        if a != b {
            return if a < b { -1 } else { 1 };
        }
    }
    0
}

/// 1, wenn alle Bytes Null sind (Initialwert eines Bytefelds), sonst 0.
///
/// # Safety
/// Wie `abap_rt_bytes_move`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_bytes_is_zero(p: *const u8, len: u64) -> i32 {
    slice_of(p, len).iter().all(|&b| b == 0) as i32
}

/// Ausgabe eines Bytefelds als Hex: je Byte zwei Großbuchstaben.
///
/// # Safety
/// Wie `abap_rt_bytes_move`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_bytes_write(p: *const u8, len: u64) {
    out(hex(slice_of(p, len)).as_bytes());
}

/// Hex-Text (Großbuchstaben, zwei Zeichen je Byte).
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Neuer `xstring` aus `len` Bytes (kopiert).
///
/// # Safety
/// Wie `abap_rt_bytes_move`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_xstr_new(p: *const u8, len: u64) -> *mut RtBytes {
    Box::into_raw(Box::new(RtBytes {
        data: slice_of(p, len).to_vec(),
    }))
}

/// Länge eines `xstring` in Bytes. Ein null-Handle hat die Länge 0.
///
/// # Safety
/// `h` ist ein Handle aus `abap_rt_xstr_new` oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_xstr_len(h: *const RtBytes) -> u64 {
    h.as_ref().map_or(0, |b| b.data.len() as u64)
}

/// Zeiger auf die Bytes eines `xstring`, für Vergleich und Zuweisung. Bei der Länge 0 ist der Zeiger null.
///
/// # Safety
/// `h` ist ein Handle aus `abap_rt_xstr_new` oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_xstr_data(h: *const RtBytes) -> *const u8 {
    match h.as_ref() {
        Some(b) if !b.data.is_empty() => b.data.as_ptr(),
        _ => std::ptr::null(),
    }
}

/// Ausgabe eines `xstring` als Hex.
///
/// # Safety
/// `h` ist ein Handle aus `abap_rt_xstr_new` oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_xstr_write(h: *const RtBytes) {
    let text = h.as_ref().map_or(String::new(), |b| hex(&b.data));
    out(text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_uses_two_uppercase_digits_per_byte() {
        assert_eq!(hex(&[0x00, 0xff, 0x0a]), "00FF0A");
        assert_eq!(hex(&[]), "");
    }

    #[test]
    fn move_truncates_on_the_right_and_pads_with_zero_bytes() {
        let mut target = [0xaa; 4];
        unsafe { abap_rt_bytes_move(target.as_mut_ptr(), 4, [1u8, 2].as_ptr(), 2) };
        assert_eq!(target, [1, 2, 0, 0]);
        let mut short = [0u8; 2];
        unsafe { abap_rt_bytes_move(short.as_mut_ptr(), 2, [7u8, 8, 9].as_ptr(), 3) };
        assert_eq!(short, [7, 8]);
    }

    #[test]
    fn compare_pads_the_shorter_side_with_zero_bytes() {
        assert_eq!(compare_padded(&[1, 2], &[1, 2, 0]), 0);
        assert_eq!(compare_padded(&[1, 2], &[1, 2, 3]), -1);
        assert_eq!(compare_padded(&[1, 3], &[1, 2]), 1);
        assert_eq!(compare_padded(&[], &[]), 0);
    }

    #[test]
    fn is_zero_is_true_for_initial_and_empty() {
        let zero = [0u8; 3];
        assert_eq!(unsafe { abap_rt_bytes_is_zero(zero.as_ptr(), 3) }, 1);
        let one = [0u8, 1, 0];
        assert_eq!(unsafe { abap_rt_bytes_is_zero(one.as_ptr(), 3) }, 0);
        assert_eq!(unsafe { abap_rt_bytes_is_zero(std::ptr::null(), 0) }, 1);
    }

    #[test]
    fn xstring_handle_keeps_its_bytes_and_length() {
        let h = unsafe { abap_rt_xstr_new([0xde, 0xad].as_ptr(), 2) };
        assert_eq!(unsafe { abap_rt_xstr_len(h) }, 2);
        let p = unsafe { abap_rt_xstr_data(h) };
        assert_eq!(unsafe { slice_of(p, 2) }, &[0xde, 0xad]);
        let empty = unsafe { abap_rt_xstr_new(std::ptr::null(), 0) };
        assert_eq!(unsafe { abap_rt_xstr_len(empty) }, 0);
        assert!(unsafe { abap_rt_xstr_data(empty) }.is_null());
        assert_eq!(unsafe { abap_rt_xstr_len(std::ptr::null()) }, 0);
    }
}
