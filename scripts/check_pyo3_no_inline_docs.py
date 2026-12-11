"""Require PyO3 runtime documentation to come from the Python stubs."""

from __future__ import annotations

import argparse
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
import re
import sys
from typing import NamedTuple

REPO_ROOT = Path(__file__).resolve().parents[1]
BINDINGS_ROOT = REPO_ROOT / "finstack-quant-py" / "src"

# Keep comments and literals intact so their delimiters never change a token tree.
_TOKEN = re.compile(
    r"(?P<doc>///(?!/)[^\n]*|/\*\*(?![*/]).*?\*/)"
    r"|(?P<comment>//[^\n]*|/\*.*?\*/)"
    r'|(?P<literal>\b(?:br|cr|r)(?P<hashes>\#*)".*?"(?P=hashes)'
    r'|(?:\bb|\bc)?"(?:\\.|[^"\\])*"'
    r"|(?:\bb)?'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])')"
    r"|(?P<word>[A-Za-z_]\w*)"
    r"|(?P<punct>::|->|[^\s])",
    re.DOTALL,
)
_PAIRED = {"(": ")", "[": "]", "{": "}"}
_ATTR_NAME = re.compile(r"^(?:(?:[A-Za-z_]\w*)?::)*([A-Za-z_]\w*)")
_STUB_DOC = re.compile(r"(?:(?:(?:\$?[A-Za-z_]\w*)?::)*pydoc!\(|\$[A-Za-z_]\w*$)")
_FIELD_ACCESSOR = re.compile(r"^pyo3\((?:[^,()]+,)*(?:get|set)(?:[,=)]|$)")
_METHOD_MACROS = frozenset({
    "label_enum",
    "py_builder_setters",
})
_CANDIDATE_MARKERS = ("///", "/**", "doc", "MODULE_DOC", "create_exception")
_SCAN_TRIGGERS = frozenset({"const", "create_exception", "setattr", *_METHOD_MACROS})


class Token(NamedTuple):
    """A significant Rust token and its character offset in the source."""

    value: str
    kind: str
    offset: int


@dataclass(frozen=True)
class Finding:
    """Inline runtime documentation at a Rust source location."""

    line: int
    owner: str


def _tokens(source: str) -> list[Token]:
    return [
        Token(match[0], kind or "", match.start())
        for match in _TOKEN.finditer(source)
        if (kind := match.lastgroup) != "comment"
    ]


def _token_tree(tokens: list[Token]) -> tuple[dict[int, int], list[int]]:
    """Map each opening delimiter to its close and each token to its enclosing opener."""
    ends = {}
    parents = []
    stack: list[int] = []
    for index, token in enumerate(tokens):
        parents.append(stack[-1] if stack else -1)
        if token.value in _PAIRED:
            stack.append(index)
        elif stack and token.value == _PAIRED[tokens[stack[-1]].value]:
            ends[stack.pop()] = index
    return ends, parents


def _attribute_items(tokens: list[Token], ends: dict[int, int], start: int, end: int) -> Iterator[str]:
    """Yield attributes inside cfg_attr while skipping the condition."""
    if start + 1 < end and tokens[start].value == "cfg_attr" and ends.get(start + 1) == end - 1:
        item_start = index = start + 2
        condition = True
        while index < end - 1:
            if tokens[index].value == ",":
                if not condition and item_start < index:
                    yield from _attribute_items(tokens, ends, item_start, index)
                condition = False
                item_start = index + 1
            index = ends.get(index, index) + 1
        if not condition and item_start < end - 1:
            yield from _attribute_items(tokens, ends, item_start, end - 1)
    else:
        yield "".join(part.value for part in tokens[start:end])


def _decorate(tokens: list[Token], ends: dict[int, int]) -> tuple[dict[int, list[str]], dict[int, list[int]]]:
    """Group Rust attributes and doc comments by the item token they precede."""
    attrs: dict[int, list[str]] = {}
    inline: dict[int, list[int]] = {}
    index = 0
    while index < len(tokens):
        owner_attrs = []
        owner_docs = []
        while index < len(tokens):
            token = tokens[index]
            if token.kind == "doc":
                owner_docs.append(token.offset)
                index += 1
            elif token.value == "#" and index + 1 in ends and tokens[index + 1].value == "[":
                end = ends[index + 1]
                for attr in _attribute_items(tokens, ends, index + 2, end):
                    owner_attrs.append(attr)
                    if attr.startswith("doc=") and not _STUB_DOC.match(attr[4:]):
                        owner_docs.append(token.offset)
                index = end + 1
            else:
                break
        if index < len(tokens):
            if owner_attrs:
                attrs[index] = owner_attrs
            if owner_docs:
                inline[index] = owner_docs
        index += 1
    return attrs, inline


