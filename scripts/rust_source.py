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
_CODE_EXIT = re.compile(r"//|/\*|\"|'(?:\\(?:u\{[0-9A-Fa-f_]+\}|x[0-9A-Fa-f]{2}|.)|[^\\'\n])'")
_BLOCK_DELIMITER = re.compile(r"/\*|\*/")
# A double-quoted literal body runs to the first unescaped quote; an escape
# consumes the next character, newline included.
_LITERAL_BODY_DQ = re.compile(r'(?:[^"\\]|\\[\s\S])*"')
_WORD_CHAR = re.compile(r"\w")


def _is_word(ch: str) -> bool:
    return (ch == "_" or ch.isalnum()) if ch.isascii() else _WORD_CHAR.match(ch) is not None


def _blank(text: str) -> str:
    if "\n" not in text:
        return " " * len(text)
    return "\n".join(" " * len(part) for part in text.split("\n"))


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
        ch = source[start]
        if ch == "/":
            pieces.append(source[index:start])
            if source[start + 1] == "/":
                end = source.find("\n", start + 2)
                end = length if end < 0 else end
                pieces.append(" " * (end - start))
            else:
                depth = 1
                end = length
                for delimiter in _BLOCK_DELIMITER.finditer(source, start + 2):
                    depth += 1 if delimiter.group() == "/*" else -1
                    if depth == 0:
                        end = delimiter.end()
                        break
                pieces.append(_blank(source[start:end]))
        elif ch == "'":
            end = token.end()
            pieces.append(source[index:start])
            pieces.append("'" + " " * (end - start - 2) + "'")
        else:
            p = start
            min_p = max(index, start - 255)
            while p > min_p and source[p - 1] == "#":
                p -= 1
            raw_start = -1
            if p > index and source[p - 1] == "r":
                if p - 2 >= index and source[p - 2] in ("b", "c") and (p - 2 == 0 or not _is_word(source[p - 3])):
                    raw_start = p - 2
                elif p - 1 == 0 or not _is_word(source[p - 2]):
                    raw_start = p - 1
            if raw_start >= 0:
                pieces.append(source[index:raw_start])
                close = '"' + "#" * (start - p)
                end = source.find(close, start + 1)
                end = length if end < 0 else end + len(close)
                pieces.append(_blank(source[raw_start:end]))
            else:
                if start > index and source[start - 1] in ("b", "c"):
                    pieces.append(source[index : start - 1])
                    pieces.append(' "')
                else:
                    pieces.append(source[index:start])
                    pieces.append('"')
                quote = start + 1
                body = _LITERAL_BODY_DQ.match(source, quote)
                if body is None:
                    pieces.append(_blank(source[quote:]))
                    end = length
                else:
                    pieces.append(_blank(source[quote : body.end() - 1]))
                    pieces.append('"')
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
