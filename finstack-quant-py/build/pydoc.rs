//! Compile the `.pyi` stub docstrings into the extension's runtime `__doc__`.
//!
//! The stubs under `finstack_quant/` are the single source of every Python
//! docstring. This module extracts each docstring (module, class, function,
//! method, property) and writes it to
//! `$OUT_DIR/pydoc/<module>/<qualified name>.txt`, where `<module>` is the
//! stub's dotted path (`finstack_quant.valuations.market`, or a private
//! fragment such as `finstack_quant.portfolio._optimization.enums`) and the qualified
//! name is `Class`, `Class.member` or `function`; the module docstring is
//! `__module__`. The crate's `pydoc!` macro (`src/bindings/pydoc.rs`) expands
//! to `include_str!` of that file, so a key with no stub docstring is a compile
//! error rather than an empty `__doc__`.
//!
//! Incremental builds persist a SHA-256 content manifest at
//! `$OUT_DIR/pydoc/.manifest` keyed by stub relative path and guarded by the
//! hash of this generator source file. Unchanged stubs skip re-tokenizing and
//! skip reading their output `.txt` files while still validating global
//! cross-file docstring collisions and cleaning up stale outputs.
//!
//! The scanner is a small Python tokenizer: it tracks strings, comments,
//! bracket depth and indentation, which is all a ruff-formatted stub needs.
//! Rules:
//! - a docstring is a statement made only of string literals that directly
//!   follows a `def`/`class` header ending in `:` (or starts the file);
//! - raw strings (`r"""`) are taken verbatim; a backslash in a non-raw
//!   docstring is rejected, so no escape decoding can drift from Python's;
//! - the text is normalised exactly as `inspect.cleandoc` does;
//! - a property's getter supplies its docstring. Setter and deleter docs are
//!   ignored;
//! - a qualified name documented twice in one stub with different text fails
//!   the build.

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Manifest filename inside `$OUT_DIR/pydoc/`.
const MANIFEST_NAME: &str = ".manifest";

/// Temporary manifest filename used for atomic replacement.
const MANIFEST_TMP_NAME: &str = ".manifest.tmp";

/// Generator source bytes hashed into the manifest header so any edit to
/// this tokenizer or cleaner automatically forces a clean full rebuild.
const GENERATOR_SOURCE: &[u8] = include_bytes!("pydoc.rs");

/// One token of a logical line.
#[derive(Debug)]
enum Token {
    /// Identifier, keyword or number.
    Name(String),
    /// String literal; `None` when it is not a plain docstring candidate.
    Str(Option<String>),
    /// Any other single character (operators, punctuation).
    Op(char),
}

/// A logical line: its indentation column and its tokens.
struct Line {
    indent: usize,
    tokens: Vec<Token>,
}

/// Docstrings of one stub keyed by qualified name (`__module__` for the module).
type Docs = BTreeMap<String, String>;

/// Cached metadata for one `.pyi` stub recorded in `$OUT_DIR/pydoc/.manifest`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ManifestEntry {
    hash: String,
    module: String,
    keys: Vec<String>,
}

/// Parsed stub awaiting filesystem sync in Phase 5.
struct ParsedStub {
    stub_rel: String,
    module: String,
    docs: Docs,
}

/// Zero-overhead hook used by tests to assert incremental skip/write counts
/// without carrying unused fields in the production build script.
trait StatsSink {
    fn on_full_rebuild(&mut self) {}
    fn on_stub_skipped(&mut self) {}
    fn on_stub_parsed(&mut self) {}
    fn on_file_written(&mut self) {}
    fn on_file_removed(&mut self) {}
}

struct NoopSink;
impl StatsSink for NoopSink {}

/// Generate `$OUT_DIR/pydoc` from every stub under `package_root`.
///
/// # Arguments
///
/// * `package_root` - The `finstack_quant` package directory holding the stubs.
/// * `out_dir` - Cargo's `OUT_DIR`; files land in `out_dir/pydoc`.
///
/// # Panics
///
/// Panics (failing the build) when a stub cannot be read or tokenized, a
/// non-raw docstring contains a backslash, one key has conflicting docstrings,
/// or two keys of one module differ only in case.
pub fn generate(package_root: &Path, out_dir: &Path) {
    let mut sink = NoopSink;
    if let Err(err) = generate_with_sink(package_root, out_dir, true, &mut sink) {
        panic!("{err}");
    }
}

