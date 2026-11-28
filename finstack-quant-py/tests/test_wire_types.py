"""The generated wire types say what the bindings accept: no less and no more.

`finstack_quant/_wire/` is generated from the Rust JSON schemas (`scripts/generate_python_wire_types.py`).
Two fixture modules hold inputs the bindings accept and inputs they reject. Each is type-checked with the
project's checker and then run against the bindings, so a wire type that drifts from the runtime in either
direction fails here.
"""

from __future__ import annotations

import ast
import importlib.util
from pathlib import Path
import re
import subprocess
import sys
from types import ModuleType
from typing import Any

import pytest

from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    Bond,
    CdsIndex,
    CdsIndexParams,
    FxForward,
    FxOption,
    InterestRateSwap,
)

REPO = Path(__file__).resolve().parents[2]
CASES = Path(__file__).parent / "wire_types"
ACCEPTED = CASES / "accepted_inputs.py"
REJECTED = CASES / "rejected_inputs.py"


def _load(path: Path) -> ModuleType:
    spec = importlib.util.spec_from_file_location(path.stem, path)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _cases(path: Path) -> list[tuple[str, int, int]]:
    """Each annotated module-level value: its name and the lines its statement spans."""
    tree = ast.parse(path.read_text(encoding="utf-8"))
    return [
        (node.target.id, node.lineno, node.end_lineno or node.lineno)
        for node in tree.body
        if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name)
    ]


def _diagnostic_lines(path: Path) -> tuple[int, list[int]]:
    """Run the type checker on one file; return its exit status and the line of each diagnostic in that file."""
    checker = Path(sys.executable).parent / "ty"
    done = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [str(checker), "check", "--extra-search-path", str(REPO / "finstack-quant-py"), str(path)],
        capture_output=True,
        text=True,
        check=False,
        cwd=REPO,
    )
    lines = [int(match) for match in re.findall(rf"--> [^\n]*{re.escape(path.name)}:(\d+):\d+", done.stdout)]
    return done.returncode, lines


def _use(name: str, value: Any) -> None:
    """Pass one fixture value to the binding that takes its type."""
    if name.startswith("SWAP_"):
        InterestRateSwap.from_conventions(value)
        return
    if name.startswith("BOND_FLOATING_"):
        Bond.floating(value)
        return
    if name.startswith("FX_FORWARD_"):
        FxForward.from_trade_date(value)
        return
    if name.startswith("FX_OPTION_"):
        FxOption.european(value)
        return
    if name.startswith("CDS_INDEX_"):
        CdsIndex.from_preset(CdsIndexParams.cdx_na_ig(42, 1, 100.0), value)
        return
    builder = (
        Bond
        .builder()
        .id("WIRE-TYPES")
        .notional(Money(1000, "USD"))
        .issue_date("2024-01-02")
        .maturity("2026-01-02")
        .discount_curve_id("USD-OIS")
        .quote_compounding("semi_annual")
    )
    if name.startswith("CASHFLOW_"):
        builder.cashflow_spec(value).build()
    else:
        cashflow = {
            "fixed": {
                "rate": "0.05",
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "following",
                "calendar_id": "weekends_only",
            }
        }
        builder.cashflow_spec(cashflow).instrument_pricing_overrides(value).build()


def test_the_type_checker_accepts_every_accepted_input() -> None:
    """A wire type that is narrower than the runtime fails here."""
    status, lines = _diagnostic_lines(ACCEPTED)
    assert (status, lines) == (0, [])


def test_the_type_checker_flags_every_rejected_input() -> None:
    """A wire type that is wider than the runtime fails here."""
    status, lines = _diagnostic_lines(REJECTED)
    assert status != 0
    cases = _cases(REJECTED)
    unflagged = [name for name, first, last in cases if not any(first <= line <= last for line in lines)]
    assert unflagged == []
    stray = [line for line in lines if not any(first <= line <= last for _, first, last in cases)]
    assert stray == []


@pytest.mark.parametrize("name", [name for name, _, _ in _cases(ACCEPTED)])
def test_the_bindings_accept_every_accepted_input(name: str) -> None:
    """Each accepted fixture value builds its instrument."""
    _use(name, getattr(_load(ACCEPTED), name))


@pytest.mark.parametrize("name", [name for name, _, _ in _cases(REJECTED)])
def test_the_bindings_reject_every_rejected_input(name: str) -> None:
    """Each rejected fixture value raises the bindings' validation error."""
    with pytest.raises(ValueError, match="invalid"):
        _use(name, getattr(_load(REJECTED), name))
