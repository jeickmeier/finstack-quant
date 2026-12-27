"""Keep platform elementary functions out of protected numerical paths.

This source guard complements the compiled native and wasm32 controls. It
checks production sources, including macro bodies and local helper functions.
The inventory is intentionally explicit so a moved owner fails the check.
"""

from __future__ import annotations

import ast
from pathlib import Path
import re
import sys

if __package__:
    from .rust_source import is_test_file, mask_non_code, production_lines
else:
    from rust_source import is_test_file, mask_non_code, production_lines

ROOT = Path(__file__).resolve().parents[2]

# Paths relative to each crate's src directory. Directory owners cover new
# modules too. Distinct pricing laws elsewhere remain under their own review.
OWNERS = {
    "analytics": (".",),
    "core": (
        "cashflow",
        "expr/eval_functions.rs",
        "market_data/term_structures/common/factor.rs",
        "math/compounding.rs",
        "math/elementary.rs",
        "math/growth.rs",
        "math/effective.rs",
        "math/linalg",
        "math/log_ratio.rs",
        "math/probability.rs",
        "math/scaled.rs",
        "math/distributions/incomplete_gamma.rs",
        "math/special_functions",
        "math/stats",
        "math/summation.rs",
    ),
    "attribution": ("metrics_based/shifts.rs",),
    "calibration": ("targets/inflation.rs",),
    "cashflows": ("builder/overnight.rs", "builder/emission/amortization.rs"),
    "econ": (
        "bayesian.rs",
        "causal/rd.rs",
        "cointegration.rs",
        "correlation.rs",
        "evaluation/events.rs",
        "factors/em.rs",
        "forecast/ardl.rs",
        "macro_econ/balance.rs",
        "macro_econ/structural.rs",
        "migration/evaluation.rs",
        "persistence/interval.rs",
        "persistence/statistics.rs",
        "regression/covariance.rs",
        "regression/inference.rs",
        "regression/logit.rs",
        "returns/predictive.rs",
        "risk/backtest.rs",
        "risk/replay.rs",
        "selection.rs",
        "series/arima.rs",
        "series/reversion.rs",
        "series/transform.rs",
        "series/var.rs",
        "structural_change/breaks.rs",
    ),
    "features": ("timeseries/advanced.rs", "timeseries/ops.rs"),
    "models": ("credit/lgd/workout.rs", "credit/pool/smm.rs", "credit/pool/default/intensity_process.rs"),
    "portfolio": ("allocation/engine.rs", "carino.rs"),
    "scenarios": ("adapters/statements.rs", "horizon.rs"),
    "statements": ("evaluator/formula_dispatch.rs", "forecast/fade.rs", "forecast/statistical.rs"),
    "statements-analytics": (
        "analysis/ecl/cecl.rs",
        "analysis/ecl/engine.rs",
        "analysis/valuation/corporate/dcf.rs",
    ),
    "valuations/core": ("metrics/returns.rs", "instruments/pricing/overnight/projection.rs"),
    "valuations/equity": ("dcf_equity/pricer.rs",),
    "valuations/fixed-income": (
        "bond/pricing/quote_conversions/annuity.rs",
        "bond/pricing/ytm_solver.rs",
        "inflation_linked_bond/metrics/register.rs",
        "loan_quotes.rs",
        "mbs_passthrough/pricer.rs",
    ),
    "valuations/rates": ("irs/pricer.rs", "inflation_swap/zero_coupon.rs"),
}

HOSTS = (
    "finstack-quant-py/src/bindings/analytics",
    "finstack-quant-wasm/src/api/analytics",
    "finstack-quant-py/finstack_quant/analytics",
    "finstack-quant-wasm/exports/analytics.js",
    "finstack-quant-wasm/exports/analytics",
)

# Exact power-of-two scaling and existing special functions have distinct contracts.
BACKEND = {
    "finstack-quant/core/src/math/elementary.rs": {
        "log1p",
        "log",
        "log10",
        "exp",
        "expm1",
        "hypot",
        "pow",
        "cbrt",
        "sinh",
        "tanh",
    },
    "finstack-quant/core/src/math/special_functions/normal.rs": {"erf", "erfc", "lgamma"},
    "finstack-quant/core/src/math/stats/numerics.rs": {"scalbn"},
    "finstack-quant/econ/src/cointegration.rs": {"frexp", "scalbn"},
}

