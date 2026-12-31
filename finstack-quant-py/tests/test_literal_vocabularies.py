"""Every ``Literal`` vocabulary in the stubs is the runtime's vocabulary.

A parameter annotated ``Literal["a", "b"]`` promises that those labels are accepted and that no other bare
label is. This test reads every such parameter from the stubs and asks the runtime. The call is the function's
own documented example with the label under test put in place of the documented argument; a builder setter no
example calls is reached through ``Owner.builder().setter(label)``. For each parameter:

- a label the runtime does not know is refused with an error that names it;
- every listed label gets past that refusal;
- every further label the refusal offers is not accepted bare. Those are the variants that carry data
  (``shifted_lognormal`` takes its shift), which the stub writes as a dict beside the ``Literal``.

A listed label may still fail for a reason of its own (``pricing="constituents"`` without constituents); only
the unknown-label refusal counts against it. Where the refusal offers no list (``Unknown position: x``), a
label missing from the stub cannot be seen from here; a wrong label still is.

A parameter with no documented example requires an explicit call in ``CALLS``.
Every listed vocabulary must exercise its runtime entry point.
"""

from __future__ import annotations

import ast
from collections.abc import Callable
import contextlib
import copy
import doctest
import importlib
import io
from pathlib import PurePosixPath
import re
from typing import Any

import pytest

from finstack_quant.covenants import Covenant, CovenantType
from finstack_quant.statements import Evaluator, ModelBuilder, StatementResult
from tests.stub_helpers import PACKAGE_DIR as STUBS, iter_stub_files, parse_stub, read_stub_text

PROBE = "__probe__"


def _statement_result() -> StatementResult:
    builder = ModelBuilder("demo")
    builder.periods("2025Q1..Q1")
    builder.value("revenue", [("2025Q1", 100.0)])
    return Evaluator().evaluate(builder.build())


_EVALUATOR = "statements/_evaluator.pyi"

# A call for each parameter no documented example reaches: (stub path under the package, owner, parameter).
CALLS: dict[tuple[str, str, str], Callable[[Any], object]] = {
    (_EVALUATOR, "StatementResult.to_arrow", "orient"): lambda label: _statement_result().to_arrow(orient=label),
    (_EVALUATOR, "StatementResult.to_pandas", "orient"): lambda label: _statement_result().to_pandas(orient=label),
    (_EVALUATOR, "StatementResult.to_polars", "orient"): lambda label: _statement_result().to_polars(orient=label),
    (_EVALUATOR, "StatementResult.to_pyarrow", "orient"): lambda label: _statement_result().to_pyarrow(orient=label),
    ("covenants/_spec.pyi", "Covenant.with_indeterminate_policy", "policy"): lambda label: Covenant(
        CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, None
    ).with_indeterminate_policy(label),
    ("valuations/instruments/_term_loan.pyi", "TermLoan.prepayment_price", "purpose"): lambda label: (
        __import__("finstack_quant.valuations.instruments", fromlist=["TermLoan"])
        .TermLoan.example()
        .prepayment_price(
            __import__("finstack_quant.cashflows.builder", fromlist=["CashFlowSchedule"]).CashFlowSchedule.from_flows(
                [],
                None,
                __import__("finstack_quant.cashflows.builder", fromlist=["CashFlowMeta"]).CashFlowMeta.from_json(
                    '{"representation": "projected"}'
                ),
            ),
            __import__("finstack_quant.core.market_data", fromlist=["MarketContext"]).MarketContext(),
            "2024-06-30",
            label,
        )
    ),
}

_EXAMPLES = doctest.DocTestParser()
_POSITION = re.compile(r" at line \d+ column \d+")


def _aliases(tree: ast.Module) -> dict[str, ast.expr]:
    found: dict[str, ast.expr] = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            found[node.targets[0].id] = node.value
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.value is not None:
            found[node.target.id] = node.value
        elif isinstance(node, ast.TypeAlias):
            found[node.name.id] = node.value
    return found


def _labels(node: ast.expr, aliases: dict[str, ast.expr], seen: frozenset[str] = frozenset()) -> list[str]:
    """The string labels of every ``Literal`` inside an annotation, module-level aliases expanded."""
    found: list[str] = []
    for part in ast.walk(node):
        if isinstance(part, ast.Subscript) and isinstance(part.value, ast.Name) and part.value.id == "Literal":
            items = part.slice.elts if isinstance(part.slice, ast.Tuple) else [part.slice]
            found += [item.value for item in items if isinstance(item, ast.Constant) and isinstance(item.value, str)]
        elif isinstance(part, ast.Name) and part.id in aliases and part.id not in seen:
            found += _labels(aliases[part.id], aliases, seen | {part.id})
    return list(dict.fromkeys(found))


