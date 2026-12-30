"""Require a recorded, verified origin for every test data file in ledgered directories.

A fixed expectation is only as good as what backs it (ADR 0039, ADR 0014,
ADR 0048). The ledger ``scripts/golden/fixtures.toml`` records, for every test
data file it covers, one of six honest provenance tiers (with ``unverified``
and the retired catch-all ``generator`` table explicitly banned):

- ``inputs``: pure market/instrument input fixtures, schema contract samples,
  canonical wire fixtures, or host configuration files containing no computed
  expected outcomes.
- ``vendor``: captured vendor screens (e.g. Bloomberg) or published textbook /
  academic tables (e.g. Hull-White 2004, Joe-Kuo Sobol directions).
- ``earlier``: archived historical baselines pre-dating this ledger.
- ``regression_pin``: internal regression, determinism, cross-host parity,
  benchmark baseline, or bespoke-structure fixtures with no independent
  external library oracle. Protected by invariant/convergence tests rather than
  hand-coded Python mirrors.
- ``external_generator.<name>``: an in-tree script named by ``script`` invoking
  an independent third-party library (QuantLib engines, R packages, SciPy /
  statsmodels). A snapshot of this repository's own schemas or registries is a
  ``regression_pin``. Python scripts are AST-checked to never import ``finstack_quant``.
- ``cited_formula.<name>``: a short standalone script under
  ``scripts/golden/academic/`` implementing a simple closed-form formula from
  an explicitly cited paper or textbook. AST-checked to never import
  ``finstack_quant``, never replay RNG streams, and carry a bibliographic
  citation in its module docstring.

The check fails when ``[unverified]`` or ``[generator]`` appears, an unknown
section or table key is present, a listed path is non-canonical or missing, a
file is listed twice, a script is missing or fails its AST checks, or any file
with a data suffix exists anywhere inside a covered directory (recursively)
without being listed.

The ``fixture-origins`` pre-commit hook runs it.
"""

from __future__ import annotations

import ast
from pathlib import Path, PurePosixPath
import re
import sys
import tomllib

REPO_ROOT = Path(__file__).resolve().parents[2]
LEDGER = "scripts/golden/fixtures.toml"
ACADEMIC_DIR = "scripts/golden/academic/"
DATA_SUFFIXES = frozenset({".csv", ".in", ".json", ".jsonl", ".tsv", ".txt", ".yaml", ".yml"})
TOP_LEVEL_KEYS = frozenset({"inputs", "vendor", "earlier", "regression_pin", "external_generator", "cited_formula"})
GENERATOR_NAME_RE = re.compile(r"^[A-Za-z0-9_]+$")
CITATION_YEAR_RE = re.compile(r"\((?:1[89]\d{2}|20\d{2})\)")
FORBIDDEN_RNG_RE = re.compile(r"philox|box_muller|pcg_?xsl", re.IGNORECASE)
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


def _parse_scripted_section(ledger: dict[str, object], section: str) -> tuple[list[tuple[str, str]], dict[str, str]]:
    section_pairs: list[tuple[str, str]] = []
    scripts: dict[str, str] = {}
    entries = ledger.get(section, {})
    if not isinstance(entries, dict):
        raise TypeError(f"`{section}` must be a table of script configs")
    for name, table in entries.items():
        if not isinstance(name, str) or not GENERATOR_NAME_RE.fullmatch(name):
            raise ValueError(f"Invalid {section} name `{name}` (must match [A-Za-z0-9_]+)")
        origin = f"{section}.{name}"
        files = _validate_files_table(origin, table, allowed_keys=frozenset({"script", "files"}))
        if not isinstance(table, dict):
            raise TypeError(f"`{origin}` must be a table")
        script = table.get("script")
        if not isinstance(script, str) or not script:
            raise TypeError(f"`{origin}` must declare a non-empty string `script` path")
        scripts[origin] = validate_repo_path(script, f"{origin}.script")
        for path in files:
            section_pairs.append((origin, path))
    return section_pairs, scripts


