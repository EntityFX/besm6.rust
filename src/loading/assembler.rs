//! Minimal BESM-6 assembler used by the native boot pult program.

use crate::error::CoreError;

pub fn assemble_word(source: &str) -> Result<u64, CoreError> {
    let line = source.trim();
    let (left_source, right_source) = match line.find(',') {
        Some(i) => (&line[..i], line[i + 1..].trim()),
        None => (line, ""),
    };
    let left = assemble_field(left_source)? as u64 & 0xFFFFFF;
    if right_source.is_empty() { return Ok(left); }
    let right = assemble_field(right_source)? as u64 & 0xFFFFFF;
    Ok((left << 24) | right)
}

fn assemble_field(source: &str) -> Result<u32, CoreError> {
    let s = source.trim();
    if s.is_empty() { return Ok(0); }
    if is_octal(s) { return Ok((parse_octal(s) & 0xFFFFFF) as u32); }
    let mut parts = s.splitn(2, char::is_whitespace);
    let mnemonic = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();
    let opcode = opcode_of(mnemonic).ok_or_else(|| {
        CoreError::invalid_argument(format!("Unsupported mnemonic: {mnemonic}"))
    })?;
    let paren = rest.find('(');
    let addr_part = paren.map_or(rest, |p| &rest[..p]).trim();
    let mut addr: i64 = 0;
    if is_octal(addr_part) { addr = parse_octal(addr_part); }
    else if let Some(stripped) = addr_part.strip_prefix('-') {
        if is_octal(stripped) { addr = -parse_octal(stripped); }
    }
    let mut reg: u32 = 0;
    if let Some(p) = paren {
        if let Some(close) = rest[p + 1..].find(')') {
            let r = rest[p + 1..p + 1 + close].trim();
            if is_octal(r) { reg = parse_octal(r) as u32; }
        }
    }
    let addr = (addr as u64 & 0x7FFF) as u32;
    Ok(((reg << 20) | ((opcode as u32) << 12) | addr) & 0xFFFFFF)
}

// Core mnemonics used by the boot pult; the full MADLEN/BEMSH table can be
// extended here without changing the caller surface.
fn opcode_of(name: &str) -> Option<u16> {
    match name.to_ascii_lowercase().as_str() {
        "atx" | "зп" | "зпм" => Some(0x00),
        "mod" | "рег" => Some(0x02),
        "xta" | "сч" => Some(0x08),
        "vtm" | "уиа" => Some(0x80 | (4 << 3)),
        "utm" | "слиа" => Some(0x80 | (5 << 3)),
        "v1m" | "пино" => Some(0x80 | (13 << 3)),
        "stop" | "стоп" => Some(0x80 | (11 << 3)),
        _ => None,
    }
}

fn is_octal(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| ('0'..='7').contains(&c))
}

fn parse_octal(s: &str) -> i64 {
    let mut value = 0i64;
    for c in s.trim().chars() {
        if ('0'..='7').contains(&c) { value = (value << 3) | (c as i64 - '0' as i64); }
    }
    value
}
