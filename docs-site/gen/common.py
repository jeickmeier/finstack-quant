"""Shared paths and content parsing for the documentation build."""

from __future__ import annotations

import hashlib
import importlib
from importlib import metadata
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

import yaml

SITE = Path(__file__).resolve().parents[1]
REPO = SITE.parent
NOTEBOOKS = REPO / "finstack-quant-py" / "examples" / "notebooks"
CONTENT = SITE / "content" / "learn"
BUILD = SITE / ".build"
ID_PATTERN = re.compile(r"(?:[1-4]\.[1-8]|C[1-5]|V[1-3]|capstone)\Z")
LAB_EXECUTION_POLICY = {
    "python_warnings": "error",
    "stderr": "forbidden",
    "cell_errors": "forbidden",
    "skipped_nonempty_cells": "forbidden",
    "canonical_assertions": "all_reached_and_succeeded",
    "published_assertions": "removed",
    "published_code": "executed",
}
SNIPPET_EXECUTION_POLICY = {
    "python_warnings": "error",
    "stderr": "forbidden",
    "exceptions": "forbidden",
    "canonical_assertions": "all_reached_and_succeeded",
    "published_assertions": "removed",
    "published_code": "executed",
}
PUBLICATION_EXECUTION_INPUTS = {
    "FINSTACK_RUN_XL_NOTEBOOK_BENCH": "0",
    "FINSTACK_RUN_EXTREME_ATTRIBUTION_NOTEBOOK_BENCH": "0",
}


def curriculum_manifest(site: Path = SITE) -> dict:
    """Read the full curriculum TOML manifest."""
    with (site / "curriculum.toml").open("rb") as handle:
        return tomllib.load(handle)


def curriculum(site: Path = SITE) -> list[dict]:
    """Read ordered curriculum records from the sole mapping manifest."""
    return curriculum_manifest(site).get("lesson", [])


def lesson_labs(record: dict) -> list[str]:
    """Return common and variant-specific lab mappings in manifest order."""
    return [
        *record.get("labs", []),
        *(lab for labs in record.get("variant_labs", {}).values() for lab in labs),
    ]


def lesson_notebook_names(record: dict) -> list[str]:
    """Return every lab and supporting example mapped to one lesson."""
    return [*lesson_labs(record), *record.get("examples", [])]


def frontmatter(path: Path) -> tuple[dict, str]:
    """Read YAML frontmatter without interpreting MDX body expressions."""
    text = path.read_text()
    match = re.match(r"\A---\r?\n(.*?)\r?\n---(?:\r?\n|\Z)", text, re.S)
    if not match:
        raise ValueError(f"{path}: missing YAML frontmatter")
    metadata = yaml.safe_load(match[1])
    if not isinstance(metadata, dict):
        raise TypeError(f"{path}: frontmatter must be a mapping")
    return metadata, text[match.end() :]


def contained(root: Path, relative: str) -> Path:
    """Resolve a relative content path and reject traversal outside its root."""
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()) or Path(relative).is_absolute():
        raise ValueError(f"Path must remain inside {root}: {relative}")
    return path


def cell_source(cell: dict) -> str:
    """Return a notebook cell source in its canonical text form."""
    source = cell.get("source", "")
    return "".join(source) if isinstance(source, list) else str(source)


def markdown_heading_slug(heading: str) -> str:
    """Generate a standard URL/anchor slug from a Markdown heading."""
    return re.sub(r"[^\w\s-]", "", heading.lower()).strip().replace(" ", "-")


def reference_anchors(text: str) -> set[str]:
    """Collect explicit and standard Markdown heading anchors."""
    anchors = set(re.findall(r'<a\s+(?:id|name)=["\']([^"\']+)', text))
    for heading in re.findall(r"^#{1,6}[ \t]+(\S.*)$", text, re.M):
        anchors.add(markdown_heading_slug(heading))
    return anchors


