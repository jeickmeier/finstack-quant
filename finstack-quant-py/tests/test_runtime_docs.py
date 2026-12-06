"""Every compiled namespace exposes the docstrings authored in its Python stubs.

Each binding owner takes its documentation through ``pydoc!``. Compare runtime
help with its stub after the same ``inspect.cleandoc`` normalization on both.
"""

from __future__ import annotations

import ast
import difflib
import functools
import importlib
import inspect
from pathlib import Path
import re
import types
from typing import Any

import pytest

from tests.stub_helpers import PACKAGE_DIR, parse_stub, stub_path


def _compiled_namespaces(extension: types.ModuleType) -> dict[str, types.ModuleType]:
    """Collect native modules from their registered exports."""
    namespaces: dict[str, types.ModuleType] = {}
    pending = [extension]
    while pending:
        parent = pending.pop()
        for name in parent.__all__:
            child = getattr(parent, name)
            if not isinstance(child, types.ModuleType) or child.__name__ in namespaces:
                continue
            if child.__name__ == f"{parent.__package__}.{name}":
                namespaces[child.__name__] = child
                pending.append(child)
    return namespaces


NAMESPACES = _compiled_namespaces(importlib.import_module("finstack_quant.finstack_quant"))


# Type slots: CPython supplies their ``__doc__``; PyO3 cannot set it.
_SLOT_TYPES = (types.WrapperDescriptorType, types.MethodWrapperType)
# Class members whose ``__doc__`` comes from the binding (methods, properties).
_DOCUMENTED_MEMBERS = (
    types.MethodDescriptorType,
    types.ClassMethodDescriptorType,
    types.GetSetDescriptorType,
    types.MemberDescriptorType,
    types.BuiltinFunctionType,
    staticmethod,
    classmethod,
)


@functools.cache
def _stub_docstrings_in(package_dir: Path, module: str) -> dict[str, str]:
    """Qualified name -> cleaned docstring for every documented stub owner under ``package_dir``."""
    tree = parse_stub(stub_path(module, package_dir=package_dir))
    docs: dict[str, str] = {}
    module_doc = ast.get_docstring(tree)
    if module_doc is not None:
        docs["__module__"] = module_doc

    def walk(body: list[ast.stmt], prefix: str) -> None:
        for node in body:
            if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
                if node.name.startswith("_") and not (node.name.startswith("__") and node.name.endswith("__")):
                    continue
                # A property setter or deleter has no separate runtime help.
                if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and any(
                    isinstance(decorator, ast.Attribute) and decorator.attr in {"setter", "deleter"}
                    for decorator in node.decorator_list
                ):
                    continue
                doc = ast.get_docstring(node)
                if doc is not None:
                    docs.setdefault(prefix + node.name, doc)
                if isinstance(node, ast.ClassDef):
                    walk(node.body, f"{prefix}{node.name}.")
            elif (
                not prefix
                and isinstance(node, ast.ImportFrom)
                and node.module is not None
                and node.module.startswith(module + ".")
                and node.module[len(module) + 1 :].startswith("_")
            ):
                private_docs = _stub_docstrings_in(package_dir, node.module)
                for alias in node.names:
                    exported = alias.asname or alias.name
                    for name, doc in private_docs.items():
                        if name == alias.name or name.startswith(alias.name + "."):
                            docs.setdefault(exported + name[len(alias.name) :], doc)
            elif isinstance(node, ast.If):
                walk(node.body, prefix)
                walk(node.orelse, prefix)

    walk(tree.body, "")
    return docs


def _stub_docstrings(module: str) -> dict[str, str]:
    """Qualified name -> cleaned docstring for every documented stub owner."""
    return _stub_docstrings_in(PACKAGE_DIR, module)


def _runtime(module: str, qualname: str) -> Any:
    obj: Any = NAMESPACES[module]
    if qualname == "__module__":
        return obj
    for part in qualname.split("."):
        obj = inspect.getattr_static(obj, part)
        if isinstance(obj, (staticmethod, classmethod)):
            obj = obj.__func__
    return obj


@pytest.mark.parametrize("module", sorted(NAMESPACES))
def test_runtime_doc_is_the_stub_docstring(module: str) -> None:
    """Compare runtime help with the authoritative stub text for every owner in ``module``."""
    docs = _stub_docstrings(module)
    mismatches: list[str] = []
    if not docs:
        mismatches.append(f"{module}: no docstrings found in stub")
    for qualname, expected in sorted(docs.items()):
        if qualname.endswith(".__init__"):
            continue
        try:
            runtime = _runtime(module, qualname)
        except AttributeError as exc:
            mismatches.append(f"{module}:{qualname}: missing at runtime ({exc})")
            continue
        if isinstance(runtime, _SLOT_TYPES):
            continue
        actual = inspect.cleandoc(runtime.__doc__ or "")
        if actual != expected:
            diff = "\n".join(
                difflib.unified_diff(
                    expected.splitlines(),
                    actual.splitlines(),
                    fromfile=f"stub:{module}:{qualname}",
                    tofile=f"runtime:{module}:{qualname}",
                    lineterm="",
                    n=1,
                )
            )
            if not diff:
                diff = f"  expected: {expected!r}\n  actual:   {actual!r}"
            mismatches.append(f"{module}:{qualname}:\n{diff}")
    assert not mismatches, f"{module}: {len(mismatches)} runtime docstring mismatch(es):\n" + "\n".join(mismatches)


