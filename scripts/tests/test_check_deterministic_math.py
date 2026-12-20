"""Regression probes for the production deterministic-math guard."""

from pathlib import Path

import pytest

from scripts.checks.check_deterministic_math import findings, host_findings, rust_findings

ROLLING = "finstack-quant/analytics/src/risk_metrics/rolling.rs"
BINDING = "finstack-quant-wasm/src/api/analytics/performance.rs"


@pytest.mark.parametrize(
    "source",
    [
        "fn local(x: f64) -> f64 { x.ln_1p() }",
        "fn local(x: f64) -> f64 { x /* comment */ . r#exp_m1 () }",
        "use std::primitive::f64 as Scalar; let op = Scalar::exp;",
        "type Scalar = std::primitive::f64; type Input = Scalar; let op = Input::ln;",
        "let op = <f64>::log10;",
        "let op = <f64 as num_traits::Float>::powi;",
        "let op = Float::hypot;",
        "use num_traits::Pow as P; let op = P::pow;",
        "let value = core::intrinsics::fadd_fast(x, y);",
        "let value = f64x2_relaxed_madd(x, y, z);",
        "iter.map(f64::exp2);",
        "use libm as m; m::log(x);",
        "use libm::{pow as power}; power(x, y);",
        "macro_rules! grow { ($x:expr) => { ($x).powf(0.5) } }",
        "macro_rules! op { ($x:expr, $f:ident) => { ($x).$f() } } op!(x, exp);",
        "macro_rules! op { ($x:expr, $f:ident) => { f64::$f($x) } } op!(x, exp);",
        "let y = x.exp(); let k = fit.exponent();",
        "let k = fit.exp();",
        "let z = x.sin();",
        "let z = x.cbrt();",
    ],
)
def test_rust_bypasses(tmp_path: Path, source: str) -> None:
    """Reject platform calls even through aliases and helpers."""
    path = tmp_path / "probe.rs"
    path.write_text(source, encoding="utf-8")
    assert rust_findings(path, ROLLING) == {1}


def test_only_production_calls_count_and_line_numbers_stay_original(tmp_path: Path) -> None:
    """Ignore production strings, comments, test modules and scale accessors."""
    path = tmp_path / "probe.rs"
    path.write_text(
        """// x.exp();
#[cfg(test)]
mod test {
    fn example() { y.ln(); }
}
let example = r#"f64::ln, libm::log"#;
let offset = fit.exponent();
let input = Offset::exp();
let z = x.sqrt().mul_add(elementary::log(y), 0.5);
let y = z
   . /* split */
   ln();
""",
        encoding="utf-8",
    )
    assert rust_findings(path, ROLLING) == {11}


def test_backend_permissions_are_local(tmp_path: Path) -> None:
    """Allow raw backend calls only in their registered modules."""
    path = tmp_path / "probe.rs"
    path.write_text("libm::log(x);\nlibm::erfc(x);\n", encoding="utf-8")
    assert rust_findings(path, ROLLING) == {1, 2}
    assert rust_findings(path, "finstack-quant/core/src/math/elementary.rs") == {2}
    assert rust_findings(path, "finstack-quant/core/src/math/special_functions/normal.rs") == {1}


def test_binding_dispatch_and_host_math_are_distinct(tmp_path: Path) -> None:
    """Inspect wrappers while preserving generated method delegation."""
    path = tmp_path / "probe.rs"
    path.write_text(
        "self.inner.$method(x);\nuse js_sys::Math as M;\nlet v = x.sqrt();\nlet y = x.mul_add(z, y);",
        encoding="utf-8",
    )
    assert rust_findings(path, BINDING) == {2, 3, 4}


@pytest.mark.parametrize(
    ("ext", "source"),
    [
        ("js", "Math.log1p(x)"),
        ("js", "const m = Math; m.exp(x)"),
        ("js", "const {pow: p} = Math; p(x, y)"),
        ("js", "globalThis.Math['expm1'](x)"),
        ("js", "x ** y"),
        ("py", "import numpy as n; n.log1p(x)"),
        ("py", "from math import exp as e; e(x)"),
        ("py", "x **= rate"),
        ("py", "pow(x, rate)"),
    ],
)
def test_host_transforms(tmp_path: Path, ext: str, source: str) -> None:
    """Identify imported and computed host operations."""
    path = tmp_path / f"probe.{ext}"
    path.write_text(source, encoding="utf-8")
    assert host_findings(path) == {1}


def test_js_template_literals_are_masked(tmp_path: Path) -> None:
    """Ignore prose mentions of Math or ** inside JS template literals."""
    path = tmp_path / "probe.mjs"
    path.write_text("const msg = `Math.exp(x) and a ** b`;\nconst y = x ** 2;\n", encoding="utf-8")
    assert host_findings(path) == {2}


def test_guard_covers_new_modules_and_rejects_stale_registrations(tmp_path: Path) -> None:
    """Report a new bypass and a moved owner while excluding test files."""
    directory = tmp_path / Path(ROLLING).parent
    directory.mkdir(parents=True)
    (directory / "growth.rs").write_text("let a = x.ln();", encoding="utf-8")
    (directory / "tests.rs").write_text("let a = x.ln();", encoding="utf-8")
    failures = findings(tmp_path)
    assert any("risk_metrics/growth.rs:1" in line for line in failures)
    assert not any("tests.rs" in line for line in failures)
    assert any("Missing protected source finstack-quant/core/src/math/growth.rs" in line for line in failures)
