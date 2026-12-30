//! Check every member, including unselected data and internal XLSX parts.
//! Validate names and bound expanded size before parsing the selected table.
//! Nested content draws from the same remaining expansion budget.

use super::reader::{INPUT_LIMIT, IoFormat, IoReadSpec, invalid};
use crate::IoLayout;
use finstack_quant_core::Result;
use std::{
    collections::BTreeSet,
    io::{self, Cursor, Read},
};
use zip::ZipArchive;

pub(super) const EXPANSION: u64 = 256 * 1024 * 1024;

// ICIO2023_2019.csv identifies release 2023 and observation year 2019.
// Directory segments may also carry a year. A repeated year is fine, but
// conflicting observation labels cannot identify one table.
fn observation_year(name: &str, layout: &IoLayout) -> Result<Option<i32>> {
    let edition = match layout {
        IoLayout::OecdIcio { release, .. } => Some(("ICIO", i32::from(*release))),
        IoLayout::Wiod2013 => Some(("WIOD", 2013)),
        IoLayout::Generic => None,
    };
    let mut found = None;
    for (depth, segment) in name.rsplit('/').enumerate() {
        let mut rest = segment;
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let (prefix, digits) = rest.split_at(start);
            let width = digits.bytes().take_while(u8::is_ascii_digit).count();
            rest = &digits[width..];
            if width != 4 {
                continue;
            }
            let year = digits[..width].parse::<i32>().map_err(invalid)?;
            let marker = prefix
                .trim_end_matches(['_', '-', ' '])
                .to_ascii_uppercase();
            if !(1900..=2100).contains(&year)
                || edition.is_some_and(|(tag, release)| {
                    year == release && (marker.ends_with(tag) || depth > 0 && segment.len() == 4)
                })
            {
                continue;
            }
            if found.is_some_and(|prior| prior != year) {
                return Err(invalid("ambiguous reference years in ZIP member path"));
            }
            found = Some(year);
        }
    }
    Ok(found)
}

fn select(names: &[String], spec: &IoReadSpec) -> Result<String> {
    let extension = match spec.format {
        IoFormat::Csv => ".csv",
        IoFormat::Tsv => ".tsv",
        IoFormat::Text => ".txt",
        IoFormat::Xls => ".xls",
        IoFormat::Xlsx => ".xlsx",
    };
    let candidates = names
        .iter()
        .filter(|s| match &spec.member {
            Some(name) => *s == name,
            None => s.to_ascii_lowercase().ends_with(extension),
        })
        .collect::<Vec<_>>();
    if spec.member.is_some() && candidates.is_empty() {
        return Err(invalid("selected member missing"));
    }
    let mut selected = None;
    for name in &candidates {
        let year = observation_year(name, &spec.layout)?;
        if year == Some(spec.metadata.year) || (year.is_none() && candidates.len() == 1) {
            if selected.is_some() {
                return Err(invalid("ambiguous ZIP members for selected year"));
            }
            selected = Some((*name).clone());
        } else if candidates.len() == 1 {
            return Err(invalid("ZIP member year differs from requested year"));
        }
    }
    selected.ok_or_else(|| invalid("missing ZIP member for selected year"))
}

fn count(bytes: &[u8]) -> Result<usize> {
    // Limit the central directory before allocating ZIP metadata. ZIP64
    // and split archives are outside the size and file count contract.
    let end = bytes
        .len()
        .checked_sub(22)
        .ok_or_else(|| invalid("truncated ZIP"))?;
    for i in (end.saturating_sub(65535)..=end).rev() {
        let record = &bytes[i..];
        let short = |j: usize| usize::from(u16::from_le_bytes([record[j], record[j + 1]]));
        if record.starts_with(b"PK\x05\x06") && short(20) == end - i {
            let n = short(10);
            if short(4) != 0
                || short(6) != 0
                || short(8) != n
                || !(1..=2048).contains(&n)
                || i >= 20 && bytes[i - 20..].starts_with(b"PK\x06\x07")
            {
                return Err(invalid("split, ZIP64 or excessive ZIP directory"));
            }
            return Ok(n);
        }
    }
    Err(invalid("missing ZIP directory"))
}

pub(super) fn extract(
    bytes: &[u8],
    spec: Option<&IoReadSpec>,
    budget: &mut u64,
) -> Result<(String, Vec<u8>)> {
    let declared = count(bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
    archive.validate_header_consistency().map_err(invalid)?;
    if archive.len() != declared || archive.has_overlapping_entries().map_err(invalid)? {
        return Err(invalid("duplicate or overlapping ZIP members"));
    }
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for i in 0..declared {
        let entry = archive.by_index_raw(i).map_err(invalid)?;
        let path = entry.name().map_err(invalid)?;
        let trimmed = path.strip_suffix('/').unwrap_or(&path);
        if path.len() > 1024
            || entry.enclosed_name().is_none()
            || entry.encrypted()
            || entry.is_symlink()
            || path.contains(['\\', ':'])
            || path.chars().any(char::is_control)
            || trimmed.split('/').any(|s| matches!(s, "" | "." | ".."))
            || !seen.insert(trimmed.to_ascii_lowercase())
        {
            return Err(invalid("unsafe, encrypted or ambiguous ZIP path"));
        }
        if entry.size() > INPUT_LIMIT as u64 || entry.size() > *budget {
            return Err(invalid("ZIP expansion limit exceeded"));
        }
        *budget -= entry.size();
        if !entry.is_dir() {
            names.push(path.into_owned());
        }
    }
    let selected = spec
        .map(|s| select(&names, s))
        .transpose()?
        .unwrap_or_default();
    let mut result = Vec::new();
    for i in 0..declared {
        let entry = archive.by_index(i).map_err(invalid)?;
        let size = entry.size();
        let save = entry.name().map_err(invalid)? == selected;
        let mut bounded = entry.take(size + 1);
        let actual = if save {
            io::copy(&mut bounded, &mut result)
        } else {
            io::copy(&mut bounded, &mut io::sink())
        }
        .map_err(invalid)?;
        if actual != size {
            return Err(invalid("actual and declared ZIP sizes differ"));
        }
    }
    Ok((selected, result))
}
