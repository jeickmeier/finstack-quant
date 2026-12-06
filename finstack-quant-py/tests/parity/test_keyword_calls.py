"""Every public callable must accept its documented parameter names as keywords.

PyO3 builds the runtime ``inspect.signature`` from ``text_signature``, so a stub/AST
comparison cannot detect a Rust parameter whose name differs from the documented one
(e.g. ``month_number`` documented as ``month``, or the Python keyword ``from``).
The only reliable check is to *call* each callable with each documented keyword
and assert the failure, if any, is not "unexpected keyword argument".
"""

from __future__ import annotations

import ast
import functools
import importlib
import inspect
from pathlib import Path
from types import ModuleType
from typing import Any

import pytest
from tests.stub_helpers import PACKAGE_DIR, iter_stub_files, parse_stub, public_module_for_stub

UNEXPECTED = "unexpected keyword argument"


class _Sentinel:
    """Deliberately wrong-typed argument; never a valid input."""


def _module_name_for(stub: Path) -> str:
    rel = stub.relative_to(PACKAGE_DIR.parent).with_suffix("")
    parts = list(rel.parts)
    if parts[-1] == "__init__":
        parts = parts[:-1]
    return ".".join(parts)


def _params(fn: ast.FunctionDef | ast.AsyncFunctionDef, *, drop_self: bool) -> list[str]:
    names = [a.arg for a in fn.args.args] + [a.arg for a in fn.args.kwonlyargs]
    if drop_self and names and names[0] in {"self", "cls"}:
        names = names[1:]
    return names


def _collect_from(body: list[ast.stmt], module: str, cases: list[tuple[str, str, str | None, str]]) -> None:
    for node in body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if node.name.startswith("_"):
                continue
            cases.extend((module, node.name, None, name) for name in _params(node, drop_self=False))
        elif isinstance(node, ast.ClassDef):
            nested = [n for n in node.body if isinstance(n, ast.ClassDef)]
            if nested and node.name.islower():
                # A lower-case class used as a submodule namespace (e.g. ``class pd:``).
                _collect_from(node.body, f"{module}.{node.name}", cases)
                continue
            for item in node.body:
                if not isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)):
                    continue
                if item.name.startswith("_") and item.name != "__init__":
                    continue
                deco = {d.id if isinstance(d, ast.Name) else getattr(d, "attr", "") for d in item.decorator_list}
                if "property" in deco or "setter" in deco:
                    continue
                cases.extend((module, item.name, node.name, name) for name in _params(item, drop_self=True))


def _stubs_by_module() -> dict[str, list[Path]]:
    grouped: dict[str, list[Path]] = {}
    for stub in iter_stub_files(exclude_reporting=True):
        grouped.setdefault(public_module_for_stub(stub), []).append(stub)
    return grouped


def _lookup(mod: ModuleType, name: str) -> Any:
    """Find ``name`` on ``mod`` or on any submodule it exposes (one level)."""
    obj = getattr(mod, name, None)
    if obj is not None:
        return obj
    for attr in dir(mod):
        sub = getattr(mod, attr, None)
        if inspect.ismodule(sub) and sub.__name__.startswith(mod.__name__):
            obj = getattr(sub, name, None)
            if obj is not None:
                return obj
    return None


def _import(module: str) -> ModuleType:
    """Import ``module``; a private stub fragment resolves to the public module above it."""
    parts = module.split(".")
    private = next((i for i, part in enumerate(parts) if i and part.startswith("_")), None)
    return importlib.import_module(".".join(parts[:private]))


# One lookup and one signature per callable, shared by its parameter cases.
@functools.cache
def _resolve(module: str, func: str, cls: str | None) -> Any:
    mod = _import(module)
    if cls is None:
        return _lookup(mod, func)
    klass = _lookup(mod, cls)
    if klass is None:
        return None
    if func == "__init__":
        return klass
    return getattr(klass, func, None)


@functools.cache
def _runtime_names(module: str, func: str, cls: str | None) -> frozenset[str] | ValueError:
    """Runtime parameter names of a resolved callable, or the error ``inspect`` raised."""
    try:
        return frozenset(inspect.signature(_resolve(module, func, cls)).parameters)
    except ValueError as exc:
        return exc


_STUBS_BY_MODULE = _stubs_by_module()
_MODULES = sorted(_STUBS_BY_MODULE)


@pytest.mark.parametrize("module", _MODULES)
def test_documented_keyword_is_accepted(module: str) -> None:
    """Every public callable in ``module`` accepts its documented parameter names as keywords."""
    cases: list[tuple[str, str, str | None, str]] = []
    for stub in _STUBS_BY_MODULE[module]:
        tree = parse_stub(stub)
        _collect_from(tree.body, _module_name_for(stub), cases)

    mismatches: list[str] = []
    for stub_module, func, cls, param in cases:
        qualname = f"{stub_module}.{cls + '.' if cls else ''}{func}"
        target = _resolve(stub_module, func, cls)
        if target is None:
            mismatches.append(f"public declaration {qualname} is absent at runtime")
            continue
        if param in {"args", "kwargs"}:
            continue
        # 1. The runtime signature must parse (a Rust parameter named after a Python
        #    keyword such as ``from`` makes ``text_signature`` unparseable).
        runtime_names = _runtime_names(stub_module, func, cls)
        if isinstance(runtime_names, ValueError):
            mismatches.append(f"{qualname}: runtime signature invalid: {runtime_names}")
            continue
        # 2. The documented name must be present in the runtime signature.
        if runtime_names and param not in runtime_names and "kwargs" not in runtime_names:
            mismatches.append(f"{qualname}: stub parameter {param!r} not in runtime signature {sorted(runtime_names)}")
            continue
        # 3. Calling by keyword must not be rejected (catches text_signature overrides
        #    that disagree with the Rust parameter name).
        # Unbound instance methods need a receiver; pass a sentinel positionally so
        # PyO3 reaches keyword parsing (receiver type errors are reported separately).
        try:
            if (
                cls is not None
                and func != "__init__"
                and (inspect.ismethoddescriptor(target) or inspect.isfunction(target))
            ):
                target(_Sentinel(), **{param: _Sentinel()})
            else:
                target(**{param: _Sentinel()})
        except TypeError as exc:
            msg = str(exc)
            if UNEXPECTED in msg:
                mismatches.append(f"{qualname} rejects keyword {param!r}: {msg}")
        except Exception:  # noqa: BLE001 - any other failure means the keyword was accepted
            pass

    assert not mismatches, f"{module}: {len(mismatches)} keyword-call mismatch(es):\n" + "\n".join(mismatches)
