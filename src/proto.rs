//! Generic protobuf wire decoding/encoding extracted from platform.rs.

// ---------- generic protobuf wire decoding ----------

#[derive(Clone, Debug)]
pub enum ProtoValue {
    Varint(u64),
    Bytes(Vec<u8>),
    Fixed32(u32),
    Fixed64(u64),
}

pub fn proto_decode(data: &[u8]) -> Vec<(u32, ProtoValue)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    fn varint(data: &[u8], pos: &mut usize) -> Option<u64> {
        let mut result = 0u64;
        let mut shift = 0;
        loop {
            if *pos >= data.len() || shift >= 64 {
                return None;
            }
            let b = data[*pos];
            *pos += 1;
            result |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Some(result);
            }
            shift += 7;
        }
    }
    while pos < data.len() {
        let Some(tag) = varint(data, &mut pos) else {
            break;
        };
        let field = (tag >> 3) as u32;
        let wire = tag & 7;
        if field == 0 {
            break;
        }
        match wire {
            0 => match varint(data, &mut pos) {
                Some(v) => out.push((field, ProtoValue::Varint(v))),
                None => break,
            },
            2 => {
                let Some(len) = varint(data, &mut pos) else {
                    break;
                };
                let len = len as usize;
                if pos + len > data.len() {
                    break;
                }
                out.push((field, ProtoValue::Bytes(data[pos..pos + len].to_vec())));
                pos += len;
            }
            5 => {
                if pos + 4 > data.len() {
                    break;
                }
                out.push((
                    field,
                    ProtoValue::Fixed32(u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap())),
                ));
                pos += 4;
            }
            1 => {
                if pos + 8 > data.len() {
                    break;
                }
                out.push((
                    field,
                    ProtoValue::Fixed64(u64::from_le_bytes(data[pos..pos + 8].try_into().unwrap())),
                ));
                pos += 8;
            }
            _ => break,
        }
    }
    out
}

pub fn proto_string(fields: &[(u32, ProtoValue)], field: u32) -> Option<String> {
    fields.iter().find_map(|(f, v)| {
        if *f == field {
            if let ProtoValue::Bytes(b) = v {
                return String::from_utf8(b.clone()).ok();
            }
        }
        None
    })
}
pub fn proto_varint(fields: &[(u32, ProtoValue)], field: u32) -> Option<u64> {
    fields.iter().find_map(|(f, v)| {
        if *f == field {
            if let ProtoValue::Varint(n) = v {
                return Some(*n);
            }
        }
        None
    })
}
pub fn proto_bytes<'a>(fields: &'a [(u32, ProtoValue)], field: u32) -> Option<&'a [u8]> {
    fields.iter().find_map(|(f, v)| {
        if *f == field {
            if let ProtoValue::Bytes(b) = v {
                return Some(b.as_slice());
            }
        }
        None
    })
}

pub fn proto_encode_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    encode_varint(out, ((field as u64) << 3) | 0);
    encode_varint(out, value);
}
pub fn proto_encode_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    encode_varint(out, ((field as u64) << 3) | 2);
    encode_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}
pub(crate) fn encode_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}
