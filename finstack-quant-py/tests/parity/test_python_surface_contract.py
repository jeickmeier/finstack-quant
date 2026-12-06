"""Check Python-only signatures and export lists against their owning surface."""

from __future__ import annotations

import ast
from collections.abc import Callable
import inspect
from pathlib import Path
import re

import pytest
from tests.stub_helpers import PACKAGE_DIR, iter_stub_files, parse_stub, read_stub_text

from finstack_quant import finstack_quant as native
from finstack_quant.core.market_data import MarketContext
from finstack_quant.models import lookback_option_price
from finstack_quant.models.factor.risk import evaluate_risk_budget
from finstack_quant.models.volatility import check_butterfly_grid, check_calendar_spread_grid, check_surface_grid
from finstack_quant.statements import CheckSuiteSpec, FinancialModelSpec, parse_and_compile, parse_formula
from finstack_quant.statements_analytics import DcfInputs, evaluate_dcf

PYTHON_ROOT = Path(__file__).parents[2]


def test_instrument_input_alias_matches_native_dispatch() -> None:
    """The native registry matches the typed Rust modules and the stub union."""
    instruments = PYTHON_ROOT / "src/bindings/valuations/instruments"
    source = (instruments / "registry.rs").read_text()
    dispatches = re.findall(r"(?ms)^with_typed_instruments! \{\n(.*?)^}", source)
    assert len(dispatches) == 1
    registered_modules = re.findall(r"(?m)^    (\w+) \{", dispatches[0])
    declared_modules = re.findall(r"(?m)^pub\(crate\) mod (\w+);", (instruments / "mod.rs").read_text())
    support_modules = {"listed", "macros", "pricing"}
    assert sorted(declared_modules) == sorted([*registered_modules, *support_modules])
    native_names = re.findall(r"\bPy(\w+)(?: => Py\w+)?[,;]", dispatches[0])
    tree = parse_stub(PACKAGE_DIR / "valuations/instruments/_instrument_input.pyi")
    alias = next(
        node
        for node in tree.body
        if isinstance(node, ast.AnnAssign)
        and isinstance(node.target, ast.Name)
        and node.target.id == "_InstrumentInput"
        and node.value is not None
    )
    assert alias.value is not None
    assert sorted(node.id for node in ast.walk(alias.value) if isinstance(node, ast.Name)) == sorted([
        *native_names,
        "InstrumentEnvelope",
    ])


def test_portfolio_and_statements_exports_include_registered_functions() -> None:
    """Both consumers can discover the registered functions through ``__all__``."""
    assert "brinson_linked" in native.portfolio.__all__
    statements = parse_stub(PACKAGE_DIR / "statements/__init__.pyi")
    exports = next(
        node.value
        for node in statements.body
        if isinstance(node, ast.Assign)
        and any(isinstance(target, ast.Name) and target.id == "__all__" for target in node.targets)
    )
    assert "merge_into_results" in ast.literal_eval(exports)


def test_stub_json_builders_are_static() -> None:
    """Reject stub declarations that imply a class argument for ``from_json``."""
    for path in iter_stub_files():
        if "from_json" not in read_stub_text(path):
            continue
        for node in ast.walk(parse_stub(path)):
            if isinstance(node, ast.FunctionDef) and node.name == "from_json":
                assert not any(
                    isinstance(decorator, ast.Name) and decorator.id == "classmethod"
                    for decorator in node.decorator_list
                ), f"{path}:{node.lineno} declares a classmethod loader"


@pytest.mark.parametrize(
    ("callable_", "parameter"),
    [
        (MarketContext.from_json, "json"),
        (CheckSuiteSpec.from_json, "json"),
        (FinancialModelSpec.from_json, "json"),
        (parse_formula, "formula"),
        (parse_and_compile, "formula"),
    ],
)
def test_signature_describes_keyword_input(callable_: Callable[..., object], parameter: str) -> None:
    """Public keyword inputs remain visible to ``inspect.signature``."""
    assert inspect.signature(callable_).parameters[parameter].kind == inspect.Parameter.POSITIONAL_OR_KEYWORD


@pytest.mark.parametrize(
    ("callable_", "parameter", "expected"),
    [
        (lookback_option_price, "strike_type", "fixed"),
        (evaluate_risk_budget, "utilization_threshold", 1.2),
        (check_butterfly_grid, "tolerance", 1e-10),
        (check_calendar_spread_grid, "tolerance", 1e-10),
        (check_surface_grid, "tolerance", 1e-10),
        (DcfInputs, "ufcf_node", "ufcf"),
        (evaluate_dcf, "market", None),
    ],
)
def test_signature_shows_the_runtime_default(
    callable_: Callable[..., object], parameter: str, expected: object
) -> None:
    """Document concrete defaults rather than placeholder ellipses."""
    assert inspect.signature(callable_).parameters[parameter].default == expected
