"""Require a recorded origin for every test data file in a ledgered directory.

A fixed expectation is only as good as what backs it (ADR 0039). The ledger
`scripts/golden/reference/fixtures.toml` records, for each test data file it
names, one of three origins:

- `generator.<name>`: `scripts/golden/reference/<name>.py` recomputes the
  file's expected values without the engine.
- `unverified`: the file holds expected values and no checked-in calculation
  produces them.
- `earlier`: the file predates the ledger and has not been classified.

The check fails when a listed file is missing, a file is listed twice, a named
generator does not exist, or a data file sits in a directory the ledger covers
without being listed. A directory is covered once the ledger lists any file in
it, so a new fixture beside ledgered ones must be given an origin.

The `fixture-origins` pre-commit hook runs it.
"""

from __future__ import annotations

from pathlib import Path
import sys
import tomllib

REPO_ROOT = Path(__file__).resolve().parent.parent
LEDGER = "scripts/golden/reference/fixtures.toml"
GENERATORS = "scripts/golden/reference"
DATA_SUFFIXES = frozenset({".csv", ".in", ".json", ".txt"})


def origins(ledger: dict[str, object]) -> list[tuple[str, str]]:
    """Return `(origin, path)` for every file the ledger lists.

    Args:
        ledger: Parsed ledger. `unverified` and `earlier` are tables with a
            `files` list of repository-relative paths; `generator` maps a
            script name to such a table.

    Returns:
        One pair per listed path, with the origin spelled `unverified`,
        `earlier` or `generator.<name>`.

    Raises:
        TypeError: A table is not shaped as described.
    """
    tables: list[tuple[str, object]] = [(key, ledger.get(key, {})) for key in ("unverified", "earlier")]
    generators = ledger.get("generator", {})
    if not isinstance(generators, dict):
        raise TypeError("`generator` must be a table of script names")
    tables.extend((f"generator.{name}", table) for name, table in generators.items())
    pairs = []
    for origin, table in tables:
        files = table.get("files", []) if isinstance(table, dict) else None
        if not isinstance(files, list) or not all(isinstance(item, str) for item in files):
            raise TypeError(f"`{origin}` must be a table with a `files` list of paths")
        pairs.extend((origin, path) for path in files)
    return pairs


def findings(root: Path, pairs: list[tuple[str, str]]) -> list[str]:
    """Return one message per ledger defect.

    Args:
        root: Repository root the relative paths resolve against.
        pairs: `(origin, path)` pairs from `origins`.

    Returns:
        Messages for missing files, duplicate listings, missing generator
        scripts and unlisted data files in covered directories, sorted.
    """
    found = []
    listed: dict[str, str] = {}
    for origin, path in pairs:
        if path in listed:
            found.append(f"{path}: listed under both `{listed[path]}` and `{origin}`")
        listed[path] = origin
        if not (root / path).is_file():
            found.append(f"{path}: listed under `{origin}` but the file does not exist")
        name = origin.removeprefix("generator.")
        if name != origin and not (root / GENERATORS / f"{name}.py").is_file():
            found.append(f"{path}: generator `{GENERATORS}/{name}.py` does not exist")
    for directory in sorted({str(Path(path).parent) for path in listed}):
        folder = root / directory
        if not folder.is_dir():
            continue
        for entry in sorted(folder.iterdir()):
            relative = f"{directory}/{entry.name}"
            if entry.is_file() and entry.suffix in DATA_SUFFIXES and relative not in listed:
                found.append(f"{relative}: data file in a ledgered directory has no origin in {LEDGER}")
    return sorted(set(found))


def main() -> int:
    """Check the repository's ledger and print each defect.

    Returns:
        Process exit status: 0 when the ledger is consistent, 1 otherwise.
    """
    pairs = origins(tomllib.loads((REPO_ROOT / LEDGER).read_text(encoding="utf-8")))
    found = findings(REPO_ROOT, pairs)
    for line in found:
        print(line)
    if found:
        print(f"{len(found)} fixture origin problem(s).", file=sys.stderr)
        return 1
    print(f"{len(pairs)} test data files have a recorded origin.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
