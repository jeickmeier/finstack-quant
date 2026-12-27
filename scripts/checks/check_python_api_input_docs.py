"""Enforce complete IntelliSense documentation on Python-facing callables.

The Python stubs are the primary IDE surface for compiled bindings, while pure
Python helpers have no generated alternative. Every public class and callable
therefore needs a substantive summary; callable inputs, outputs, errors, and
usage examples must be documented where they are useful to a Python user.
NumPy-style and Google-style sections are supported.
"""

from __future__ import annotations

import argparse
import ast
from functools import cache
from pathlib import Path
import re
import sys

REPO_ROOT = Path(__file__).resolve().parents[2]
PACKAGE_ROOT = REPO_ROOT / "finstack-quant-py" / "finstack_quant"
# Generated from the Rust JSON schemas by scripts/generate_python_wire_types.py.
# These are type shapes, not API classes: they have no behaviour to document or
# to show in an example, and their text is the schema's Rustdoc, which
# `mise run rust-doc` checks at its source.
GENERATED_WIRE_TYPES = PACKAGE_ROOT / "_wire"
GENERIC_DESCRIPTION_RE = re.compile(
    r"^(?:the )?(?:input|parameter|value)(?: (?:value|parameter|to use|for the operation))?[.!]?$",
    re.IGNORECASE,
)
LEGACY_EXAMPLE_PROMPT_RE = re.compile(
    r"^(?:callable\([A-Za-z_][A-Za-z0-9_.]*\)|"
    r"[A-Za-z_][A-Za-z0-9_.]*\.__name__|"
    r"isinstance\([A-Za-z_][A-Za-z0-9_.]*,\s*(?:type|object)\))$"
)
EXAMPLE_SETUP_PROMPT_RE = re.compile(r"^(?:from\s+\S+\s+import\s.+|import\s.+)$")
DOES_NOT_RAISE_RE = re.compile(
    r"does not\s+raise|never\s+raises|does not\s+throw",
    re.IGNORECASE,
)
SECTION_NAMES = frozenset({
    "Parameters",
    "Args",
    "Returns",
    "Raises",
    "Examples",
    "Notes",
    "Warnings",
    "Sources",
    "Attributes",
})
FABRICATED_DOC_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    (
        "annotated-representation boilerplate",
        re.compile(r"\bannotated representation\b", re.IGNORECASE),
    ),
    (
        "binding-operation parameter boilerplate",
        re.compile(r"Value supplied for `+[^`]+`+ to the documented binding operation\."),
    ),
    (
        "constructor-summary boilerplate",
        re.compile(r"Compute\s+init for `+[^`]+`+\."),
    ),
    (
        "ValueError-schema boilerplate",
        re.compile(
            r"If the JSON payload cannot be parsed or does not satisfy the `+ValueError`+ schema and invariants\."
        ),
    ),
    (
        "unspecified-constraint boilerplate",
        re.compile(r"If (?:constructor|supplied) inputs violate the documented .*?constraints\."),
    ),
    (
        "generic-identifier boilerplate",
        re.compile(r"Stable identifier used to select the required object or result entry\."),
    ),
    (
        "generic-date boilerplate",
        re.compile(r"Date used in the documented calculation or scheduling role\."),
    ),
    (
        "generic-sequence boilerplate",
        re.compile(r"Ordered input values consumed by the calculation in the documented representation\."),
    ),
    (
        "generic-selector boilerplate",
        re.compile(r"Supported selector string or enum value controlling the documented behavior\."),
    ),
    (
        "value-of-name boilerplate",
        re.compile(r"\bValue of `{1,2}[A-Za-z_][A-Za-z0-9_]*`{1,2}\."),
    ),
    (
        "compute-typename boilerplate",
        re.compile(r"\bCompute [A-Z][A-Za-z0-9_]+\."),
    ),
    (
        "generic-field-exposed boilerplate",
        re.compile(r"\bexposed by this\b", re.IGNORECASE),
    ),
    (
        "generic-compute-for boilerplate",
        re.compile(r"\bCompute \S+ for `"),
    ),
    (
        "generic-return-the-for boilerplate",
        re.compile(r"\bReturn the .+ for `[A-Za-z_][A-Za-z0-9_.]*`\."),
    ),
    (
        "generic-nan-sentinel boilerplate",
        re.compile(r"undefined results use ``None``, ``NaN``, or ``inf``"),
    ),
)
_RETURNS_SECTIONS = frozenset({"Returns"})
_RAISES_SECTIONS = frozenset({"Raises"})
_MARKUP_TRANSLATION = str.maketrans("", "", "`*_[]()")
_NEXT_PARAMETER_HEADER_RE = re.compile(
    r"^\s*(?:[-*]\s+`?[A-Za-z_][A-Za-z0-9_]*`?\s*(?:[-—:]\s+)|"
    r"`?[A-Za-z_][A-Za-z0-9_]*`?(?:\s*\([^)]*\))?\s*:)"
)
_ANY_FABRICATED_DOC_RE = re.compile(
    "|".join(
        f"(?i:{pattern.pattern})" if pattern.flags & re.IGNORECASE else f"(?:{pattern.pattern})"
        for _, pattern in FABRICATED_DOC_PATTERNS
    )
)