def _functions(body: list[ast.stmt], owner: tuple[str, ...] = ()):  # noqa: ANN202
    for node in body:
        if isinstance(node, ast.ClassDef):
            yield from _functions(node.body, (*owner, node.name))
        elif isinstance(node, ast.FunctionDef):
            yield ".".join((*owner, node.name)), node


def _holds_a_literal(node: ast.expr) -> bool:
    return any(
        isinstance(part, ast.Subscript) and isinstance(part.value, ast.Name) and part.value.id == "Literal"
        for part in ast.walk(node)
    )


def _container(node: ast.expr) -> str:
    """How the argument carries its labels: ``"list"``, ``"map"`` or a bare ``"label"``.

    ``"list"`` when the ``Literal`` sits inside ``list[...]`` or ``Sequence[...]``, ``"map"`` when it is the
    value type of ``Mapping[...]`` or ``dict[...]``.

    A data-carrying variant written as a dict beside the ``Literal`` (``Literal[...] | dict[str, float]``) is
    not a map of labels.
    """
    for part in ast.walk(node):
        if isinstance(part, ast.Subscript) and isinstance(part.value, ast.Name):
            if part.value.id in {"list", "Sequence", "tuple", "Iterable"}:
                return "list"
            if part.value.id in {"Mapping", "dict"} and _holds_a_literal(part.slice):
                return "map"
    return "label"


def _literal_parameters() -> list[tuple[str, str, str, list[str], str]]:
    """Every public parameter with a string ``Literal``: (stub, owner, parameter, labels, container)."""
    found = []
    for path in iter_stub_files():
        if "Literal" not in read_stub_text(path):
            continue
        tree = parse_stub(path)
        aliases = _aliases(tree)
        stub = path.relative_to(STUBS).as_posix()
        for owner, function in _functions(tree.body):
            if any(part.startswith("_") and not part.startswith("__") for part in owner.split(".")):
                continue
            for arg in [*function.args.posonlyargs, *function.args.args, *function.args.kwonlyargs]:
                if arg.annotation is None:
                    continue
                labels = _labels(arg.annotation, aliases)
                if labels:
                    found.append((stub, owner, arg.arg, labels, _container(arg.annotation)))
    return found


def _locate(stub: str, owner: str) -> tuple[ast.FunctionDef, ast.ClassDef | None]:
    body = parse_stub(STUBS / stub).body
    parent = None
    *classes, name = owner.split(".")
    for part in classes:
        parent = next(node for node in body if isinstance(node, ast.ClassDef) and node.name == part)
        body = parent.body
    return next(node for node in body if isinstance(node, ast.FunctionDef) and node.name == name), parent


def _public_module(stub: str) -> str:
    """The public module a stub's names are exported from: its path up to the first private part."""
    parts: list[str] = []
    for part in PurePosixPath(stub).with_suffix("").parts:
        if part.startswith("_"):
            break
        parts.append(part)
    return ".".join(["finstack_quant", *parts])


def _documented_calls(stub: str, owner: str, parameter: str) -> list[tuple[list[doctest.Example], ast.Module]]:
    """Each documented example that calls the function, as (the examples before it, its syntax tree).

    The tree is returned with a placeholder name ``__label__`` where the parameter's argument goes.
    """
    function, parent = _locate(stub, owner)
    args = [arg.arg for arg in [*function.args.posonlyargs, *function.args.args]]
    if parent is not None and not any(ast.unparse(d) == "staticmethod" for d in function.decorator_list):
        args = args[1:]
    position = args.index(parameter) if parameter in args else None
    name = parent.name if parent is not None and function.name == "__init__" else function.name
    docs = [ast.get_docstring(node) for node in (function, parent) if node is not None]
    found = []
    for doc in filter(None, docs):
        examples = _EXAMPLES.get_examples(doc)
        for index, example in enumerate(examples):
            try:
                tree = ast.parse(example.source)
            except SyntaxError:
                continue
            hit = False
            for node in ast.walk(tree):
                if not isinstance(node, ast.Call):
                    continue
                called = node.func
                if isinstance(called, ast.Name):
                    # A method is called on an object; a bare name of the same spelling is something else.
                    if called.id != name or (parent is not None and function.name != "__init__"):
                        continue
                elif not (isinstance(called, ast.Attribute) and called.attr == name):
                    continue
                placeholder = ast.Name("__label__", ast.Load())
                keyword = next((item for item in node.keywords if item.arg == parameter), None)
                if keyword is not None:
                    keyword.value = placeholder
                elif position is not None and position < len(node.args):
                    node.args[position] = placeholder
                else:
                    node.keywords.append(ast.keyword(arg=parameter, value=placeholder))
                hit = True
            if hit:
                # A `try` in the example would swallow the runtime's answer: its body is run bare.
                if len(tree.body) == 1 and isinstance(tree.body[0], ast.Try):
                    tree = ast.Module(body=tree.body[0].body, type_ignores=[])
                found.append((examples[:index], ast.fix_missing_locations(tree)))
    return found