@pytest.mark.parametrize("module", sorted(NAMESPACES))
def test_no_runtime_docstring_without_a_stub_source(module: str) -> None:
    """Every documented runtime owner has a corresponding stub source."""
    stub = _stub_docstrings(module)
    runtime_module = NAMESPACES[module]
    assert importlib.import_module(module) is runtime_module
    assert "__module__" in stub, f"{module} requires a module docstring in its stub"
    orphans = []
    for name in runtime_module.__all__:
        member = getattr(runtime_module, name)
        if (inspect.isroutine(member) or inspect.isclass(member)) and member.__doc__ and name not in stub:
            orphans.append(name)
        if not inspect.isclass(member):
            continue
        for attr, value in vars(member).items():
            if (attr.startswith("_") and attr != "__reduce__") or not isinstance(value, _DOCUMENTED_MEMBERS):
                continue
            if value.__doc__ and f"{name}.{attr}" not in stub:
                orphans.append(f"{name}.{attr}")
    assert orphans == []


@pytest.mark.parametrize(
    ("name", "parameters", "guidance"),
    [
        (
            "MertonMcCalibrationSpec",
            ("target", "parameter", "low_paths", "max_iterations", "tolerance_pv", "bracket", "seed"),
            ("2,000", "40", "1e-4", "auto-brackets", "ValueError"),
        ),
        (
            "MetricPricingOverrides",
            ("bump_config", "theta_period", "breakeven_config", "bond_risk_basis", "theta_day_basis", "var_config"),
            ("one day", "calendar_365", "trading_252", "ValueError", "TypeError"),
        ),
        (
            "MarketHistory",
            ("base_date", "window_days", "scenarios"),
            ("required", "calendar days", "decimal", "relative", "ValueError", "TypeError"),
        ),
    ],
)
def test_runtime_class_help_explains_constructor(
    name: str, parameters: tuple[str, ...], guidance: tuple[str, ...]
) -> None:
    """Class help must expose constructor guidance without relying on slot docs."""
    # PyO3's class RAW_DOC does not include the #[new] method's docstring.
    doc = inspect.cleandoc(_runtime("finstack_quant.valuations.instruments", name).__doc__ or "")
    assert "\nParameters\n----------\n" in doc
    assert "\nRaises\n------\n" in doc
    for parameter in parameters:
        assert re.search(rf"(?m)^{re.escape(parameter)} :", doc), f"{name}: missing {parameter} guidance"
    for phrase in guidance:
        assert phrase in doc, f"{name}: missing {phrase!r} guidance"


def test_private_stub_helpers_are_not_runtime_owners(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Private typing declarations retain IDE docs without requiring runtime exports."""
    fixture = tmp_path / "models" / "__init__.pyi"
    fixture.parent.mkdir()
    fixture.write_text(
        '"""Public models namespace."""\n'
        "class _PrivateShape:\n"
        '    """Internal record shape."""\n'
        "class Public:\n"
        '    """Public model guidance."""\n'
        "    @property\n"
        "    def value(self):\n"
        '        """Read the effective value."""\n'
        "        ...\n"
        "    @value.setter\n"
        "    def value(self, candidate):\n"
        '        """Replace the stored value."""\n'
        "        ...\n"
        "    def __reduce__(self):\n"
        '        """Reconstruct the public model."""\n'
        "        ...\n"
    )
    monkeypatch.setattr(importlib.import_module(__name__), "PACKAGE_DIR", tmp_path)
    assert _stub_docstrings("finstack_quant.models") == {
        "__module__": "Public models namespace.",
        "Public": "Public model guidance.",
        "Public.value": "Read the effective value.",
        "Public.__reduce__": "Reconstruct the public model.",
    }


def test_private_stub_reexports_keep_public_runtime_owners(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Imported private definitions retain class and member docs under public aliases."""
    package = tmp_path / "models" / "credit"
    package.mkdir(parents=True)
    (package / "__init__.pyi").write_text(
        '"""Public credit namespace."""\n'
        "from finstack_quant.models.credit._impl import Internal as Public\n"
        "from finstack_quant.models.credit._nested.leaf import Leaf as Leaf\n"
        "from finstack_quant.models.credit.other import Ignore\n"
    )
    (package / "_impl.pyi").write_text(
        '"""Private implementation."""\n'
        "class Internal:\n"
        '    """Shared class guidance."""\n'
        "    def value(self) -> float:\n"
        '        """Return the selected value."""\n'
        "        ...\n"
    )
    (package / "_nested").mkdir()
    (package / "_nested" / "leaf.pyi").write_text(
        '"""Nested private fragment."""\nclass Leaf:\n    """Nested fragment guidance."""\n'
    )
    monkeypatch.setattr(importlib.import_module(__name__), "PACKAGE_DIR", tmp_path)
    assert _stub_docstrings("finstack_quant.models.credit") == {
        "__module__": "Public credit namespace.",
        "Public": "Shared class guidance.",
        "Public.value": "Return the selected value.",
        "Leaf": "Nested fragment guidance.",
    }
