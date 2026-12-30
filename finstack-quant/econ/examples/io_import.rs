//! Read a pinned input-output document from a file or an annual OECD CSV directory.
//!
//! Run `io_import REQUEST.json FILE_OR_DIRECTORY [--inspect]` with an
//! `IoReadSpec` containing empty `bytes` and a SHA-256 pin for the entire file.
//! Inspection returns signed flows and margin discrepancies. The default
//! checks the accounts and emits both regional and national views as JSON.
//! See `examples/README.md` for a synthetic CSV and both commands.

use finstack_quant_econ::{IoFormat, IoLayout, IoReadSpec, inspect_io, read_io};
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

const REQUEST_LIMIT: u64 = 1024 * 1024;
const DOCUMENT_LIMIT: u64 = 128 * 1024 * 1024;
const ENTRY_LIMIT: usize = 10_000;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

// Only inspect regular files and caller-owned directories. Reject symlinks in
// the supplied path as well as in discovered annual filenames.
fn checked_type(path: &Path) -> io::Result<fs::FileType> {
    for part in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        if fs::symlink_metadata(part)?.is_symlink() {
            return Err(invalid(format!("symlink rejected at {}", part.display())));
        }
    }
    Ok(fs::symlink_metadata(path)?.file_type())
}

fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    if !checked_type(path)?.is_file() {
        return Err(invalid(format!(
            "expected regular file at {}",
            path.display()
        )));
    }
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > limit {
        return Err(invalid(format!(
            "invalid or oversized file at {}",
            path.display()
        )));
    }
    // Also bound the actual read, even if the file grew after the length check.
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!(
            "read limit exceeded at {}",
            path.display()
        )));
    }
    Ok(bytes)
}

fn annual_csv(directory: &Path, request: &IoReadSpec) -> io::Result<PathBuf> {
    let IoLayout::OecdIcio { release, .. } = &request.layout else {
        return Err(invalid("directory selection requires an OECD ICIO layout"));
    };
    if request.format != IoFormat::Csv || request.member.is_some() {
        return Err(invalid("directory selection requires unarchived CSV files"));
    }
    let year = request.metadata.year.to_string();
    let prefix = format!("icio{release}_");
    let mut found = None;
    for (index, entry) in fs::read_dir(directory)?.enumerate() {
        if index >= ENTRY_LIMIT {
            return Err(invalid("annual directory exceeds the entry limit"));
        }
        let entry = entry?;
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("expected UTF-8 CSV filenames"))?
            .to_ascii_lowercase();
        // ICIO2023_2020.csv carries both an edition and a reference year.
        let annual = stem.strip_prefix(&prefix).unwrap_or(&stem);
        let mut years = annual
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| s.len() == 4);
        if !years.clone().any(|s| s == year) {
            continue;
        }
        if years.nth(1).is_some() {
            return Err(invalid(format!("ambiguous years in {}", path.display())));
        }
        if !entry.file_type()?.is_file() {
            return Err(invalid(format!(
                "expected a regular annual CSV at {}",
                path.display()
            )));
        }
        if found.replace(path).is_some() {
            return Err(invalid(format!("multiple annual CSV files for {year}")));
        }
    }
    found.ok_or_else(|| invalid(format!("no annual CSV for {year}")))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let (Some(request), Some(source)) = (args.next(), args.next()) else {
        return Err("usage: io_import REQUEST.json FILE_OR_DIRECTORY [--inspect]".into());
    };
    let mut spec: IoReadSpec =
        serde_json::from_slice(&bounded_read(Path::new(&request), REQUEST_LIMIT)?)?;
    if !spec.bytes.is_empty() {
        return Err("the request must have an empty bytes array".into());
    }
    if !spec
        .sha256
        .as_deref()
        .is_some_and(|pin| pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("the request must include a 64-digit SHA-256 pin".into());
    }
    let mut source = PathBuf::from(source);
    if checked_type(&source)?.is_dir() {
        source = annual_csv(&source, &spec)?;
    }
    spec.bytes = bounded_read(&source, DOCUMENT_LIMIT)?;

    let mut output = BufWriter::new(io::stdout().lock());
    match args.next().as_deref() {
        None => serde_json::to_writer(&mut output, &read_io(&spec)?)?,
        Some(flag) if flag == "--inspect" && args.next().is_none() => {
            serde_json::to_writer(&mut output, &inspect_io(&spec)?)?
        }
        _ => return Err("usage: io_import REQUEST.json FILE_OR_DIRECTORY [--inspect]".into()),
    }
    writeln!(output)?;
    output.flush()?;
    Ok(())
}
