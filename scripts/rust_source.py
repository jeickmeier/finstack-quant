"""Shared reading of hand-written Rust sources for the repository checkers.

`check_loc.py` and `check_lint_suppressions.py` both measure production Rust:
the files under each crate's `src/`, minus test-only files (a module's
`tests.rs` and anything under a `tests/` directory), generated code, and the
items under test-only attributes.
"""

from __future__ import annotations

from collections.abc import Iterator
import os
from pathlib import Path
import re

# Directories that hold hand-written Rust crates, relative to the repository root.
SOURCE_ROOTS = ("finstack-quant", "finstack-quant-py/src", "finstack-quant-wasm/src")
# `tests` covers both a crate's integration tests and test-only module files
# under `src/` (`#[cfg(test)] #[path = "tests/x.rs"] mod x_tests;`).
SKIPPED_DIRS = {"target", "node_modules", "pkg", "pkg-node", "tests", "generated", "__pycache__"}
TEST_ATTRIBUTE_RE = re.compile(r"^\s*#\[\s*(?:[A-Za-z_]\w*::)*test\b[^\]]*\]\s*$")
CFG_RE = re.compile(r"^\s*#\[\s*cfg\s*\((?P<predicate>.*)\)\s*\]\s*$")

# The next token that leaves ordinary code, tried in this order at each offset.
# A raw string's `r`/`br`/`cr` must not continue an identifier (`\w` is exactly
# `str.isalnum()` plus `_`). A quote starts a character literal only when a
# complete one-character literal follows; otherwise it is a lifetime and stays
# code.
_CODE_EXIT = re.compile(
    r'(?<!\w)(?P<raw>[bc]?r(?P<hashes>#{0,255})")'
    r"|(?P<line>//)"
    r"|(?P<block>/\*)"
    r'|(?P<string>[bc]?")'
    r"|(?P<char>'(?:\\(?:u\{[0-9A-Fa-f_]+\}|x[0-9A-Fa-f]{2}|.)|[^\\'\n])')"
)
_BLOCK_DELIMITER = re.compile(r"/\*|\*/")
# A literal body runs to the first unescaped delimiter; an escape consumes the
# next character, newline included.
_LITERAL_BODY = {
    '"': re.compile(r'(?:[^"\\]|\\[\s\S])*"'),
    "'": re.compile(r"(?:[^'\\]|\\[\s\S])*'"),
}
_NOT_NEWLINE = re.compile(r"[^\n]")


def _blank(text: str) -> str:
    return _NOT_NEWLINE.sub(" ", text)


def mask_non_code(source: str) -> str:
    """Mask comments and Rust literals while preserving character offsets and newlines.

    It handles nested block comments, ordinary/byte/C strings, raw strings,
    character literals, and lifetimes.

    Every masked character except a newline becomes a space. Raw strings are
    masked whole; comments are masked with their delimiters; ordinary and byte
    strings and character literals keep their quotes (a byte string's `b` is
    masked). An unterminated comment or literal is masked to the end.
    """
    pieces: list[str] = []
    length = len(source)
    index = 0
    while (token := _CODE_EXIT.search(source, index)) is not None:
        start = token.start()
        pieces.append(source[index:start])
        if token.group("raw") is not None:
            close = f'"{token.group("hashes")}'
            end = source.find(close, token.end())
            end = length if end < 0 else end + len(close)
            pieces.append(_blank(source[start:end]))
        elif token.group("line") is not None:
            end = source.find("\n", token.end())
            end = length if end < 0 else end
            pieces.append(_blank(source[start:end]))
        elif token.group("block") is not None:
            depth = 1
            end = length
            for delimiter in _BLOCK_DELIMITER.finditer(source, token.end()):
                depth += 1 if delimiter.group() == "/*" else -1
                if depth == 0:
                    end = delimiter.end()
                    break
            pieces.append(_blank(source[start:end]))
        else:
            quote = start + 1 if token.group("char") is not None or source[start] == '"' else start + 2
            if quote == start + 2:
                pieces.append(" ")
            pieces.append(source[quote - 1])
            body = _LITERAL_BODY[source[quote - 1]].match(source, quote)
            if body is None:
                pieces.append(_blank(source[quote:]))
                end = length
            else:
                pieces.append(_blank(source[quote : body.end() - 1]))
                pieces.append(source[body.end() - 1])
                end = body.end()
        index = end
    pieces.append(source[index:])
    return "".join(pieces)


def split_top_level(value: str) -> list[str]:
    """Split a comma-delimited Rust list while respecting token groups."""
    parts: list[str] = []
    stack: list[str] = []
    closers = {"(": ")", "[": "]", "{": "}"}
    start = 0
    for index, character in enumerate(value):
        if character in closers:
            stack.append(closers[character])
        elif stack and character == stack[-1]:
            stack.pop()
        elif character == "," and not stack:
            parts.append(value[start:index].strip())
            start = index + 1
    parts.append(value[start:].strip())
    return [part for part in parts if part]


def is_test_file(path: Path) -> bool:
    """Return whether a Rust file is a module's sibling test file (`tests.rs`)."""
    return path.name == "tests.rs"


def iter_rust_sources(root: Path) -> list[Path]:
    """Hand-written, non-test Rust files under each crate's `src/` directory, sorted."""
    files: list[Path] = []
    for source_root in SOURCE_ROOTS:
        base = root / source_root
        if not base.is_dir():
            continue
        for current, dirnames, filenames in os.walk(base):
            dirnames[:] = sorted(d for d in dirnames if d not in SKIPPED_DIRS and not d.startswith("."))
            current_path = Path(current)
            if "src" not in current_path.relative_to(root).parts:
                continue
            for filename in sorted(filenames):
                path = current_path / filename
                if path.suffix == ".rs" and not is_test_file(path):
                    files.append(path)
    return files


def is_test_only_attribute(line: str) -> bool:
    """Return whether a line is an attribute that makes the next item test-only.

    `#[test]`-style attributes, `#[cfg(test)]` and `#[cfg(all(test, ...))]`
    qualify; `#[cfg(not(test))]` and `#[cfg(any(test, ...))]` do not, because
    that code also compiles outside tests.
    """
    if TEST_ATTRIBUTE_RE.match(line):
        return True
    match = CFG_RE.match(line)
    if match is None:
        return False
    predicate = re.sub(r"\s+", "", match.group("predicate"))
    if predicate == "test":
        return True
    return (
        predicate.startswith("all(")
        and "not(test" not in predicate
        and re.search(r"(?<![\w(])test(?!\w)", predicate[4:]) is not None
    )


def production_lines(path: Path) -> Iterator[tuple[int, str]]:
    """Yield `(line_number, line)` for a file's lines outside test-only items.

    Items are delimited by brace depth; braces in strings and comments are not
    special-cased, which the formatted sources in this workspace do not need.
    """
    skipping = False
    started = False
    depth = 0
    with path.open("r", encoding="utf-8", errors="ignore") as handle:
        for number, line in enumerate(handle, start=1):
            if skipping:
                if not started:
                    if "{" in line:
                        started = True
                        depth = line.count("{") - line.count("}")
                        if depth <= 0:
                            skipping = started = False
                    elif ";" in line:
                        skipping = False
                else:
                    depth += line.count("{") - line.count("}")
                    if depth <= 0:
                        skipping = started = False
                continue
            if is_test_only_attribute(line):
                skipping = True
                started = False
                depth = 0
                continue
            yield number, line
