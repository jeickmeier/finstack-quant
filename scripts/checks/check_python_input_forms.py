"""Keep the input forms of the Python API to one per value, and say what each dict holds.

In the Python API a ``str`` argument is a value: a label, a code, a date, an id.
It is never a JSON document. JSON text enters through a named loader
(``T.from_json``) or ``json.loads``, and the text of a
result comes from ``to_json()``. A ``dict`` argument is the serde form of a
Rust type, and its annotation names that type.

This check reads the ``.pyi`` stubs under ``finstack-quant-py/finstack_quant``
and applies four rules.

Input. A parameter whose annotation holds ``str`` in the same union as a class
the package defines offers two ways to pass one value, so it fails.
Module-level type aliases are expanded first. Classes for which a string is a
label are listed in ``LABEL_CLASSES``.

Output. A public function or member named ``*_json`` (other than ``to_json``
and ``from_json``) is a text twin of a typed form, so it fails unless it is
listed in ``JSON_NAMED``.

Dict shape. A public parameter annotated only as a dict of unnamed shape
(``dict[str, Any]``, ``dict[str, object]``, ``Mapping[str, Any]``, with or
without ``None``) fails unless it is listed in ``UNTYPED_DICTS``. The types to
name are generated from the Rust JSON schemas into
``finstack_quant/_wire/<crate>.pyi`` (``scripts/codegen/generate_python_wire_types.py``).

Hand-written shapes. A ``TypedDict`` written by hand in a stub fails unless it
is listed in ``HAND_WRITTEN_TYPED_DICTS``: a dict a parameter takes has a
generated type, so a hand-written one needs its reason.

Every exempt entry carries its reason, and an entry that no longer matches
anything is also an error, so the lists cannot go stale.

The check sees names and annotations only, and it does not judge
``dict | str``, where the string is a label for some parameters.
``finstack-quant-py/tests/test_json_text_inputs.py`` proves the runtime
behaviour.
"""

from __future__ import annotations

import argparse
import ast
from collections import deque
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[2]
STUB_ROOT = REPO_ROOT / "finstack-quant-py" / "finstack_quant"

_VARIANT = "a variant name"

# Classes whose string form is a label or a number in text, not a document.
LABEL_CLASSES: dict[str, str] = {
    "Bps": "a basis-point amount in text",
    "BusinessDayConvention": _VARIANT,
    "CFKind": _VARIANT,
    "CollateralAssetClass": _VARIANT,
    "Compounding": _VARIANT,
    "CreditRating": "a rating label such as 'BBB+'",
    "CrossSectionalOp": _VARIANT,
    "Currency": "an ISO 4217 code",
    "CurveKind": _VARIANT,
    "DayCount": "a day-count name such as 'act_365f'",
    "FeeAccrualBasis": _VARIANT,
    "FeeBase": "the label of a fee base without parameters",
    "FloatingLegCompounding": _VARIANT,
    "FxConversionPolicy": _VARIANT,
    "GridMode": _VARIANT,
    "HolidayCalendar": "a calendar code such as 'nyse'",
    "LeaseGrowthConvention": _VARIANT,
    "Money": "a decimal amount in text",
    "NodeType": _VARIANT,
    "OvernightIndexConstraintApplication": _VARIANT,
    "PairwiseOp": _VARIANT,
    "Rate": "a decimal rate in text",
    "RiskMeasure": "one of the two measures without parameters",
    "RollRule": _VARIANT,
    "RoundingMode": _VARIANT,
    "Stage": _VARIANT,
    "StubKind": _VARIANT,
    "Tenor": "a tenor such as '3M'",
    "TenorMatchMode": _VARIANT,
    "TenorUnit": _VARIANT,
    "TimeRollMode": _VARIANT,
    "TimeSeriesOp": _VARIANT,
}

_VALIDATES = "validates JSON text; the text is its subject"

# Public functions and members named `*_json`: (stub path under the package, qualified name).
JSON_NAMED: dict[tuple[str, str], str] = {
    ("scenarios/_templates.pyi", "validate_scenario_spec_json"): _VALIDATES,
    ("valuations/instruments/_json_validation.pyi", "validate_instrument_json"): _VALIDATES,
}

# The two names that carry JSON text for every type.
_JSON_FORM_NAMES = frozenset({"to_json", "from_json"})

