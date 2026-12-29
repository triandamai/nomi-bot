//! Protobuf as text that can be read, changed and sent, without knowing the message.

const MAX_BODY_BYTES: usize = 64 * 1024;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn format_body(bytes: &[u8], try_protobuf: bool) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let truncated = bytes.len() > MAX_BODY_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_BODY_BYTES)];
    let mut text = if try_protobuf {
        decode_proto_wire(slice, 0)
            .or_else(|| std::str::from_utf8(slice).ok().map(Into::into))
            .unwrap_or_else(|| format!("[binary {} B]", bytes.len()))
    } else if let Ok(s) = std::str::from_utf8(slice) {
        s.into()
    } else {
        format!("[binary {} B]", bytes.len())
    };
    if truncated {
        text.push_str(&format!("\n… ({} B total)", bytes.len()));
    }
    text
}

/// Lightweight Protobuf wire-format pretty printer for debug inspection. `parse_body` reads it back.
fn decode_proto_wire(mut buf: &[u8], depth: usize) -> Option<String> {
    if depth > 4 || buf.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    let indent = "  ".repeat(depth);
    while !buf.is_empty() {
        let tag = read_varint(&mut buf)?;
        let field = tag >> 3;
        let wire = tag & 0x07;
        if field == 0 {
            return None;
        }
        match wire {
            0 => {
                let value = read_varint(&mut buf)?;
                lines.push(format!("{indent}{field}: {value}"));
            }
            1 => {
                if buf.len() < 8 {
                    return None;
                }
                let value = u64::from_le_bytes(buf[..8].try_into().ok()?);
                buf = &buf[8..];
                lines.push(format!("{indent}{field}: {value}i64"));
            }
            2 => {
                let len = usize::try_from(read_varint(&mut buf)?).ok()?;
                if buf.len() < len {
                    return None;
                }
                let data = &buf[..len];
                buf = &buf[len..];
                if let Ok(text) = std::str::from_utf8(data)
                    && text.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
                {
                    lines.push(format!("{indent}{field}: {text:?}"));
                } else if let Some(nested) = decode_proto_wire(data, depth + 1) {
                    lines.push(format!("{indent}{field} {{\n{nested}\n{indent}}}"));
                } else {
                    lines.push(format!("{indent}{field}: `{}`", hex(data)));
                }
            }
            5 => {
                if buf.len() < 4 {
                    return None;
                }
                let value = u32::from_le_bytes(buf[..4].try_into().ok()?);
                buf = &buf[4..];
                lines.push(format!("{indent}{field}: {value}i32"));
            }
            _ => return None,
        }
    }
    Some(lines.join("\n"))
}

fn read_varint(buf: &mut &[u8]) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0;
    while !buf.is_empty() && shift < 64 {
        let byte = buf[0];
        *buf = &buf[1..];
        result |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

/// The bytes of what `format_body` shows. An error is the number of the line that is wrong.
pub(super) fn parse_body(text: &str) -> Result<Vec<u8>, usize> {
    let mut open: Vec<(u64, usize, Vec<u8>)> = Vec::new();
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let wrong = index + 1;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "}" {
            let (field, _, outside) = open.pop().ok_or(wrong)?;
            let inside = std::mem::replace(&mut out, outside);
            write_bytes(&mut out, field, &inside);
            continue;
        }
        let end = line.find(|letter: char| !letter.is_ascii_digit()).ok_or(wrong)?;
        let field: u64 = line[..end].parse().map_err(|_| wrong)?;
        if !(1..=536_870_911).contains(&field) {
            return Err(wrong);
        }
        let value = line[end..].trim_start();
        let value = value.strip_prefix(':').unwrap_or(value).trim();
        if value == "{" {
            open.push((field, wrong, std::mem::take(&mut out)));
            continue;
        }
        write_value(&mut out, field, value).ok_or(wrong)?;
    }
    match open.first() {
        Some((_, line, _)) => Err(*line),
        None => Ok(out),
    }
}

fn write_value(out: &mut Vec<u8>, field: u64, value: &str) -> Option<()> {
    if let Some(text) = value.strip_prefix('"') {
        write_bytes(out, field, unescape(text.strip_suffix('"')?)?.as_bytes());
    } else if let Some(digits) = value.strip_prefix('`') {
        let digits = digits.strip_suffix('`')?;
        if !digits.is_ascii() || !digits.len().is_multiple_of(2) {
            return None;
        }
        let pairs = (0..digits.len()).step_by(2);
        let bytes: Option<Vec<u8>> = pairs
            .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).ok())
            .collect();
        write_bytes(out, field, &bytes?);
    } else if let Some(number) = value.strip_suffix("i32") {
        let number: u32 = number.parse().ok()?;
        write_varint(out, field << 3 | 5);
        out.extend(number.to_le_bytes());
    } else if let Some(number) = value.strip_suffix("i64") {
        let number: u64 = number.parse().ok()?;
        write_varint(out, field << 3 | 1);
        out.extend(number.to_le_bytes());
    } else {
        let number = value
            .parse::<u64>()
            .or_else(|_| value.parse::<i64>().map(i64::cast_unsigned));
        write_varint(out, field << 3);
        write_varint(out, number.ok()?);
    }
    Some(())
}

/// Undoes `{:?}` of a text.
fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            // It should have ended the text.
            '"' => return None,
            '\\' => out.push(match letters.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '0' => '\0',
                same @ ('"' | '\'' | '\\') => same,
                'u' => {
                    let code: String = letters.by_ref().take_while(|letter| *letter != '}').collect();
                    char::from_u32(u32::from_str_radix(code.strip_prefix('{')?, 16).ok()?)?
                }
                _ => return None,
            }),
            letter => out.push(letter),
        }
    }
    Some(out)
}

fn write_bytes(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    write_varint(out, field << 3 | 2);
    write_varint(out, bytes.len() as u64);
    out.extend(bytes);
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}
