"""Run the example notebooks and write one searchable site page for each."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib

import common
from common import BUILD, NOTEBOOKS, SITE
import nbformat
import notebook_page
from publication_source import remove_notebook_assertions

INDEX = NOTEBOOKS / "index.toml"
RUNNER = NOTEBOOKS / "run_all_notebooks.py"
EXECUTED = BUILD / "notebooks"
RESULTS = BUILD / "notebook-results.json"
SITE_INDEX = BUILD / "notebook-index.json"
PAGES = SITE / "content" / "notebooks"
ASSETS = SITE / "public" / "notebook-assets"


def reading_order() -> list[dict]:
    """Return the levels of the notebook index, in reading order."""
    return tomllib.loads(INDEX.read_text(encoding="utf-8"))["level"]


def notebook_paths(levels: list[dict]) -> list[str]:
    """Return every indexed notebook path, in reading order."""
    return [f"{name}.ipynb" for level in levels for group in level["group"] for name in group["notebooks"]]


def read_source(relative: str) -> nbformat.NotebookNode:
    """Read an authored notebook, refusing one saved with outputs."""
    notebook = nbformat.read(common.contained(NOTEBOOKS, relative), as_version=4)
    nbformat.validate(notebook)
    if any(cell.outputs or cell.execution_count is not None for cell in notebook.cells if cell.cell_type == "code"):
        raise ValueError(f"{relative}: clear outputs and execution counts before building")
    return notebook


def run_keys(names: list[str]) -> dict[str, str]:
    """Fingerprint each notebook with everything else that can change its outputs."""
    shared = json.dumps(
        [common.runtime_identity(), common.input_digest(), common.digest(RUNNER), common.digest(Path(__file__))],
        sort_keys=True,
    )
    return {name: hashlib.sha256(f"{shared}{common.digest(NOTEBOOKS / name)}".encode()).hexdigest() for name in names}


def read_results() -> dict[str, str]:
    """Return the fingerprints of earlier successful runs, or none if unreadable."""
    try:
        results = json.loads(RESULTS.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return results if isinstance(results, dict) else {}


def run_notebook(tree: Path, relative: str, timeout: int, env: dict[str, str]) -> str | None:
    """Run one notebook in ``tree`` with the strict runner; return its report if it failed."""
    result = subprocess.run(
        [
            sys.executable,
            str(tree / RUNNER.name),
            *("--notebook-root", str(tree), "--directory", relative),
            *("--save-outputs", "--timeout", str(timeout), "--jobs", "1"),
        ],
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )
    return None if result.returncode == 0 and not result.stderr.strip() else result.stdout + result.stderr


def run_stale(names: list[str], *, jobs: int, timeout: int, force: bool) -> list[str]:
    """Run the notebooks whose stored results are out of date; return the failures."""
    keys, results = run_keys(names), read_results()
    stale = [name for name in names if force or results.get(name) != keys[name] or not (EXECUTED / name).is_file()]
    print(f"Notebooks: {len(names) - len(stale)} current, {len(stale)} to run", flush=True)
    if not stale:
        return []
    failed = []
    env = common.execution_environment()
    with TemporaryDirectory(prefix=".notebook-run-", dir=SITE) as directory, ThreadPoolExecutor(jobs) as pool:
        tree = Path(directory) / "notebooks"
        shutil.copytree(NOTEBOOKS, tree, ignore=shutil.ignore_patterns("__pycache__", ".ipynb_checkpoints"))
        pending = {pool.submit(run_notebook, tree, name, timeout, env): name for name in stale}
        for future in as_completed(pending):
            name = pending[future]
            report = future.result()
            if report is not None:
                failed.append(name)
                results.pop(name, None)
                print(f"FAIL {name}\n{report}", file=sys.stderr, flush=True)
                continue
            (EXECUTED / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(tree / name, EXECUTED / name)
            results[name] = keys[name]
            print(f"PASS {name}", flush=True)
    common.write_json(RESULTS, dict(sorted(results.items())))
    return sorted(failed)


def write_pages(levels: list[dict], *, executed: bool) -> None:
    """Replace the site's notebook pages, with captured outputs when ``executed``."""
    names = notebook_paths(levels)
    notebooks = {}
    for name in names:
        source = read_source(name)
        notebooks[name] = nbformat.read(EXECUTED / name, as_version=4) if executed else source
        remove_notebook_assertions(notebooks[name], name)
    titles = {name: notebook_page.title(notebook, name) for name, notebook in notebooks.items()}
    for output in (PAGES, ASSETS):
        shutil.rmtree(output, ignore_errors=True)
    for name, notebook in notebooks.items():
        page = PAGES / Path(name).with_suffix(".mdx")
        page.parent.mkdir(parents=True, exist_ok=True)
        page.write_text(notebook_page.render_page(notebook, name, titles, ASSETS), encoding="utf-8")
        nbformat.write(notebook, ASSETS / name)
    common.write_json(
        SITE_INDEX,
        [
            {
                "title": level["title"],
                "summary": level["summary"],
                "groups": [
                    {
                        "title": group["title"],
                        "notebooks": [{"slug": slug, "title": titles[f"{slug}.ipynb"]} for slug in group["notebooks"]],
                    }
                    for group in level["group"]
                ],
            }
            for level in levels
        ],
    )
    print(f"Notebook pages: {len(names)} written", flush=True)


def main() -> int:
    """Run what changed, then write every page."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--notebook", action="append", help="Only run this notebook path; repeat for several")
    parser.add_argument("--no-run", action="store_true", help="Write the pages from source, without outputs")
    parser.add_argument("--force", action="store_true", help="Run notebooks whose results are current")
    parser.add_argument("--timeout", type=int, default=600, help="Seconds allowed for each notebook")
    parser.add_argument("--jobs", type=int, default=common.default_jobs(), help="Notebooks to run at once")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be at least 1")
    levels = reading_order()
    names = notebook_paths(levels)
    if unknown := sorted(set(args.notebook or []) - set(names)):
        parser.error(f"not in {INDEX.name}: {unknown}")
    if not args.no_run:
        selected = args.notebook or names
        if failed := run_stale(selected, jobs=args.jobs, timeout=args.timeout, force=args.force):
            print(f"{len(failed)} notebooks failed: {failed}", file=sys.stderr)
            return 1
        if args.notebook:
            return 0
    write_pages(levels, executed=not args.no_run)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