_INSTRUMENTS = "valuations/instruments"
# Public parameters annotated as a dict of unnamed shape: (stub path under the package, qualified name, parameter).
UNTYPED_DICTS: dict[tuple[str, str, str], str] = {
    ("statements/_types/model.pyi", "NodeSpec.__init__", "meta"): (
        "free-form metadata: any JSON object is stored as given"
    ),
    (f"{_INSTRUMENTS}/_json_validation.pyi", "instrument_envelope_from_spec", "spec"): (
        "the bare spec of the instrument named by `type_tag`: its shape differs by instrument"
    ),
}

_RETURNED = (
    "the shape of a returned dict: a generated wire type is an input type (a key may hold a host object), "
    "and a returned dict never holds one"
)
_RETURNED_TOO = (
    "also the shape a getter returns: a returned dict never holds a host object, so the generated input type "
    "does not describe it"
)
_STEP_PARAMS = "calibration/_step_params.pyi"
_XVA = "margin/_xva.pyi"
_EXPOSURE_KWARGS = (
    "the keyword arguments of `ExposureProfile(...)`, spelt for `Unpack`, which takes a TypedDict class "
    "and not the generated alias"
)
_EXPOSURE_FACTOR = (
    "narrower than the generated `ExposureFactor`, as the runtime is: the exposure engine takes two of the "
    "five `curve_kind` labels"
)

_ECON_MATRIX = (
    "Python accepts labelled DataFrames and nested rows for these VAR inputs. The generated Rust wire "
    "types require flat JSON arrays and are also used where the Python matrix conversion does not apply."
)

# TypedDicts written by hand in a stub: (stub path under the package, class name).
HAND_WRITTEN_TYPED_DICTS: dict[tuple[str, str], str] = {
    ("calibration/_report.pyi", "_DependencyGraph"): _RETURNED,
    ("calibration/_report.pyi", "_DependencyNode"): _RETURNED,
    (_STEP_PARAMS, "_BaseCorrelationParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_CapFloorHullWhiteStepParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_DiscountCurveParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_ForwardCurveParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_HazardCurveParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_HullWhiteStepParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_InflationCurveParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_ParametricCurveParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_StudentTParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_SviSurfaceParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_SwaptionVolParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_VolSurfaceParamsFields"): _RETURNED,
    (_STEP_PARAMS, "_XccyBasisParamsFields"): _RETURNED,
    ("core/math/stats.pyi", "_OhlcParams"): (
        "Borrowed OHLC slices have no persisted wire type. The Python request accepts strided NumPy "
        "arrays and pandas or Polars series alongside sequences for each price leg."
    ),
    ("econ/_dynamics.pyi", "_BvarRows"): _ECON_MATRIX,
    ("econ/_time_series.pyi", "_EstimatedRows"): _ECON_MATRIX,
    ("econ/_time_series.pyi", "_EstimatedSource"): _ECON_MATRIX,
    ("econ/_time_series.pyi", "_ShockRows"): _ECON_MATRIX,
    ("econ/_time_series.pyi", "_VarAnalysisRows"): _ECON_MATRIX,
    ("margin/_regulatory/frtb.pyi", "_DrcPositionFields"): _RETURNED,
    (_XVA, "_ExposureDiagnosticsFields"): _EXPOSURE_KWARGS,
    (_XVA, "_ExposureProfileFields"): _EXPOSURE_KWARGS,
    (_XVA, "_MvaInterval"): _RETURNED,
    (_XVA, "_MvaPoint"): _RETURNED,
    ("models/volatility/_volatility_arbitrage.pyi", "_ArbitrageViolation"): _RETURNED,
    ("models/volatility/_volatility_arbitrage.pyi", "_ViolationLocation"): _RETURNED,
    ("portfolio/_exposure.pyi", "_EquityExposureFactor"): _EXPOSURE_FACTOR,
    ("portfolio/_exposure.pyi", "_FxExposureFactor"): _EXPOSURE_FACTOR,
    ("portfolio/_exposure.pyi", "_RateExposureFactor"): _EXPOSURE_FACTOR,
    ("portfolio/_margin.pyi", "_FrtbUnmappedPosition"): _RETURNED,
    ("statements_analytics/_credit_context.pyi", "_ReferenceValue"): (
        "narrower than the generated `CreditReferenceValue`, as the runtime is: the credit context takes two of "
        "the six `measure` labels"
    ),
    (f"{_INSTRUMENTS}/_bond_breakeven.pyi", "BondBreakevenConfig"): (
        "narrower than the generated `BreakevenConfig`, as the runtime is: the bond ladder takes three of the five "
        "`target` labels; it is also the shape `config` returns"
    ),
    (f"{_INSTRUMENTS}/_bond_future.pyi", "DeliverableBond"): _RETURNED_TOO,
    (f"{_INSTRUMENTS}/_listed.pyi", "FutureOptionFields"): _RETURNED,
}

