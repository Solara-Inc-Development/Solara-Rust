use crate::buf::{PacketReader, PacketWriter};
use crate::error::{ProtocolError, ProtocolResult};

pub const MAX_NBT_DEPTH: usize = 512;
pub const MAX_NBT_ELEMENTS: usize = 1_048_576;

const TAG_END: u8 = 0;
const TAG_BYTE: u8 = 1;
const TAG_SHORT: u8 = 2;
const TAG_INT: u8 = 3;
const TAG_LONG: u8 = 4;
const TAG_FLOAT: u8 = 5;
const TAG_DOUBLE: u8 = 6;
const TAG_BYTE_ARRAY: u8 = 7;
const TAG_STRING: u8 = 8;
const TAG_LIST: u8 = 9;
const TAG_COMPOUND: u8 = 10;
const TAG_INT_ARRAY: u8 = 11;
const TAG_LONG_ARRAY: u8 = 12;

/// Representation of a Minecraft Named Binary Tag (NBT) value.
#[derive(Debug, Clone, PartialEq)]
pub enum NbtTag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<NbtTag>),
    Compound(Vec<(String, NbtTag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtTag {
    pub const fn tag_id(&self) -> u8 {
        match self {
            Self::End => TAG_END,
            Self::Byte(_) => TAG_BYTE,
            Self::Short(_) => TAG_SHORT,
            Self::Int(_) => TAG_INT,
            Self::Long(_) => TAG_LONG,
            Self::Float(_) => TAG_FLOAT,
            Self::Double(_) => TAG_DOUBLE,
            Self::ByteArray(_) => TAG_BYTE_ARRAY,
            Self::String(_) => TAG_STRING,
            Self::List(_) => TAG_LIST,
            Self::Compound(_) => TAG_COMPOUND,
            Self::IntArray(_) => TAG_INT_ARRAY,
            Self::LongArray(_) => TAG_LONG_ARRAY,
        }
    }

    pub fn get(&self, key: &str) -> Option<&NbtTag> {
        match self {
            Self::Compound(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

fn read_nbt_string(r: &mut PacketReader<'_>) -> ProtocolResult<String> {
    let len = usize::from(r.read_u16()?);
    let bytes = r.read_exact(len)?;
    // Modified UTF-8 is ASCII-compatible for standard identifiers and text; validate UTF-8 cleanly.
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| ProtocolError::InvalidUtf8)
}

fn write_nbt_string(w: &mut PacketWriter, s: &str) {
    let mut end = s.len().min(usize::from(u16::MAX));
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &s.as_bytes()[..end];
    w.write_u16(bytes.len() as u16);
    w.write_slice(bytes);
}

enum NbtFrame {
    List {
        elem_id: u8,
        remaining: usize,
        items: Vec<NbtTag>,
    },
    Compound {
        entries: Vec<(String, NbtTag)>,
        pending_key: String,
    },
}

fn read_scalar_or_array(r: &mut PacketReader<'_>, tag_id: u8) -> ProtocolResult<NbtTag> {
    match tag_id {
        TAG_END => Ok(NbtTag::End),
        TAG_BYTE => Ok(NbtTag::Byte(r.read_i8()?)),
        TAG_SHORT => Ok(NbtTag::Short(r.read_i16()?)),
        TAG_INT => Ok(NbtTag::Int(r.read_i32()?)),
        TAG_LONG => Ok(NbtTag::Long(r.read_i64()?)),
        TAG_FLOAT => Ok(NbtTag::Float(r.read_f32()?)),
        TAG_DOUBLE => Ok(NbtTag::Double(r.read_f64()?)),
        TAG_BYTE_ARRAY => {
            let len = check_array_len(r.read_i32()?)?;
            let raw = r.read_exact(len)?;
            Ok(NbtTag::ByteArray(raw.iter().map(|&b| b as i8).collect()))
        }
        TAG_STRING => Ok(NbtTag::String(read_nbt_string(r)?)),
        TAG_INT_ARRAY => {
            let len = check_array_len(r.read_i32()?)?;
            let mut vals = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                vals.push(r.read_i32()?);
            }
            Ok(NbtTag::IntArray(vals))
        }
        TAG_LONG_ARRAY => {
            let len = check_array_len(r.read_i32()?)?;
            let mut vals = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                vals.push(r.read_i64()?);
            }
            Ok(NbtTag::LongArray(vals))
        }
        other => Err(ProtocolError::InvalidNbtTag(other)),
    }
}

fn read_payload(r: &mut PacketReader<'_>, root_tag_id: u8) -> ProtocolResult<NbtTag> {
    let mut stack: Vec<NbtFrame> = Vec::new();
    let mut next_tag_id = root_tag_id;

    loop {
        if stack.len() > MAX_NBT_DEPTH {
            return Err(ProtocolError::NbtDepthExceeded(MAX_NBT_DEPTH));
        }

        let mut completed = match next_tag_id {
            TAG_LIST => {
                let elem_id = r.read_u8()?;
                let len = check_array_len(r.read_i32()?)?;
                if elem_id == TAG_END && len > 0 {
                    return Err(ProtocolError::InvalidNbtTag(elem_id));
                }
                if len == 0 {
                    NbtTag::List(Vec::new())
                } else {
                    stack.push(NbtFrame::List {
                        elem_id,
                        remaining: len,
                        items: Vec::with_capacity(len.min(1024)),
                    });
                    next_tag_id = elem_id;
                    continue;
                }
            }
            TAG_COMPOUND => {
                let child_id = r.read_u8()?;
                if child_id == TAG_END {
                    NbtTag::Compound(Vec::new())
                } else {
                    let pending_key = read_nbt_string(r)?;
                    stack.push(NbtFrame::Compound {
                        entries: Vec::new(),
                        pending_key,
                    });
                    next_tag_id = child_id;
                    continue;
                }
            }
            other => read_scalar_or_array(r, other)?,
        };

        loop {
            match stack.pop() {
                None => return Ok(completed),
                Some(NbtFrame::List {
                    elem_id,
                    mut remaining,
                    mut items,
                }) => {
                    items.push(completed);
                    remaining -= 1;
                    if remaining == 0 {
                        completed = NbtTag::List(items);
                    } else {
                        stack.push(NbtFrame::List {
                            elem_id,
                            remaining,
                            items,
                        });
                        next_tag_id = elem_id;
                        break;
                    }
                }
                Some(NbtFrame::Compound {
                    mut entries,
                    pending_key,
                }) => {
                    entries.push((pending_key, completed));
                    let child_id = r.read_u8()?;
                    if child_id == TAG_END {
                        completed = NbtTag::Compound(entries);
                    } else {
                        let next_key = read_nbt_string(r)?;
                        stack.push(NbtFrame::Compound {
                            entries,
                            pending_key: next_key,
                        });
                        next_tag_id = child_id;
                        break;
                    }
                }
            }
        }
    }
}

fn check_array_len(raw: i32) -> ProtocolResult<usize> {
    if raw < 0 {
        return Err(ProtocolError::NegativeLength(raw));
    }
    let len = raw as usize;
    if len > MAX_NBT_ELEMENTS {
        return Err(ProtocolError::LengthTooLarge {
            len,
            max: MAX_NBT_ELEMENTS,
        });
    }
    Ok(len)
}

fn write_payload(w: &mut PacketWriter, tag: &NbtTag) {
    match tag {
        NbtTag::End => {}
        NbtTag::Byte(v) => w.write_i8(*v),
        NbtTag::Short(v) => w.write_i16(*v),
        NbtTag::Int(v) => w.write_i32(*v),
        NbtTag::Long(v) => w.write_i64(*v),
        NbtTag::Float(v) => w.write_f32(*v),
        NbtTag::Double(v) => w.write_f64(*v),
        NbtTag::ByteArray(vals) => {
            w.write_i32(vals.len() as i32);
            for &b in vals {
                w.write_i8(b);
            }
        }
        NbtTag::String(s) => write_nbt_string(w, s),
        NbtTag::List(items) => {
            let elem_id = items.first().map_or(TAG_END, NbtTag::tag_id);
            w.write_u8(elem_id);
            w.write_i32(items.len() as i32);
            for item in items {
                write_payload(w, item);
            }
        }
        NbtTag::Compound(entries) => {
            for (name, val) in entries {
                w.write_u8(val.tag_id());
                write_nbt_string(w, name);
                write_payload(w, val);
            }
            w.write_u8(TAG_END);
        }
        NbtTag::IntArray(vals) => {
            w.write_i32(vals.len() as i32);
            for &v in vals {
                w.write_i32(v);
            }
        }
        NbtTag::LongArray(vals) => {
            w.write_i32(vals.len() as i32);
            for &v in vals {
                w.write_i64(v);
            }
        }
    }
}

/// Reads anonymous/rootless Network NBT (used on the wire in Minecraft 1.20.2+ / 26.3).
pub fn read_network_nbt(r: &mut PacketReader<'_>) -> ProtocolResult<NbtTag> {
    let tag_id = r.read_u8()?;
    read_payload(r, tag_id)
}

fn try_write_nbt_string(w: &mut PacketWriter, s: &str) -> ProtocolResult<()> {
    let max = usize::from(u16::MAX);
    if s.len() > max {
        return Err(ProtocolError::LengthTooLarge { len: s.len(), max });
    }
    w.write_u16(s.len() as u16);
    w.write_slice(s.as_bytes());
    Ok(())
}

fn try_write_payload(w: &mut PacketWriter, tag: &NbtTag) -> ProtocolResult<()> {
    match tag {
        NbtTag::End => {}
        NbtTag::Byte(v) => w.write_i8(*v),
        NbtTag::Short(v) => w.write_i16(*v),
        NbtTag::Int(v) => w.write_i32(*v),
        NbtTag::Long(v) => w.write_i64(*v),
        NbtTag::Float(v) => w.write_f32(*v),
        NbtTag::Double(v) => w.write_f64(*v),
        NbtTag::ByteArray(vals) => {
            let len = i32::try_from(vals.len()).map_err(|_| ProtocolError::LengthTooLarge {
                len: vals.len(),
                max: i32::MAX as usize,
            })?;
            w.write_i32(len);
            for &b in vals {
                w.write_i8(b);
            }
        }
        NbtTag::String(s) => try_write_nbt_string(w, s)?,
        NbtTag::List(items) => {
            let len = i32::try_from(items.len()).map_err(|_| ProtocolError::LengthTooLarge {
                len: items.len(),
                max: i32::MAX as usize,
            })?;
            let elem_id = items.first().map_or(TAG_END, NbtTag::tag_id);
            w.write_u8(elem_id);
            w.write_i32(len);
            for item in items {
                try_write_payload(w, item)?;
            }
        }
        NbtTag::Compound(entries) => {
            for (name, val) in entries {
                w.write_u8(val.tag_id());
                try_write_nbt_string(w, name)?;
                try_write_payload(w, val)?;
            }
            w.write_u8(TAG_END);
        }
        NbtTag::IntArray(vals) => {
            let len = i32::try_from(vals.len()).map_err(|_| ProtocolError::LengthTooLarge {
                len: vals.len(),
                max: i32::MAX as usize,
            })?;
            w.write_i32(len);
            for &v in vals {
                w.write_i32(v);
            }
        }
        NbtTag::LongArray(vals) => {
            let len = i32::try_from(vals.len()).map_err(|_| ProtocolError::LengthTooLarge {
                len: vals.len(),
                max: i32::MAX as usize,
            })?;
            w.write_i32(len);
            for &v in vals {
                w.write_i64(v);
            }
        }
    }
    Ok(())
}

/// Writes anonymous/rootless Network NBT, rejecting strings/keys longer than 65535 bytes.
pub fn try_write_network_nbt(w: &mut PacketWriter, tag: &NbtTag) -> ProtocolResult<()> {
    w.write_u8(tag.tag_id());
    try_write_payload(w, tag)
}

/// Writes anonymous/rootless Network NBT (used on the wire in Minecraft 1.20.2+ / 26.3).
pub fn write_network_nbt(w: &mut PacketWriter, tag: &NbtTag) {
    w.write_u8(tag.tag_id());
    write_payload(w, tag);
}

/// Reads classic named-root NBT (used in Anvil `.mca` region files and `level.dat`).
pub fn read_named_nbt(r: &mut PacketReader<'_>) -> ProtocolResult<(String, NbtTag)> {
    let tag_id = r.read_u8()?;
    if tag_id == TAG_END {
        return Ok((String::new(), NbtTag::End));
    }
    let name = read_nbt_string(r)?;
    let tag = read_payload(r, tag_id)?;
    Ok((name, tag))
}

/// Writes classic named-root NBT, rejecting strings/keys longer than 65535 bytes.
pub fn try_write_named_nbt(w: &mut PacketWriter, name: &str, tag: &NbtTag) -> ProtocolResult<()> {
    w.write_u8(tag.tag_id());
    if !matches!(tag, NbtTag::End) {
        try_write_nbt_string(w, name)?;
        try_write_payload(w, tag)?;
    }
    Ok(())
}

/// Writes classic named-root NBT (used in Anvil `.mca` region files and `level.dat`).
pub fn write_named_nbt(w: &mut PacketWriter, name: &str, tag: &NbtTag) {
    w.write_u8(tag.tag_id());
    if !matches!(tag, NbtTag::End) {
        write_nbt_string(w, name);
        write_payload(w, tag);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_and_named_nbt_roundtrip() {
        let doc = NbtTag::Compound(vec![
            ("text".into(), NbtTag::String("Hello Solara".into())),
            ("protocol".into(), NbtTag::Int(777)),
            ("heights".into(), NbtTag::LongArray(vec![1, 2, 3, -4])),
        ]);

        let mut nw = PacketWriter::new();
        write_network_nbt(&mut nw, &doc);
        let mut nr = PacketReader::new(nw.as_slice());
        assert_eq!(read_network_nbt(&mut nr).expect("net nbt"), doc);
        nr.ensure_empty().expect("empty");

        let mut dw = PacketWriter::new();
        write_named_nbt(&mut dw, "Level", &doc);
        let mut dr = PacketReader::new(dw.as_slice());
        let (root_name, parsed) = read_named_nbt(&mut dr).expect("disk nbt");
        assert_eq!(root_name, "Level");
        assert_eq!(parsed, doc);
        dr.ensure_empty().expect("empty");
    }

    #[test]
    fn enforces_max_nesting_depth() {
        let mut w = PacketWriter::new();
        w.write_u8(TAG_LIST);
        for _ in 0..=(MAX_NBT_DEPTH + 2) {
            w.write_u8(TAG_LIST);
            w.write_i32(1);
        }
        let mut r = PacketReader::new(w.as_slice());
        assert!(matches!(
            read_network_nbt(&mut r),
            Err(ProtocolError::NbtDepthExceeded(_))
        ));
    }

    #[test]
    fn write_nbt_string_clamps_utf8_boundary_without_corrupting_stream() {
        let mut long = "a".repeat(usize::from(u16::MAX) - 1);
        long.push('é'); // 2-byte UTF-8 straddling byte 65535
        long.push_str(&"z".repeat(200));
        let doc = NbtTag::Compound(vec![
            ("big".into(), NbtTag::String(long)),
            ("after".into(), NbtTag::Int(42)),
        ]);
        let mut w = PacketWriter::new();
        write_network_nbt(&mut w, &doc);
        let mut r = PacketReader::new(w.as_slice());
        let decoded = read_network_nbt(&mut r).expect("valid bounded NBT");
        r.ensure_empty().expect("no trailing bytes");
        assert_eq!(decoded.get("after"), Some(&NbtTag::Int(42)));
        let Some(NbtTag::String(big)) = decoded.get("big") else {
            panic!("expected big string");
        };
        assert_eq!(big.len(), usize::from(u16::MAX) - 1);
    }

    #[test]
    fn try_write_nbt_rejects_oversized_strings_and_keys() {
        let too_long = "x".repeat(usize::from(u16::MAX) + 1);
        let mut w = PacketWriter::new();
        assert!(matches!(
            try_write_network_nbt(&mut w, &NbtTag::String(too_long.clone())),
            Err(ProtocolError::LengthTooLarge { .. })
        ));
        let mut w2 = PacketWriter::new();
        let bad_doc = NbtTag::Compound(vec![(too_long.clone(), NbtTag::Byte(1))]);
        assert!(matches!(
            try_write_named_nbt(&mut w2, "root", &bad_doc),
            Err(ProtocolError::LengthTooLarge { .. })
        ));
        let mut w3 = PacketWriter::new();
        assert!(matches!(
            try_write_named_nbt(&mut w3, &too_long, &NbtTag::Byte(1)),
            Err(ProtocolError::LengthTooLarge { .. })
        ));
    }
}
