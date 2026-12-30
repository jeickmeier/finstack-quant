//! FQS1 = magic, u32 little-endian directory length, 32-byte SHA-256
//! of directory, canonical directory JSON, then contiguous record blocks.
//! Typed compact serde_json encodes finite doubles with round-trip precision.
//! Hashes detect corruption, not forgery by someone who can replace the index.
use super::{
    directory::{check_keys, check_manifest},
    model::{Payload, encode},
    types::*,
};
use finstack_quant_core::{Error, Result};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fmt::Display,
    io::{self, Write},
};

pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_DIRECTORY: usize = 1024 * 1024;
const HEADER: usize = 40;
const MAGIC: &[u8; 4] = b"FQS1";
pub(super) fn invalid(msg: impl Display) -> Error {
    Error::Validation(format!("Study archive: {msg}"))
}

pub(super) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}

struct Limited {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for Limited {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > self.limit - self.bytes.len() {
            return Err(io::Error::other("study byte limit exceeded"));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn canonical(value: &impl Serialize, limit: usize) -> Result<Vec<u8>> {
    let mut writer = Limited {
        bytes: vec![],
        limit,
    };
    serde_json::to_writer(&mut writer, value).map_err(invalid)?;
    Ok(writer.bytes)
}

fn parse<T: DeserializeOwned + Serialize>(bytes: &[u8]) -> Result<T> {
    let value = serde_json::from_slice::<T>(bytes).map_err(invalid)?;
    // Noncanonical encodings can hide ignored fields or duplicate map keys.
    if canonical(&value, bytes.len())? != bytes {
        return Err(invalid("noncanonical JSON record"));
    }
    Ok(value)
}

pub(super) fn pack(manifest: &mut StudyManifest, entries: &[StudyEntry]) -> Result<Vec<u8>> {
    check_keys(entries.iter().map(|e| e.key.as_str()))?;
    let mut body = Vec::new();
    let mut expanded = 0;
    let mut remaining = MAX_BYTES;
    for entry in entries {
        entry.check_layout(None)?;
        let descriptor = entry.describe()?;
        let result = entry.replay(None)?;
        remaining -= canonical(&result, remaining)?.len();
        let raw = encode(entry, result.draws())?;
        expanded += raw.len();
        if expanded > MAX_BYTES {
            return Err(invalid("expanded payloads exceed 16 MiB"));
        }
        let sha256 = hash(&raw);
        let length = raw.len();
        let stored = if manifest.compressed {
            let mut encoder = ZlibEncoder::new(
                Limited {
                    bytes: vec![],
                    limit: MAX_BYTES - body.len(),
                },
                Compression::default(),
            );
            encoder.write_all(&raw).map_err(invalid)?;
            encoder.finish().map_err(invalid)?.bytes
        } else {
            raw
        };
        if stored.len() > MAX_BYTES - body.len() {
            return Err(invalid("archive exceeds 16 MiB"));
        }
        manifest.members.push(StudyMember {
            descriptor,
            offset: body.len(),
            length: stored.len(),
            expanded: length,
            stored_sha256: hash(&stored),
            sha256,
        });
        body.extend_from_slice(&stored);
    }
    check_manifest(manifest, body.len())?;
    let json = canonical(manifest, MAX_DIRECTORY)?;
    let size = HEADER + json.len() + body.len();
    if size > MAX_BYTES {
        return Err(invalid("archive exceeds 16 MiB"));
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&Sha256::digest(&json));
    out.extend_from_slice(&json);
    out.extend_from_slice(&body);
    Ok(out)
}

pub(super) struct Directory<'a> {
    pub manifest: StudyManifest,
    body: &'a [u8],
}
impl<'a> Directory<'a> {
    pub(super) fn open(bytes: &'a [u8]) -> Result<Self> {
        if !(HEADER..=MAX_BYTES).contains(&bytes.len()) || !bytes.starts_with(MAGIC) {
            return Err(invalid("bad archive size, signature or version"));
        }
        let n = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        if n > MAX_DIRECTORY || HEADER + n > bytes.len() {
            return Err(invalid("invalid directory size"));
        }
        let (index, body) = bytes[HEADER..].split_at(n);
        if Sha256::digest(index)[..] != bytes[8..HEADER] {
            return Err(invalid("directory digest mismatch"));
        }
        let manifest = parse(index)?;
        check_manifest(&manifest, body.len())?;
        for member in &manifest.members {
            if hash(&body[member.offset..member.offset + member.length]) != member.stored_sha256 {
                return Err(invalid(format!(
                    "stored digest mismatch for {}",
                    member.descriptor.key
                )));
            }
        }
        Ok(Self { manifest, body })
    }
    fn decode(&self, member: &StudyMember) -> Result<Payload> {
        let bytes = &self.body[member.offset..member.offset + member.length];
        let mut expanded;
        let raw = if self.manifest.compressed {
            expanded = vec![0; member.expanded + 1];
            let mut decoder = Decompress::new(true);
            let status = decoder
                .decompress(bytes, &mut expanded, FlushDecompress::Finish)
                .map_err(invalid)?;
            if status != Status::StreamEnd
                || decoder.total_in() != member.length as u64
                || decoder.total_out() != member.expanded as u64
            {
                return Err(invalid("truncated, trailing or excessive zlib expansion"));
            }
            &expanded[..member.expanded]
        } else {
            bytes
        };
        if hash(raw) != member.sha256 {
            return Err(invalid("record digest mismatch"));
        }
        let payload: Payload = parse(raw)?;
        payload.entry.check_layout(Some(&payload.draws))?;
        if payload.entry.describe()? != member.descriptor {
            return Err(invalid(
                "record disagrees with directory, shape or specification",
            ));
        }
        Ok(payload)
    }

    pub(super) fn read(&self, keys: Option<&[String]>) -> Result<Vec<StudyRecord>> {
        let members = &self.manifest.members;
        let selected = if let Some(keys) = keys {
            check_keys(keys.iter().map(String::as_str))?;
            keys.iter()
                .map(|key| {
                    members
                        .iter()
                        .find(|m| m.descriptor.key == *key)
                        .ok_or_else(|| invalid(format!("unknown key {key}")))
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            members.iter().collect()
        };
        let mut records = vec![];
        let mut remaining = MAX_BYTES;
        for member in selected {
            let payload = self.decode(member)?;
            let result = payload.entry.replay(Some(payload.draws))?;
            remaining -= canonical(&result, remaining)?.len();
            records.push(StudyRecord {
                entry: payload.entry,
                result,
            });
        }
        Ok(records)
    }
}