/// Execute the 5-phase incremental docstring generator, returning `Err` instead
/// of panicking so unit tests can assert fail-closed behavior cleanly.
fn generate_with_sink(
    package_root: &Path,
    out_dir: &Path,
    emit_rerun: bool,
    sink: &mut dyn StatsSink,
) -> Result<(), String> {
    // Phase 1 — Discover stubs & emit sound Cargo rerun directives.
    let mut stubs = Vec::new();
    collect_stubs(package_root, &mut stubs)?;
    stubs.sort();

    if emit_rerun {
        for path in rerun_paths(package_root, &stubs) {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }

    // Phase 2 — Load content-hash manifest (fail closed to full rebuild).
    // A leftover `.manifest.tmp` indicates a previous run was interrupted
    // during Phase 5 before committing `.manifest`, so force a full rebuild
    // so `sync_dir` removes `.manifest.tmp` and any half-written `.txt` files.
    let out_root = out_dir.join("pydoc");
    let expected_header = manifest_header();
    let prev_manifest = if out_root.join(MANIFEST_TMP_NAME).symlink_metadata().is_ok() {
        None
    } else {
        load_manifest(&out_root.join(MANIFEST_NAME), &expected_header)
    };
    let full_rebuild = prev_manifest.is_none();
    if full_rebuild {
        sink.on_full_rebuild();
    }

    // Phase 3 — Hash, classify, and parse only dirty stubs (read-only).
    let mut new_manifest: BTreeMap<String, ManifestEntry> = BTreeMap::new();
    let mut parsed_stubs: Vec<ParsedStub> = Vec::new();

    for stub in &stubs {
        let bytes =
            fs::read(stub).map_err(|err| format!("cannot read {}: {err}", stub.display()))?;
        let hash = sha256_hex(&bytes);
        let stub_rel = relative_stub_key(package_root, stub)?;
        let module = module_name(package_root, stub)?;

        let cached = prev_manifest
            .as_ref()
            .and_then(|manifest| manifest.get(&stub_rel))
            .filter(|prev| {
                prev.hash == hash
                    && prev.module == module
                    && prev.keys.iter().all(|key| {
                        out_root
                            .join(&prev.module)
                            .join(format!("{key}.txt"))
                            .is_file()
                    })
            });

        if let Some(prev) = cached {
            sink.on_stub_skipped();
            new_manifest.insert(stub_rel, prev.clone());
        } else {
            let source = String::from_utf8(bytes)
                .map_err(|err| format!("cannot decode {} as UTF-8: {err}", stub.display()))?;
            let docs = extract(&source)
                .map_err(|err| format!("cannot parse {}: {err}", stub.display()))?;
            sink.on_stub_parsed();
            let keys: Vec<String> = docs.keys().cloned().collect();
            new_manifest.insert(
                stub_rel.clone(),
                ManifestEntry {
                    hash,
                    module: module.clone(),
                    keys,
                },
            );
            parsed_stubs.push(ParsedStub {
                stub_rel,
                module,
                docs,
            });
        }
    }

    // Phase 4 — Global cross-file and case-only collision validation (read-only).
    let mut seen: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
    for (stub_rel, entry) in &new_manifest {
        for key in &entry.keys {
            let lookup = (entry.module.clone(), key.to_lowercase());
            if let Some((prev_key, prev_stub)) = seen.get(&lookup) {
                if prev_key == key {
                    return Err(format!(
                        "duplicate docstring output {}/{key}.txt from {prev_stub} and {stub_rel}",
                        entry.module
                    ));
                }
                return Err(format!(
                    "{stub_rel}: docstring key `{key}` differs from `{prev_key}` (in {prev_stub}) only in case"
                ));
            }
            seen.insert(lookup, (key.clone(), stub_rel.clone()));
        }
    }

    // Phase 5 — Apply minimal filesystem sync and atomic manifest persistence.
    if full_rebuild {
        let mut files: BTreeMap<PathBuf, String> = BTreeMap::new();
        for parsed in parsed_stubs {
            let mod_dir = out_root.join(&parsed.module);
            for (key, text) in parsed.docs {
                files.insert(mod_dir.join(format!("{key}.txt")), text);
            }
        }
        sync_dir(&out_root, &files, sink)?;
        write_manifest(&out_root, &expected_header, &new_manifest)?;
        return Ok(());
    }

    let Some(prev_manifest) = prev_manifest else {
        return Err("internal error: missing manifest on incremental branch".into());
    };

    let removed_entries: Vec<&ManifestEntry> = prev_manifest
        .iter()
        .filter(|(stub_rel, _)| !new_manifest.contains_key(*stub_rel))
        .map(|(_, entry)| entry)
        .collect();

    if parsed_stubs.is_empty() && removed_entries.is_empty() {
        return Ok(());
    }

    let live_outputs: BTreeSet<(&str, &str)> = new_manifest
        .values()
        .flat_map(|entry| {
            entry
                .keys
                .iter()
                .map(move |key| (entry.module.as_str(), key.as_str()))
        })
        .collect();

    // Remove stale outputs before writing updated ones (matching `sync_dir`),
    // so case-only key renames (`Foo` -> `foo`) delete the old entry before
    // creating the new one on case-insensitive filesystems (APFS/NTFS).
    let mut dirs_to_prune: BTreeSet<PathBuf> = BTreeSet::new();
    {
        let mut cleanup_prev = |prev: &ManifestEntry| -> Result<(), String> {
            let mod_dir = out_root.join(&prev.module);
            for old_key in &prev.keys {
                if !live_outputs.contains(&(prev.module.as_str(), old_key.as_str())) {
                    let path = mod_dir.join(format!("{old_key}.txt"));
                    match fs::remove_file(&path) {
                        Ok(()) => sink.on_file_removed(),
                        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                        Err(err) => {
                            return Err(format!("cannot remove {}: {err}", path.display()));
                        }
                    }
                    dirs_to_prune.insert(mod_dir.clone());
                }
            }
            Ok(())
        };

        for parsed in &parsed_stubs {
            if let Some(prev) = prev_manifest.get(&parsed.stub_rel) {
                cleanup_prev(prev)?;
            }
        }
        for removed in removed_entries {
            cleanup_prev(removed)?;
        }
    }

    for parsed in &parsed_stubs {
        let mod_dir = out_root.join(&parsed.module);
        for (key, text) in &parsed.docs {
            let path = mod_dir.join(format!("{key}.txt"));
            write_if_changed(&path, text, sink)?;
        }
    }

    for dir in dirs_to_prune {
        if dir.is_dir() {
            let mut entries = fs::read_dir(&dir)
                .map_err(|err| format!("cannot list {}: {err}", dir.display()))?;
            if entries.next().is_none() {
                fs::remove_dir(&dir)
                    .map_err(|err| format!("cannot remove {}: {err}", dir.display()))?;
            }
        }
    }

    write_manifest(&out_root, &expected_header, &new_manifest)?;
    Ok(())
}

/// Compute Cargo `rerun-if-changed` paths strictly per `.pyi` stub file.
///
/// Emits each collected `.pyi` file individually (sorted and deduplicated) with
/// zero directory watches: Cargo watches directories recursively, so watching
/// any directory would recursively stat unrelated files (`__pycache__/`, `.so`,
/// `_wire/`, `reporting/`). Every new stub fragment is re-exported in its
/// watched `__init__.pyi`, and any ungenerated `pydoc!` key fails loudly at
/// compile time via `include_str!`.
fn rerun_paths(package_root: &Path, stubs: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = BTreeSet::new();
    for stub in stubs {
        if stub != package_root && stub.starts_with(package_root) {
            paths.insert(stub.clone());
        }
    }
    paths.into_iter().collect()
}

/// Recursively collect `.pyi` files, skipping caches and the generated wire
/// types (`_wire/`, written by `scripts/generate_python_wire_types.py`). Those
/// are type shapes with no runtime module, so no `pydoc!` key names them, and
/// their text is Rustdoc copied from the JSON schemas.
fn collect_stubs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("cannot list {}: {err}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|err| format!("cannot read directory entry in {}: {err}", dir.display()))?
            .path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|name| name != "__pycache__" && name != "_wire")
            {
                collect_stubs(&path, out)?;
            }
        } else if path.extension().is_some_and(|ext| ext == "pyi") {
            out.push(path);
        }
    }
    Ok(())
}

/// Forward-slash-normalized relative path of a stub below `package_root`.
fn relative_stub_key(package_root: &Path, stub: &Path) -> Result<String, String> {
    let relative = stub.strip_prefix(package_root).map_err(|_| {
        format!(
            "stub {} does not descend from {}",
            stub.display(),
            package_root.display()
        )
    })?;
    let mut parts = Vec::new();
    for component in relative.components() {
        if let Component::Normal(part) = component {
            let text = part
                .to_str()
                .ok_or_else(|| format!("non-UTF-8 path component in {}", stub.display()))?;
            parts.push(text);
        }
    }
    if parts.is_empty() {
        return Err(format!("empty relative stub path for {}", stub.display()));
    }
    Ok(parts.join("/"))
}

/// Dotted module path of a stub (`valuations/market/__init__.pyi` ->
/// `finstack_quant.valuations.market`, `portfolio/_brinson.pyi` ->
/// `finstack_quant.portfolio._brinson`).
fn module_name(package_root: &Path, stub: &Path) -> Result<String, String> {
    let relative = stub.strip_prefix(package_root).map_err(|_| {
        format!(
            "stub {} does not descend from {}",
            stub.display(),
            package_root.display()
        )
    })?;
    let mut parts = vec!["finstack_quant".to_string()];
    for component in relative.with_extension("").components() {
        let part = component.as_os_str().to_string_lossy().into_owned();
        if part != "__init__" {
            parts.push(part);
        }
    }
    Ok(parts.join("."))
}