def _py_method_scopes(tokens: list[Token], attrs: dict[int, list[str]], parents: list[int]) -> set[int]:
    scopes = set()
    for index, attributes in attrs.items():
        if any((m := _ATTR_NAME.match(attr)) and m[1] == "pymethods" for attr in attributes):
            for body in range(index + 1, len(tokens)):
                if parents[body] != parents[index]:
                    continue
                if tokens[body].value == "{":
                    scopes.add(body)
                    break
                if tokens[body].value == ";":
                    break
    return scopes


def _owner(tokens: list[Token], index: int) -> str:
    """Use the item's Rust name when available."""
    for i in range(index, min(index + 10, len(tokens) - 1)):
        if tokens[i].value in {"struct", "enum", "fn", "const"}:
            return tokens[i + 1].value
        if tokens[i].value in {"=>", "->", "=", ";", "{"}:
            break
    return tokens[index].value


def find_inline_docs(path: Path) -> list[Finding]:
    """Find Rust prose attached to a PyO3 owner or generated by a binding macro."""
    source = path.read_text(encoding="utf-8")
    if not any(marker in source for marker in _CANDIDATE_MARKERS):
        return []
    tokens = _tokens(source)
    ends, parents = _token_tree(tokens)
    attrs, inline = _decorate(tokens, ends)
    methods = _py_method_scopes(tokens, attrs, parents)
    macros = []
    findings = []

    def line_of(offset: int) -> int:
        return source.count("\n", 0, offset) + 1

    for start, token in enumerate(tokens):
        if token.value not in _SCAN_TRIGGERS:
            continue
        tail = tokens[start + 1 : start + 4]
        if token.value == "const" and tail and tail[0].value == "MODULE_DOC":
            findings.append(Finding(line_of(token.offset), "MODULE_DOC"))
        if token.value in _METHOD_MACROS and tail and tail[0].value == "!" and start + 2 in ends:
            macros.append((start + 2, ends[start + 2]))
        if token.value == "create_exception" and tail and tail[0].value == "!" and start + 2 in ends:
            opener = start + 2
            close = ends[opener]
            commas = [
                index for index in range(opener + 1, close) if parents[index] == opener and tokens[index].value == ","
            ]
            if len(commas) >= 3 and commas[2] + 1 < close:
                doc = "".join(part.value for part in tokens[commas[2] + 1 : close]).removesuffix(",")
                if not _STUB_DOC.match(doc):
                    findings.append(Finding(line_of(tokens[commas[2] + 1].offset), "create_exception!"))
        if (
            token.value == "setattr"
            and len(tail) == 3
            and [part.value for part in tail] == ["(", '"__doc__"', ","]
            and start + 4 < len(tokens)
            and (tokens[start + 4].kind == "literal" or tokens[start + 4].value == "concat")
        ):
            findings.append(Finding(line_of(tokens[start + 4].offset), "module __doc__"))
    for index, offsets in inline.items():
        attributes = attrs.get(index, [])
        names = {m[1] for attr in attributes if (m := _ATTR_NAME.match(attr))}
        if (
            names & {"pyclass", "pyfunction"}
            or any(_FIELD_ACCESSOR.match(attr) for attr in attributes)
            or parents[index] in methods
            or any(lo < index < hi for lo, hi in macros)
        ):
            findings.append(Finding(line_of(offsets[0]), _owner(tokens, index)))
    return sorted(set(findings), key=lambda finding: (finding.line, finding.owner))


def main() -> int:
    """Check the bindings or the supplied source paths."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_args()
    paths = args.paths or [BINDINGS_ROOT]
    files = sorted({item for path in paths for item in (path.rglob("*.rs") if path.is_dir() else [path])})
    if not files or any(not path.is_file() or path.suffix != ".rs" for path in files):
        parser.error("supply Rust source files or directories containing them")
    count = 0
    for path in files:
        for finding in find_inline_docs(path):
            count += 1
            display_path = path.relative_to(REPO_ROOT) if path.is_relative_to(REPO_ROOT) else path
            sys.stderr.write(
                f"{display_path}:{finding.line}: {finding.owner}: source Python docs from its .pyi stub with pydoc!\n"
            )
    sys.stdout.write(f"PyO3 runtime documentation: {count} inline doc finding(s) in {len(files)} files\n")
    return int(count > 0)


if __name__ == "__main__":
    raise SystemExit(main())
