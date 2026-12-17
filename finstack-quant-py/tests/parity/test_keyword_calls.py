"""Check published signatures independently of successful native keyword calls.

A PyO3 text signature need not describe the parser Rust actually generated.
Replay successful examples with their arguments spelled out, using the original
bound receiver and supplying all siblings. A negative control must reject the
unknown keyword by name. An exception during extraction is never a pass.
"""

from __future__ import annotations

import ast
from collections import defaultdict
from collections.abc import Callable, Iterator
import doctest
import importlib
import inspect
from pathlib import Path
from types import BuiltinMethodType, MethodDescriptorType
from typing import Any

import pytest
from tests.parity.keyword_examples import additional_examples
from tests.stub_helpers import iter_stub_files, parse_stub, public_module_for_stub

from finstack_quant.models.credit.liability_management import LmeTerms

type Target = Callable[..., Any]
type Declaration = tuple[str, ast.FunctionDef | ast.AsyncFunctionDef]


def _declarations(body: list[ast.stmt], owner: str = "") -> Iterator[Declaration]:
    for node in body:
        if isinstance(node, ast.ClassDef):
            yield from _declarations(node.body, owner + node.name + ".")
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if node.name.startswith("_") and node.name != "__init__":
                continue
            decorators = {ast.unparse(item).split(".")[-1] for item in node.decorator_list}
            if not decorators.intersection({"property", "setter", "deleter"}):
                yield owner + node.name, node


def _stubs_by_module() -> dict[str, list[Path]]:
    grouped = defaultdict(list)
    for stub in iter_stub_files(exclude_reporting=True):
        grouped[public_module_for_stub(stub)].append(stub)
    return dict(grouped)


STUBS = _stubs_by_module()


def _inventory() -> dict[str, dict[str, dict[str, ast.arg]]]:
    """Only named positional-or-keyword and keyword-only inputs belong here."""
    result = defaultdict(dict)
    for module, stubs in STUBS.items():
        for name, fn in (decl for stub in stubs for decl in _declarations(parse_stub(stub).body)):
            args = [*fn.args.args, *fn.args.kwonlyargs]
            if "." in name and args and args[0].arg in {"self", "cls"}:
                args = args[1:]
            if args:
                assert name not in result[module], f"duplicate declaration {module}.{name}"
                result[module][name] = {arg.arg: arg for arg in args}
    return dict(result)


DECLARATIONS = _inventory()


def _resolve(module: str, name: str) -> Target:
    target = importlib.import_module(module)
    for part in name.removesuffix(".__init__").split("."):
        target = getattr(target, part)
    assert callable(target), f"{module}.{name}"
    return target


def test_keyword_signature_inventory() -> None:
    """Require public resolution and keyword-capable parameters independently of examples."""
    assert set(DECLARATIONS["finstack_quant.analytics"]["Performance.cagr"]) == {"day_count", "ctx"}
    assert "value" in DECLARATIONS["finstack_quant.valuations.instruments"]["BondBuilder.id"]
    for module, declarations in DECLARATIONS.items():
        for name, args in declarations.items():
            signature = inspect.signature(_resolve(module, name))
            keyword_names = {
                p.name for p in signature.parameters.values() if p.kind in (p.POSITIONAL_OR_KEYWORD, p.KEYWORD_ONLY)
            }
            assert args.keys() <= keyword_names, f"{module}.{name}: missing {args.keys() - keyword_names}"


class _ByKeyword(ast.NodeTransformer):
    """Wrap calls in the examples, keeping evaluation order and the actual receiver."""

    def visit_Call(self, node: ast.Call) -> ast.Call:
        self.generic_visit(node)
        node.args.insert(0, node.func)
        node.func = ast.Name("_by_keyword", ast.Load())
        return node


def _examples(stub: Path) -> Iterator[str]:
    parser = doctest.DocTestParser()
    for node in ast.walk(parse_stub(stub)):
        if not isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        doc = ast.get_docstring(node)
        if doc and ">>>" in doc:
            # Intentional errors are tested by the doctest runner. They cannot prove acceptance.
            yield "\n".join(
                ex.source for ex in parser.get_examples(doc) if not ex.exc_msg and not ex.options.get(doctest.SKIP)
            )


def _exercise(target: Target, args: tuple[Any, ...], kwargs: dict[str, Any]) -> tuple[Any, set[str]]:
    """Require an informative refusal and a valid call with precisely the same siblings."""
    call = inspect.signature(target).bind(*args, **kwargs)
    # LME fields depend on the chosen transaction. Supplying an absent field is invalid.
    if target is not LmeTerms:
        call.apply_defaults()
    # Ellipsis denotes a Rust default with no Python literal equivalent.
    fields = {name: value for name, value in call.arguments.items() if value is not ...}
    if fields:
        typo = f"{next(iter(fields))}_misspelled"
        with pytest.raises((TypeError, ValueError), match=typo):
            target(**fields, **{typo: True})
    return target(**fields), set(fields)


class _Calls:
    def __init__(self, module: str) -> None:
        self.module = module
        self.samples: dict[str, Any] = {}
        self.declarations = DECLARATIONS[module]
        self.pending = {_resolve(module, name): set(args) for name, args in self.declarations.items()}
        assert len(self.pending) == len(self.declarations), f"duplicate native targets in {module}"

    def __call__(self, target: Target, /, *args: Any, **kwargs: Any) -> Any:
        native = target
        # Only the descriptor is used for look-up. Invoke the bound method.
        if isinstance(target, BuiltinMethodType) and type(target.__self__).__module__ == self.module:
            native = getattr(type(target.__self__), target.__name__)
        if isinstance(native, (type, MethodDescriptorType, BuiltinMethodType)) and self.pending.get(native):
            value, used = _exercise(target, args, kwargs)
            self.pending[native] -= used
        else:
            value = target(*args, **kwargs)
        if type(value).__module__ == self.module:
            self.samples.setdefault(type(value).__name__, value)
        self.restore(value)
        return value

    def restore(self, value: Any) -> None:
        """Use a real serialized result for loaders with no positive example of their own."""
        owner = type(value)
        if owner.__module__ == self.module and self.pending.get(getattr(owner, "from_json", None)):
            self(owner.from_json, value.to_json())

    def replay(self) -> None:
        module = importlib.import_module(self.module)
        seen = set()
        for stub in STUBS[self.module]:
            for source in _examples(stub):
                if not source or source in seen:
                    continue
                seen.add(source)
                tree = _ByKeyword().visit(ast.parse(source))
                # The examples have their own line numbers. Like doctest, use a
                # synthetic filename so coverage doesn't attribute them to stub declarations.
                code = compile(ast.fix_missing_locations(tree), f"<doctest {stub}>", "exec")
                exec(code, dict(vars(module), _by_keyword=self))

    def missing(self) -> dict[str, list[str]]:
        return {
            name: sorted(unused) for name in self.declarations if (unused := self.pending[_resolve(self.module, name)])
        }


@pytest.mark.parametrize("module", sorted(DECLARATIONS))
def test_documented_keyword_is_accepted(module: str) -> None:
    calls = _Calls(module)
    calls.replay()
    additional_examples(calls)
    assert not (missing := calls.missing()), f"{module}: no successful keyword example for {missing}"