_MAPPING_NAMES = frozenset({"dict", "Dict", "Mapping", "MutableMapping"})
_UNNAMED_VALUES = frozenset({"Any", "object"})


@dataclass(frozen=True)
class Finding:
    """One parameter that takes a typed object or the same object as text."""

    path: Path
    line: int
    owner: str
    parameter: str
    classes: tuple[str, ...]

    def format(self, root: Path) -> str:
        """Render the finding in compiler-style form.

        Parameters
        ----------
        root : Path
            Directory the reported path is shown relative to.

        Returns:
        -------
        str
            ``path:line: message`` for one finding.
        """
        try:
            shown = self.path.relative_to(root)
        except ValueError:
            shown = self.path
        named = ", ".join(self.classes[:3]) + (", ..." if len(self.classes) > 3 else "")
        return (
            f"{shown}:{self.line}: {self.owner}({self.parameter}) takes `str` beside {named}; "
            "a str is a value, so drop `str` and load JSON text with the class's loader or `json.loads`"
        )


def _name(node: ast.expr) -> str | None:
    """Return the last name of ``Name`` or ``module.Name``, else ``None``."""
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.Attribute):
        return node.attr
    return None


def type_aliases(tree: ast.Module) -> dict[str, ast.expr]:
    """Collect the module-level type aliases of one stub.

    Parameters
    ----------
    tree : ast.Module
        Parsed stub module.

    Returns:
    -------
    dict[str, ast.expr]
        Alias name to the annotation it stands for (``X = A | B``,
        ``X: TypeAlias = A | B`` and ``type X = A | B``).
    """
    aliases: dict[str, ast.expr] = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            aliases[node.targets[0].id] = node.value
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.value is not None:
            aliases[node.target.id] = node.value
        elif isinstance(node, ast.TypeAlias):
            aliases[node.name.id] = node.value
    return aliases


def _union_members(annotation: ast.expr, aliases: dict[str, ast.expr], seen: frozenset[str]) -> list[ast.expr] | None:
    """Return the members of ``annotation`` if it is a union, expanding aliases; else ``None``."""
    if isinstance(annotation, ast.BinOp) and isinstance(annotation.op, ast.BitOr):
        sides = [annotation.left, annotation.right]
    elif isinstance(annotation, ast.Subscript) and _name(annotation.value) in {"Union", "Optional"}:
        sides = list(annotation.slice.elts) if isinstance(annotation.slice, ast.Tuple) else [annotation.slice]
    else:
        return None
    members: list[ast.expr] = []
    for side in sides:
        members.extend(_flatten(side, aliases, seen))
    return members


def _flatten(node: ast.expr, aliases: dict[str, ast.expr], seen: frozenset[str]) -> list[ast.expr]:
    """Return ``node`` as union members: itself, or the members it stands for."""
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        try:
            node = ast.parse(node.value, mode="eval").body
        except SyntaxError:
            return [node]
    name = _name(node)
    if name in aliases and name not in seen:
        return _flatten(aliases[name], aliases, seen | {name})
    nested = _union_members(node, aliases, seen)
    return [node] if nested is None else nested


def _union_levels(annotation: ast.expr, aliases: dict[str, ast.expr]) -> Iterator[list[ast.expr]]:
    """Yield the members of every union inside an annotation, one list per union."""
    members = _flatten(annotation, aliases, frozenset())
    if len(members) > 1:
        yield members
    for member in members:
        if isinstance(member, ast.Subscript):
            elements = member.slice.elts if isinstance(member.slice, ast.Tuple) else [member.slice]
            for element in elements:
                yield from _union_levels(element, aliases)


