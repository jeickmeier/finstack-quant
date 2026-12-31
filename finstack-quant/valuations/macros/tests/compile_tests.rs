//! Compile-fail and compile-pass UI tests for `FinancialBuilder`.
//!
//! Uses `rustc` directly against the compiled proc-macro artifact and minimal
//! stub crates so the suite runs offline with zero extra workspace dependencies.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Harness {
    dir: PathBuf,
    macro_dylib: PathBuf,
    core_rlib: PathBuf,
    vcore_rlib: PathBuf,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/financial_builder_ui")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp ui dir");

        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        let deps_dir = find_deps_dir();
        let macro_dylib = find_macro_dylib(&deps_dir);

        let core_src = dir.join("finstack_quant_core.rs");
        fs::write(
            &core_src,
            r#"
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Validation(String),
    Other(String),
}
pub type Result<T> = core::result::Result<T, Error>;
"#,
        )
        .expect("write core stub");
        let core_rlib = dir.join("libfinstack_quant_core.rlib");
        let status = Command::new(&rustc)
            .args([
                "--edition=2024",
                "--crate-type=lib",
                "--crate-name=finstack_quant_core",
            ])
            .arg(&core_src)
            .arg("-o")
            .arg(&core_rlib)
            .status()
            .expect("compile core stub");
        assert!(status.success(), "core stub must compile");

        let vcore_src = dir.join("finstack_quant_valuations_core.rs");
        fs::write(
            &vcore_src,
            r#"
pub mod instruments {
    pub trait Instrument {
        fn validate_invariants(&self) -> finstack_quant_core::Result<()>;
    }
}
"#,
        )
        .expect("write vcore stub");
        let vcore_rlib = dir.join("libfinstack_quant_valuations_core.rlib");
        let status = Command::new(&rustc)
            .args([
                "--edition=2024",
                "--crate-type=lib",
                "--crate-name=finstack_quant_valuations_core",
            ])
            .arg("--extern")
            .arg(format!("finstack_quant_core={}", core_rlib.display()))
            .arg(&vcore_src)
            .arg("-o")
            .arg(&vcore_rlib)
            .status()
            .expect("compile vcore stub");
        assert!(status.success(), "vcore stub must compile");

        Self {
            dir,
            macro_dylib,
            core_rlib,
            vcore_rlib,
        }
    }

    fn compile_case(&self, case: &str, code: &str) -> std::process::Output {
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        let src = self.dir.join(format!("{case}.rs"));
        fs::write(&src, code).expect("write test case");
        Command::new(&rustc)
            .args([
                "--edition=2024",
                "--crate-type=lib",
                "--emit=metadata",
                "--error-format=short",
            ])
            .arg(format!("--crate-name=case_{case}"))
            .arg("--extern")
            .arg(format!(
                "finstack_quant_valuations_macros={}",
                self.macro_dylib.display()
            ))
            .arg("--extern")
            .arg(format!("finstack_quant_core={}", self.core_rlib.display()))
            .arg("--extern")
            .arg(format!(
                "finstack_quant_valuations_core={}",
                self.vcore_rlib.display()
            ))
            .arg(&src)
            .arg("--out-dir")
            .arg(&self.dir)
            .output()
            .expect("invoke rustc")
    }

    fn assert_fail(&self, case: &str, code: &str, expected_substr: &str) {
        let out = self.compile_case(case, code);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "case `{case}` unexpectedly compiled!\nstderr:\n{stderr}"
        );
        assert!(
            stderr.contains(expected_substr),
            "case `{case}` failed without `{expected_substr}`!\nstderr:\n{stderr}"
        );
    }

    fn assert_pass(&self, case: &str, code: &str) {
        let out = self.compile_case(case, code);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "case `{case}` failed to compile!\nstderr:\n{stderr}"
        );
    }
}

fn find_deps_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe path");
    // Integration test binaries live in target/<profile>/deps/<bin>
    exe.parent().expect("deps parent dir").to_path_buf()
}

