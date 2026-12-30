//! Fetch one pinned release file or replay it from a private byte cache.
//! Run `io_fetch REQUEST.json PRIVATE_CACHE [OFFLINE_FILE]` with an
//! `IoCatalogueSpec` containing one file and a lowercase SHA-256 pin.
//! A cache hit still verifies the bytes. On a miss, supply the offline
//! file or a direct HTTPS source. Pass the JSON result's `manifest` back
//! as `cache` on the next request. See `examples/README.md` for both runs.
use finstack_quant_econ::{IoCatalogueSpec, io_catalogue};
use std::{
    error::Error,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MAX_BYTES: u64 = 1_000_000_000;

fn bounded(input: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("acquisition exceeds the verification budget".into());
    }
    Ok(bytes)
}

fn download(source: &str) -> Result<Vec<u8>> {
    if !source.starts_with("https://") {
        return Err("supply an HTTPS URL or an explicit offline input".into());
    }
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--globoff",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--location",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "600",
            "--url",
            source,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let data = bounded(child.stdout.take().ok_or("missing curl output")?);
    let status = child.wait()?;
    let bytes = data?;
    if !status.success() {
        return Err("download failed".into());
    }
    Ok(bytes)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        return Err("usage: io_fetch REQUEST.json PRIVATE_CACHE [OFFLINE_FILE]".into());
    }
    let mut query: IoCatalogueSpec = serde_json::from_slice(&fs::read(&args[0])?)?;
    let mut files = std::mem::take(&mut query.files);
    if files.len() != 1
        || query.provider.is_none()
        || query.release.is_none()
        || query.year.is_none()
    {
        return Err("specify one file, provider, edition and reference year".into());
    }
    io_catalogue(&query)?;
    let file = &mut files[0];
    if !file.bytes.is_empty()
        || file.sha256.len() != 64
        || !file
            .sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("supply empty bytes and a lowercase SHA-256 pin".into());
    }
    let root = Path::new(&args[1]);
    let object = root.join(&file.sha256);
    let cached = object.try_exists()?;
    file.bytes = if cached {
        bounded(File::open(&object)?)?
    } else if let Some(path) = args.get(2) {
        bounded(File::open(path)?)?
    } else {
        download(&file.source)?
    };
    query.files = files;
    let verified = io_catalogue(&query)?;
    if !cached {
        fs::create_dir_all(root)?;
        let pending = object.with_extension(format!("{}.part", std::process::id()));
        let mut output = File::create_new(&pending)?;
        output.write_all(&query.files[0].bytes)?;
        output.sync_all()?;
        drop(output);
        fs::rename(pending, object)?;
    }
    serde_json::to_writer_pretty(io::stdout().lock(), &verified)?;
    println!();
    Ok(())
}
