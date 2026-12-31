//! Default attribute consistency tests across all split valuation crates.

use std::fs;
use std::path::{Path, PathBuf};

const CRATE_SRC_DIRS: &[&str] = &[
    "core/src",
    "rates/src",
    "fixed-income/src",
    "credit/src",
    "equity/src",
    "fx/src",
    "exotics/src",
    "structured-credit/src",
    "src",
];

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|n| n.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn collect_all_valuation_rs_files() -> Vec<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for rel in CRATE_SRC_DIRS {
        collect_rs_files(&manifest_dir.join(rel), &mut files)
            .expect("should collect valuation .rs files");
    }
    files.sort();
    files
}

fn parse_attribute(lines: &[&str], start_idx: usize) -> (String, usize) {
    let mut attr = lines[start_idx].trim().to_string();
    let mut i = start_idx;
    while !attr.contains(']') && i + 1 < lines.len() {
        i += 1;
        attr.push(' ');
        attr.push_str(lines[i].trim());
    }
    (attr, i)
}

fn is_option_type(ty: &str) -> bool {
    let ty = ty.trim();
    let stripped = ty.strip_prefix("::").unwrap_or(ty).trim_start();
    for prefix in ["core::option::Option<", "std::option::Option<", "Option<"] {
        if stripped.starts_with(prefix) {
            return true;
        }
    }
    false
}

fn attr_has_word(attr: &str, macro_name: &str, word: &str) -> bool {
    let needle = format!("{macro_name}(");
    let Some(start) = attr.find(&needle) else {
        return false;
    };
    let rest = &attr[start + needle.len()..];
    let Some(end) = rest.rfind(')') else {
        return false;
    };
    let body = &rest[..end];
    body.split(',').any(|part| {
        let key = part.split('=').next().unwrap_or("").trim();
        key == word
    })
}

fn brace_delta(line: &str) -> isize {
    let code = line.split("//").next().unwrap_or("");
    let opens = code.chars().filter(|&c| c == '{').count() as isize;
    let closes = code.chars().filter(|&c| c == '}').count() as isize;
    opens - closes
}

fn is_struct_decl(line: &str) -> bool {
    let trimmed = line.trim_start();
    let after_vis = if let Some(rest) = trimmed.strip_prefix("pub(") {
        match rest.find(')') {
            Some(idx) => rest[idx + 1..].trim_start(),
            None => return false,
        }
    } else if let Some(rest) = trimmed.strip_prefix("pub ") {
        rest.trim_start()
    } else {
        trimmed
    };
    after_vis.starts_with("struct ")
}

fn extract_field_type(lines: &[&str], start_idx: usize) -> (String, String, usize) {
    let first = lines[start_idx].trim();
    let after_vis = if let Some(rest) = first.strip_prefix("pub(") {
        match rest.find(')') {
            Some(idx) => rest[idx + 1..].trim_start(),
            None => first,
        }
    } else if let Some(rest) = first.strip_prefix("pub ") {
        rest.trim_start()
    } else {
        first
    };
    let Some((name, rest)) = after_vis.split_once(':') else {
        return (String::new(), String::new(), start_idx);
    };
    let mut ty = rest.split("//").next().unwrap_or("").trim().to_string();
    let mut idx = start_idx;
    let mut angle_depth = ty.chars().filter(|&c| c == '<').count() as isize
        - ty.chars().filter(|&c| c == '>').count() as isize;
    while (!ty.ends_with(',') || angle_depth > 0) && idx + 1 < lines.len() {
        let next = lines[idx + 1].trim();
        if next.starts_with('}') && angle_depth <= 0 {
            break;
        }
        idx += 1;
        let part = next.split("//").next().unwrap_or("").trim();
        angle_depth += part.chars().filter(|&c| c == '<').count() as isize
            - part.chars().filter(|&c| c == '>').count() as isize;
        ty.push(' ');
        ty.push_str(part);
    }
    let ty = ty.trim_end_matches(',').trim().to_string();
    (name.trim().to_string(), ty, idx)
}