@cache
def _parameter_header_re(parameter: str) -> re.Pattern[str]:
    return re.compile(rf"^\s*(?:[-*]\s+)?`?{re.escape(parameter)}`?(?:\s*\([^)]*\))?\s*(?::|[-—])\s*(.*)$")


class DocumentationError:
    """A missing or insufficient Python API-documentation entry."""

    def __init__(self, path: Path, line: int, symbol: str, message: str) -> None:
        """Create one diagnostic bound to a public callable."""
        self.path = path
        self.line = line
        self.symbol = symbol
        self.message = message

    def format(self) -> str:
        """Render the diagnostic in compiler-style form."""
        return f"{self.path.relative_to(REPO_ROOT)}:{self.line}: {self.symbol}: {self.message}"


def callable_arguments(node: ast.FunctionDef | ast.AsyncFunctionDef) -> list[str]:
    """Return user-supplied argument names from one Python callable."""
    arguments = node.args
    names = [argument.arg for argument in arguments.posonlyargs + arguments.args + arguments.kwonlyargs]
    names = [name for name in names if name not in {"self", "cls"}]
    if arguments.vararg is not None:
        names.append(arguments.vararg.arg)
    if arguments.kwarg is not None:
        names.append(arguments.kwarg.arg)
    return names


def is_public_callable(node: ast.FunctionDef | ast.AsyncFunctionDef) -> bool:
    """Return whether one named callable is a documented public API entry.

    ``__call__`` counts because the main chart of a ``finstack_quant.reporting.accessors``
    helper is its call, which users write as ``obj.plot(...)``.
    """
    return node.name in {"__init__", "__call__"} or not node.name.startswith("_")


def is_section_heading(lines: list[str], index: int) -> bool:
    """Return whether one docstring line starts a supported NumPy- or Google-style section."""
    line = lines[index].strip()
    if line.rstrip(":") not in SECTION_NAMES:
        return False
    if line.endswith(":"):
        return True
    next_line = lines[index + 1].strip() if index + 1 < len(lines) else ""
    return bool(next_line) and not next_line.strip("-")


def _section_description_lines(lines: list[str], section_names: frozenset[str]) -> str | None:
    for index, line in enumerate(lines):
        if line.strip().rstrip(":") not in section_names:
            continue
        fragments: list[str] = []
        for continuation_index in range(index + 1, len(lines)):
            stripped = lines[continuation_index].strip()
            if continuation_index != index + 1 and is_section_heading(lines, continuation_index):
                break
            if not stripped or not stripped.strip("-"):
                continue
            fragments.append(stripped)
        description = " ".join(fragments).strip()
        if description:
            return description
    return None


def section_description(docstring: str, section_names: frozenset[str]) -> str | None:
    """Return the substantive content from one NumPy- or Google-style section."""
    return _section_description_lines(docstring.splitlines(), section_names)


def _has_summary_lines(lines: list[str]) -> bool:
    for line in lines:
        text = line.strip()
        if not text:
            continue
        return text.rstrip(":") not in SECTION_NAMES and len(text) >= 16
    return False


