//! Minimal encodings of the native OS Dubna path: UPP punch cards (GOST
//! 10859), АЦПУ printer output, and KOI-7 for console/operator text.

use crate::error::CoreError;

/// GOST 10859 punch-card code to Unicode table (lowercase/symbol range).
pub const GOST_TO_UNICODE_LAT: [u16; 96] = [
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037, // 000-007
    0x0038, 0x0039, 0x002b, 0x002d, 0x002f, 0x002c, 0x002e, 0x0020, // 010-017
    0x23e8, 0x2191, 0x0028, 0x0029, 0x00d7, 0x003d, 0x003b, 0x005b, // 020-027
    0x005d, 0x002a, 0x2018, 0x2019, 0x2260, 0x003c, 0x003e, 0x003a, // 030-037
    0x0041, 0x0411, 0x0042, 0x0413, 0x0414, 0x0045, 0x0416, 0x0417, // 040-047
    0x0418, 0x0419, 0x004b, 0x041b, 0x004d, 0x0048, 0x004f, 0x041f, // 050-057
    0x0050, 0x0043, 0x0054, 0x0059, 0x0424, 0x0058, 0x0426, 0x0427, // 060-067
    0x0428, 0x0429, 0x042b, 0x042c, 0x042d, 0x042e, 0x042f, 0x0044, // 070-077
    0x0046, 0x0047, 0x0049, 0x004a, 0x004c, 0x004e, 0x0051, 0x0052, // 100-107
    0x0053, 0x0055, 0x0056, 0x0057, 0x005a, 0x203e, 0x2a7d, 0x2a7e, // 110-117
    0x2228, 0x2227, 0x2283, 0x00ac, 0x00f7, 0x2261, 0x0025, 0x25c7, // 120-127
    0x007c, 0x2015, 0x005f, 0x0021, 0x0022, 0x042a, 0x00b0, 0x2032, // 130-137
];

pub const KOI7_TO_UNICODE_TABLE: [u16; 128] = [
    0x0000, 0x0001, 0x0002, 0x0003, 0x0004, 0x042a, 0x0006, 0x00d7,
    0x0008, 0x0009, 0x000a, 0x000b, 0x000c, 0x000d, 0x2a7d, 0x2a7e,
    0x2018, 0x0011, 0x0012, 0x0013, 0x0014, 0x2015, 0x2191, 0x23e8,
    0x2260, 0x00b0, 0x00f7, 0x2019, 0x2283, 0x2261, 0x2228, 0x00ac,
    0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027,
    0x0028, 0x0029, 0x002a, 0x002b, 0x002c, 0x002d, 0x002e, 0x002f,
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037,
    0x0038, 0x0039, 0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f,
    0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047,
    0x0048, 0x0049, 0x004a, 0x004b, 0x004c, 0x004d, 0x004e, 0x004f,
    0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056, 0x0057,
    0x0058, 0x0059, 0x005a, 0x005b, 0x203e, 0x005d, 0x007c, 0x005f,
    0x042e, 0x0410, 0x0411, 0x0426, 0x0414, 0x0415, 0x0424, 0x0413,
    0x0425, 0x0418, 0x0419, 0x041a, 0x041b, 0x041c, 0x041d, 0x041e,
    0x041f, 0x042f, 0x0420, 0x0421, 0x0422, 0x0423, 0x0416, 0x0412,
    0x042c, 0x042b, 0x0417, 0x0428, 0x042d, 0x0429, 0x0427, 0x007f,
];

pub const CARD_COLUMNS: usize = 80;
pub const CARD_ROWS: usize = 12;
const END_OF_DECK: &str = "``````";

pub fn gost_to_unicode(code: i32) -> char {
    if code < 0 || code >= 0x60 {
        return '\0';
    }
    let value = GOST_TO_UNICODE_LAT[code as usize] as u32;
    char::from_u32(value).unwrap_or('\0')
}

pub fn koi7_to_unicode(value: i32) -> char {
    let code = (value & 0x7F) as usize;
    char::from_u32(KOI7_TO_UNICODE_TABLE[code] as u32).unwrap_or('\0')
}