#[test]
fn builder_default_and_serde_default_match_across_crates() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = collect_all_valuation_rs_files();
    assert!(
        !files.is_empty(),
        "expected valuation source files across split crates"
    );

    let mut violations = Vec::new();
    let mut structs_checked = 0usize;

    for file in files {
        let content = fs::read_to_string(&file).expect("should read valuation source file");
        if !content.contains("FinancialBuilder") {
            continue;
        }
        let rel = file
            .strip_prefix(manifest_dir)
            .unwrap_or(&file)
            .display()
            .to_string();
        let lines: Vec<&str> = content.lines().collect();
        let mut i = 0usize;
        while i < lines.len() {
            let trimmed = lines[i].trim_start();
            if !trimmed.starts_with("#[") {
                i += 1;
                continue;
            }
            let mut struct_attrs = Vec::new();
            while i < lines.len() {
                let ts = lines[i].trim_start();
                if ts.starts_with("#[") {
                    let (attr, end_idx) = parse_attribute(&lines, i);
                    struct_attrs.push(attr);
                    i = end_idx + 1;
                } else if ts.is_empty() || ts.starts_with("//") {
                    i += 1;
                } else {
                    break;
                }
            }
            let derives_fb = struct_attrs
                .iter()
                .any(|a| a.contains("derive(") && a.contains("FinancialBuilder"));
            if !derives_fb || i >= lines.len() || !is_struct_decl(lines[i]) {
                continue;
            }
            while i < lines.len() && !lines[i].contains('{') && !lines[i].contains(';') {
                i += 1;
            }
            if i >= lines.len() || !lines[i].contains('{') {
                i += 1;
                continue;
            }

            structs_checked += 1;
            let mut depth = brace_delta(lines[i]);
            i += 1;
            let mut pending_attrs: Vec<String> = Vec::new();

            while i < lines.len() && depth > 0 {
                let ts = lines[i].trim_start();
                if ts.starts_with("#[") {
                    let (attr, end_idx) = parse_attribute(&lines, i);
                    pending_attrs.push(attr);
                    i = end_idx + 1;
                    continue;
                }
                if ts.is_empty() || ts.starts_with("//") {
                    i += 1;
                    continue;
                }
                if ts.starts_with('}') && depth == 1 {
                    depth = 0;
                    i += 1;
                    break;
                }
                if depth == 1 && ts.contains(':') {
                    let field_line = i + 1;
                    let (field_name, field_ty, end_idx) = extract_field_type(&lines, i);
                    let is_builder_skip = pending_attrs
                        .iter()
                        .any(|a| attr_has_word(a, "builder", "skip"));
                    let is_serde_skip = pending_attrs
                        .iter()
                        .any(|a| attr_has_word(a, "serde", "skip"));
                    let is_serde_flatten = pending_attrs
                        .iter()
                        .any(|a| attr_has_word(a, "serde", "flatten"));
                    let has_builder_default = pending_attrs
                        .iter()
                        .any(|a| attr_has_word(a, "builder", "default"));
                    let has_serde_default = pending_attrs
                        .iter()
                        .any(|a| attr_has_word(a, "serde", "default"));
                    let is_opt = is_option_type(&field_ty);

                    if is_opt && has_builder_default && !is_builder_skip {
                        violations.push(format!(
                            "{rel}:{field_line}: Option field `{field_name}` must not carry #[builder(default)]"
                        ));
                    } else if !is_opt && !is_builder_skip && !is_serde_skip && !is_serde_flatten {
                        if has_builder_default && !has_serde_default {
                            violations.push(format!(
                                "{rel}:{field_line}: `{field_name}` has #[builder(default)] without #[serde(default)]"
                            ));
                        }
                        if has_serde_default && !has_builder_default {
                            violations.push(format!(
                                "{rel}:{field_line}: `{field_name}` has #[serde(default)] without #[builder(default)]"
                            ));
                        }
                    }

                    pending_attrs.clear();
                    i = end_idx + 1;
                    continue;
                }
                depth += brace_delta(ts);
                pending_attrs.clear();
                i += 1;
            }
        }
    }

    assert!(
        structs_checked >= 50,
        "expected at least 50 FinancialBuilder structs across split crates, found {structs_checked}"
    );
    assert!(
        violations.is_empty(),
        "Builder and serde default attributes must match on all FinancialBuilder structs:\n{}",
        violations.join("\n")
    );
}

#[test]
fn instrument_types_do_not_store_the_legacy_full_override_bag() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = collect_all_valuation_rs_files();
    let mut violations = Vec::new();

    for file in files {
        let content = fs::read_to_string(&file).expect("should read valuation source file");
        if content.contains("pub pricing_overrides:") {
            let rel = file
                .strip_prefix(manifest_dir)
                .unwrap_or(&file)
                .display()
                .to_string();
            violations.push(rel);
        }
    }

    assert!(
        violations.is_empty(),
        "Instrument types must store only focused pricing override categories.\n{}",
        violations.join("\n")
    );
}