def parse_ledger(ledger: dict[str, object]) -> tuple[list[tuple[str, str]], dict[str, str]]:
    """Parse and validate a ledger mapping.

    Args:
        ledger: Parsed TOML dictionary.

    Returns:
        ``(pairs, scripts)`` where ``pairs`` lists ``(origin, path)`` and
        ``scripts`` maps ``external_generator.<name>`` and
        ``cited_formula.<name>`` to their repo-relative script path.

    Raises:
        TypeError: A table or field has the wrong type.
        ValueError: ``unverified`` or retired ``generator`` is present, unknown
            keys appear, a name is malformed, or a path is non-canonical.
    """
    if "unverified" in ledger:
        raise ValueError("`unverified` origin is banned; assign every fixture a verified origin")
    if "generator" in ledger:
        raise ValueError(
            "`generator` origin is retired; use `external_generator`, `cited_formula`, `vendor`, or `regression_pin`"
        )
    unknown_top = set(ledger.keys()) - TOP_LEVEL_KEYS
    if unknown_top:
        raise ValueError(f"Unknown top-level ledger section(s): {sorted(unknown_top)}")

    pairs: list[tuple[str, str]] = []
    for key in ("inputs", "vendor", "earlier", "regression_pin"):
        if key in ledger:
            for path in _validate_files_table(key, ledger[key]):
                pairs.append((key, path))

    scripts: dict[str, str] = {}
    for section in ("external_generator", "cited_formula"):
        sec_pairs, sec_scripts = _parse_scripted_section(ledger, section)
        pairs.extend(sec_pairs)
        scripts.update(sec_scripts)

    return pairs, scripts


def origins(ledger: dict[str, object]) -> list[tuple[str, str]]:
    """Return validated ``(origin, path)`` pairs for the ledger."""
    pairs, _ = parse_ledger(ledger)
    return pairs


def _check_python_script_ast(script_path: Path, display_path: str, *, cited_formula: bool) -> list[str]:
    """Verify a Python reference generator imports no engine code (and meets cited_formula rules)."""
    problems: list[str] = []
    try:
        source = script_path.read_text(encoding="utf-8")
        tree = ast.parse(source, filename=display_path)
    except (OSError, SyntaxError) as exc:
        return [f"{display_path}: failed to parse generator script: {exc}"]

    if cited_formula:
        if not display_path.startswith(ACADEMIC_DIR):
            problems.append(f"{display_path}: cited_formula script must live under `{ACADEMIC_DIR}`")
        docstring = ast.get_docstring(tree) or ""
        if not CITATION_YEAR_RE.search(docstring):
            problems.append(f"{display_path}: cited_formula docstring must include a bibliographic citation year")

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                if alias.name == "finstack_quant" or alias.name.startswith("finstack_quant."):
                    problems.append(f"{display_path}: generator must not import `{alias.name}`")
        elif isinstance(node, ast.ImportFrom):
            if node.module and (node.module == "finstack_quant" or node.module.startswith("finstack_quant.")):
                problems.append(f"{display_path}: generator must not import from `{node.module}`")
        elif (
            cited_formula
            and isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
            and FORBIDDEN_RNG_RE.search(node.name)
        ):
            problems.append(f"{display_path}: cited_formula must not mirror RNG stream `{node.name}`")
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
    checked_scripts: set[tuple[str, bool]] = set()
    script_map = external_scripts or {}

    for origin, path in pairs:
        if origin == "unverified":
            found.append(f"{path}: `unverified` origin is banned")
            continue
        if origin.startswith("generator."):
            found.append(f"{path}: retired `{origin}` origin is banned")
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

        if origin.startswith(("external_generator.", "cited_formula.")):
            is_cited = origin.startswith("cited_formula.")
            script = script_map.get(origin)
            script_path = (root / script) if script else None
            if not script or script_path is None or not script_path.is_file():
                label = "cited_formula" if is_cited else "external generator"
                found.append(f"{norm}: {label} script `{script}` for `{origin}` does not exist")
            elif check_scripts and (script, is_cited) not in checked_scripts:
                checked_scripts.add((script, is_cited))
                if script.endswith(".py"):
                    found.extend(_check_python_script_ast(script_path, script, cited_formula=is_cited))
                elif is_cited:
                    found.append(f"{script}: cited_formula script must be a Python file under `{ACADEMIC_DIR}`")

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
