//! Decoding of command output captured from external processes.
//!
//! Windows console programs write in the console OEM code page when stdout is
//! redirected. On Russian Windows that is CP866, not UTF-8, so decoding those
//! bytes as UTF-8 lossily used to turn localised winget and installer messages
//! into replacement characters. Valid UTF-8 (macOS, Linux, WSL) is returned as
//! is; other bytes are decoded as CP866.

use std::borrow::Cow;

/// CP866 characters for bytes `0x80..=0xFF`.
const CP866_HIGH: [char; 128] = [
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}',
    '\u{2555}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{255C}', '\u{255B}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{255E}', '\u{255F}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{2567}',
    '\u{2568}', '\u{2564}', '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256B}',
    '\u{256A}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{258C}', '\u{2590}', '\u{2580}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
    '\u{0401}', '\u{0451}', '\u{0404}', '\u{0454}', '\u{0407}', '\u{0457}', '\u{040E}', '\u{045E}',
    '\u{00B0}', '\u{2219}', '\u{00B7}', '\u{221A}', '\u{2116}', '\u{00A4}', '\u{25A0}', '\u{00A0}',
];

/// Decodes captured stdout/stderr bytes without corrupting OEM text.
///
/// Windows tools such as `wsl.exe` print UTF-16LE with or without a BOM.
/// Those bytes are detected before UTF-8/CP866 because plain ASCII halves of
/// UTF-16 text are valid UTF-8 (and contain NUL bytes).
pub fn decode_console(bytes: &[u8]) -> Cow<'_, str> {
    if let Some(text) = decode_utf16(bytes) {
        return Cow::Owned(text);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut decoded = String::with_capacity(bytes.len());
    for byte in bytes {
        if *byte < 0x80 {
            decoded.push(char::from(*byte));
        } else {
            decoded.push(CP866_HIGH[usize::from(*byte - 0x80)]);
        }
    }
    Cow::Owned(decoded)
}

/// Decodes UTF-16 with a BOM or BOM-less UTF-16 with NUL bytes on one byte parity.
fn decode_utf16(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Some(decode_utf16_units(rest, true));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Some(decode_utf16_units(rest, false));
    }
    if bytes.len() < 4 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let little_nuls = bytes
        .iter()
        .enumerate()
        .filter(|(index, byte)| **byte == 0 && index % 2 == 1)
        .count();
    let big_nuls = bytes
        .iter()
        .enumerate()
        .filter(|(index, byte)| **byte == 0 && index % 2 == 0)
        .count();
    let total_nuls = bytes
        .iter()
        .map(|byte| usize::from(*byte == 0))
        .sum::<usize>();
    if total_nuls == 0 {
        return None;
    }
    let little = little_nuls == total_nuls;
    let big = big_nuls == total_nuls;
    if little == big {
        return None;
    }
    let text = decode_utf16_units(bytes, little);
    is_plausible_text(&text).then_some(text)
}

/// Decodes 2-byte UTF-16 units with the selected byte order.
fn decode_utf16_units(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Whether decoded text looks like console output rather than arbitrary bytes.
fn is_plausible_text(text: &str) -> bool {
    !text.is_empty()
        && !text.contains('\0')
        && text
            .chars()
            .all(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
}

#[cfg(test)]
mod tests {
    use super::decode_console;

    #[test]
    fn keeps_valid_utf8_unchanged() {
        assert_eq!(
            decode_console("\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}".as_bytes()),
            "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}"
        );
    }

    #[test]
    fn decodes_cp866_cyrillic() {
        // "Error" in CP866.
        let bytes = [0x8E, 0xE8, 0xA8, 0xA1, 0xAA, 0xA0];
        assert_eq!(
            decode_console(&bytes),
            "\u{41e}\u{448}\u{438}\u{431}\u{43a}\u{430}"
        );
    }

    #[test]
    fn decodes_mixed_ascii_and_cp866() {
        // "exit 2: Error" in CP866.
        let mut bytes = b"exit 2: ".to_vec();
        bytes.extend_from_slice(&[0x8E, 0xE8, 0xA8, 0xA1, 0xAA, 0xA0]);
        assert_eq!(
            decode_console(&bytes),
            "exit 2: \u{41e}\u{448}\u{438}\u{431}\u{43a}\u{430}"
        );
    }

    #[test]
    fn decodes_utf16le_console_output_without_bom() {
        let expected = "\u{414}\u{438}\u{441}\u{442}\u{440}\u{438}\u{431}\u{443}\u{442}\u{438}\u{432} WSL: Ubuntu\r\n";
        let mut bytes = Vec::new();
        for unit in expected.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_console(&bytes), expected);
    }

    #[test]
    fn decodes_utf16_with_bom_in_both_byte_orders() {
        let text = "WSL: Ubuntu";
        let mut little = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            little.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_console(&little), text);

        let mut big = vec![0xFE, 0xFF];
        for unit in text.encode_utf16() {
            big.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(decode_console(&big), text);
    }
}