/// Write `text` to `path` only when missing or different, preserving mtimes on
/// unchanged docstrings.
fn write_if_changed(path: &Path, text: &str, sink: &mut dyn StatsSink) -> Result<(), String> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("output path {} has no parent directory", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    fs::write(path, text).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    sink.on_file_written();
    Ok(())
}

/// Write `files` under `root`, touching only changed files and deleting stale
/// ones, so unchanged docstrings keep their mtime and a removed docstring stops
/// resolving.
fn sync_dir(
    root: &Path,
    files: &BTreeMap<PathBuf, String>,
    sink: &mut dyn StatsSink,
) -> Result<(), String> {
    if root.exists() {
        remove_stale(root, files, sink)?;
    }
    for (path, text) in files {
        write_if_changed(path, text, sink)?;
    }
    Ok(())
}

/// Remove stale files and empty descendants. Return whether this directory is empty.
fn remove_stale(
    dir: &Path,
    files: &BTreeMap<PathBuf, String>,
    sink: &mut dyn StatsSink,
) -> Result<bool, String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("cannot list {}: {err}", dir.display()))?;
    let mut empty = true;
    for entry in entries {
        let path = entry
            .map_err(|err| format!("cannot read directory entry in {}: {err}", dir.display()))?
            .path();
        if path.is_dir() {
            if remove_stale(&path, files, sink)? {
                fs::remove_dir(&path)
                    .map_err(|err| format!("cannot remove {}: {err}", path.display()))?;
            } else {
                empty = false;
            }
        } else if files.contains_key(&path) {
            empty = false;
        } else {
            fs::remove_file(&path)
                .map_err(|err| format!("cannot remove {}: {err}", path.display()))?;
            if path
                .file_name()
                .is_none_or(|name| name != MANIFEST_NAME && name != MANIFEST_TMP_NAME)
            {
                sink.on_file_removed();
            }
        }
    }
    Ok(empty)
}

/// Manifest header line embedding the version tag and SHA-256 of `pydoc.rs`.
fn manifest_header() -> String {
    format!("pydoc-manifest-v1\t{}", sha256_hex(GENERATOR_SOURCE))
}

/// Percent-encode `%`, `\t`, `\n`, and `\r` so line-based manifest fields
/// round-trip losslessly for any valid UTF-8 path or key.
fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