def has_summary(docstring: str) -> bool:
    """Return whether a docstring starts with a reader-facing summary."""
    return _has_summary_lines(docstring.splitlines())


def _example_prompts_lines(lines: list[str]) -> list[str]:
    for index, line in enumerate(lines):
        if line.strip().rstrip(":") != "Examples":
            continue
        prompts: list[str] = []
        for continuation_index in range(index + 1, len(lines)):
            if continuation_index != index + 1 and is_section_heading(lines, continuation_index):
                break
            stripped = lines[continuation_index].strip()
            if stripped.startswith(">>>"):
                prompts.append(stripped.removeprefix(">>>").strip())
        return prompts
    return []


def example_prompts(docstring: str) -> list[str]:
    """Return primary-prompt expressions from one Examples section."""
    if "Examples" not in docstring:
        return []
    return _example_prompts_lines(docstring.splitlines())


def _has_substantive_prompts(prompts: list[str]) -> bool:
    return any(
        LEGACY_EXAMPLE_PROMPT_RE.fullmatch(prompt) is None and EXAMPLE_SETUP_PROMPT_RE.fullmatch(prompt) is None
        for prompt in prompts
    )


def has_example(docstring: str) -> bool:
    """Return whether a docstring has a doctest-style usage example."""
    return bool(example_prompts(docstring))


def has_substantive_example(docstring: str) -> bool:
    """Reject import-only and legacy introspection-only doctests."""
    return _has_substantive_prompts(example_prompts(docstring))


def documents_nonraising_behavior(docstring: str) -> bool:
    """Return whether a docstring states that the callable does not raise."""
    return DOES_NOT_RAISE_RE.search(docstring) is not None


def returns_value(node: ast.FunctionDef | ast.AsyncFunctionDef) -> bool:
    """Return whether a callable's annotation indicates a user-visible result."""
    if node.name == "__init__":
        return False
    annotation = node.returns
    if annotation is None:
        return True
    if isinstance(annotation, ast.Constant) and annotation.value is None:
        return False
    return not (isinstance(annotation, ast.Name) and annotation.id.lower() == "none")


def is_class_or_static_method(node: ast.FunctionDef | ast.AsyncFunctionDef) -> bool:
    """Return whether a callable is a public class-level API entry point."""
    return any(
        isinstance(decorator, ast.Name) and decorator.id in {"classmethod", "staticmethod"}
        for decorator in node.decorator_list
    )


def _parameter_description_lines(lines: list[str], parameter: str) -> str | None:
    header = _parameter_header_re(parameter)
    for index, line in enumerate(lines):
        match = header.match(line)
        if match is None:
            continue
        fragments = [match.group(1)]
        header_indent = len(line) - len(line.lstrip())
        for continuation_index in range(index + 1, len(lines)):
            continuation = lines[continuation_index]
            stripped = continuation.strip()
            if not stripped:
                continue
            continuation_indent = len(continuation) - len(continuation.lstrip())
            if (
                continuation_indent <= header_indent and _NEXT_PARAMETER_HEADER_RE.match(continuation)
            ) or is_section_heading(lines, continuation_index):
                break
            if not stripped.strip("-"):
                continue
            fragments.append(stripped)
        description = " ".join(fragment for fragment in fragments if fragment).strip()
        if description:
            return description
    return None


def parameter_description(docstring: str, parameter: str) -> str | None:
    """Extract one NumPy- or Google-style parameter description."""
    if parameter not in docstring:
        return None
    return _parameter_description_lines(docstring.splitlines(), parameter)


def is_substantive(description: str) -> bool:
    """Reject empty, tautological, and implausibly short descriptions."""
    plain_text = description.translate(_MARKUP_TRANSLATION).strip()
    return len(plain_text) >= 16 and GENERIC_DESCRIPTION_RE.fullmatch(plain_text) is None


def fabricated_doc_messages(docstring: str) -> list[str]:
    """Return diagnostics for known generator-emitted documentation boilerplate."""
    normalized = " ".join(docstring.split())
    if _ANY_FABRICATED_DOC_RE.search(normalized) is None:
        return []
    return [message for message, pattern in FABRICATED_DOC_PATTERNS if pattern.search(normalized) is not None]