def digest(path: Path) -> str:
    """Return the SHA-256 of one source file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def runtime_identity() -> dict[str, object]:
    """Identify the loaded extension and Python interpreter for build evidence."""
    extension = importlib.import_module("finstack_quant.finstack_quant")
    binary = Path(extension.__file__)
    python_sources = hashlib.sha256()
    package = REPO / "finstack-quant-py" / "finstack_quant"
    for path in sorted(package.rglob("*.py")):
        python_sources.update(str(path.relative_to(package)).encode())
        python_sources.update(path.read_bytes())
    execution_packages = {
        name: metadata.version(name)
        for name in ("ipykernel", "matplotlib", "nbclient", "nbconvert", "nbformat", "numpy", "pandas")
    }
    return {
        "python": sys.version.split()[0],
        "python_executable": str(Path(sys.executable).resolve()),
        "package": extension.__version__,
        "extension_sha256": digest(binary),
        "python_sources_sha256": python_sources.hexdigest(),
        "uv_lock_sha256": digest(REPO / "uv.lock"),
        "execution_packages": execution_packages,
        "publication_execution_inputs": dict(PUBLICATION_EXECUTION_INPUTS),
    }


def execution_environment(build_root: Path = BUILD) -> dict[str, str]:
    """Return the strict worker environment after preparing writable plot caches."""
    env = os.environ.copy()
    matplotlib_cache = build_root / "cache" / "matplotlib"
    xdg_cache = build_root / "cache" / "xdg"
    matplotlib_cache.mkdir(parents=True, exist_ok=True)
    xdg_cache.mkdir(parents=True, exist_ok=True)
    env["MPLBACKEND"] = "Agg"
    env["MPLCONFIGDIR"] = str(matplotlib_cache)
    env["XDG_CACHE_HOME"] = str(xdg_cache)
    env.update(PUBLICATION_EXECUTION_INPUTS)
    if not any(matplotlib_cache.glob("fontlist-v*.json")):
        completed = subprocess.run(
            [
                sys.executable,
                "-c",
                "from matplotlib import font_manager; _ = font_manager.fontManager",
            ],
            capture_output=True,
            text=True,
            env=env,
            check=False,
        )
        allowed = "Matplotlib is building the font cache; this may take a moment."
        diagnostics = [line for line in completed.stderr.splitlines() if line.strip() != allowed]
        if completed.returncode or diagnostics:
            detail = "\n".join([completed.stdout, *diagnostics]).strip()
            raise RuntimeError(f"Could not prepare the Matplotlib cache: {detail}")
    return env


def fixture_digest() -> str:
    """Fingerprint shared factories and notebook data, excluding generated outputs."""
    value = hashlib.sha256()
    for path in sorted(NOTEBOOKS.rglob("*")):
        if (
            path.is_file()
            and not {"__pycache__", ".ipynb_checkpoints"}.intersection(path.parts)
            and path.suffix in {".py", ".json", ".csv", ".toml", ".yaml", ".yml", ".parquet"}
        ):
            value.update(str(path.relative_to(NOTEBOOKS)).encode())
            value.update(path.read_bytes())
    # Notebooks read these repository inputs directly rather than copying them
    # into the notebook tree. Keep every such input in the same freshness gate.
    external_inputs = [
        *sorted((REPO / "finstack-quant" / "calibration" / "examples").rglob("*.json")),
        REPO / "finstack-quant" / "models" / "data" / "defaults" / "pricer_defaults.v1.json",
    ]
    for path in external_inputs:
        value.update(str(path.relative_to(REPO)).encode())
        value.update(path.read_bytes())
    return value.hexdigest()


_NOTEBOOK_CACHE: dict[tuple[str, int, int], dict] = {}


def load_notebook_cached(path: Path) -> dict:
    """Read and parse a notebook JSON file, caching by resolved path, mtime_ns and size."""
    resolved = path.resolve()
    stat = resolved.stat()
    key = (str(resolved), stat.st_mtime_ns, stat.st_size)
    cached = _NOTEBOOK_CACHE.get(key)
    if cached is not None:
        return cached
    notebook = json.loads(resolved.read_text(encoding="utf-8"))
    # Evict stale entries for the same path when the file has changed on disk.
    prefix = str(resolved)
    for old_key in [k for k in _NOTEBOOK_CACHE if k[0] == prefix and k != key]:
        _NOTEBOOK_CACHE.pop(old_key, None)
    _NOTEBOOK_CACHE[key] = notebook
    return notebook


def extension_stat() -> list[int]:
    """Return ``[st_dev, st_ino, st_size, st_mtime_ns]`` for the loaded finstack extension."""
    extension = importlib.import_module("finstack_quant.finstack_quant")
    stat = Path(extension.__file__).stat()
    return [stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns]


def notebook_closure(names: list[str], notebook_root: Path = NOTEBOOKS) -> set[str]:
    """Return mapped notebooks and their recursively declared source dependencies."""
    pending = list(names)
    resolved: set[str] = set()
    while pending:
        name = pending.pop()
        if name in resolved:
            continue
        path = contained(notebook_root, name)
        notebook = load_notebook_cached(path)
        dependencies = notebook.get("metadata", {}).get("analyst_dependencies", [])
        if not isinstance(dependencies, list) or not all(isinstance(item, str) for item in dependencies):
            raise ValueError(f"{name}: analyst_dependencies must list notebook-relative paths")
        resolved.add(name)
        pending.extend(dependencies)
    return resolved


def lesson_notebooks(record: dict, notebook_root: Path = NOTEBOOKS) -> dict[str, str]:
    """Fingerprint every mapped notebook and recursively declared source dependency."""
    names = notebook_closure(lesson_notebook_names(record), notebook_root)
    return {name: digest(contained(notebook_root, name)) for name in sorted(names)}


def notebook_dependencies(relative: str, notebook_root: Path = NOTEBOOKS) -> dict[str, str]:
    """Fingerprint recursively declared notebook source dependencies."""
    names = notebook_closure([relative], notebook_root) - {relative}
    return {name: digest(contained(notebook_root, name)) for name in sorted(names)}


def read_lab_report(build_root: Path = BUILD) -> dict:
    """Read the recorded labs report or return an empty dict if missing."""
    path = build_root / "labs.json"
    return json.loads(path.read_text()) if path.exists() else {}


def lab_entries_by_notebook(report: dict) -> dict[str, dict]:
    """Index lab report entries by relative notebook name."""
    return {entry["notebook"]: entry for entry in report.get("labs", [])}


def default_jobs() -> int:
    """Return the default parallel worker count based on available CPUs."""
    if hasattr(os, "sched_getaffinity"):
        return max(1, len(os.sched_getaffinity(0)))
    return max(1, os.cpu_count() or 1)


def copy_file_atomic(source: Path, target: Path) -> None:
    """Copy one file into place via a unique sibling temporary file."""
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=target.parent, prefix=f".{target.name}.", suffix=".tmp", delete=False) as tmp:
        temp = Path(tmp.name)
    try:
        shutil.copy2(source, temp)
        temp.chmod(0o644)
        temp.replace(target)
    except BaseException:
        temp.unlink(missing_ok=True)
        raise


def write_json(path: Path, value: object) -> None:
    """Write a readable UTF-8 build artifact using a unique atomic temp-file replace."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=path.parent, prefix=f".{path.name}.", suffix=".tmp", delete=False
    ) as tmp:
        temp = Path(tmp.name)
        try:
            tmp.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")
        except BaseException:
            tmp.close()
            temp.unlink(missing_ok=True)
            raise
    try:
        temp.chmod(0o644)
        temp.replace(path)
    except BaseException:
        temp.unlink(missing_ok=True)
        raise
