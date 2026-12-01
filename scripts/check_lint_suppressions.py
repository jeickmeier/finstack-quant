"""Fail on lint suppressions and test-file names the Rust rules forbid.

`AGENTS.md`, `.agents/rules/rust/code-standards.md` and
`.agents/rules/rust/testing-standards.md` allow, in production Rust:

- no `#[allow(...)]` or `#[expect(...)]` of `clippy::too_many_arguments`,
  `clippy::expect_used`, `clippy::unwrap_used`, `dead_code`,
  `unused_imports` or `missing_docs`: a function with more than seven inputs
  takes a params struct, unused code and imports are deleted (or `cfg`-gated
  when platform-specific), fallible calls propagate errors, and public items
  are documented. Conditional attributes are checked when they can apply to
  production code;
- no sibling test file named other than `tests.rs` (`*_tests.rs`,
  `tests_*.rs`): test-only module files are a module's `tests.rs` or live
  under a `tests/` directory.

Test-only items (`#[cfg(test)]`, `#[test]`), test files and the dev-only
fixture crates (`DEV_ONLY_CRATES`, dev-dependencies of the tests only) are
exempt.
`scripts/lint_suppressions_backlog.txt` lists the suppressions not yet
removed, by `path: lint`; a finding it lists is tolerated, and an entry that no
longer matches a finding fails, so the list only shrinks. `--report` lists the
findings without failing.
"""

from __future__ import annotations

import argparse
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from rust_source import SOURCE_ROOTS, iter_rust_sources, mask_non_code, split_top_level

FORBIDDEN = (
    "clippy::too_many_arguments",
    "clippy::expect_used",
    "clippy::unwrap_used",
    "dead_code",
    "unused_imports",
    "missing_docs",
)
# Dev-dependency-only crates: their helpers panic on malformed fixtures by design.
DEV_ONLY_CRATES = ("finstack-quant/valuations/test-support/", "finstack-quant/test-utils/")
_SUPPRESSION_NAME = re.compile(r"\b(?:allow|expect)\b")
_ATTRIBUTE = re.compile(r"#\s*(?P<inner>!)?\s*\[")
_IDENTIFIER = r"(?:r#)?[A-Za-z_]\w*"
_META = re.compile(rf"(?P<name>{_IDENTIFIER}(?:\s*::\s*{_IDENTIFIER})*)(?:\s*\((?P<args>.*)\))?", re.DOTALL)
_DELIMITERS = re.compile(r"[()\[\]{}]")
_ITEM_BOUNDARY = re.compile(r"[([{,;}]")
_BRACES = re.compile(r"[{}]")
_CLOSER = {"[": "]", "(": ")", "{": "}"}


@dataclass(frozen=True)
class Attribute:
    """One attribute's spelling and source range outside comments and literals."""

    start: int
    end: int
    inner: bool
    body: str


def _group_end(code: str, opener: int) -> int:
    stack: list[str] = []
    for token in _DELIMITERS.finditer(code, opener):
        delimiter = token[0]
        if delimiter in _CLOSER:
            stack.append(_CLOSER[delimiter])
        elif stack and delimiter == stack[-1]:
            stack.pop()
            if not stack:
                return token.end()
    return len(code)


def _attribute_groups(code: str) -> Iterator[list[Attribute]]:
    group: list[Attribute] = []
    end = 0
    for opener in _ATTRIBUTE.finditer(code):
        if opener.start() < end:
            continue
        if group and code[end : opener.start()].strip():
            yield group
            group = []
        end = _group_end(code, opener.end() - 1)
        group.append(Attribute(opener.start(), end, bool(opener["inner"]), code[opener.end() : end - 1]))
    if group:
        yield group


def _meta(value: str) -> tuple[str, list[str]]:
    match = _META.fullmatch(value.strip())
    if match is None:
        return "", []
    return "".join(match["name"].split()).replace("r#", ""), split_top_level(match["args"] or "")


def _production_condition(value: str) -> bool | None:
    """Evaluate what is decidable with `test` disabled and other cfgs unknown."""
    name, args = _meta(value)
    if name in {"test", "false"}:
        return False
    if name == "true":
        return True
    if name == "not" and len(args) == 1:
        inner = _production_condition(args[0])
        return None if inner is None else not inner
    if name in {"all", "any"}:
        conditions = [_production_condition(arg) for arg in args]
        deciding = name == "any"
        if deciding in conditions:
            return deciding
        if None not in conditions:
            return not deciding
    return None


def _production_meta(value: str, certain: bool = True) -> Iterator[tuple[str, list[str], bool]]:
    name, args = _meta(value)
    if name != "cfg_attr":
        yield name, args, certain
    elif args and (condition := _production_condition(args[0])) is not False:
        for child in args[1:]:
            yield from _production_meta(child, certain and condition is True)