def is_private_fragment(path: Path) -> bool:
    """Return whether ``path`` is a private stub fragment such as ``_foo.pyi`` or ``_dir/foo.pyi``.

    Args:
        path: Stub or Python file; components are taken relative to the binding
            package when the file lives under it, otherwise only the file name counts.

    Returns:
        ``True`` when a non-dunder component of the path starts with ``_``.
    """
    resolved = path.resolve()
    try:
        parts = resolved.relative_to(PACKAGE_ROOT).with_suffix("").parts
    except ValueError:
        parts = (resolved.stem,)
    return any(part.startswith("_") and not part.startswith("__") for part in parts)


class PublicCallableVisitor:
    """Collect complete API-documentation errors without visiting private helpers."""

    def __init__(self, path: Path) -> None:
        """Prepare to inspect one stub or pure-Python module."""
        self.path = path
        self.errors: list[DocumentationError] = []
        self.scope: list[str] = []

    def inspect_fabricated_docs(self, docstring: str, line: int, symbol: str) -> None:
        """Reject known false boilerplate in one public documentation owner."""
        for message in fabricated_doc_messages(docstring):
            self.errors.append(DocumentationError(self.path, line, symbol, message))

    def inspect_module(self, tree: ast.Module) -> None:
        """Inspect module-level docs and every public class or callable."""
        if is_private_fragment(self.path):
            # The public module's `__init__.pyi` owns the module docs; a
            # fragment only contributes members.
            self.inspect_body(tree.body)
            return
        docstring = ast.get_docstring(tree)
        if docstring is None:
            self.errors.append(DocumentationError(self.path, 1, "module", "missing module docstring"))
        else:
            lines = docstring.splitlines()
            if not _has_summary_lines(lines):
                self.errors.append(DocumentationError(self.path, 1, "module", "missing substantive module summary"))
            else:
                prompts = _example_prompts_lines(lines) if "Examples" in docstring else []
                if not prompts:
                    self.errors.append(DocumentationError(self.path, 1, "module", "missing module usage example"))
                elif not _has_substantive_prompts(prompts):
                    self.errors.append(DocumentationError(self.path, 1, "module", "placeholder module usage example"))
            self.inspect_fabricated_docs(docstring, 1, "module")
        self.inspect_body(tree.body)

    def inspect_body(self, body: list[ast.stmt], class_docstring: str | None = None) -> None:
        """Inspect module and class members, excluding nested implementation helpers."""
        for node in body:
            if isinstance(node, ast.ClassDef):
                if not node.name.startswith("_"):
                    self.scope.append(node.name)
                    self.inspect_class(node)
                    self.scope.pop()
            elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and is_public_callable(node):
                self.inspect_callable(node, class_docstring)

    def inspect_class(self, node: ast.ClassDef) -> None:
        """Check a public class as the shared usage entry point for its methods."""
        docstring = ast.get_docstring(node)
        symbol = ".".join(self.scope)
        if docstring is None:
            self.errors.append(DocumentationError(self.path, node.lineno, symbol, "missing class docstring"))
        else:
            lines = docstring.splitlines()
            if not _has_summary_lines(lines):
                self.errors.append(
                    DocumentationError(self.path, node.lineno, symbol, "missing substantive class summary")
                )
            else:
                prompts = _example_prompts_lines(lines) if "Examples" in docstring else []
                if not prompts:
                    self.errors.append(
                        DocumentationError(self.path, node.lineno, symbol, "missing class usage example")
                    )
                elif not _has_substantive_prompts(prompts):
                    self.errors.append(
                        DocumentationError(self.path, node.lineno, symbol, "placeholder class usage example")
                    )
            self.inspect_fabricated_docs(docstring, node.lineno, symbol)
        self.inspect_body(node.body, docstring)

    def inspect_callable(
        self,
        node: ast.FunctionDef | ast.AsyncFunctionDef,
        class_docstring: str | None,
    ) -> None:
        """Check one public callable's complete IntelliSense documentation."""
        parameters = callable_arguments(node)
        symbol_name = "constructor" if node.name == "__init__" else node.name
        symbol = ".".join([*self.scope, symbol_name])
        owner_docstring = ast.get_docstring(node)
        docstring = owner_docstring
        if docstring is None and node.name == "__init__":
            docstring = class_docstring
        if docstring is None:
            self.errors.append(DocumentationError(self.path, node.lineno, symbol, "missing callable docstring"))
            return

        lines = docstring.splitlines()
        if not _has_summary_lines(lines):
            self.errors.append(
                DocumentationError(self.path, node.lineno, symbol, "missing substantive callable summary")
            )
        if owner_docstring is not None:
            self.inspect_fabricated_docs(owner_docstring, node.lineno, symbol)

        for parameter in parameters:
            description = _parameter_description_lines(lines, parameter) if parameter in docstring else None
            if description is None:
                self.errors.append(
                    DocumentationError(
                        self.path,
                        node.lineno,
                        symbol,
                        f"missing documentation for `{parameter}`",
                    )
                )
            elif not is_substantive(description):
                self.errors.append(
                    DocumentationError(
                        self.path,
                        node.lineno,
                        symbol,
                        f"documentation for `{parameter}` is not substantive",
                    )
                )

        if returns_value(node):
            description = _section_description_lines(lines, _RETURNS_SECTIONS) if "Returns" in docstring else None
            if description is None:
                self.errors.append(DocumentationError(self.path, node.lineno, symbol, "missing Returns section"))
            elif not is_substantive(description):
                self.errors.append(
                    DocumentationError(self.path, node.lineno, symbol, "Returns section is not substantive")
                )

        has_raises = "Raises" in docstring and _section_description_lines(lines, _RAISES_SECTIONS) is not None
        if not has_raises and not documents_nonraising_behavior(docstring):
            self.errors.append(
                DocumentationError(
                    self.path,
                    node.lineno,
                    symbol,
                    "callable without Raises must document that it does not raise",
                )
            )

        if not self.scope or is_class_or_static_method(node):
            prompts = _example_prompts_lines(lines) if "Examples" in docstring else []
            if not prompts:
                self.errors.append(DocumentationError(self.path, node.lineno, symbol, "missing callable usage example"))
            elif not _has_substantive_prompts(prompts):
                self.errors.append(
                    DocumentationError(self.path, node.lineno, symbol, "placeholder callable usage example")
                )


