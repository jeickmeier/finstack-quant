"""Regression tests for enforcing stub-owned PyO3 documentation."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT = Path(__file__).parents[1] / "checks" / "check_pyo3_no_inline_docs.py"
_SPEC = importlib.util.spec_from_file_location("check_pyo3_no_inline_docs", _SCRIPT)
assert _SPEC is not None
assert _SPEC.loader is not None
_CHECKER = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _CHECKER
_SPEC.loader.exec_module(_CHECKER)


def test_legacy_inline_docs_are_rejected(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """Report inline prose on direct bindings and generated Python owners."""
    fixture = tmp_path / "inline.rs"
    fixture.write_text(
        """#![allow(unused)]
/// Class prose.
#[pyo3::pyclass]
struct Widget {
    /// Field prose.
    #[pyo3(get, set)]
    count: usize,
}

#[::pyo3::pymethods]
impl Widget {
    #[doc = concat!(
        "Function prose",
        "."
    )]
    fn value(&self) -> usize {
        self.count
    }
}

#[pyfunction]
/** Function prose. */
fn add_one(x: i32) -> i32 { x + 1 }

crate::bindings::macros::label_enum!(PyWidgetKind, RustKind, "WidgetKind", module = "m", {
    /// Enum factory prose.
    fn size(&self) -> usize { 0 }
});
py_builder_setters!(
    PyOptionBuilder("OptionBuilder", module = "m") |slf| {
        /// Builder factory prose.
        build(value: &str) => |b| b;
    }
);
const MODULE_DOC: &str = "Module prose.";
fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.setattr("__doc__", "Another module description.")
}

pyo3::create_exception!(finstack_quant, MyError, PyValueError, "Exception prose.");
""",
        encoding="utf-8",
    )
    findings = _CHECKER.find_inline_docs(fixture)
    assert [finding.owner for finding in findings] == [
        "Widget",
        "count",
        "value",
        "add_one",
        "size",
        "build",
        "MODULE_DOC",
        "module __doc__",
        "create_exception!",
    ]
    monkeypatch.setattr(sys, "argv", [str(_SCRIPT), str(fixture)])
    assert _CHECKER.main() == 1
    captured = capsys.readouterr()
    assert "9 inline doc finding(s)" in captured.out
    assert f"{fixture}:{findings[0].line}: Widget" in captured.err


def test_stub_docs_and_rust_only_comments_are_allowed(tmp_path: Path) -> None:
    """Keep Rust-only documentation and accept stub keys in generated code."""
    fixture = tmp_path / "allowed.rs"
    fixture.write_text(
        """//! Module docs for Rust contributors.
/// Rust-only helper documentation.
fn helper() {}

#[doc = pydoc!("finstack_quant.widgets", "Widget")]
#[pyclass]
struct Widget {
    /// Owned Rust value.
    inner: String,
}

#[pymethods]
impl Widget {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.widgets", "Widget.size")]
    fn size(&self) -> usize {
        /// Rust-only implementation detail.
        fn count(s: &str) -> usize { s.len() }
        count(&self.inner)
    }
}

macro_rules! methods {
    ($ty:ident, $module:literal, $doc:expr) => {
        #[::pyo3::pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, "value")]
            fn value(&self) {}
            #[doc = $doc]
            fn helper(&self) {}
        }
    }
}

const STRING: &str = r##"quotes \"# and
/// no doc comments
#[pyfunction]
const MODULE_DOC = "lookalike";
"##;
pyo3::create_exception!(
    finstack_quant.widgets, WidgetError, PyValueError,
    pydoc!("finstack_quant.widgets", "WidgetError")
);
fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.setattr("__doc__", pydoc!("finstack_quant.widgets", "__module__"))
}
""",
        encoding="utf-8",
    )
    assert _CHECKER.find_inline_docs(fixture) == []


def test_conditional_pyo3_docs_are_checked(tmp_path: Path) -> None:
    """Inspect conditional and nested docs while allowing conditional stub keys."""
    fixture = tmp_path / "conditional.rs"
    fixture.write_text(
        """#[pyfunction]
#[cfg_attr(all(), doc = "Inline prose")]
fn first() {}

#[cfg_attr(any(test, feature = "api"), pyfunction, cfg_attr(all(), doc = "Nested prose"))]
fn second() {}

#[pyfunction]
#[cfg_attr(all(), doc = pydoc!("finstack_quant.widgets", "third"))]
fn third() {}

#[cfg_attr(all(), doc = "Rust-only prose")]
fn helper() {}
""",
        encoding="utf-8",
    )
    assert [(finding.line, finding.owner) for finding in _CHECKER.find_inline_docs(fixture)] == [
        (2, "first"),
        (5, "second"),
    ]
