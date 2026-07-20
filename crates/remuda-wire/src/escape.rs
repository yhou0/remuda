use crate::WireError;

pub(crate) fn escape_field(value: &str) -> String {
    value
        .bytes()
        .flat_map(|byte| match byte {
            b'%' => "%25".bytes().collect::<Vec<_>>(),
            b'\t' => "%09".bytes().collect(),
            b'\n' => "%0A".bytes().collect(),
            b'\r' => "%0D".bytes().collect(),
            other => vec![other],
        })
        .map(char::from)
        .collect()
}

pub(crate) fn unescape_field(value: &str) -> Result<String, WireError> {
    if value.is_empty() || value.len() > 1024 {
        return Err(WireError::Malformed("field is empty or too long"));
    }
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            output.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len() {
            return Err(WireError::Malformed("incomplete percent escape"));
        }
        output.push((hex_value(bytes[index + 1])? << 4) | hex_value(bytes[index + 2])?);
        index += 3;
    }
    String::from_utf8(output).map_err(|_| WireError::Malformed("field is not UTF-8"))
}

fn hex_value(byte: u8) -> Result<u8, WireError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(WireError::Malformed("invalid percent escape")),
    }
}