/// Decode a percent-encoded manifest field, returning `None` on malformed escapes.
fn unescape_field(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = hex_nibble(*bytes.get(i + 1)?)?;
            let lo = hex_nibble(*bytes.get(i + 2)?)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Return whether `value` is a safe single path component (non-empty, not `.`
/// or `..`, containing no `/`, `\`, or `\0`, and parsing as one normal path
/// component) for `$OUT_DIR/pydoc/<module>/<key>.txt`.
fn is_safe_path_component(value: &str) -> bool {
    if value.is_empty() || value == "." || value == ".." || value.contains(['/', '\\', '\0']) {
        return false;
    }
    let mut components = Path::new(value).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// Load and validate `$OUT_DIR/pydoc/.manifest`, failing closed to `None` on
/// any missing, stale, truncated, tampered, or malformed content.
fn load_manifest(path: &Path, expected_header: &str) -> Option<BTreeMap<String, ManifestEntry>> {
    let content = fs::read_to_string(path).ok()?;
    let without_trailing_nl = content.strip_suffix('\n')?;
    let (body_trimmed, trailer) = without_trailing_nl.rsplit_once('\n')?;
    let body_bytes = content.as_bytes().get(..=body_trimmed.len())?;

    let mut lines = body_trimmed.split('\n');
    if lines.next()? != expected_header {
        return None;
    }

    let mut trailer_parts = trailer.split('\t');
    if trailer_parts.next()? != "E" {
        return None;
    }
    let expected_entries: usize = trailer_parts.next()?.parse().ok()?;
    let expected_checksum = trailer_parts.next()?;
    if trailer_parts.next().is_some()
        || !is_sha256_hex(expected_checksum)
        || sha256_hex(body_bytes) != expected_checksum
    {
        return None;
    }

    let mut entries = BTreeMap::new();
    let mut seen_by_module: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    while let Some(line) = lines.next() {
        let mut parts = line.split('\t');
        if parts.next()? != "S" {
            return None;
        }
        let stub_rel = unescape_field(parts.next()?)?;
        let hash = parts.next()?.to_string();
        let module = unescape_field(parts.next()?)?;
        let key_count: usize = parts.next()?.parse().ok()?;
        if parts.next().is_some()
            || stub_rel.is_empty()
            || !is_sha256_hex(&hash)
            || !is_safe_path_component(&module)
            || entries.contains_key(&stub_rel)
        {
            return None;
        }
        let module_keys = seen_by_module.entry(module.clone()).or_default();
        let mut keys = Vec::new();
        for _ in 0..key_count {
            let key_line = lines.next()?;
            let mut key_parts = key_line.split('\t');
            if key_parts.next()? != "K" {
                return None;
            }
            let key = unescape_field(key_parts.next()?)?;
            if key_parts.next().is_some()
                || !is_safe_path_component(&key)
                || !module_keys.insert(key.to_lowercase())
            {
                return None;
            }
            keys.push(key);
        }
        entries.insert(stub_rel, ManifestEntry { hash, module, keys });
    }
    if entries.len() != expected_entries {
        return None;
    }
    Some(entries)
}

/// Atomically persist `$OUT_DIR/pydoc/.manifest` via `.manifest.tmp` + `rename`,
/// ending with an `E\t<entry_count>\t<sha256>` integrity trailer.
fn write_manifest(
    out_root: &Path,
    header: &str,
    entries: &BTreeMap<String, ManifestEntry>,
) -> Result<(), String> {
    fs::create_dir_all(out_root)
        .map_err(|err| format!("cannot create {}: {err}", out_root.display()))?;
    let mut buf = String::new();
    buf.push_str(header);
    buf.push('\n');
    for (stub_rel, entry) in entries {
        let _ = writeln!(
            buf,
            "S\t{}\t{}\t{}\t{}",
            escape_field(stub_rel),
            entry.hash,
            escape_field(&entry.module),
            entry.keys.len()
        );
        for key in &entry.keys {
            let _ = writeln!(buf, "K\t{}", escape_field(key));
        }
    }
    let checksum = sha256_hex(buf.as_bytes());
    let _ = writeln!(buf, "E\t{}\t{checksum}", entries.len());
    let tmp_path = out_root.join(MANIFEST_TMP_NAME);
    let final_path = out_root.join(MANIFEST_NAME);
    fs::write(&tmp_path, buf)
        .map_err(|err| format!("cannot write {}: {err}", tmp_path.display()))?;
    fs::rename(&tmp_path, &final_path).map_err(|err| {
        format!(
            "cannot rename {} to {}: {err}",
            tmp_path.display(),
            final_path.display()
        )
    })?;
    Ok(())
}

/// Pure safe Rust FIPS 180-4 SHA-256 returning lowercase 64-char hex.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let process_block = |block: &[u8; 64], state: &mut [u32; 8]| {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(hh);
    };

    let mut chunks = data.chunks_exact(64);
    for chunk in &mut chunks {
        let mut block = [0u8; 64];
        block.copy_from_slice(chunk);
        process_block(&block, &mut h);
    }

    let rem = chunks.remainder();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut tail = [0u8; 64];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    if rem.len() >= 56 {
        process_block(&tail, &mut h);
        tail = [0u8; 64];
    }
    tail[56..64].copy_from_slice(&bit_len.to_be_bytes());
    process_block(&tail, &mut h);

    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Extract the docstrings of one stub, rejecting conflicting docs for the same key.
fn extract(source: &str) -> Result<Docs, String> {
    let lines = tokenize(source)?;
    let mut docs = Docs::new();

    if let Some(first) = lines.first()
        && let Some(text) = docstring(first)?
    {
        docs.insert("__module__".to_string(), text);
    }

    // Enclosing scopes: (header indent, class qualified name, or `None` inside a function).
    let mut scopes: Vec<(usize, Option<String>)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        while scopes
            .last()
            .is_some_and(|(indent, _)| line.indent <= *indent)
        {
            scopes.pop();
        }
        let Some((is_class, name)) = definition(line) else {
            continue;
        };
        let opens_block = matches!(line.tokens.last(), Some(Token::Op(':')));
        let in_function = scopes.iter().any(|(_, class)| class.is_none());
        let qualified = match scopes.last() {
            Some((_, Some(class))) => format!("{class}.{name}"),
            _ => name,
        };
        if opens_block
            && !in_function
            && !is_property_writer(&lines[..index], line.indent)
            && let Some(next) = lines.get(index + 1)
            && next.indent > line.indent
            && let Some(text) = docstring(next)?
        {
            match docs.entry(qualified.clone()) {
                Entry::Occupied(existing) if existing.get() != &text => {
                    return Err(format!("conflicting docstrings for {qualified}"));
                }
                Entry::Occupied(_) => {}
                Entry::Vacant(entry) => {
                    entry.insert(text);
                }
            }
        }
        if opens_block {
            scopes.push((line.indent, is_class.then_some(qualified)));
        }
    }
    Ok(docs)
}

/// Check whether this definition has a property setter or deleter decorator.
fn is_property_writer(previous: &[Line], indent: usize) -> bool {
    previous
        .iter()
        .rev()
        .take_while(|line| {
            line.indent == indent && matches!(line.tokens.first(), Some(Token::Op('@')))
        })
        .any(|line| {
            matches!(
                line.tokens.as_slice(),
                [.., Token::Op('.'), Token::Name(name)] if name == "setter" || name == "deleter"
            )
        })
}

/// `Some((is_class, name))` when the line is a `def`/`async def`/`class` header.
fn definition(line: &Line) -> Option<(bool, String)> {
    let mut tokens = line.tokens.iter();
    let mut keyword = match tokens.next()? {
        Token::Name(word) => word.as_str(),
        _ => return None,
    };
    if keyword == "async" {
        keyword = match tokens.next()? {
            Token::Name(word) => word.as_str(),
            _ => return None,
        };
    }
    let is_class = match keyword {
        "def" => false,
        "class" => true,
        _ => return None,
    };
    match tokens.next()? {
        Token::Name(name) => Some((is_class, name.clone())),
        _ => None,
    }
}

/// The cleaned docstring if `line` is a statement made only of string literals.
fn docstring(line: &Line) -> Result<Option<String>, String> {
    if line.tokens.is_empty()
        || !line
            .tokens
            .iter()
            .all(|token| matches!(token, Token::Str(_)))
    {
        return Ok(None);
    }
    let mut text = String::new();
    for token in &line.tokens {
        match token {
            Token::Str(Some(part)) => text.push_str(part),
            _ => return Err("docstring contains a backslash escape or a prefixed string".into()),
        }
    }
    Ok(Some(cleandoc(&text)))
}

/// Python's `inspect.cleandoc`.
fn cleandoc(doc: &str) -> String {
    let mut lines: Vec<String> = doc.split('\n').map(expand_tabs).collect();
    let margin = lines
        .iter()
        .skip(1)
        .filter_map(|line| {
            let content = line.trim_start().len();
            (content > 0).then(|| line.len() - content)
        })
        .min();
    if let Some(first) = lines.first_mut() {
        *first = first.trim_start().to_string();
    }
    if let Some(margin) = margin {
        for line in lines.iter_mut().skip(1) {
            *line = line.get(margin..).unwrap_or("").to_string();
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    while lines.first().is_some_and(String::is_empty) {
        lines.remove(0);
    }
    lines.join("\n")
}

/// Python's `str.expandtabs()` with the default tab size of 8.
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        if c == '\t' {
            let spaces = 8 - column % 8;
            out.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}

/// Split Python source into logical lines of tokens.
fn tokenize(source: &str) -> Result<Vec<Line>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut lines = Vec::new();
    let mut tokens = Vec::new();
    let mut indent = 0;
    let mut at_line_start = true;
    let mut depth = 0usize;
    let mut i = 0;
    let mut line_number = 1;
    while i < chars.len() {
        let c = chars[i];
        if at_line_start {
            let mut column = 0;
            while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                column = if chars[i] == '\t' {
                    (column / 8 + 1) * 8
                } else {
                    column + 1
                };
                i += 1;
            }
            indent = column;
            at_line_start = false;
            continue;
        }
        match c {
            '\n' => {
                line_number += 1;
                i += 1;
                if depth == 0 {
                    if !tokens.is_empty() {
                        lines.push(Line {
                            indent,
                            tokens: std::mem::take(&mut tokens),
                        });
                    }
                    at_line_start = true;
                }
            }
            ' ' | '\t' | '\r' | '\x0c' => i += 1,
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '\\' if chars.get(i + 1) == Some(&'\n') => {
                line_number += 1;
                i += 2;
            }
            '(' | '[' | '{' => {
                depth += 1;
                tokens.push(Token::Op(c));
                i += 1;
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                tokens.push(Token::Op(c));
                i += 1;
            }
            '"' | '\'' => {
                let (token, next, newlines) = string(&chars, i, "", line_number)?;
                tokens.push(token);
                line_number += newlines;
                i = next;
            }
            c if c.is_alphanumeric() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let is_prefix = word.len() <= 2
                    && word.chars().all(|ch| "rRbBuUfF".contains(ch))
                    && matches!(chars.get(i), Some('"' | '\''));
                if is_prefix {
                    let (token, next, newlines) = string(&chars, i, &word, line_number)?;
                    tokens.push(token);
                    line_number += newlines;
                    i = next;
                } else {
                    tokens.push(Token::Name(word));
                }
            }
            other => {
                tokens.push(Token::Op(other));
                i += 1;
            }
        }
    }
    if !tokens.is_empty() {
        lines.push(Line { indent, tokens });
    }
    Ok(lines)
}

