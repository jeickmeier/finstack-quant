"""Shared paths, fingerprints and execution settings for the documentation build."""

from __future__ import annotations

import hashlib
import importlib
from importlib import metadata
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

SITE = Path(__file__).resolve().parents[1]
REPO = SITE.parent
NOTEBOOKS = REPO / "finstack-quant-py" / "examples" / "notebooks"
BUILD = SITE / ".build"
PUBLICATION_EXECUTION_INPUTS = {
    "FINSTACK_RUN_XL_NOTEBOOK_BENCH": "0",
    "FINSTACK_RUN_EXTREME_ATTRIBUTION_NOTEBOOK_BENCH": "0",
}


def contained(root: Path, relative: str) -> Path:
    """Resolve a relative content path and reject traversal outside its root."""
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()) or Path(relative).is_absolute():
        raise ValueError(f"Path must remain inside {root}: {relative}")
    return path


def markdown_heading_slug(heading: str) -> str:
    """Generate a standard URL/anchor slug from a Markdown heading."""
    return re.sub(r"[^\w\s-]", "", heading.lower()).strip().replace(" ", "-")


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
    # Jupyter draws plt.show() inline; a file-only backend warns, and warnings fail a notebook.
    env["MPLBACKEND"] = "module://matplotlib_inline.backend_inline"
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


def input_digest() -> str:
    """Fingerprint the data files in the notebook tree and the repository inputs listed below."""
    value = hashlib.sha256()
    for path in sorted(NOTEBOOKS.rglob("*")):
        if (
            path.is_file()
            and path.name not in {"index.toml", "ruff.toml"}
            and not {"__pycache__", ".ipynb_checkpoints"}.intersection(path.parts)
            and path.suffix in {".json", ".csv", ".toml", ".yaml", ".yml", ".parquet"}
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


def default_jobs() -> int:
    """Return the default parallel worker count based on available CPUs."""
    if hasattr(os, "sched_getaffinity"):
        return max(1, len(os.sched_getaffinity(0)))
    return max(1, os.cpu_count() or 1)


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