fn find_macro_dylib(deps_dir: &Path) -> PathBuf {
    let mut roots = vec![deps_dir.to_path_buf()];
    // Support Cargo's per-package build-dir layout (`build/<pkg>/<hash>/out/`).
    if let Some(pkg_dir) = deps_dir.parent().and_then(Path::parent) {
        roots.push(pkg_dir.to_path_buf());
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for root in roots {
        collect_macro_dylibs(&root, &mut best);
    }
    best.expect("compiled finstack_quant_valuations_macros proc-macro dylib")
        .1
}

fn collect_macro_dylibs(dir: &Path, best: &mut Option<(std::time::SystemTime, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let prefix = "libfinstack_quant_valuations_macros";
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_macro_dylibs(&path, best);
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_dylib = name.ends_with(".dylib") || name.ends_with(".so") || name.ends_with(".dll");
        if (name.starts_with(prefix) || name.starts_with("finstack_quant_valuations_macros"))
            && is_dylib
        {
            let mtime = path
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime > *t) {
                *best = Some((mtime, path));
            }
        }
    }
}

#[test]
fn rejected_macro_forms_emit_direct_compile_errors() {
    let h = Harness::new("rejections");

    h.assert_fail(
        "generic_struct",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub struct Gen<T> { pub x: T }
"#,
        "FinancialBuilder does not support generic structs",
    );

    h.assert_fail(
        "where_clause",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub struct WhereS where i32: Copy { pub x: i32 }
"#,
        "FinancialBuilder does not support generic structs",
    );

    h.assert_fail(
        "tuple_struct",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub struct Tuple(pub i32);
"#,
        "FinancialBuilder requires named fields",
    );

    h.assert_fail(
        "enum_derive",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub enum E { A }
"#,
        "FinancialBuilder can only be derived for structs",
    );

    h.assert_fail(
        "dup_struct_validate",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok, validate = ok)]
pub struct S { pub x: i32 }
"#,
        "duplicate struct builder attribute `validate`",
    );

    h.assert_fail(
        "dup_struct_validate_separate_attrs",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
#[builder(validate = ok)]
pub struct S { pub x: i32 }
"#,
        "duplicate struct builder attribute `validate`",
    );

    h.assert_fail(
        "dup_field_default",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    #[builder(default, default = 1)]
    pub x: i32,
}
"#,
        "duplicate builder attribute `default`",
    );

    h.assert_fail(
        "dup_field_default_separate_attrs",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    #[builder(default)]
    #[builder(default)]
    pub x: i32,
}
"#,
        "duplicate builder attribute `default`",
    );

    h.assert_fail(
        "unknown_struct_key",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
#[builder(bogus = 1)]
pub struct S { pub x: i32 }
"#,
        "unsupported struct builder attribute",
    );

    h.assert_fail(
        "unknown_field_key",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub struct S { #[builder(bogus)] pub x: i32 }
"#,
        "unsupported builder attribute",
    );

    h.assert_fail(
        "optional_marker",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, FinancialBuilder)]
pub struct S { #[builder(optional)] pub x: i32 }
"#,
        "unsupported builder attribute `optional`",
    );

    h.assert_fail(
        "bare_default_on_option",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    #[builder(default)]
    pub x: Option<i32>,
}
"#,
        "#[builder(default)] is not allowed on Option<T> fields",
    );

    h.assert_fail(
        "explicit_default_on_option",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    #[builder(default = Some(1))]
    pub x: std::option::Option<i32>,
}
"#,
        "#[builder(default)] is not allowed on Option<T> fields",
    );

    h.assert_fail(
        "build_field_collision",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S { pub build: i32 }
"#,
        "collides with another generated method",
    );

    h.assert_fail(
        "opt_setter_collision_after",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    pub foo: Option<i32>,
    pub foo_opt: i32,
}
"#,
        "collides with another generated method",
    );

    h.assert_fail(
        "opt_setter_collision_before",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    pub foo_opt: i32,
    pub foo: Option<i32>,
}
"#,
        "collides with another generated method",
    );

    h.assert_fail(
        "qualified_foreign_option",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
mod fake { #[derive(Clone)] pub struct Option<T>(pub T); }
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S { pub x: fake::Option<i32> }
"#,
        "rejects non-standard types named `Option`",
    );

    h.assert_fail(
        "shadowed_option_type",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Clone, Default)]
pub struct Option<T>(pub T);
fn ok(_: &S) -> finstack_quant_core::Result<()> { Ok(()) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S { pub x: Option<i32> }
"#,
        "mismatched types",
    );

    h.assert_fail(
        "validator_wrong_return_type",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
fn bad(_: &S) -> finstack_quant_core::Result<i32> { Ok(1) }
#[derive(Clone, FinancialBuilder)]
#[builder(validate = bad)]
pub struct S { pub x: i32 }
"#,
        "mismatched types",
    );

    h.assert_fail(
        "staged_on_option",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Default)]
