use crate::TensorSignature;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_HEADER_BYTES: usize = 16 * 1024 * 1024;
const MAX_TENSORS: usize = 100_000;
const MAX_METADATA_ENTRIES: usize = 100_000;
const MAX_TENSOR_NAME_BYTES: usize = 4096;
const MAX_DIMENSIONS: usize = 8;

#[derive(Debug, Clone, Copy)]
pub(super) struct HeaderParseError {
    pub code: &'static str,
    pub reason: &'static str,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TensorInfo {
    dtype: String,
    shape: Vec<u64>,
    data_offsets: [u64; 2],
}

struct SafeTensorsHeader {
    tensors: Vec<(String, TensorInfo)>,
    metadata: BTreeMap<String, String>,
}

impl<'de> Deserialize<'de> for SafeTensorsHeader {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HeaderVisitor;

        impl<'de> Visitor<'de> for HeaderVisitor {
            type Value = SafeTensorsHeader;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a SafeTensors header object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut keys = BTreeSet::new();
                let mut tensors = Vec::new();
                let mut metadata = BTreeMap::new();
                while let Some(name) = map.next_key::<String>()? {
                    if !keys.insert(name.clone()) {
                        return Err(A::Error::custom("duplicate SafeTensors header key"));
                    }
                    if name == "__metadata__" {
                        metadata = map.next_value::<BTreeMap<String, String>>()?;
                        if metadata.len() > MAX_METADATA_ENTRIES {
                            return Err(A::Error::custom(
                                "SafeTensors metadata exceeds the 100,000 entry limit",
                            ));
                        }
                        continue;
                    }
                    if tensors.len() >= MAX_TENSORS {
                        return Err(A::Error::custom(
                            "SafeTensors header exceeds the 100,000 tensor limit",
                        ));
                    }
                    if name.len() > MAX_TENSOR_NAME_BYTES {
                        return Err(A::Error::custom(
                            "SafeTensors tensor name exceeds the 4 KiB limit",
                        ));
                    }
                    let info = map.next_value::<TensorInfo>()?;
                    if info.dtype.is_empty()
                        || info.dtype.len() > 32
                        || info.shape.len() > MAX_DIMENSIONS
                        || info.data_offsets[0] > info.data_offsets[1]
                    {
                        return Err(A::Error::custom(
                            "SafeTensors tensor metadata is invalid or exceeds limits",
                        ));
                    }
                    tensors.push((name, info));
                }
                Ok(SafeTensorsHeader { tensors, metadata })
            }
        }

        deserializer.deserialize_map(HeaderVisitor)
    }
}

pub(super) fn parse_safetensors_header(
    header: &[u8],
) -> Result<Vec<TensorSignature>, HeaderParseError> {
    parse_safetensors_header_with_metadata(header).map(|(tensors, _)| tensors)
}

pub(super) fn parse_safetensors_header_with_metadata(
    header: &[u8],
) -> Result<(Vec<TensorSignature>, BTreeMap<String, String>), HeaderParseError> {
    let length_prefix = header.get(..8).ok_or(HeaderParseError {
        code: "invalid_header",
        reason: "SafeTensors header is shorter than its length prefix.",
    })?;
    let header_len = u64::from_le_bytes(length_prefix.try_into().expect("length is checked"));
    let header_len = usize::try_from(header_len).map_err(|_| HeaderParseError {
        code: "header_too_large",
        reason: "SafeTensors header length is not representable.",
    })?;
    if header_len > MAX_HEADER_BYTES {
        return Err(HeaderParseError {
            code: "header_too_large",
            reason: "SafeTensors header exceeds the 16 MiB limit.",
        });
    }
    let end = 8_usize.checked_add(header_len).ok_or(HeaderParseError {
        code: "header_too_large",
        reason: "SafeTensors header length overflows the address space.",
    })?;
    let json_bytes = header.get(8..end).ok_or(HeaderParseError {
        code: "truncated_header",
        reason: "SafeTensors header bytes are truncated.",
    })?;
    let parsed =
        serde_json::from_slice::<SafeTensorsHeader>(json_bytes).map_err(|_| HeaderParseError {
            code: "invalid_header",
            reason: "SafeTensors header contains malformed, duplicate, or oversized metadata.",
        })?;

    let tensors = parsed
        .tensors
        .into_iter()
        .map(|(name, info)| TensorSignature {
            name,
            dtype: info.dtype,
            shape: info.shape,
        })
        .collect();
    Ok((tensors, parsed.metadata))
}