def _iter_statements(tree: ast.Module) -> Iterator[ast.stmt]:
    """Yield every statement in ``tree`` in the same BFS order as ``ast.walk``."""
    queue: deque[ast.stmt | ast.ExceptHandler | ast.match_case] = deque(tree.body)
    while queue:
        node = queue.popleft()
        if isinstance(node, (ast.ExceptHandler, ast.match_case)):
            queue.extend(node.body)
            continue
        yield node
        if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef, ast.With, ast.AsyncWith)):
            queue.extend(node.body)
        elif isinstance(node, (ast.For, ast.AsyncFor, ast.While, ast.If)):
            queue.extend(node.body)
            queue.extend(node.orelse)
        elif isinstance(node, (ast.Try, ast.TryStar)):
            queue.extend(node.body)
            queue.extend(node.handlers)
            queue.extend(node.orelse)
            queue.extend(node.finalbody)
        elif isinstance(node, ast.Match):
            queue.extend(node.cases)


def package_classes(trees: dict[Path, ast.Module]) -> set[str]:
    """Collect the names of the classes the stubs define.

    Parameters
    ----------
    trees : dict[Path, ast.Module]
        Parsed stub modules keyed by their path.

    Returns:
    -------
    set[str]
        Name of every class defined anywhere in the stubs.
    """
    return {node.name for tree in trees.values() for node in _iter_statements(tree) if isinstance(node, ast.ClassDef)}


def _parameters(function: ast.FunctionDef) -> Iterator[ast.arg]:
    arguments = function.args
    yield from arguments.posonlyargs
    yield from arguments.args
    yield from arguments.kwonlyargs
    if arguments.vararg is not None:
        yield arguments.vararg
    if arguments.kwarg is not None:
        yield arguments.kwarg


def _functions(body: Sequence[ast.stmt], owner: tuple[str, ...]) -> Iterator[tuple[str, ast.FunctionDef]]:
    for node in body:
        if isinstance(node, ast.ClassDef):
            yield from _functions(node.body, (*owner, node.name))
        elif isinstance(node, ast.FunctionDef):
            yield ".".join((*owner, node.name)), node


def _declared_names(body: Sequence[ast.stmt], owner: tuple[str, ...]) -> Iterator[tuple[str, int]]:
    """Yield ``(qualified name, line)`` for each function and annotated attribute, classes included."""
    for node in body:
        if isinstance(node, ast.ClassDef):
            yield from _declared_names(node.body, (*owner, node.name))
        elif isinstance(node, ast.FunctionDef):
            yield ".".join((*owner, node.name)), node.lineno
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
            yield ".".join((*owner, node.target.id)), node.lineno


def find_typed_or_text(
    trees: dict[Path, ast.Module],
    classes: set[str],
    *,
    aliases_by_path: dict[Path, dict[str, ast.expr]] | None = None,
) -> list[Finding]:
    """List every parameter annotated with ``str`` beside a package class.

    Parameters
    ----------
    trees : dict[Path, ast.Module]
        Parsed stub modules keyed by their path.
    classes : set[str]
        Names of the classes the package defines.
    aliases_by_path : dict[Path, dict[str, ast.expr]] or None
        Optional precomputed module-level type aliases per stub path.

    Returns:
    -------
    list[Finding]
        One finding per parameter, before any exemption is applied.
    """
    per_file = (
        {path: type_aliases(tree) for path, tree in trees.items()} if aliases_by_path is None else aliases_by_path
    )
    shared: dict[str, ast.expr] = {}
    for local_aliases in per_file.values():
        shared.update(local_aliases)
    findings: list[Finding] = []
    for path, tree in trees.items():
        local_aliases = per_file[path]
        aliases = {**shared, **local_aliases} if local_aliases else shared
        for owner, function in _functions(tree.body, ()):
            for parameter in _parameters(function):
                if parameter.annotation is None:
                    continue
                beside: set[str] = set()
                for members in _union_levels(parameter.annotation, aliases):
                    names = {_name(member) for member in members}
                    if "str" in names:
                        beside.update(name for name in names if name in classes)
                if beside:
                    findings.append(Finding(path, parameter.lineno, owner, parameter.arg, tuple(sorted(beside))))
    return findings


def find_json_named(trees: dict[Path, ast.Module]) -> list[tuple[Path, int, str]]:
    """List every public function or member whose name ends in ``_json``.

    Parameters
    ----------
    trees : dict[Path, ast.Module]
        Parsed stub modules keyed by their path.

    Returns:
    -------
    list[tuple[Path, int, str]]
        ``(path, line, qualified name)`` for each function, method, property
        and annotated attribute, before any exemption is applied.
        ``to_json``, ``from_json``, names with a leading underscore and
        members of a class with a leading underscore are not listed.
    """
    named: list[tuple[Path, int, str]] = []
    for path, tree in trees.items():
        for owner, line in _declared_names(tree.body, ()):
            parts = owner.split(".")
            if parts[-1] in _JSON_FORM_NAMES or not parts[-1].endswith("_json"):
                continue
            if any(part.startswith("_") for part in parts):
                continue
            named.append((path, line, owner))
    return named