def public_callable_errors(path: Path) -> list[DocumentationError]:
    """Return complete API-documentation diagnostics for one Python API file."""
    visitor = PublicCallableVisitor(path)
    visitor.inspect_module(ast.parse(path.read_text(encoding="utf-8"), filename=str(path)))
    return visitor.errors


def parse_args() -> argparse.Namespace:
    """Parse optional Python API paths and diagnostic limits."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "paths",
        nargs="*",
        type=Path,
        help="Stub or Python files/directories to check; defaults to the binding package.",
    )
    parser.add_argument(
        "--max-errors",
        type=int,
        default=200,
        help="Maximum diagnostics to print before the summary (default: 200).",
    )
    return parser.parse_args()


def input_paths(requested: list[Path]) -> list[Path]:
    """Expand requested files/directories or the full Python binding package."""
    roots = requested or [PACKAGE_ROOT]
    paths: list[Path] = []
    for root in roots:
        path = (REPO_ROOT / root).resolve() if not root.is_absolute() else root
        if path.is_dir():
            paths.extend([*path.rglob("*.pyi"), *path.rglob("*.py")])
        elif path.suffix in {".py", ".pyi"}:
            paths.append(path)
        else:
            raise ValueError(f"not a Python API file or directory: {root}")
    return sorted(path for path in set(paths) if GENERATED_WIRE_TYPES not in path.parents)


def main() -> int:
    """Check every Python stub and pure-Python public module."""
    args = parse_args()
    try:
        paths = input_paths(args.paths)
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    errors = [error for path in paths for error in public_callable_errors(path)]
    if not errors:
        print(f"Python API documentation: clean ({len(paths)} files)")
        return 0

    for error in errors[: args.max_errors]:
        print(error.format(), file=sys.stderr)
    if len(errors) > args.max_errors:
        print(f"... {len(errors) - args.max_errors} additional documentation errors omitted", file=sys.stderr)
    print(f"Python API documentation: {len(errors)} error(s) in {len(paths)} files", file=sys.stderr)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