pub(super) fn parse_gguf_header(header: &[u8]) -> Result<Vec<TensorSignature>, HeaderParseError> {
    if header.len() > MAX_HEADER_BYTES {
        return Err(HeaderParseError {
            code: "header_too_large",
            reason: "GGUF metadata header exceeds the 16 MiB limit.",
        });
    }
    let mut cursor = Cursor::new(header);
    if cursor.read_bytes(4)? != b"GGUF" {
        return Err(invalid_gguf());
    }
    let version = cursor.read_u32()?;
    if !(2..=3).contains(&version) {
        return Err(HeaderParseError {
            code: "unsupported_gguf_version",
            reason: "Only GGUF versions 2 and 3 are supported.",
        });
    }
    let tensor_count = checked_count(cursor.read_u64()?, MAX_TENSORS, "tensor")?;
    let metadata_count = checked_count(cursor.read_u64()?, MAX_METADATA_ENTRIES, "metadata")?;
    for _ in 0..metadata_count {
        cursor.read_string()?;
        let value_type = cursor.read_u32()?;
        cursor.skip_metadata_value(value_type, true)?;
    }

    let mut tensors = Vec::with_capacity(tensor_count);
    for _ in 0..tensor_count {
        let name = cursor.read_string()?;
        if name.len() > MAX_TENSOR_NAME_BYTES {
            return Err(HeaderParseError {
                code: "invalid_tensor_metadata",
                reason: "GGUF tensor name exceeds the 4 KiB limit.",
            });
        }
        let dimension_count = cursor.read_u32()? as usize;
        if dimension_count > MAX_DIMENSIONS {
            return Err(HeaderParseError {
                code: "invalid_tensor_metadata",
                reason: "GGUF tensor rank exceeds the eight-dimension limit.",
            });
        }
        let mut shape = Vec::with_capacity(dimension_count);
        for _ in 0..dimension_count {
            shape.push(cursor.read_u64()?);
        }
        // GGUF stores the contiguous dimension first; recipes use outermost-first shapes.
        shape.reverse();
        let tensor_type = cursor.read_u32()?;
        cursor.read_u64()?;
        tensors.push(TensorSignature {
            name: name.to_owned(),
            dtype: ggml_type_name(tensor_type)
                .unwrap_or_else(|| format!("GGML_TYPE_{tensor_type}")),
            shape,
        });
    }
    Ok(tensors)
}

fn checked_count(
    value: u64,
    maximum: usize,
    kind: &'static str,
) -> Result<usize, HeaderParseError> {
    let count = usize::try_from(value).map_err(|_| HeaderParseError {
        code: "header_too_large",
        reason: "GGUF count is not representable.",
    })?;
    if count > maximum {
        return Err(HeaderParseError {
            code: "header_too_large",
            reason: match kind {
                "tensor" => "GGUF tensor count exceeds the 100,000 tensor limit.",
                _ => "GGUF metadata count exceeds the 100,000 entry limit.",
            },
        });
    }
    Ok(count)
}

fn ggml_type_name(value: u32) -> Option<String> {
    let name = match value {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        6 => "Q5_0",
        7 => "Q5_1",
        8 => "Q8_0",
        9 => "Q8_1",
        10 => "Q2_K",
        11 => "Q3_K",
        12 => "Q4_K",
        13 => "Q5_K",
        14 => "Q6_K",
        15 => "Q8_K",
        16 => "IQ2_XXS",
        17 => "IQ2_XS",
        18 => "IQ3_XXS",
        19 => "IQ1_S",
        20 => "IQ4_NL",
        21 => "IQ3_S",
        22 => "IQ2_S",
        23 => "IQ4_XS",
        24 => "I8",
        25 => "I16",
        26 => "I32",
        27 => "I64",
        28 => "F64",
        29 => "IQ1_M",
        30 => "BF16",
        31 => "Q4_0_4_4",
        32 => "Q4_0_4_8",
        33 => "Q4_0_8_8",
        34 => "TQ1_0",
        35 => "TQ2_0",
        36 => "MXFP4",
        37 => "NVFP4",
        38 => "Q1_0",
        _ => return None,
    };
    Some(name.to_owned())
}

fn invalid_gguf() -> HeaderParseError {
    HeaderParseError {
        code: "invalid_header",
        reason: "GGUF header has an invalid magic value or is truncated.",
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn read_bytes(&mut self, length: usize) -> Result<&'a [u8], HeaderParseError> {
        let end = self.offset.checked_add(length).ok_or(invalid_gguf())?;
        let value = self.bytes.get(self.offset..end).ok_or(invalid_gguf())?;
        self.offset = end;
        Ok(value)
    }

    fn read_u8(&mut self) -> Result<u8, HeaderParseError> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, HeaderParseError> {
        Ok(u16::from_le_bytes(
            self.read_bytes(2)?.try_into().expect("length is checked"),
        ))
    }

    fn read_u32(&mut self) -> Result<u32, HeaderParseError> {
        Ok(u32::from_le_bytes(
            self.read_bytes(4)?.try_into().expect("length is checked"),
        ))
    }

    fn read_u64(&mut self) -> Result<u64, HeaderParseError> {
        Ok(u64::from_le_bytes(
            self.read_bytes(8)?.try_into().expect("length is checked"),
        ))
    }

    fn read_string(&mut self) -> Result<&'a str, HeaderParseError> {
        let length = usize::try_from(self.read_u64()?).map_err(|_| invalid_gguf())?;
        let bytes = self.read_bytes(length)?;
        std::str::from_utf8(bytes).map_err(|_| invalid_gguf())
    }

    fn skip_metadata_value(
        &mut self,
        value_type: u32,
        allow_array: bool,
    ) -> Result<(), HeaderParseError> {
        match value_type {
            0 | 1 | 7 => {
                let value = self.read_u8()?;
                if value_type == 7 && value > 1 {
                    return Err(invalid_gguf());
                }
            }
            2 | 3 => {
                self.read_u16()?;
            }
            4..=6 => {
                self.read_u32()?;
            }
            8 => {
                self.read_string()?;
            }
            9 if allow_array => {
                let element_type = self.read_u32()?;
                let count = checked_count(self.read_u64()?, MAX_METADATA_ENTRIES, "metadata")?;
                if element_type == 9 {
                    return Err(invalid_gguf());
                }
                for _ in 0..count {
                    self.skip_metadata_value(element_type, false)?;
                }
            }
            10..=12 => {
                self.read_u64()?;
            }
            _ => return Err(invalid_gguf()),
        }
        Ok(())
    }
}