def _is_public(owner: str) -> bool:
    """Whether a qualified name is public: no private part, a dunder method aside."""
    return not any(part.startswith("_") and not part.startswith("__") for part in owner.split("."))


def _is_unnamed_dict(node: ast.expr) -> bool:
    """Whether ``node`` is ``dict[str, Any]`` or one of its spellings."""
    if not (isinstance(node, ast.Subscript) and _name(node.value) in _MAPPING_NAMES):
        return False
    if not (isinstance(node.slice, ast.Tuple) and len(node.slice.elts) == 2):
        return False
    key, value = node.slice.elts
    return _name(key) == "str" and _name(value) in _UNNAMED_VALUES


def find_untyped_dicts(
    trees: dict[Path, ast.Module],
    *,
    aliases_by_path: dict[Path, dict[str, ast.expr]] | None = None,
) -> list[tuple[Path, int, str, str]]:
    """List every public parameter annotated only as a dict of unnamed shape.

    Parameters
    ----------
    trees : dict[Path, ast.Module]
        Parsed stub modules keyed by their path.
    aliases_by_path : dict[Path, dict[str, ast.expr]] or None
        Optional precomputed module-level type aliases per stub path.

    Returns:
    -------
    list[tuple[Path, int, str, str]]
        ``(path, line, qualified name, parameter)`` for each parameter whose
        annotation, with module-level aliases expanded and ``None`` set aside,
        is ``dict[str, Any]``, ``dict[str, object]`` or the ``Mapping``
        spelling of either. A dict beside another type is not listed.
    """
    found: list[tuple[Path, int, str, str]] = []
    for path, tree in trees.items():
        aliases = type_aliases(tree) if aliases_by_path is None else aliases_by_path[path]
        for owner, function in _functions(tree.body, ()):
            if not _is_public(owner):
                continue
            for parameter in _parameters(function):
                if parameter.annotation is None:
                    continue
                members = [
                    member
                    for member in _flatten(parameter.annotation, aliases, frozenset())
                    if not (isinstance(member, ast.Constant) and member.value is None)
                ]
                if len(members) == 1 and _is_unnamed_dict(members[0]):
                    found.append((path, parameter.lineno, owner, parameter.arg))
    return found


def find_typed_dicts(trees: dict[Path, ast.Module]) -> list[tuple[Path, int, str]]:
    """List every ``TypedDict`` a stub declares.

    Parameters
    ----------
    trees : dict[Path, ast.Module]
        Parsed stub modules keyed by their path.

    Returns:
    -------
    list[tuple[Path, int, str]]
        ``(path, line, class name)`` for each class with ``TypedDict`` among
        its bases, each class that extends one declared earlier in the same
        stub, and each ``Name = TypedDict("Name", ...)`` assignment.
    """
    found: list[tuple[Path, int, str]] = []
    for path, tree in trees.items():
        declared = {"TypedDict"}
        for node in _iter_statements(tree):
            if isinstance(node, ast.ClassDef) and any(_name(base) in declared for base in node.bases):
                declared.add(node.name)
                found.append((path, node.lineno, node.name))
            elif (
                isinstance(node, ast.Assign)
                and len(node.targets) == 1
                and isinstance(node.targets[0], ast.Name)
                and isinstance(node.value, ast.Call)
                and _name(node.value.func) == "TypedDict"
            ):
                found.append((path, node.lineno, node.targets[0].id))
    return found


def _collect_stub_paths(stub_root: Path) -> list[Path]:
    return [path for path in sorted(stub_root.rglob("*.pyi")) if "_wire" not in path.relative_to(stub_root).parts]


