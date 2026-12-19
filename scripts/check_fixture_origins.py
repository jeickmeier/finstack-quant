"""Require a recorded, verified origin for every test data file in ledgered directories.

A fixed expectation is only as good as what backs it (ADR 0039). The ledger
`scripts/golden/reference/fixtures.toml` records, for every test data file it
covers, one of five origins (with ``unverified`` explicitly banned):

- ``inputs``: pure market/instrument input fixtures, schema contract samples,
  canonical wire fixtures, or host configuration files containing no computed
  expected outcomes.
- ``vendor``: captured vendor screens (e.g. Bloomberg) or published textbook
  tables (e.g. Hull-White 2004).
- ``earlier``: archived historical baselines pre-dating this ledger.
- ``generator.<name>``: ``scripts/golden/reference/<name>.py`` recomputes the
  file's expected values without importing ``finstack_quant`` or writing files.
- ``external_generator.<name>``: an in-tree non-``reference/`` script
  (e.g. QuantLib parity or R/Python golden generator) named by ``script``.

The check fails when ``[unverified]`` appears, an unknown section or table key
is present, a listed path is non-canonical or missing, a file is listed twice,
any ``generator.<name>`` table is invalid/missing/imports ``finstack_quant``/
writes files, an ``external_generator`` script is missing, or any file with a
data suffix exists anywhere inside a covered directory (recursively) without
being listed.

The ``fixture-origins`` pre-commit hook runs it.
"""

from __future__ import annotations

import ast
from pathlib import Path, PurePosixPath
import re
import sys
import tomllib

REPO_ROOT = Path(__file__).resolve().parent.parent
LEDGER = "scripts/golden/reference/fixtures.toml"
GENERATORS = "scripts/golden/reference"
DATA_SUFFIXES = frozenset({".csv", ".in", ".json", ".jsonl", ".tsv", ".txt", ".yaml", ".yml"})
TOP_LEVEL_KEYS = frozenset({"inputs", "vendor", "earlier", "generator", "external_generator"})
GENERATOR_NAME_RE = re.compile(r"^[A-Za-z0-9_]+$")
SKIP_DIR_NAMES = frozenset({"__pycache__", "node_modules", "target", ".git"})


def validate_repo_path(path: str, origin: str) -> str:
    """Validate and return a canonical repo-relative POSIX path."""
    if not isinstance(path, str) or not path:
        raise TypeError(f"`{origin}` contains a non-string or empty path: {path!r}")
    if "\\" in path:
        raise ValueError(f"`{origin}` path `{path}` must use POSIX `/` separators")
    if path.startswith(("/", "./")) or path.endswith("/") or "//" in path:
        raise ValueError(f"`{origin}` path `{path}` is not canonical")
    posix = PurePosixPath(path)
    if ".." in posix.parts or "." in posix.parts or posix.as_posix() != path:
        raise ValueError(f"`{origin}` path `{path}` is not canonical")
    return path


def _validate_files_table(
    origin: str, table: object, *, allowed_keys: frozenset[str] = frozenset({"files"})
) -> list[str]:
    if not isinstance(table, dict):
        raise TypeError(f"`{origin}` must be a table with keys {sorted(allowed_keys)}")
    unknown = set(table.keys()) - allowed_keys
    if unknown:
        raise ValueError(f"`{origin}` contains unknown key(s): {sorted(unknown)}")
    if "files" not in table:
        raise ValueError(f"`{origin}` must declare a `files` list")
    files = table["files"]
    if not isinstance(files, list) or not files or not all(isinstance(item, str) for item in files):
        raise TypeError(f"`{origin}` `files` must be a non-empty list of paths")
    return [validate_repo_path(item, origin) for item in files]


def parse_ledger(ledger: dict[str, object]) -> tuple[list[tuple[str, str]], dict[str, str]]:
    """Parse and validate a ledger mapping.

    Args:
        ledger: Parsed TOML dictionary.

    Returns:
        ``(pairs, external_scripts)`` where ``pairs`` lists ``(origin, path)``
        and ``external_scripts`` maps ``external_generator.<name>`` to its
        repo-relative generator script path.

    Raises:
        TypeError: A table or field has the wrong type.
        ValueError: ``unverified`` is present, unknown keys appear, a name is
            malformed, or a path is non-canonical.
    """
    if "unverified" in ledger:
        raise ValueError("`unverified` origin is banned; assign every fixture a verified origin")
    unknown_top = set(ledger.keys()) - TOP_LEVEL_KEYS
    if unknown_top:
        raise ValueError(f"Unknown top-level ledger section(s): {sorted(unknown_top)}")

    pairs: list[tuple[str, str]] = []
    for key in ("inputs", "vendor", "earlier"):
        if key in ledger:
            for path in _validate_files_table(key, ledger[key]):
                pairs.append((key, path))

    generators = ledger.get("generator", {})
    if not isinstance(generators, dict):
        raise TypeError("`generator` must be a table of script names")
    for name, table in generators.items():
        if not isinstance(name, str) or not GENERATOR_NAME_RE.fullmatch(name):
            raise ValueError(f"Invalid generator name `{name}` (must match [A-Za-z0-9_]+)")
        origin = f"generator.{name}"
        for path in _validate_files_table(origin, table):
            pairs.append((origin, path))

    external_scripts: dict[str, str] = {}
    externals = ledger.get("external_generator", {})
    if not isinstance(externals, dict):
        raise TypeError("`external_generator` must be a table of external generator configs")
    for name, table in externals.items():
        if not isinstance(name, str) or not GENERATOR_NAME_RE.fullmatch(name):
            raise ValueError(f"Invalid external_generator name `{name}` (must match [A-Za-z0-9_]+)")
        origin = f"external_generator.{name}"
        files = _validate_files_table(origin, table, allowed_keys=frozenset({"script", "files"}))
        if not isinstance(table, dict):
            raise TypeError(f"`{origin}` must be a table")
        script = table.get("script")
        if not isinstance(script, str) or not script:
            raise TypeError(f"`{origin}` must declare a non-empty string `script` path")
        external_scripts[origin] = validate_repo_path(script, f"{origin}.script")
        for path in files:
            pairs.append((origin, path))

    return pairs, external_scripts