def _test_only(metadata: list[tuple[str, list[str], bool]]) -> bool:
    return any(
        certain
        and (
            name.rsplit("::", 1)[-1] == "test"
            or (name == "cfg" and len(args) == 1 and _production_condition(args[0]) is False)
        )
        for name, args, certain in metadata
    )


def _item_end(code: str, start: int) -> int:
    # A test-only item ends at its body, terminator, or enclosing delimiter.
    while (token := _ITEM_BOUNDARY.search(code, start)) is not None:
        if token[0] not in "([":
            return _group_end(code, token.start()) if token[0] == "{" else token.end()
        start = _group_end(code, token.start())
    return len(code)


def _scope_end(code: str, start: int) -> int:
    depth = 0
    for token in _BRACES.finditer(code, start):
        if token[0] == "}" and depth == 0:
            return token.end()
        depth += 1 if token[0] == "{" else -1
    return len(code)


def _suppressions(code: str) -> Iterator[tuple[int, set[str]]]:
    test_end = 0
    for group in _attribute_groups(code):
        if group[0].start < test_end:
            continue
        expanded = [(attr, list(_production_meta(attr.body))) for attr in group]
        if any(attr.inner and _test_only(meta) for attr, meta in expanded):
            test_end = _scope_end(code, group[-1].end)
            continue
        item_test_only = any(not attr.inner and _test_only(meta) for attr, meta in expanded)
        if item_test_only:
            test_end = _item_end(code, group[-1].end)
        for attr, metadata in expanded:
            if not item_test_only or attr.inner:
                lints = {
                    "".join(arg.split()).replace("r#", "")
                    for name, args, _ in metadata
                    if name in {"allow", "expect"}
                    for arg in args
                }
                if lints:
                    yield attr.start, lints


def suppression_findings(root: Path) -> list[str]:
    """Every forbidden suppression in production Rust, as `path:line: message`."""
    found: list[str] = []
    for path in iter_rust_sources(root):
        rel = path.relative_to(root).as_posix()
        if rel.startswith(DEV_ONLY_CRATES):
            continue
        source = path.read_text(encoding="utf-8")
        if _SUPPRESSION_NAME.search(source) is None:
            continue
        for offset, lints in _suppressions(mask_non_code(source)):
            number = source.count("\n", 0, offset) + 1
            found.extend(f"{rel}:{number}: suppresses {lint}" for lint in FORBIDDEN if lint in lints)
    return found


def test_file_findings(root: Path) -> list[str]:
    """Every `*_tests.rs` or `tests_*.rs` under a crate's `src/`, outside `tests/`."""
    found: list[str] = []
    for source_root in SOURCE_ROOTS:
        base = root / source_root
        if not base.is_dir():
            continue
        for path in sorted({*base.rglob("*_tests.rs"), *base.rglob("tests_*.rs")}):
            parts = path.relative_to(root).parts
            if "src" in parts and "target" not in parts and "tests" not in parts:
                found.append(
                    f"{path.relative_to(root).as_posix()}: rename to the module's tests.rs or move under tests/"
                )
    return found


def load_backlog(root: Path) -> set[tuple[str, str]]:
    """The `(path, lint)` pairs `scripts/lint_suppressions_backlog.txt` tolerates."""
    path = root / "scripts" / "lint_suppressions_backlog.txt"
    if not path.is_file():
        return set()
    entries = set()
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        file, lint, _reason = (part.strip() for part in line.split(": ", 2))
        entries.add((file, lint))
    return entries


def apply_backlog(found: list[str], backlog: set[tuple[str, str]]) -> list[str]:
    """Drop findings the backlog tolerates; report backlog entries that match none."""
    remaining = []
    matched = set()
    for finding in found:
        match = re.match(r"^(?P<path>[^:]+):\d+: suppresses (?P<lint>\S+)$", finding)
        key = (match["path"], match["lint"]) if match else None
        if key in backlog:
            matched.add(key)
        else:
            remaining.append(finding)
    remaining.extend(
        f"{path}: backlog entry for {lint} matches no suppression; delete it from scripts/lint_suppressions_backlog.txt"
        for path, lint in sorted(backlog - matched)
    )
    return remaining


def main(argv: list[str] | None = None) -> int:
    """Print the findings; exit 1 on any unless `--report`."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--report", action="store_true", help="list findings without failing")
    args = parser.parse_args(argv)
    root = Path(__file__).resolve().parent.parent
    found = apply_backlog(suppression_findings(root), load_backlog(root)) + test_file_findings(root)
    for finding in found:
        print(finding)
    if found:
        print(f"{len(found)} forbidden lint suppression(s) or test-file name(s) in production Rust.")
        return 0 if args.report else 1
    print("No forbidden lint suppressions or test-file names in production Rust.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