def _check_paths(stub_root: Path, paths: Sequence[Path]) -> list[str]:
    # The generated wire types (scripts/codegen/generate_python_wire_types.py) are type shapes with the
    # names of Rust types, not parameters of the public API; they are not inputs to this check.
    trees = {path: ast.parse(path.read_text(encoding="utf-8")) for path in paths}
    per_file_aliases = {path: type_aliases(tree) for path, tree in trees.items()}
    used_labels: set[str] = set()
    diagnostics: list[str] = []
    for finding in find_typed_or_text(trees, package_classes(trees), aliases_by_path=per_file_aliases):
        used_labels.update(name for name in finding.classes if name in LABEL_CLASSES)
        documents = tuple(name for name in finding.classes if name not in LABEL_CLASSES)
        if documents:
            diagnostics.append(
                Finding(finding.path, finding.line, finding.owner, finding.parameter, documents).format(
                    stub_root.parent.parent
                )
            )
    used_named: set[tuple[str, str]] = set()
    for path, line, owner in find_json_named(trees):
        key = (path.relative_to(stub_root).as_posix(), owner)
        if key in JSON_NAMED:
            used_named.add(key)
            continue
        try:
            shown = path.relative_to(stub_root.parent.parent)
        except ValueError:
            shown = path
        diagnostics.append(
            f"{shown}:{line}: {owner} is named `*_json`; return the typed value and let callers take "
            "text from `to_json()`, or list it in JSON_NAMED with its reason"
        )
    shown_root = stub_root.parent.parent
    used_untyped: set[tuple[str, str, str]] = set()
    for path, line, owner, parameter in find_untyped_dicts(trees, aliases_by_path=per_file_aliases):
        key = (path.relative_to(stub_root).as_posix(), owner, parameter)
        if key in UNTYPED_DICTS:
            used_untyped.add(key)
            continue
        shown = path.relative_to(shown_root) if path.is_relative_to(shown_root) else path
        diagnostics.append(
            f"{shown}:{line}: {owner}({parameter}) is a dict of unnamed shape; annotate it with the wire type "
            "of the Rust type it is read into (finstack_quant/_wire), or list it in UNTYPED_DICTS with its reason"
        )
    used_typed_dicts: set[tuple[str, str]] = set()
    for path, line, name in find_typed_dicts(trees):
        key = (path.relative_to(stub_root).as_posix(), name)
        if key in HAND_WRITTEN_TYPED_DICTS:
            used_typed_dicts.add(key)
            continue
        shown = path.relative_to(shown_root) if path.is_relative_to(shown_root) else path
        diagnostics.append(
            f"{shown}:{line}: {name} is a hand-written TypedDict; use the generated wire type of the Rust type "
            "(finstack_quant/_wire), or list it in HAND_WRITTEN_TYPED_DICTS with its reason"
        )
    diagnostics.extend(
        f"LABEL_CLASSES entry {name!r} matches no parameter; remove it"
        for name in sorted(set(LABEL_CLASSES) - used_labels)
    )
    diagnostics.extend(
        f"JSON_NAMED entry {key!r} matches no function; remove it" for key in sorted(set(JSON_NAMED) - used_named)
    )
    diagnostics.extend(
        f"UNTYPED_DICTS entry {key!r} matches no parameter; remove it"
        for key in sorted(set(UNTYPED_DICTS) - used_untyped)
    )
    diagnostics.extend(
        f"HAND_WRITTEN_TYPED_DICTS entry {key!r} matches no TypedDict; remove it"
        for key in sorted(set(HAND_WRITTEN_TYPED_DICTS) - used_typed_dicts)
    )
    return diagnostics


def check(stub_root: Path) -> list[str]:
    """Check every stub under ``stub_root`` and return the diagnostics.

    Parameters
    ----------
    stub_root : Path
        Package directory whose ``.pyi`` files are read.

    Returns:
    -------
    list[str]
        One line per violation or stale exemption; empty when the tree is clean.
    """
    return _check_paths(stub_root, _collect_stub_paths(stub_root))


def main(argv: Sequence[str] | None = None) -> int:
    """Run the check from the command line.

    Parameters
    ----------
    argv : Sequence[str] or None
        Command-line arguments without the program name; ``None`` reads ``sys.argv``.

    Returns:
    -------
    int
        ``0`` when the stubs are clean, ``1`` otherwise.
    """
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--stub-root", type=Path, default=STUB_ROOT, help="package directory holding the .pyi stubs")
    arguments = parser.parse_args(argv)
    paths = _collect_stub_paths(arguments.stub_root)
    diagnostics = _check_paths(arguments.stub_root, paths)
    for line in diagnostics:
        print(line, file=sys.stderr)
    if diagnostics:
        print(f"Python input forms: {len(diagnostics)} problem(s)", file=sys.stderr)
        return 1
    print(f"Python input forms: clean ({len(paths)} stub files)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
