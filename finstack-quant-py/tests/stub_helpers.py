"""Read a public module's stub together with the private fragments it re-exports.

A public module's ``__init__.pyi`` re-exports declarations from private
fragments (``_foo.pyi``, ``_dir/foo.pyi``) that mirror the Rust binding files.
Tests that inspect stub declarations go through these helpers instead of
reading ``__init__.pyi`` alone.
"""

from __future__ import annotations

import ast
import functools
from pathlib import Path

import finstack_quant

PACKAGE_DIR = Path(finstack_quant.__file__).resolve().parent


@functools.cache
def iter_stub_files(
    package_dir: Path = PACKAGE_DIR,
    *,
    exclude_reporting: bool = False,
) -> tuple[Path, ...]:
    """Return every non-``_wire`` ``.pyi`` stub under ``package_dir`` in sorted order."""
    return tuple(
        path
        for path in sorted(package_dir.rglob("*.pyi"))
        if "_wire" not in path.relative_to(package_dir).parts
        and (not exclude_reporting or "reporting" not in path.relative_to(package_dir).parts)
    )


@functools.cache
def read_stub_text(path: Path) -> str:
    """Read and cache the UTF-8 source text of a ``.pyi`` stub file."""
    return path.read_text(encoding="utf-8")


@functools.cache
def parse_stub(path: Path) -> ast.Module:
    """Parse and cache the AST of a ``.pyi`` stub file.

    Callers must treat the returned AST as immutable.
    """
    return ast.parse(read_stub_text(path), filename=str(path))


def public_module_for_stub(path: Path, *, package_dir: Path = PACKAGE_DIR) -> str:
    """Return the public dotted module name owning ``path`` (stopping before private ``_`` parts)."""
    rel = path.relative_to(package_dir).with_suffix("")
    parts: list[str] = []
    for part in rel.parts:
        if part.startswith("_"):
            break
        parts.append(part)
    return ".".join(["finstack_quant", *parts])


def stub_path(module: str, *, package_dir: Path = PACKAGE_DIR) -> Path:
    """Return the stub file declaring ``module`` (``finstack_quant.<dotted path>``)."""
    base = package_dir.joinpath(*module.split(".")[1:])
    package = base / "__init__.pyi"
    return package if package.exists() else base.with_suffix(".pyi")


def _fragment_imports(module: str, tree: ast.Module) -> list[ast.ImportFrom]:
    return [
        node
        for node in tree.body
        if isinstance(node, ast.ImportFrom)
        and node.module is not None
        and node.module.startswith(module + ".")
        and node.module[len(module) + 1 :].startswith("_")
    ]


def stub_sources(module: str) -> list[Path]:
    """Return the module stub followed by every private fragment it re-exports from."""
    path = stub_path(module)
    tree = parse_stub(path)
    paths = [path]
    for node in _fragment_imports(module, tree):
        assert node.module is not None
        fragment = stub_path(node.module)
        if fragment not in paths:
            paths.append(fragment)
    return paths


def stub_text(module: str) -> str:
    """Return the concatenated source of the module stub and its fragments."""
    return "\n".join(read_stub_text(path) for path in stub_sources(module))


def stub_definitions(module: str) -> list[ast.stmt]:
    """Return the module's top-level statements with re-exported fragment definitions inlined.

    A ``from <module>._frag import Name as Name`` re-export is replaced by the
    class or function definitions of ``Name`` in that fragment.
    """
    tree = parse_stub(stub_path(module))
    reexports = {id(node): node for node in _fragment_imports(module, tree)}
    out: list[ast.stmt] = []
    for node in tree.body:
        imported = reexports.get(id(node))
        if imported is None:
            out.append(node)
            continue
        assert imported.module is not None
        names = {alias.name for alias in imported.names}
        out.extend(
            definition
            for definition in stub_definitions(imported.module)
            if isinstance(definition, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
            and definition.name in names
        )
    return out