def _caller(stub: str, owner: str, parameter: str) -> Callable[[object], None] | None:
    """A function that makes the documented call with one value for the parameter, or ``None``."""
    calls = _documented_calls(stub, owner, parameter)
    module = importlib.import_module(_public_module(stub))
    own = CALLS.get((stub, owner, parameter))
    if own is not None:
        assert not calls, f"{owner}({parameter}) has a documented call; remove it from CALLS"
        return own
    if calls:

        def replay(value: object) -> None:
            last: Exception | None = None
            for earlier, tree in calls:
                namespace = dict(vars(module))
                with contextlib.redirect_stdout(io.StringIO()):
                    for example in earlier:
                        with contextlib.suppress(Exception):
                            exec(compile(example.source, "<documented example>", "single"), namespace)
                    namespace["__label__"] = value
                    try:
                        exec(compile(copy.deepcopy(tree), "<documented example>", "exec"), namespace)
                    except Exception as error:
                        # The refusal that names the value is the answer; another failure is the example's own.
                        if isinstance(value, str) and value in str(error):
                            raise
                        last = error
                        continue
                    return
            if last is not None:
                raise last

        return replay
    builder, _, setter = owner.partition(".")
    target = getattr(module, builder.removesuffix("Builder"), None)
    if builder.endswith("Builder") and setter and "." not in setter and hasattr(target, "builder"):

        def through_a_fresh_builder(value: object) -> None:
            getattr(target.builder(), setter)(value)

        return through_a_fresh_builder
    return None


def _answer(call: Callable[[object], None], value: object) -> str | None:
    """The runtime's error text for one value, positions removed, or ``None`` when the call went through."""
    try:
        call(value)
    except Exception as error:  # noqa: BLE001 - whatever the binding raises is the answer
        return _POSITION.sub("", f"{type(error).__name__}: {error}")
    return None


def _offered(refusal: str) -> list[str]:
    """The labels a refusal offers after ``expected`` (or ``one of``, ``Supported:``)."""
    parts = re.split(r"\bexpected\b|\bone of\b|\bSupported:", refusal, maxsplit=1)
    if len(parts) < 2:
        return []
    found = re.findall(r"[`'\"]([A-Za-z0-9_./+\-]+)[`'\"]", parts[1])
    if not found:
        # A list written without quotes: `expected one of senior_secured, senior, subordinated, junior`.
        found = [word for word in re.findall(r"[A-Za-z0-9_]+", parts[1]) if word not in {"one", "of", "or", "and"}]
    return [label for label in dict.fromkeys(found) if label != PROBE]


PARAMETERS = _literal_parameters()


def test_the_stubs_declare_literal_vocabularies() -> None:
    """The reader finds the vocabularies; an empty list would make every check below vacuous."""
    assert len(PARAMETERS) > 50


@pytest.mark.parametrize(
    ("stub", "owner", "parameter", "labels", "container"),
    PARAMETERS,
    ids=[f"{stub}::{owner}({parameter})" for stub, owner, parameter, _, _ in PARAMETERS],
)
def test_a_literal_vocabulary_is_the_runtimes(
    stub: str, owner: str, parameter: str, labels: list[str], container: str
) -> None:
    """The listed labels pass, an unknown one is refused by name, and no offered label is missing from the list."""
    call = _caller(stub, owner, parameter)
    assert call is not None, f"Supply a runtime call for {owner}({parameter}) in CALLS"

    def wrap(label: str) -> object:
        if container == "list":
            return [label]
        if container == "map":
            return {"KEY": label}
        return label

    refusal = _answer(call, wrap(PROBE))
    assert refusal is not None, "an unknown label was accepted"
    assert PROBE in refusal, f"the refusal does not name the unknown label: {refusal}"

    refused = [label for label in labels if _answer(call, wrap(label)) == refusal.replace(PROBE, label)]
    assert refused == [], f"listed labels the runtime does not know: {refused}"

    missing = [label for label in _offered(refusal) if label not in labels and _answer(call, wrap(label)) is None]
    assert missing == [], f"labels the runtime accepts that the Literal does not list: {missing}"


def test_listed_entries_name_real_parameters() -> None:
    """A ``CALLS`` entry that names no ``Literal`` parameter is stale."""
    known = {(stub, owner, parameter) for stub, owner, parameter, _, _ in PARAMETERS}
    assert sorted(set(CALLS) - known) == []