def origins(ledger: dict[str, object]) -> list[tuple[str, str]]:
    """Return validated ``(origin, path)`` pairs for the ledger."""
    pairs, _ = parse_ledger(ledger)
    return pairs


def _check_reference_script_ast(script_path: Path, display_path: str) -> list[str]:
    """Verify a `scripts/golden/reference/*.py` script imports no engine code and writes no files."""
    problems: list[str] = []
    try:
        source = script_path.read_text(encoding="utf-8")
        tree = ast.parse(source, filename=display_path)
    except (OSError, SyntaxError) as exc:
        return [f"{display_path}: failed to parse generator script: {exc}"]

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                if alias.name == "finstack_quant" or alias.name.startswith("finstack_quant."):
                    problems.append(f"{display_path}: generator must not import `{alias.name}`")
        elif isinstance(node, ast.ImportFrom):
            if node.module and (node.module == "finstack_quant" or node.module.startswith("finstack_quant.")):
                problems.append(f"{display_path}: generator must not import from `{node.module}`")
        elif isinstance(node, ast.Attribute) and node.attr in {"write_text", "write_bytes"}:
            problems.append(f"{display_path}: generator must not call `{node.attr}`")
        elif isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "open":
            mode: str | None = None
            if len(node.args) >= 2 and isinstance(node.args[1], ast.Constant) and isinstance(node.args[1].value, str):
                mode = node.args[1].value
            for kw in node.keywords:
                if kw.arg == "mode" and isinstance(kw.value, ast.Constant) and isinstance(kw.value.value, str):
                    mode = kw.value.value
            if mode is not None and any(flag in mode for flag in ("w", "a", "x", "+")):
                problems.append(f"{display_path}: generator must not open files with write mode `{mode}`")
    return problems


def findings(
    root: Path,
    pairs: list[tuple[str, str]],
    *,
    external_scripts: dict[str, str] | None = None,
    check_scripts: bool = True,
) -> list[str]:
    """Return one message per ledger defect, sorted."""
    found: list[str] = []
    listed: dict[str, str] = {}
    checked_generators: set[str] = set()
    external_map = external_scripts or {}

    for origin, path in pairs:
        if origin == "unverified":
            found.append(f"{path}: `unverified` origin is banned")
            continue
        try:
            norm = validate_repo_path(path, origin)
        except (TypeError, ValueError) as exc:
            found.append(str(exc))
            continue

        if norm in listed:
            found.append(f"{norm}: listed under both `{listed[norm]}` and `{origin}`")
        listed[norm] = origin
        if not (root / norm).is_file():
            found.append(f"{norm}: listed under `{origin}` but the file does not exist")

        if origin.startswith("generator."):
            name = origin.removeprefix("generator.")
            if not GENERATOR_NAME_RE.fullmatch(name):
                found.append(f"{norm}: invalid generator name `{name}`")
                continue
            rel_gen = f"{GENERATORS}/{name}.py"
            gen_path = root / rel_gen
            if not gen_path.is_file():
                found.append(f"{norm}: generator `{rel_gen}` does not exist")
            elif check_scripts and rel_gen not in checked_generators:
                checked_generators.add(rel_gen)
                found.extend(_check_reference_script_ast(gen_path, rel_gen))
        elif origin.startswith("external_generator."):
            script = external_map.get(origin)
            if not script or not (root / script).is_file():
                found.append(f"{norm}: external generator script `{script}` for `{origin}` does not exist")

    covered_dirs = sorted({PurePosixPath(path).parent.as_posix() for path in listed})
    for directory in covered_dirs:
        folder = root if directory == "." else root / directory
        if not folder.is_dir():
            continue
        candidates = folder.iterdir() if directory == "." else folder.rglob("*")
        for entry in sorted(candidates):
            if not entry.is_file() or entry.suffix.lower() not in DATA_SUFFIXES:
                continue
            rel_parts = entry.relative_to(root).parts
            if any(part in SKIP_DIR_NAMES for part in rel_parts):
                continue
            relative = entry.relative_to(root).as_posix()
            if relative not in listed:
                found.append(f"{relative}: data file in a ledgered directory has no origin in {LEDGER}")
    return sorted(set(found))


def main() -> int:
    """Check the repository's ledger and print each defect."""
    ledger = tomllib.loads((REPO_ROOT / LEDGER).read_text(encoding="utf-8"))
    pairs, external_scripts = parse_ledger(ledger)
    found = findings(REPO_ROOT, pairs, external_scripts=external_scripts)
    for line in found:
        print(line)
    if found:
        print(f"{len(found)} fixture origin problem(s).", file=sys.stderr)
        return 1
    print(f"{len(pairs)} test data files have a recorded, verified origin.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
