"""Reject engine and binding files that name the component registry or the docs site.

The dependency runs one way. `finstack-quant-ui/` and `docs-site/` read the
Rust crates and the Python and WASM bindings: their schemas, example inputs,
test fixtures and built packages. Nothing under `finstack-quant/`,
`finstack-quant-py/` or `finstack-quant-wasm/` reads them back. A Rust, Python
or WASM test that loaded a registry fixture would make the optional
presentation layer a dependency of the engine (ADR 0017) and would break when
the registry is removed (`docs/REMOVING_THE_UI.md`).

Every tracked text file in those three trees is scanned, in code, comments and
prose alike, for the directory names `finstack-quant-ui` and `docs-site`. Input
that an engine test and the registry both need lives in the engine tree, and
the registry reads it there.

One file is allowed: `finstack-quant-py/tests/parity/test_zero_trace_invariants.py`
scans the whole repository for retired names, the registry and the docs site
included, so it names both by design.

The `ui-boundary` pre-commit hook runs it.
"""

from __future__ import annotations

from collections.abc import Iterable
from pathlib import Path
import shutil
import subprocess
import sys

REPO_ROOT = Path(__file__).resolve().parent.parent
ENGINE_TREES = ("finstack-quant", "finstack-quant-py", "finstack-quant-wasm")
PRESENTATION_NAMES = (b"finstack-quant-ui", b"docs-site")
ALLOWED = ("finstack-quant-py/tests/parity/test_zero_trace_invariants.py",)


def tracked_files(root: Path) -> list[str]:
    """Return the repository-relative path of every tracked file in the engine trees."""
    git = shutil.which("git")
    if git is None:
        raise SystemExit("git is not on PATH")
    listing = subprocess.run(  # noqa: S603 -- resolved git executable with a fixed subcommand; no shell.
        [git, "ls-files", "-z", "--", *ENGINE_TREES],
        cwd=root,
        check=True,
        capture_output=True,
    ).stdout
    return [name.decode("utf-8") for name in listing.split(b"\0") if name]


def findings(root: Path, files: Iterable[str]) -> list[str]:
    """Return `path:line: text` for every line in `files` that names the registry or the docs site.

    Args:
        root: Repository root the relative paths resolve against.
        files: Repository-relative paths, with forward slashes, of the files to scan.
            Files in `ALLOWED`, missing files and binary files are skipped.

    Returns:
        One entry per offending line, in the order the files were given.
    """
    found = []
    for relative in files:
        path = root / relative
        if relative in ALLOWED or not path.is_file():
            continue
        data = path.read_bytes()
        if b"\0" in data or not any(name in data for name in PRESENTATION_NAMES):
            continue
        found.extend(
            f"{relative}:{number}: {line.decode('utf-8', errors='replace').strip()[:160]}"
            for number, line in enumerate(data.splitlines(), start=1)
            if any(name in line for name in PRESENTATION_NAMES)
        )
    return found


def main(root: Path = REPO_ROOT, files: Iterable[str] | None = None) -> int:
    """Print every violation and return a non-zero exit status when any exist."""
    found = findings(root, tracked_files(root) if files is None else files)
    if found:
        print("The engine and its bindings must not name finstack-quant-ui or docs-site.")
        print("The registry reads the engine; an engine file that reads it back makes it a dependency.")
        print(f"Move shared input into the engine tree. Only {' and '.join(ALLOWED)} may name them")
        print("(ARCHITECTURE.md, 'Dependency direction').")
        print("\n".join(found))
        return 1
    print("UI boundary check passed: no engine or binding file names the registry or the docs site.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
