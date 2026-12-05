"""The generated wire types say what the bindings accept: no less and no more.

`finstack_quant/_wire/` is generated from the Rust JSON schemas (`scripts/generate_python_wire_types.py`).
Two fixture modules hold inputs the bindings accept and inputs they reject. Each is type-checked with the
project's checker and then run against the bindings, so a wire type that drifts from the runtime in either
direction fails here.

The builder setters typed from the schemas are checked against real values as well: for every instrument that
has an `example()`, each field the example holds is type-checked under its setter's annotation and passed to
the setter. The setters are read from the stubs, so one typed later is covered without a change here.

Two more fixture modules hold whole calls, for a parameter that takes a typed object or its dict, or a date in
more than one form: calls the bindings accept in every form named, and calls they reject.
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
from finstack_quant.valuations import instruments
from finstack_quant.valuations.instruments import (
    Bond,
    CdsIndex,
    CdsIndexParams,
    CreditDefaultSwap,
    FxForward,
    FxOption,
    InterestRateSwap,
)

REPO = Path(__file__).resolve().parents[2]
STUBS = REPO / "finstack-quant-py" / "finstack_quant"
CASES = Path(__file__).parent / "wire_types"
ACCEPTED = CASES / "accepted_inputs.py"
REJECTED = CASES / "rejected_inputs.py"
ACCEPTED_CALLS = CASES / "accepted_calls.py"
REJECTED_CALLS = CASES / "rejected_calls.py"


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
    if name.startswith("CDS_CONVENTION_"):
        CreditDefaultSwap.from_convention("isda_na", 100.0, value)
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


def _setter_examples() -> list[tuple[str, str, str, list[tuple[str, str, str | None]], Any]]:
    """Each builder setter annotated with a wire type whose instrument example holds a value for its field.

    One entry is (builder, setter, annotation, [(module, name, asname), ...], value).
    """
    found = []
    for stub in sorted(STUBS.rglob("*.pyi")):
        if "_wire" in stub.parts:
            continue
        tree = ast.parse(stub.read_text(encoding="utf-8"))
        all_imports: dict[str, tuple[str, str, str | None]] = {}
        wire_locals: set[str] = set()
        for node in tree.body:
            if not isinstance(node, ast.ImportFrom) or not node.module:
                continue
            for alias in node.names:
                local_name = alias.asname or alias.name
                all_imports[local_name] = (node.module, alias.name, alias.asname)
                if node.module.startswith("finstack_quant._wire."):
                    wire_locals.add(local_name)
        for node in tree.body:
            if not (isinstance(node, ast.ClassDef) and node.name.endswith("Builder") and wire_locals):
                continue
            owner = getattr(instruments, node.name.removesuffix("Builder"), None)
            if owner is None or not hasattr(owner, "example"):
                continue
            fields = owner.example().to_dict()
            for method in node.body:
                if not isinstance(method, ast.FunctionDef) or len(method.args.args) != 2:
                    continue
                annotation = method.args.args[1].annotation
                value = fields.get(method.name)
                if annotation is None or value is None:
                    continue
                referenced = {part.id for part in ast.walk(annotation) if isinstance(part, ast.Name)}
                if referenced & wire_locals:
                    imports = [all_imports[name] for name in sorted(referenced) if name in all_imports]
                    found.append((node.name, method.name, ast.unparse(annotation), imports, value))
    return found


SETTER_EXAMPLES = _setter_examples()


def test_the_type_checker_accepts_every_example_field_under_its_setter(tmp_path: Path) -> None:
    """A setter annotation narrower than the field it sets fails here.

    Two of the examples hold the shapes the generator widens for: an optional `Tenor` given as its dict, and
    date-value pairs given as lists.
    """
    covered = {(builder, setter) for builder, setter, _, _, _ in SETTER_EXAMPLES}
    assert {("CallableRangeAccrualBuilder", "range_accrual"), ("LeveredRealEstateEquityBuilder", "asset")} <= covered
    imports: dict[str, set[tuple[str, str | None]]] = {}
    lines = []
    for builder, setter, annotation, names, value in SETTER_EXAMPLES:
        for module, orig_name, asname in names:
            imports.setdefault(module, set()).add((orig_name, asname))
        lines.append(f"{builder}_{setter}: {annotation} = {value!r}")
    header = ["from typing import TYPE_CHECKING", "", "if TYPE_CHECKING:"]
    for module in sorted(imports):
        specs = [
            f"{orig_name} as {asname}" if asname else orig_name
            for orig_name, asname in sorted(imports[module], key=lambda item: (item[0], item[1] or ""))
        ]
        header.append(f"    from {module} import {', '.join(specs)}")
    path = tmp_path / "setter_examples.py"
    path.write_text("\n".join([*header, "", *lines, ""]), encoding="utf-8")
    status, flagged = _diagnostic_lines(path)
    rejected = [lines[line - len(header) - 2].split(":", 1)[0] for line in flagged]
    assert (status, rejected) == (0, [])


@pytest.mark.parametrize(
    ("builder", "setter", "value"),
    [(builder, setter, value) for builder, setter, _, _, value in SETTER_EXAMPLES],
    ids=[f"{builder}.{setter}" for builder, setter, _, _, _ in SETTER_EXAMPLES],
)
def test_the_setter_accepts_its_example_field(builder: str, setter: str, value: Any) -> None:
    """Each example field is taken by the setter whose annotation it was checked under."""
    owner = getattr(instruments, builder.removesuffix("Builder"))
    getattr(owner.builder(), setter)(value)


def _calls(path: Path) -> list[tuple[str, int, int]]:
    """Each module-level ``call_*`` function: its name and the lines it spans."""
    tree = ast.parse(path.read_text(encoding="utf-8"))
    return [
        (node.name, node.lineno, node.end_lineno or node.lineno)
        for node in tree.body
        if isinstance(node, ast.FunctionDef) and node.name.startswith("call_")
    ]


def test_the_type_checker_accepts_every_accepted_call() -> None:
    """A parameter annotated narrower than the forms its binding takes fails here."""
    status, lines = _diagnostic_lines(ACCEPTED_CALLS)
    assert (status, lines) == (0, [])


@pytest.mark.parametrize("name", [name for name, _, _ in _calls(ACCEPTED_CALLS)])
def test_the_bindings_accept_every_accepted_call(name: str) -> None:
    """Each accepted call runs, in every form it names."""
    getattr(_load(ACCEPTED_CALLS), name)()


def test_the_type_checker_flags_every_rejected_call() -> None:
    """A parameter annotated wider than what its binding takes fails here."""
    status, lines = _diagnostic_lines(REJECTED_CALLS)
    assert status != 0
    calls = _calls(REJECTED_CALLS)
    unflagged = [name for name, first, last in calls if not any(first <= line <= last for line in lines)]
    assert unflagged == []
    stray = [line for line in lines if not any(first <= line <= last for _, first, last in calls)]
    assert stray == []


@pytest.mark.parametrize("name", [name for name, _, _ in _calls(REJECTED_CALLS)])
def test_the_bindings_reject_every_rejected_call(name: str) -> None:
    """Each rejected call raises the bindings' argument error."""
    with pytest.raises((TypeError, ValueError)):
        getattr(_load(REJECTED_CALLS), name)()
