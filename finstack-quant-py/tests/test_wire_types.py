"""The generated wire types say what the bindings accept: no less and no more.

`finstack_quant/_wire/` is generated from the Rust JSON schemas (`scripts/codegen/generate_python_wire_types.py`).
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
from dataclasses import dataclass
import importlib.util
import json
from pathlib import Path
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
from tests.stub_helpers import iter_stub_files, parse_stub, read_stub_text

REPO = Path(__file__).resolve().parents[2]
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


@dataclass(frozen=True)
class _TyBatch:
    diagnostics: dict[Path, list[tuple[int, str]]]
    setter_path: Path
    setter_header_len: int
    setter_lines: list[str]

    def lines_for(self, path: Path) -> list[int]:
        return [line for line, _ in self.diagnostics.get(path.resolve(), [])]


def _render_setter_examples() -> tuple[int, list[str], str]:
    """Render the temporary module checking every instrument example field under its builder setter annotation."""
    imports: dict[str, set[tuple[str, str | None]]] = {}
    lines: list[str] = []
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
    source = "\n".join([*header, "", *lines, ""])
    return len(header), lines, source


@pytest.fixture(scope="module")
def ty_batch(tmp_path_factory: pytest.TempPathFactory) -> _TyBatch:
    """Run ``ty check`` once over all five wire-type target files and route diagnostics by resolved path."""
    header_len, setter_lines, setter_source = _render_setter_examples()
    setter_path = tmp_path_factory.mktemp("wire_types") / "setter_examples.py"
    setter_path.write_text(setter_source, encoding="utf-8")

    targets = (ACCEPTED, REJECTED, ACCEPTED_CALLS, REJECTED_CALLS, setter_path)
    by_path: dict[Path, list[tuple[int, str]]] = {target.resolve(): [] for target in targets}
    checker = Path(sys.executable).parent / "ty"
    done = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [
            str(checker),
            "check",
            "--output-format",
            "gitlab",
            "--extra-search-path",
            str(REPO / "finstack-quant-py"),
            *(str(target) for target in targets),
        ],
        capture_output=True,
        text=True,
        check=False,
        cwd=REPO,
    )
    if done.returncode not in (0, 1):
        pytest.fail(f"ty check failed with exit code {done.returncode}:\n{done.stdout}\n{done.stderr}")
    try:
        entries = json.loads(done.stdout)
    except json.JSONDecodeError as exc:
        pytest.fail(f"ty check produced invalid JSON ({exc}):\n{done.stdout}\n{done.stderr}")
    if not isinstance(entries, list):
        pytest.fail(f"ty check produced unexpected JSON payload: {entries!r}")

    unattributed: list[Any] = []
    for entry in entries:
        raw_location = entry.get("location") if isinstance(entry, dict) else None
        location = raw_location if isinstance(raw_location, dict) else {}
        raw_path = location.get("path", "")
        raw_positions = location.get("positions")
        positions = raw_positions if isinstance(raw_positions, dict) else {}
        raw_begin = positions.get("begin")
        begin = raw_begin if isinstance(raw_begin, dict) else {}
        line = begin.get("line")
        description = str(entry.get("description", "")) if isinstance(entry, dict) else repr(entry)
        if not isinstance(raw_path, str) or not raw_path or isinstance(line, bool) or not isinstance(line, int):
            unattributed.append(entry)
            continue
        candidate = Path(raw_path)
        resolved = (candidate if candidate.is_absolute() else REPO / candidate).resolve()
        if resolved in by_path:
            by_path[resolved].append((line, description))
        else:
            unattributed.append(entry)

    if unattributed:
        pytest.fail(f"ty check reported unattributed diagnostics: {unattributed}")
    if done.returncode != 0 and not any(by_path.values()):
        pytest.fail(f"ty check exited {done.returncode} with no attributed diagnostics:\n{done.stdout}\n{done.stderr}")
    return _TyBatch(
        diagnostics=by_path,
        setter_path=setter_path,
        setter_header_len=header_len,
        setter_lines=setter_lines,
    )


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


def test_the_type_checker_accepts_every_accepted_input(ty_batch: _TyBatch) -> None:
    """A wire type that is narrower than the runtime fails here."""
    assert ty_batch.diagnostics[ACCEPTED.resolve()] == []


def test_the_type_checker_flags_every_rejected_input(ty_batch: _TyBatch) -> None:
    """A wire type that is wider than the runtime fails here."""
    lines = ty_batch.lines_for(REJECTED)
    assert lines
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
    for stub in iter_stub_files():
        text = read_stub_text(stub)
        if "_wire" not in text or "Builder" not in text:
            continue
        tree = parse_stub(stub)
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


def test_the_type_checker_accepts_every_example_field_under_its_setter(ty_batch: _TyBatch) -> None:
    """A setter annotation narrower than the field it sets fails here.

    Two of the examples hold the shapes the generator widens for: an optional `Tenor` given as its dict, and
    date-value pairs given as lists.
    """
    covered = {(builder, setter) for builder, setter, _, _, _ in SETTER_EXAMPLES}
    assert {("CallableRangeAccrualBuilder", "range_accrual"), ("LeveredRealEstateEquityBuilder", "asset")} <= covered
    flagged = ty_batch.lines_for(ty_batch.setter_path)
    rejected = [
        ty_batch.setter_lines[idx].split(":", 1)[0]
        if 0 <= (idx := line - ty_batch.setter_header_len - 2) < len(ty_batch.setter_lines)
        else f"line {line}"
        for line in flagged
    ]
    assert rejected == []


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


def test_the_type_checker_accepts_every_accepted_call(ty_batch: _TyBatch) -> None:
    """A parameter annotated narrower than the forms its binding takes fails here."""
    assert ty_batch.diagnostics[ACCEPTED_CALLS.resolve()] == []


@pytest.mark.parametrize("name", [name for name, _, _ in _calls(ACCEPTED_CALLS)])
def test_the_bindings_accept_every_accepted_call(name: str) -> None:
    """Each accepted call runs, in every form it names."""
    getattr(_load(ACCEPTED_CALLS), name)()


def test_the_type_checker_flags_every_rejected_call(ty_batch: _TyBatch) -> None:
    """A parameter annotated wider than what its binding takes fails here."""
    lines = ty_batch.lines_for(REJECTED_CALLS)
    assert lines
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