pub struct Draft;
#[derive(Clone, FinancialBuilder)]
pub struct S {
    #[builder(staged = Draft)]
    pub x: Option<i32>,
}
"#,
        "#[builder(staged = <type>)] applies only to required non-skipped fields without a default",
    );

    h.assert_fail(
        "staged_with_skip",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Default)]
pub struct Draft;
#[derive(Clone, FinancialBuilder)]
pub struct S {
    #[builder(staged = Draft, skip)]
    pub x: i32,
}
"#,
        "#[builder(staged = <type>)] applies only to required non-skipped fields without a default",
    );

    h.assert_fail(
        "staged_with_default",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
#[derive(Default)]
pub struct Draft;
#[derive(Clone, FinancialBuilder)]
pub struct S {
    #[builder(staged = Draft, default = 1)]
    pub x: i32,
}
"#,
        "#[builder(staged = <type>)] applies only to required non-skipped fields without a default",
    );
}

#[test]
fn valid_macro_forms_compile_cleanly() {
    let h = Harness::new("pass");

    h.assert_pass(
        "fallible_default_and_std_options",
        r#"
use finstack_quant_valuations_macros::FinancialBuilder;
use finstack_quant_core::{Error, Result};

type MyAlias<T> = core::option::Option<T>;

#[derive(Clone, Default)]
pub struct Attributes;

fn fallible_val() -> Result<i32> {
    Err(Error::Other("boom".into()))
}

fn ok(_: &S) -> Result<()> { Ok(()) }

#[derive(Clone, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    #[builder(default = fallible_val()?)]
    pub defaulted: i32,
    pub plain_opt: Option<i32>,
    pub core_opt: core::option::Option<String>,
    pub std_opt: ::std::option::Option<bool>,
    pub aliased: MyAlias<u32>,
    pub attributes: Attributes,
}

pub fn use_builder() -> Result<S> {
    S::builder()
        .aliased(None)
        .attributes(Attributes)
        .plain_opt(1)
        .plain_opt_opt(None)
        .build()
}
"#,
    );
}

#[test]
fn lazy_fallible_default_and_option_clearing_behavior() {
    let h = Harness::new("runtime");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let src = h.dir.join("runtime_main.rs");
    let bin = h.dir.join("runtime_main");
    fs::write(
        &src,
        r#"
use std::sync::atomic::{AtomicUsize, Ordering};
use finstack_quant_valuations_macros::FinancialBuilder;
use finstack_quant_core::{Error, Result};

static CALLS: AtomicUsize = AtomicUsize::new(0);

fn fallible_default() -> Result<i32> {
    CALLS.fetch_add(1, Ordering::SeqCst);
    Err(Error::Other("default_failed".into()))
}

fn ok(_: &S) -> Result<()> { Ok(()) }

#[derive(Clone, Debug, PartialEq, FinancialBuilder)]
#[builder(validate = ok)]
pub struct S {
    pub required: i32,
    #[builder(default = fallible_default()?)]
    pub defaulted: i32,
    pub opt: Option<i32>,
}

fn main() {
    // Missing required field returns before evaluating the default expression.
    let err = S::builder().build().unwrap_err();
    assert_eq!(err, Error::Validation("SBuilder: missing required field 'required'".into()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    // Supplied value skips the default expression.
    let built = S::builder().required(1).defaulted(7).opt(3).opt_opt(None).build().unwrap();
    assert_eq!(built, S { required: 1, defaulted: 7, opt: None });
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    // Omitted field evaluates the default once and propagates its error.
    let err = S::builder().required(1).build().unwrap_err();
    assert_eq!(err, Error::Other("default_failed".into()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}
"#,
    )
    .expect("write runtime test");
    let out = Command::new(&rustc)
        .args(["--edition=2024", "--crate-type=bin"])
        .arg("--extern")
        .arg(format!(
            "finstack_quant_valuations_macros={}",
            h.macro_dylib.display()
        ))
        .arg("--extern")
        .arg(format!("finstack_quant_core={}", h.core_rlib.display()))
        .arg("--extern")
        .arg(format!(
            "finstack_quant_valuations_core={}",
            h.vcore_rlib.display()
        ))
        .arg(&src)
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("compile runtime test");
    assert!(
        out.status.success(),
        "runtime test failed to compile:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&bin).output().expect("execute runtime test");
    assert!(
        run.status.success(),
        "runtime test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}