METHODS = r"ln|ln_1p|log|log1p|log2|log10|exp|exp2|exp_m1|expm1|powf|powi|hypot|sin|cos|tan|sin_cos|asin|acos|atan|atan2|sinh|cosh|tanh|asinh|acosh|atanh|cbrt"
METHOD = re.compile(rf"\.\s*(?:r#)?(?P<name>{METHODS}|\$\w+)\s*\(")
RELAXED = re.compile(r"\b(?:f(?:add|sub|mul|div|rem)_(?:fast|algebraic)|f(?:32x4|64x2)_relaxed_\w+)\b")
HOST_RUST = re.compile(r"\bMath\b|\b(?:f32|f64)\s*::\s*(?:sqrt|mul_add)\b|\.\s*(?:sqrt|mul_add)\s*\(")
LIBM = re.compile(r"\blibm\b(?:\s*::\s*(\w+))?")
ALIAS = re.compile(r"\b(?:(\w+)\s+as\s+(\w+)|type\s+(\w+)\s*=\s*(?:\w+\s*::\s*)*(\w+))\b")
HOST_MATH = {"log", "log1p", "log10", "log2", "exp", "expm1", "exp2", "sqrt", "hypot", "pow", "power", "fma"}


def rust_findings(path: Path, relative: str) -> set[int]:
    """Return original line numbers even for split calls and disabled test modules."""
    production = dict(production_lines(path))
    code = mask_non_code("".join(production.values()))
    numbers = list(production)
    lines = {numbers[code.count("\n", 0, match.start())] for match in RELAXED.finditer(code)}
    host = relative.startswith(("finstack-quant-py/", "finstack-quant-wasm/"))
    if host:
        for match in HOST_RUST.finditer(code):
            lines.add(numbers[code.count("\n", 0, match.start())])
    for match in LIBM.finditer(code):
        # Ban reimports (including use libm::{...} and use libm as ...).
        if match[1] not in BACKEND.get(relative, set()):
            lines.add(numbers[code.count("\n", 0, match.start())])
    for match in METHOD.finditer(code):
        # Binding macros delegate to the wrapped Performance object.
        if host and match["name"].startswith("$") and code[: match.start()].endswith("self.inner"):
            continue
        lines.add(numbers[code.count("\n", 0, match.start())])

    # Reject function items too, e.g. iter.map(f64::exp), including aliases,
    # qualified trait calls, and <f64>::ln rather than just method calls.
    types = {"f64", "f32", "Float", "FloatCore", "Real", "Math", "Pow"}
    aliases = ALIAS.findall(code)
    while True:
        new = {b or c for a, b, c, d in aliases if (a or d) in types} - types
        if not new:
            break
        types.update(new)
    owners = "|".join(sorted(types))
    qualified = rf"\b(?:{owners})\b\s*>?\s*::\s*(?:r#)?(?:{METHODS}|pow|\$\w+)\b"
    for match in re.finditer(qualified, code):
        lines.add(numbers[code.count("\n", 0, match.start())])
    return lines


def host_findings(path: Path) -> set[int]:
    """Forbid local host transforms, including aliasing and exponentiation."""
    source = path.read_text(encoding="utf-8")
    if path.suffix == ".py":
        lines = set()
        for node in ast.walk(ast.parse(source)):
            if (
                (isinstance(node, ast.Attribute) and node.attr in HOST_MATH)
                or (isinstance(node, ast.Name) and node.id == "pow")
                or (isinstance(node, (ast.AugAssign, ast.BinOp)) and isinstance(node.op, ast.Pow))
                or (
                    isinstance(node, ast.ImportFrom)
                    and any(name.name in HOST_MATH or name.name == "*" for name in node.names)
                )
            ):
                lines.add(node.lineno)
        return lines
    # Reject Math itself to include destructuring, references, and computed
    # members. Mask quoted text and comments, including executable doc examples.
    tokens = re.compile(
        r"""//[^\n]*|/\*[\s\S]*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|(?P<math>\bMath\b|\*\*)"""
    )
    return {source.count("\n", 0, item.start()) + 1 for item in tokens.finditer(source) if item["math"]}


def findings(root: Path) -> list[str]:
    """Check all selected production paths. Stale registrations are errors."""
    paths = [root / "finstack-quant" / owner / "src" / unit for owner, units in OWNERS.items() for unit in units]
    paths.extend(root / host for host in HOSTS)
    errors = []
    for owner in paths:
        if not owner.exists():
            errors.append(f"Missing protected source {owner.relative_to(root)}")
            continue
        for path in sorted(owner.rglob("*")) if owner.is_dir() else [owner]:
            if (
                path.suffix not in {".rs", ".js", ".mjs", ".py"}
                or is_test_file(path)
                or "tests" in path.relative_to(owner).parts
            ):
                continue
            relative = path.relative_to(root).as_posix()
            lines = rust_findings(path, relative) if path.suffix == ".rs" else host_findings(path)
            errors.extend(f"{relative}:{line} use Core math::elementary" for line in sorted(lines))
    return errors


if __name__ == "__main__":
    issues = findings(ROOT)
    for issue in issues:
        print(issue, file=sys.stderr)
    sys.exit(int(bool(issues)))