pub fn unicode_to_koi7(value: i32) -> i32 {
    match value {
        0x007F => 0x7F,
        0x0410 | 0x0430 => 0x61,
        0x0411 | 0x0431 => 0x62,
        0x0412 | 0x0432 => 0x77,
        0x0413 | 0x0433 => 0x67,
        0x0414 | 0x0434 => 0x64,
        0x0415 | 0x0435 => 0x65,
        0x0416 | 0x0436 => 0x76,
        0x0417 | 0x0437 => 0x7A,
        0x0418 | 0x0438 => 0x69,
        0x0419 | 0x0439 => 0x6A,
        0x041A | 0x043A => 0x6B,
        0x041B | 0x043B => 0x6C,
        0x041C | 0x043C => 0x6D,
        0x041D | 0x043D => 0x6E,
        0x041E | 0x043E => 0x6F,
        0x041F | 0x043F => 0x70,
        0x0420 | 0x0440 => 0x72,
        0x0421 | 0x0441 => 0x73,
        0x0422 | 0x0442 => 0x74,
        0x0423 | 0x0443 => 0x75,
        0x0424 | 0x0444 => 0x66,
        0x0425 | 0x0445 => 0x68,
        0x0426 | 0x0446 => 0x63,
        0x0427 | 0x0447 => 0x7E,
        0x0428 | 0x0448 => 0x7B,
        0x0429 | 0x0449 => 0x7D,
        0x042B | 0x044B => 0x79,
        0x042C | 0x044C => 0x78,
        0x042D | 0x044D => 0x7C,
        0x042E | 0x044E => 0x60,
        0x042F | 0x044F => 0x71,
        _ => -1,
    }
}

pub fn normalize_card_line(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    for value in line.chars() {
        result.push(match value {
            '\t' => ' ',
            '?' => '!',
            '&' => '+',
            '@' => 'A',
            '$' => 'S',
            '{' => '(',
            '}' => ')',
            '#' => 'N',
            '^' => '\u{2191}',
            '`' => '\u{2019}',
            '\\' => '/',
            '~' => '\u{2015}',
            _ => value,
        });
    }
    result
}

pub fn end_card() -> [u16; CARD_COLUMNS] {
    let mut image = [0u16; CARD_COLUMNS];
    image[0] = 0xFFF;
    image[40] = 0xFFF;
    image
}

/// Convert one UPP card line (up to 120 characters) into 80 columns × 12 rows.
pub fn build_card(line: &str) -> Result<[u16; CARD_COLUMNS], CoreError> {
    let text: String = line.chars().take(120).collect();
    let text = normalize_card_line(&text).replace('\'', "\u{2019}");
    let mut image = [0u16; CARD_COLUMNS];
    for (i, original) in text.chars().enumerate() {
        let mut ch = original.to_uppercase().next().unwrap_or(original);
        ch = match ch {
            '\u{0410}' => 'A',
            '\u{0412}' => 'B',
            '\u{0421}' => 'C',
            '\u{0415}' => 'E',
            '\u{041D}' => 'H',
            '\u{041A}' => 'K',
            '\u{041C}' => 'M',
            '\u{041E}' => 'O',
            '\u{0420}' => 'P',
            '\u{0422}' => 'T',
            '\u{0425}' => 'X',
            '\u{0423}' => 'Y',
            _ => ch,
        };
        ch = match ch {
            '\u{2264}' => '\u{2A7D}',
            '\u{2265}' => '\u{2A7E}',
            '\u{2469}' => '\u{23E8}',
            '\u{2423}' => ' ',
            '\u{25CA}' => '\u{25C7}',
            _ => ch,
        };
        let mut code: i32 = -1;
        for (c, table) in GOST_TO_UNICODE_LAT.iter().enumerate() {
            if *table as u32 == ch as u32 {
                code = c as i32;
                break;
            }
        }
        if code < 0 {
            return Err(CoreError::invalid_argument(format!(
                "Unsupported character U+{:04X} at position {}.",
                original as u32,
                i + 1
            )));
        }
        if ((code as u32).count_ones() & 1) == 0 {
            code |= 0x80;
        }
        let row = i / 10;
        for bit in 0..8 {
            if (code & (0x80 >> bit)) != 0 {
                image[(i % 10) * 8 + bit] |= 1u16 << row;
            }
        }
    }
    Ok(image)
}

pub fn build_deck(text: &str) -> Result<Vec<[u16; CARD_COLUMNS]>, CoreError> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = normalized.split('\n').collect();
    if let Some(last) = lines.last() {
        if last.is_empty() {
            lines.pop();
        }
    }
    let mut end = false;
    let mut cards = Vec::with_capacity(lines.len() + 1);
    for line in lines {
        if line.trim() == END_OF_DECK {
            cards.push(end_card());
            end = true;
            break;
        }
        cards.push(build_card(line)?);
    }
    if !end {
        cards.push(end_card());
    }
    Ok(cards)
}