/// Scan one string literal starting at its opening quote `chars[start]`.
///
/// Returns the token, the index after the closing quote, and the number of
/// newlines consumed. Only unprefixed and `r`-prefixed strings yield text; a
/// backslash in an unprefixed string yields `Str(None)`.
fn string(
    chars: &[char],
    start: usize,
    prefix: &str,
    line_number: usize,
) -> Result<(Token, usize, usize), String> {
    let quote = chars[start];
    let triple = chars.get(start + 1) == Some(&quote) && chars.get(start + 2) == Some(&quote);
    let raw = prefix.eq_ignore_ascii_case("r");
    let plain = prefix.is_empty() || raw;
    let mut i = start + if triple { 3 } else { 1 };
    let mut text = String::new();
    let mut escaped = false;
    let mut newlines = 0;
    loop {
        let Some(&c) = chars.get(i) else {
            return Err(format!(
                "unterminated string starting on line {line_number}"
            ));
        };
        if c == '\\' {
            escaped = true;
            text.push(c);
            if let Some(&next) = chars.get(i + 1) {
                if next == '\n' {
                    newlines += 1;
                }
                text.push(next);
            }
            i += 2;
            continue;
        }
        if c == quote {
            if !triple {
                i += 1;
                break;
            }
            if chars.get(i + 1) == Some(&quote) && chars.get(i + 2) == Some(&quote) {
                i += 3;
                break;
            }
        } else if c == '\n' {
            if !triple {
                return Err(format!(
                    "newline in single-quoted string on line {line_number}"
                ));
            }
            newlines += 1;
        }
        text.push(c);
        i += 1;
    }
    let value = (plain && (raw || !escaped)).then_some(text);
    Ok((Token::Str(value), i, newlines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime};

    #[derive(Default, Debug, PartialEq, Eq)]
    struct TestStats {
        full_rebuild: bool,
        skipped: usize,
        parsed: usize,
        written: usize,
        removed: usize,
        events: Vec<&'static str>,
    }

    impl StatsSink for TestStats {
        fn on_full_rebuild(&mut self) {
            self.full_rebuild = true;
        }
        fn on_stub_skipped(&mut self) {
            self.skipped += 1;
        }
        fn on_stub_parsed(&mut self) {
            self.parsed += 1;
        }
        fn on_file_written(&mut self) {
            self.written += 1;
            self.events.push("write");
        }
        fn on_file_removed(&mut self) {
            self.removed += 1;
            self.events.push("remove");
        }
    }

    struct TempTree {
        root: PathBuf,
    }

    impl TempTree {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("pydoc_rs_test_{name}_{}_{id}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("create temp root");
            Self { root }
        }

        fn pkg(&self) -> PathBuf {
            self.root.join("finstack_quant")
        }

        fn out(&self) -> PathBuf {
            self.root.join("out")
        }

        fn write_stub(&self, rel: &str, content: &str) -> PathBuf {
            let path = self.pkg().join(rel);
            fs::create_dir_all(path.parent().expect("stub parent")).expect("mkdir");
            fs::write(&path, content).expect("write stub");
            path
        }

        fn run(&self) -> Result<TestStats, String> {
            let mut stats = TestStats::default();
            generate_with_sink(&self.pkg(), &self.out(), false, &mut stats)?;
            Ok(stats)
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn sentinel_time() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)
    }

    fn backdate_tree(dir: &Path) {
        if !dir.exists() {
            return;
        }
        for entry in fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                backdate_tree(&path);
            } else {
                let file = fs::File::options().write(true).open(&path).expect("open");
                file.set_modified(sentinel_time()).expect("set_modified");
            }
        }
    }

    fn file_mtime(path: &Path) -> SystemTime {
        fs::metadata(path)
            .expect("metadata")
            .modified()
            .expect("modified")
    }

    fn sign_manifest(body: &str, entry_count: usize) -> String {
        let checksum = sha256_hex(body.as_bytes());
        format!("{body}E\t{entry_count}\t{checksum}\n")
    }

    fn dir_entry_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("read_dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56-byte two-block padding boundary
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 64-byte exact single block boundary
        let block64 = [b'a'; 64];
        assert_eq!(
            sha256_hex(&block64),
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"
        );
    }

    #[test]
    fn cold_build_writes_outputs_and_manifest() {
        let tree = TempTree::new("cold");
        tree.write_stub(
            "alpha.pyi",
            "\"\"\"Alpha module.\"\"\"\ndef f() -> None:\n    \"\"\"Fn f.\"\"\"\n",
        );
        tree.write_stub(
            "core/__init__.pyi",
            "\"\"\"Core module.\"\"\"\nclass Foo:\n    \"\"\"Class Foo.\"\"\"\n",
        );

        let stats = tree.run().expect("cold build");
        assert!(stats.full_rebuild);
        assert_eq!(stats.parsed, 2);
        assert_eq!(stats.skipped, 0);
        assert_eq!(stats.written, 4);
        assert_eq!(
            fs::read_to_string(tree.out().join("pydoc/finstack_quant.alpha/__module__.txt"))
                .expect("read"),
            "Alpha module."
        );
        assert_eq!(
            fs::read_to_string(tree.out().join("pydoc/finstack_quant.core/Foo.txt")).expect("read"),
            "Class Foo."
        );
        assert!(tree.out().join("pydoc/.manifest").is_file());
    }

    #[test]
    fn warm_noop_skips_all_stubs_and_preserves_mtimes() {
        let tree = TempTree::new("warm_noop");
        tree.write_stub(
            "a.pyi",
            "\"\"\"A.\"\"\"\ndef f() -> None:\n    \"\"\"F.\"\"\"\n",
        );
        tree.write_stub("sub/b.pyi", "\"\"\"B.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);

        let stats = tree.run().expect("warm");
        assert_eq!(
            stats,
            TestStats {
                full_rebuild: false,
                skipped: 2,
                parsed: 0,
                written: 0,
                removed: 0,
                events: Vec::new(),
            }
        );
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.a/__module__.txt")),
            sentinel_time()
        );
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.a/f.txt")),
            sentinel_time()
        );
        assert_eq!(file_mtime(&pydoc_dir.join(".manifest")), sentinel_time());
    }

    #[test]
    fn single_file_edit_reparses_only_edited_stub_and_cleans_stale_symbol() {
        let tree = TempTree::new("single_edit");
        tree.write_stub(
            "a.pyi",
            "\"\"\"A.\"\"\"\ndef keep() -> None:\n    \"\"\"Keep.\"\"\"\ndef change() -> None:\n    \"\"\"Old.\"\"\"\ndef drop_me() -> None:\n    \"\"\"Gone.\"\"\"\n",
        );
        tree.write_stub("b.pyi", "\"\"\"B.\"\"\"\n");
        tree.write_stub("c.pyi", "\"\"\"C.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);

        tree.write_stub(
            "a.pyi",
            "\"\"\"A.\"\"\"\ndef keep() -> None:\n    \"\"\"Keep.\"\"\"\ndef change() -> None:\n    \"\"\"New.\"\"\"\ndef added() -> None:\n    \"\"\"Added.\"\"\"\n",
        );
        let stats = tree.run().expect("edit");
        assert_eq!(
            stats,
            TestStats {
                full_rebuild: false,
                skipped: 2,
                parsed: 1,
                written: 2,
                removed: 1,
                events: vec!["remove", "write", "write"],
            }
        );
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.a/keep.txt")),
            sentinel_time()
        );
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.b/__module__.txt")),
            sentinel_time()
        );
        assert_eq!(
            fs::read_to_string(pydoc_dir.join("finstack_quant.a/change.txt")).expect("read"),
            "New."
        );
        assert_eq!(
            fs::read_to_string(pydoc_dir.join("finstack_quant.a/added.txt")).expect("read"),
            "Added."
        );
        assert!(!pydoc_dir.join("finstack_quant.a/drop_me.txt").exists());
    }

    #[test]
    fn type_only_edit_preserves_all_txt_mtimes() {
        let tree = TempTree::new("type_only");
        tree.write_stub(
            "a.pyi",
            "def f(x: int) -> int:\n    \"\"\"Stable doc.\"\"\"\n",
        );
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);

        tree.write_stub(
            "a.pyi",
            "def f(x: float) -> float:\n    \"\"\"Stable doc.\"\"\"\n",
        );
        let stats = tree.run().expect("type edit");
        assert_eq!(stats.parsed, 1);
        assert_eq!(stats.written, 0);
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.a/f.txt")),
            sentinel_time()
        );

        let stats2 = tree.run().expect("second run");
        assert_eq!(stats2.parsed, 0);
        assert_eq!(stats2.skipped, 1);
    }

    #[test]
    fn file_addition_parses_only_new_stub() {
        let tree = TempTree::new("addition");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);

        tree.write_stub("core/dates/new_mod.pyi", "\"\"\"New nested.\"\"\"\n");
        let stats = tree.run().expect("add");
        assert_eq!(stats.parsed, 1);
        assert_eq!(stats.skipped, 1);
        assert_eq!(stats.written, 1);
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.a/__module__.txt")),
            sentinel_time()
        );
        assert_eq!(
            fs::read_to_string(pydoc_dir.join("finstack_quant.core.dates.new_mod/__module__.txt"))
                .expect("read"),
            "New nested."
        );
    }

    #[test]
    fn file_deletion_removes_orphaned_outputs_and_empty_module_dir() {
        let tree = TempTree::new("deletion");
        let p_a = tree.write_stub(
            "a.pyi",
            "\"\"\"A.\"\"\"\ndef f() -> None:\n    \"\"\"F.\"\"\"\n",
        );
        tree.write_stub("b.pyi", "\"\"\"B.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);
        fs::remove_file(p_a).expect("remove a.pyi");

        let stats = tree.run().expect("after delete");
        assert_eq!(stats.parsed, 0);
        assert_eq!(stats.skipped, 1);
        assert_eq!(stats.removed, 2);
        assert!(!pydoc_dir.join("finstack_quant.a").exists());
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.b/__module__.txt")),
            sentinel_time()
        );
    }

    #[test]
    fn cross_file_collision_detected_against_cached_stub() {
        let tree = TempTree::new("collision");
        tree.write_stub("foo.pyi", "class Bar:\n    \"\"\"Original.\"\"\"\n");
        tree.run().expect("cold");

        // Exact collision across cached foo.pyi and new foo/__init__.pyi
        let init = tree.write_stub("foo/__init__.pyi", "class Bar:\n    \"\"\"Dup.\"\"\"\n");
        let err = tree.run().expect_err("exact collision must fail");
        assert!(err.contains("duplicate docstring output"), "{err}");
        assert_eq!(
            fs::read_to_string(tree.out().join("pydoc/finstack_quant.foo/Bar.txt")).expect("read"),
            "Original."
        );

        // Case-only collision against cached stub
        fs::write(&init, "class bar:\n    \"\"\"Case dup.\"\"\"\n").expect("write");
        let err2 = tree.run().expect_err("case collision must fail");
        assert!(err2.contains("only in case"), "{err2}");
        assert_eq!(
            fs::read_to_string(tree.out().join("pydoc/finstack_quant.foo/Bar.txt")).expect("read"),
            "Original."
        );
    }

    #[test]
    fn corrupt_and_missing_manifest_recover_cleanly() {
        let tree = TempTree::new("corrupt");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        let stale = pydoc_dir.join("stale_mod/orphan.txt");
        fs::create_dir_all(stale.parent().expect("parent")).expect("mkdir");
        fs::write(&stale, "orphan").expect("write orphan");

        // Missing manifest
        fs::remove_file(pydoc_dir.join(".manifest")).expect("rm manifest");
        let stats = tree.run().expect("recover missing");
        assert!(stats.full_rebuild);
        assert!(!stale.exists());
        assert!(!pydoc_dir.join("stale_mod").exists());

        // Truncated manifest
        fs::write(
            pydoc_dir.join(".manifest"),
            "pydoc-manifest-v1\t0000\nS\tbroken\n",
        )
        .expect("corrupt");
        let stats2 = tree.run().expect("recover truncated");
        assert!(stats2.full_rebuild);

        // Wrong header version
        fs::write(
            pydoc_dir.join(".manifest"),
            "pydoc-manifest-v99\tdeadbeef\n",
        )
        .expect("wrong");
        let stats3 = tree.run().expect("recover version");
        assert!(stats3.full_rebuild);
        assert_eq!(
            fs::read_to_string(pydoc_dir.join("finstack_quant.a/__module__.txt")).expect("read"),
            "A."
        );
    }

    #[test]
    fn deleted_output_txt_recovers_only_affected_stub() {
        let tree = TempTree::new("deleted_txt");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.write_stub("b.pyi", "\"\"\"B.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        backdate_tree(&pydoc_dir);
        fs::remove_file(pydoc_dir.join("finstack_quant.a/__module__.txt")).expect("rm txt");

        let stats = tree.run().expect("recover single");
        assert!(!stats.full_rebuild);
        assert_eq!(stats.parsed, 1);
        assert_eq!(stats.skipped, 1);
        assert_eq!(stats.written, 1);
        assert_eq!(
            fs::read_to_string(pydoc_dir.join("finstack_quant.a/__module__.txt")).expect("read"),
            "A."
        );
        assert_eq!(
            file_mtime(&pydoc_dir.join("finstack_quant.b/__module__.txt")),
            sentinel_time()
        );
    }

    #[test]
    fn empty_docstring_stub_caches_cleanly() {
        let tree = TempTree::new("empty_stub");
        tree.write_stub("empty.pyi", "X: int\n");
        let stats = tree.run().expect("cold");
        assert_eq!(stats.parsed, 1);
        assert_eq!(stats.written, 0);

        let stats2 = tree.run().expect("warm");
        assert!(!stats2.full_rebuild);
        assert_eq!(stats2.parsed, 0);
        assert_eq!(stats2.skipped, 1);
    }

    #[test]
    fn rerun_paths_emits_strictly_per_pyi_file_with_no_dir_watches() {
        let tree = TempTree::new("rerun");
        let root = tree.pkg();
        let root_stub = tree.write_stub("schema.pyi", "\"\"\"S.\"\"\"\n");
        let nested_stub = tree.write_stub("core/dates/sub/leaf.pyi", "\"\"\"L.\"\"\"\n");
        tree.write_stub("_wire/ignored.pyi", "\"\"\"W.\"\"\"\n");
        let reporting = root.join("reporting/helper.py");
        fs::create_dir_all(reporting.parent().expect("p")).expect("mkdir");
        fs::write(&reporting, "x = 1\n").expect("write");
        let pycache = root.join("__pycache__/foo.pyi");
        fs::create_dir_all(pycache.parent().expect("p")).expect("mkdir");
        fs::write(&pycache, "\"\"\"C.\"\"\"\n").expect("write");

        let mut stubs = Vec::new();
        collect_stubs(&root, &mut stubs).expect("collect");
        stubs.sort();
        let watched = rerun_paths(&root, &stubs);

        let mut expected_sorted = vec![nested_stub, root_stub];
        expected_sorted.sort();
        assert_eq!(watched, expected_sorted);
        assert!(
            watched
                .iter()
                .all(|p| p.is_file() && p.extension().is_some_and(|e| e == "pyi"))
        );
        assert!(!watched.contains(&root));
        assert!(!watched.contains(&root.join("core")));
        assert!(!watched.contains(&root.join("core/dates")));
        assert!(!watched.contains(&root.join("core/dates/sub")));
        assert!(!watched.iter().any(|p| p.components().any(|c| {
            let name = c.as_os_str();
            name == "_wire" || name == "reporting" || name == "__pycache__"
        })));
    }

    #[test]
    fn manifest_escape_roundtrip_handles_special_chars_and_unicode() {
        let tricky = "path%with\ttab\nnewline\rcr/αβγ";
        let enc = escape_field(tricky);
        assert!(!enc.contains('\t') && !enc.contains('\n') && !enc.contains('\r'));
        assert_eq!(unescape_field(&enc).as_deref(), Some(tricky));
        assert_eq!(unescape_field("bad%2"), None);
        assert_eq!(unescape_field("bad%ZZ"), None);
    }

    #[test]
    fn case_only_key_rename_removes_old_file_before_writing_new() {
        let tree = TempTree::new("case_rename");
        tree.write_stub("a.pyi", "class Foo:\n    \"\"\"Same doc.\"\"\"\n");
        tree.run().expect("cold");

        // Same-stub case-only rename with identical docstring text (APFS/NTFS hazard).
        tree.write_stub("a.pyi", "class foo:\n    \"\"\"Same doc.\"\"\"\n");
        let stats = tree.run().expect("case rename");
        assert!(!stats.full_rebuild);
        assert_eq!(stats.parsed, 1);
        assert_eq!(stats.removed, 1);
        assert_eq!(stats.written, 1);
        assert_eq!(stats.events, vec!["remove", "write"]);
        let mod_a = tree.out().join("pydoc/finstack_quant.a");
        assert_eq!(dir_entry_names(&mod_a), vec!["foo.txt"]);
        assert_eq!(
            fs::read_to_string(mod_a.join("foo.txt")).expect("read"),
            "Same doc."
        );

        // Cross-stub case-only rename via `removed_entries` + new stub in same module.
        let mod_x = tree.write_stub("mod_x.pyi", "class Bar:\n    \"\"\"Cross.\"\"\"\n");
        tree.run().expect("add mod_x");
        fs::remove_file(mod_x).expect("rm mod_x.pyi");
        tree.write_stub("mod_x/__init__.pyi", "class bar:\n    \"\"\"Cross.\"\"\"\n");
        let stats2 = tree.run().expect("cross stub rename");
        assert!(!stats2.full_rebuild);
        assert_eq!(stats2.events, vec!["remove", "write"]);
        let mod_x_dir = tree.out().join("pydoc/finstack_quant.mod_x");
        assert_eq!(dir_entry_names(&mod_x_dir), vec!["bar.txt"]);
        assert_eq!(
            fs::read_to_string(mod_x_dir.join("bar.txt")).expect("read"),
            "Cross."
        );
    }

    #[test]
    fn corrupt_manifest_huge_key_count_fails_closed_without_panic() {
        let tree = TempTree::new("huge_key_count");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.run().expect("cold");

        let manifest_path = tree.out().join("pydoc").join(MANIFEST_NAME);
        let zeros = "0".repeat(64);
        let body = format!(
            "{}\nS\ta.pyi\t{zeros}\tfinstack_quant.a\t{}\n",
            manifest_header(),
            usize::MAX
        );

        // Raw corrupt manifest without trailer.
        fs::write(&manifest_path, &body).expect("write raw corrupt");
        let stats = tree.run().expect("recover raw huge key_count");
        assert!(stats.full_rebuild);

        // Defense in depth: even with a valid signed trailer, must not panic/OOM.
        fs::write(&manifest_path, sign_manifest(&body, 1)).expect("write signed corrupt");
        let stats2 = tree.run().expect("recover signed huge key_count");
        assert!(stats2.full_rebuild);
    }

    #[test]
    fn corrupt_manifest_duplicate_or_case_colliding_keys_recover_cleanly() {
        let tree = TempTree::new("dup_keys");
        let stub_path = tree.write_stub(
            "a.pyi",
            "\"\"\"A.\"\"\"\nclass Foo:\n    \"\"\"Foo.\"\"\"\n",
        );
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        let manifest_path = pydoc_dir.join(MANIFEST_NAME);
        let real_hash = sha256_hex(&fs::read(&stub_path).expect("read stub"));

        // Re-signed duplicate K inside one S record.
        let dup_body = format!(
            "{}\nS\ta.pyi\t{real_hash}\tfinstack_quant.a\t2\nK\t__module__\nK\t__module__\n",
            manifest_header()
        );
        fs::write(&manifest_path, sign_manifest(&dup_body, 1)).expect("write dup");
        let stats = tree.run().expect("recover dup keys");
        assert!(stats.full_rebuild);

        // Re-signed case-colliding K inside one S record (with stray file on disk).
        let stray = pydoc_dir.join("finstack_quant.a/foo.txt");
        fs::write(&stray, "stray").expect("write stray");
        let case_body = format!(
            "{}\nS\ta.pyi\t{real_hash}\tfinstack_quant.a\t2\nK\tFoo\nK\tfoo\n",
            manifest_header()
        );
        fs::write(&manifest_path, sign_manifest(&case_body, 1)).expect("write case dup");
        let stats2 = tree.run().expect("recover case dup keys");
        assert!(stats2.full_rebuild);
        assert_eq!(
            dir_entry_names(&pydoc_dir.join("finstack_quant.a")),
            vec!["Foo.txt", "__module__.txt"]
        );

        // Re-signed cross-entry case-colliding K across two S records in same module.
        let cross_body = format!(
            "{}\nS\ta.pyi\t{real_hash}\tfinstack_quant.a\t1\nK\tFoo\nS\ta/__init__.pyi\t{real_hash}\tfinstack_quant.a\t1\nK\tfoo\n",
            manifest_header()
        );
        fs::write(&manifest_path, sign_manifest(&cross_body, 2)).expect("write cross dup");
        assert!(load_manifest(&manifest_path, &manifest_header()).is_none());
    }

    #[test]
    fn corrupt_manifest_boundary_truncation_and_trailer_tampering_recover_cleanly() {
        let tree = TempTree::new("truncation");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        let b_path = tree.write_stub("b.pyi", "\"\"\"B.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        let manifest_path = pydoc_dir.join(MANIFEST_NAME);

        // 1. Header-only truncation must not leave stale orphans behind.
        let stale = pydoc_dir.join("finstack_quant.stale/Old.txt");
        fs::create_dir_all(stale.parent().expect("parent")).expect("mkdir");
        fs::write(&stale, "stale").expect("write stale");
        fs::write(&manifest_path, format!("{}\n", manifest_header())).expect("header only");
        let stats = tree.run().expect("recover header only");
        assert!(stats.full_rebuild);
        assert!(!stale.exists());

        // 2. Clean mid-entry boundary truncation after a.pyi's K lines + deleted b.pyi.
        let valid = fs::read_to_string(&manifest_path).expect("read valid");
        let cut = valid.find("S\tb.pyi\t").expect("b entry");
        fs::write(&manifest_path, &valid[..cut]).expect("mid truncate");
        fs::remove_file(&b_path).expect("rm b.pyi");
        let stats2 = tree.run().expect("recover mid boundary");
        assert!(stats2.full_rebuild);
        assert!(!pydoc_dir.join("finstack_quant.b").exists());

        // 3. Valid-hex bit flip in body without updating trailer checksum.
        tree.write_stub("b.pyi", "\"\"\"B.\"\"\"\n");
        tree.run().expect("rebuild both");
        let valid2 = fs::read_to_string(&manifest_path).expect("read valid2");
        let s_idx = valid2.find("S\ta.pyi\t").expect("a entry");
        let hash_pos = s_idx + "S\ta.pyi\t".len();
        let mut flipped = valid2.clone().into_bytes();
        flipped[hash_pos] = if flipped[hash_pos] == b'0' {
            b'1'
        } else {
            b'0'
        };
        fs::write(&manifest_path, flipped).expect("write flipped");
        let stats3 = tree.run().expect("recover bit flip");
        assert!(stats3.full_rebuild);

        // 4. Extra trailing line after valid E trailer.
        let valid3 = fs::read_to_string(&manifest_path).expect("read valid3");
        fs::write(&manifest_path, format!("{valid3}extra\n")).expect("write trailing");
        let stats4 = tree.run().expect("recover trailing");
        assert!(stats4.full_rebuild);

        // 5. Wrong entry count in re-signed E trailer.
        let valid4 = fs::read_to_string(&manifest_path).expect("read valid4");
        let e_idx = valid4.rfind("E\t").expect("trailer");
        fs::write(&manifest_path, sign_manifest(&valid4[..e_idx], 1)).expect("write wrong count");
        let stats5 = tree.run().expect("recover wrong count");
        assert!(stats5.full_rebuild);
    }

    #[test]
    fn leftover_manifest_tmp_forces_full_rebuild_and_cleans_up() {
        let tree = TempTree::new("leftover_tmp");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.run().expect("cold");

        let pydoc_dir = tree.out().join("pydoc");
        let tmp_path = pydoc_dir.join(MANIFEST_TMP_NAME);
        let orphan = pydoc_dir.join("finstack_quant.half/Orphan.txt");
        fs::create_dir_all(orphan.parent().expect("parent")).expect("mkdir");
        fs::write(&orphan, "partial").expect("write orphan");
        fs::write(&tmp_path, "interrupted").expect("write tmp");

        let stats = tree.run().expect("recover tmp");
        assert!(stats.full_rebuild);
        assert!(!tmp_path.exists());
        assert!(!pydoc_dir.join("finstack_quant.half").exists());
        assert!(pydoc_dir.join("finstack_quant.a/__module__.txt").is_file());

        // Next run resumes incremental fast path cleanly.
        let stats2 = tree.run().expect("warm after recovery");
        assert!(!stats2.full_rebuild);
        assert_eq!(stats2.skipped, 1);
        assert_eq!(stats2.parsed, 0);
    }

    #[test]
    fn corrupt_manifest_path_traversal_never_deletes_outside_out_dir() {
        assert!(!is_safe_path_component(""));
        assert!(!is_safe_path_component("."));
        assert!(!is_safe_path_component(".."));
        assert!(!is_safe_path_component("../victim"));
        assert!(!is_safe_path_component("..\\victim"));
        assert!(!is_safe_path_component("/abs"));
        assert!(!is_safe_path_component("a/b"));
        assert!(!is_safe_path_component("a\\b"));
        assert!(!is_safe_path_component("bad\0name"));
        assert!(is_safe_path_component("finstack_quant.core"));
        assert!(is_safe_path_component("__module__"));
        assert!(is_safe_path_component("Foo.bar"));
        assert!(is_safe_path_component("path%with\ttab"));
        assert!(is_safe_path_component("αβγ"));

        let tree = TempTree::new("traversal");
        tree.write_stub("a.pyi", "\"\"\"A.\"\"\"\n");
        tree.run().expect("cold");

        let victim = tree.root.join("victim.txt");
        fs::write(&victim, "keep me").expect("write victim");

        let manifest_path = tree.out().join("pydoc").join(MANIFEST_NAME);
        let zeros = "0".repeat(64);

        // Hostile signed manifest with traversal in K.
        let bad_k = format!(
            "{}\nS\ta.pyi\t{zeros}\tfinstack_quant.a\t1\nK\t../../../victim\n",
            manifest_header()
        );
        fs::write(&manifest_path, sign_manifest(&bad_k, 1)).expect("write bad K");
        let stats = tree.run().expect("recover bad K");
        assert!(stats.full_rebuild);
        assert!(victim.is_file());

        // Hostile signed manifest with traversal in module.
        let bad_mod = format!(
            "{}\nS\ta.pyi\t{zeros}\t../..\t1\nK\tvictim\n",
            manifest_header()
        );
        fs::write(&manifest_path, sign_manifest(&bad_mod, 1)).expect("write bad module");
        let stats2 = tree.run().expect("recover bad module");
        assert!(stats2.full_rebuild);
        assert!(victim.is_file());
    }

    #[test]
    fn empty_package_manifest_roundtrips_with_integrity_trailer() {
        let tree = TempTree::new("empty_pkg");
        fs::create_dir_all(tree.pkg()).expect("mkdir pkg");

        let stats = tree.run().expect("cold empty");
        assert!(stats.full_rebuild);
        assert_eq!(stats.parsed, 0);
        assert_eq!(stats.written, 0);
        let manifest_text =
            fs::read_to_string(tree.out().join("pydoc").join(MANIFEST_NAME)).expect("read");
        assert!(manifest_text.contains("\nE\t0\t"));

        let stats2 = tree.run().expect("warm empty");
        assert!(!stats2.full_rebuild);
        assert_eq!(stats2.parsed, 0);
        assert_eq!(stats2.skipped, 0);
    }
}
