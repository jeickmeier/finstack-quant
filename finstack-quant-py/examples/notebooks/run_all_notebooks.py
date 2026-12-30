#!/usr/bin/env python3
"""Execute all example notebooks and report pass/fail status.

Uses nbclient to run each notebook programmatically.
"""

from __future__ import annotations

import argparse
from concurrent.futures import ProcessPoolExecutor, as_completed
import functools
import hashlib
import importlib
import inspect
import os
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory
import time
import warnings

from nbclient import NotebookClient
from nbclient.exceptions import CellExecutionError
import nbformat
from traitlets.config import Config

NOTEBOOKS_DIR = Path(__file__).resolve().parent
CHART_GUIDE = NOTEBOOKS_DIR.parents[1] / "finstack_quant" / "reporting" / "README.md"

# Runs in the kernel. Logs the first start of each function under finstack_quant/reporting.
_CHART_RECORDER = """
_finstack_reporting = str(_FinstackPath(_finstack_extension.__file__).parent / 'reporting')
def _finstack_chart_start(code, _offset):
    if code.co_filename.startswith(_finstack_reporting):
        with open(_finstack_os.environ['FINSTACK_CHART_LOG'], 'a', encoding='utf-8') as log:
            log.write(f'{code.co_filename}:{code.co_qualname}\\n')
    return _finstack_sys.monitoring.DISABLE
_finstack_sys.monitoring.use_tool_id(4, 'finstack-charts')
_finstack_sys.monitoring.register_callback(4, _finstack_sys.monitoring.events.PY_START, _finstack_chart_start)
_finstack_sys.monitoring.set_events(4, _finstack_sys.monitoring.events.PY_START)"""


@functools.cache
def _extension_sha256() -> str:
    """Compute the SHA-256 digest of the parent process's finstack extension once."""
    extension = importlib.import_module("finstack_quant.finstack_quant")
    ext_file = getattr(extension, "__file__", None)
    if not ext_file:
        raise RuntimeError("finstack_quant.finstack_quant has no __file__ path")
    return hashlib.sha256(Path(ext_file).read_bytes()).hexdigest()


def _available_cpus() -> int:
    """Return usable CPU count, respecting Linux affinity masks when available."""
    if hasattr(os, "sched_getaffinity"):
        return max(1, len(os.sched_getaffinity(0)))
    return max(1, os.cpu_count() or 1)


def _resolve_jobs(cli_jobs: int | None, parser: argparse.ArgumentParser) -> int:
    """Resolve worker count from --jobs, FQ_NOTEBOOK_JOBS, or CPU count (fail-closed)."""
    if cli_jobs is not None:
        if cli_jobs < 1:
            parser.error("--jobs must be at least 1")
        return cli_jobs
    raw_env = os.environ.get("FQ_NOTEBOOK_JOBS")
    if raw_env is None or raw_env == "":
        return _available_cpus()
    try:
        jobs = int(raw_env)
    except ValueError:
        parser.error(f"FQ_NOTEBOOK_JOBS must be a positive integer, got {raw_env!r}")
    if jobs < 1:
        parser.error(f"FQ_NOTEBOOK_JOBS must be at least 1, got {raw_env!r}")
    return jobs


def _public_charts() -> dict[str, str]:
    """Map the code of every public chart, as the kernel logs it, to the name a reader calls."""
    from finstack_quant.reporting import accessors, plots

    charts = {f"plots.{name}": getattr(plots, name) for name in plots.__all__}
    for helper in accessors.__all__:
        owner = f"{helper.removesuffix('Plots')}.plot"
        for name, member in vars(getattr(accessors, helper)).items():
            if name == "__call__":
                charts[owner] = member
            elif inspect.isfunction(member) and not name.startswith("_"):
                charts[f"{owner}.{name}"] = member
    # The kernel records the function that ran, so aliases would silently
    # credit the last public name even when the notebook used the first.
    by_code: dict[str, str] = {}
    for name, chart in charts.items():
        code = f"{chart.__code__.co_filename}:{chart.__code__.co_qualname}"
        if code in by_code:
            raise ValueError(f"Chart has two public names: {by_code[code]} and {name}")
        by_code[code] = name
    return by_code


def _chart_index() -> list[tuple[str, Path]]:
    """Read the chart guide's index as (chart, linked notebook) pairs."""
    index = CHART_GUIDE.read_text(encoding="utf-8").split("\n## Chart index\n")[1].split("\n## ")[0]
    links = re.findall(r"^\| \[`(plots\.\w+)`\]\((\S+)\)", index, re.MULTILINE)
    for owner, main, named in re.findall(r"^\| `(\w+)` \| (.+) \| (.*) \|$", index, re.MULTILINE):
        links += [(f"{owner}.plot", link) for link in re.findall(r"\]\((\S+)\)$", main)]
        links += [
            (f"{owner}.plot.{name}", link)
            for name, link in re.findall(r"\[`(\w+)`\]\((\S+?)\)", named)
        ]
    return [
        (chart, (CHART_GUIDE.parent / link).resolve().relative_to(NOTEBOOKS_DIR))
        for chart, link in links
    ]


def _check_chart_examples(chart_logs: Path) -> bool:
    """Report whether every public chart was drawn, and by the notebook the chart guide links.

    *chart_logs* holds one log per notebook, at the notebook's relative path.
    """
    public = _public_charts()
    drawn = {
        log.relative_to(chart_logs).with_suffix(".ipynb"): {
            public[code] for code in log.read_text(encoding="utf-8").splitlines() if code in public
        }
        for log in chart_logs.rglob("*.log")
    }
    missing = sorted(set(public.values()).difference(*drawn.values()))
    wrong_links = sorted(
        f"{chart} ({notebook})"
        for chart, notebook in _chart_index()
        if chart not in drawn.get(notebook, set())
    )
    print(f"\nPublic charts without a notebook example: {', '.join(missing) or 'none'}")
    print(
        f"Chart guide links to a notebook that does not draw the chart: {', '.join(wrong_links) or 'none'}"
    )
    return not missing and not wrong_links


def find_notebooks(base_dir: Path, subdirectory: str | None = None) -> list[Path]:
    """Find notebooks under *base_dir*, optionally filtered to *subdirectory*.

    *subdirectory* may name either a directory to search recursively or a single
    ``.ipynb`` file, and is resolved relative to *base_dir*.
    """
    search_root = base_dir / subdirectory if subdirectory else base_dir
    if not search_root.exists():
        return []
    if search_root.is_file():
        return [search_root] if search_root.suffix == ".ipynb" else []
    notebooks = sorted(search_root.glob("**/*.ipynb"))
    return [nb for nb in notebooks if ".ipynb_checkpoints" not in str(nb)]


def run_notebook(
    notebook_path: Path,
    timeout: int,
    save_outputs: bool = False,
    expected_extension_sha256: str | None = None,
    chart_log: Path | None = None,
) -> tuple[bool, str, float]:
    """Run a single notebook; return (success, message, elapsed_seconds).

    When *save_outputs* is set, a successfully executed notebook is written back
    with its freshly computed outputs. Notebooks that fail are never written, so
    a broken run cannot overwrite a good file. With *chart_log*, the kernel
    appends the code location of every reporting function it starts to that file.
    """
    start = time.time()
    try:
        # A verified notebook must already be valid on disk.  In particular,
        # do not let nbformat silently repair missing cell IDs while reading.
        with warnings.catch_warnings():
            warnings.simplefilter("error")
            with open(notebook_path, encoding="utf-8") as f:
                nb = nbformat.read(f, as_version=4)
            nbformat.validate(nb)
        if any("skip-execution" in cell.get("metadata", {}).get("tags", []) for cell in nb.cells):
            raise ValueError("skip-execution tags are not allowed in verified notebooks")

        with TemporaryDirectory(prefix="finstack-notebook-") as ipc_dir:
            config = Config()
            config.KernelManager.transport = "ipc"
            config.KernelManager.ip = str(Path(ipc_dir) / "kernel")
            ipython_dir = Path(ipc_dir) / "ipython"
            ipython_dir.mkdir()
            previous_ipython_dir = os.environ.get("IPYTHONDIR")
            os.environ["IPYTHONDIR"] = str(ipython_dir)
            try:
                client = NotebookClient(
                    nb,
                    timeout=timeout,
                    kernel_name="python3",
                    resources={"metadata": {"path": str(notebook_path.parent)}},
                    config=config,
                    force_raise_errors=True,
                )
                # The guard below uses assert, so the kernel must not run optimized.
                kernel_env = os.environ.copy()
                kernel_env["PYTHONOPTIMIZE"] = "0"
                kernel_env["FINSTACK_EXPECTED_PYTHON"] = str(Path(sys.executable).resolve())
                kernel_env["FINSTACK_EXPECTED_EXTENSION_SHA256"] = (
                    expected_extension_sha256
                    if expected_extension_sha256 is not None
                    else _extension_sha256()
                )
                # Configure warnings around each authored cell, after Jupyter has
                # booted and before it shuts down. This keeps kernel lifecycle
                # deprecations separate from warnings caused by notebook code. The
                # same guard proves the kernel uses this interpreter and extension.
                guard = nbformat.v4.new_code_cell(
                    "import hashlib as _finstack_hashlib\n"
                    "import importlib as _finstack_importlib\n"
                    "import os as _finstack_os\n"
                    "from pathlib import Path as _FinstackPath\n"
                    "import sys as _finstack_sys\n"
                    "import warnings as _finstack_warnings\n"
                    "_finstack_expected_python = _FinstackPath("
                    "_finstack_os.environ['FINSTACK_EXPECTED_PYTHON']).resolve()\n"
                    "assert _FinstackPath(_finstack_sys.executable).resolve() == _finstack_expected_python, "
                    "'Notebook kernel interpreter mismatch: ' "
                    "+ f'{_finstack_sys.executable} != {_finstack_expected_python}'\n"
                    "_finstack_extension = _finstack_importlib.import_module('finstack_quant.finstack_quant')\n"
                    "_finstack_extension_sha256 = _finstack_hashlib.sha256("
                    "_FinstackPath(_finstack_extension.__file__).read_bytes()).hexdigest()\n"
                    "assert _finstack_extension_sha256 == "
                    "_finstack_os.environ['FINSTACK_EXPECTED_EXTENSION_SHA256'], "
                    "'Notebook kernel loaded a different finstack extension'\n"
                    "_finstack_warning_filters = list(_finstack_warnings.filters)\n"
                    "def _finstack_warning_start(info):\n"
                    "    global _finstack_warning_filters\n"
                    "    _finstack_warning_filters = list(_finstack_warnings.filters)\n"
                    "    _finstack_warnings.simplefilter('error')\n"
                    "def _finstack_warning_end(result):\n"
                    "    _finstack_warnings.filters[:] = _finstack_warning_filters\n"
                    "get_ipython().events.register('pre_run_cell', _finstack_warning_start)\n"
                    "get_ipython().events.register('post_run_cell', _finstack_warning_end)"
                )
                if chart_log is not None:
                    chart_log.parent.mkdir(parents=True, exist_ok=True)
                    kernel_env["FINSTACK_CHART_LOG"] = str(chart_log)
                    guard.source += _CHART_RECORDER
                nb.cells.insert(0, guard)
                try:
                    client.execute(env=kernel_env)
                finally:
                    del nb.cells[0]
            finally:
                if previous_ipython_dir is None:
                    os.environ.pop("IPYTHONDIR", None)
                else:
                    os.environ["IPYTHONDIR"] = previous_ipython_dir
            # The temporary guard consumed execution count 1. Keep the saved
            # build copy numbered from the first authored code cell.
            for cell in nb.cells:
                if isinstance(cell.get("execution_count"), int):
                    cell.execution_count -= 1
                for output in cell.get("outputs", []):
                    if isinstance(output.get("execution_count"), int):
                        output.execution_count -= 1

        for cell_number, cell in enumerate(nb.cells, start=1):
            if cell.cell_type != "code" or not cell.source.strip():
                continue
            if cell.execution_count is None or any(
                output.output_type == "error" for output in cell.outputs
            ):
                raise ValueError("Notebook contains a skipped or failed code cell")
            for output in cell.outputs:
                if output.output_type != "stream" or output.get("name") != "stderr":
                    continue
                stderr = str(output.get("text", "")).strip()
                if stderr:
                    preview = " ".join(stderr.splitlines())[:500]
                    raise ValueError(f"Notebook emitted stderr in cell {cell_number}: {preview}")

        elapsed = time.time() - start
        cell_count = sum(1 for c in nb.cells if c.cell_type == "code")
        if save_outputs:
            with open(notebook_path, "w", encoding="utf-8") as f:
                nbformat.write(nb, f)
            return True, f"Executed {cell_count} code cells; outputs saved", elapsed
        return True, f"Executed {cell_count} code cells", elapsed

    except CellExecutionError as e:
        elapsed = time.time() - start
        lines = str(e).split("\n")
        # Skip the leading "An error occurred..." banner so we surface the
        # actual exception (AttributeError, ValueError, ...) rather than the
        # cell source that always contains the word "error".
        for i in range(len(lines) - 1, -1, -1):
            line = lines[i]
            if line.startswith(("-----", "An error occurred")):
                continue
            if "Error" in line or "Exception" in line:
                start_idx = max(0, i - 2)
                end_idx = min(len(lines), i + 8)
                return False, "\n".join(lines[start_idx:end_idx]), elapsed
        return False, "\n".join(lines[-12:]), elapsed

    except TimeoutError as exc:
        detail = str(exc).strip()
        message = f"Timed out (>{timeout}s)"
        if detail:
            message = f"{message}\n{detail}"
        return False, message, time.time() - start

    except Exception as e:
        return False, f"{type(e).__name__}: {e}", time.time() - start


def _fmt(seconds: float) -> str:
    return f"{seconds * 1000:.0f}ms" if seconds < 1 else f"{seconds:.2f}s"


def main() -> int:
    with TemporaryDirectory(prefix="finstack-charts-") as directory:
        return _run(Path(directory))


def _run(chart_logs: Path) -> int:
    parser = argparse.ArgumentParser(description="Run finstack example notebooks")
    parser.add_argument(
        "--notebook-root",
        type=Path,
        default=NOTEBOOKS_DIR,
        help="Notebook tree to execute, such as a copy whose saved outputs leave the source unchanged",
    )
    parser.add_argument(
        "--directory",
        help="Only run notebooks in this subdirectory, or a single .ipynb path",
    )
    parser.add_argument("--timeout", type=int, default=300, help="Per-notebook timeout in seconds")
    parser.add_argument("--verbose", action="store_true", help="Show detailed output")
    parser.add_argument(
        "--fail-fast",
        action="store_true",
        help="Stop after the first notebook failure",
    )
    parser.add_argument(
        "--save-outputs",
        action="store_true",
        help="Write each successfully executed notebook back with fresh outputs",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=None,
        help=(
            "Notebooks to execute at once, each in its own process "
            "(default: FQ_NOTEBOOK_JOBS or available CPU count)"
        ),
    )
    args = parser.parse_args()
    jobs = _resolve_jobs(args.jobs, parser)

    base_dir = args.notebook_root.resolve()
    if not base_dir.is_dir():
        parser.error(f"Notebook root is not a directory: {base_dir}")
    notebooks = find_notebooks(base_dir, args.directory)
    if any(not notebook.resolve().is_relative_to(base_dir) for notebook in notebooks):
        parser.error("--directory must remain inside --notebook-root")

    if not notebooks:
        print("No notebooks found!")
        return 1

    expected_extension_sha256 = _extension_sha256()
    print(f"Found {len(notebooks)} notebooks to run:\n")
    for nb in notebooks:
        print(f"  - {nb.relative_to(base_dir)}")
    print()

    # Only a run of every example notebook can check the charts and the guide's links.
    every_notebook = {nb.relative_to(NOTEBOOKS_DIR) for nb in find_notebooks(NOTEBOOKS_DIR)}
    full_run = {nb.relative_to(base_dir) for nb in notebooks} == every_notebook

    results: dict[Path, tuple[bool, str, float]] = {}
    successful: list[Path] = []
    failed: list[Path] = []
    t0 = time.time()

    def timeout_for(nb_path: Path) -> int:
        rel = nb_path.relative_to(base_dir)
        return max(args.timeout, 900) if "10_capstone" in rel.parts else args.timeout

    def chart_log_for(nb_path: Path) -> Path | None:
        rel = nb_path.relative_to(base_dir)
        return chart_logs / rel.with_suffix(".log") if full_run else None

    def record(i: int, nb_path: Path, outcome: tuple[bool, str, float]) -> bool:
        """Store one outcome and print its line; return True when it passed."""
        ok, _, elapsed = outcome
        results[nb_path] = outcome
        (successful if ok else failed).append(nb_path)
        verdict = "PASS" if ok else "FAIL"
        rel = nb_path.relative_to(base_dir)
        print(f"[{i}/{len(notebooks)}] {rel}: {verdict} ({_fmt(elapsed)})", flush=True)
        return ok

    effective_jobs = min(jobs, len(notebooks))
    if effective_jobs == 1:
        for i, nb_path in enumerate(notebooks, 1):
            outcome = run_notebook(
                nb_path,
                timeout_for(nb_path),
                args.save_outputs,
                expected_extension_sha256,
                chart_log_for(nb_path),
            )
            if not record(i, nb_path, outcome) and args.fail_fast:
                print("\nStopped early (--fail-fast).")
                break
    else:
        # Processes, not threads: run_notebook sets IPYTHONDIR per notebook.
        with ProcessPoolExecutor(max_workers=effective_jobs) as pool:
            futures = {
                pool.submit(
                    run_notebook,
                    nb,
                    timeout_for(nb),
                    args.save_outputs,
                    expected_extension_sha256,
                    chart_log_for(nb),
                ): nb
                for nb in notebooks
            }
            for i, future in enumerate(as_completed(futures), 1):
                nb_path = futures[future]
                if not record(i, nb_path, future.result()) and args.fail_fast:
                    print("\nStopped early (--fail-fast).")
                    for pending in futures:
                        pending.cancel()
                    break

    total = time.time() - t0
    executed = len(successful) + len(failed)
    print("\n" + "=" * 60)
    print(f"SUMMARY: {len(successful)}/{executed} passed in {_fmt(total)}")
    if executed < len(notebooks):
        print(f"({len(notebooks) - executed} notebook(s) not run)")
    print("=" * 60)

    if successful:
        print(f"\nPASS ({len(successful)}):")
        for nb_path in successful:
            _, _, elapsed = results[nb_path]
            print(f"  {nb_path.relative_to(base_dir)} ({_fmt(elapsed)})")

    if failed:
        print(f"\nFAIL ({len(failed)}):")
        for nb_path in failed:
            _, error, elapsed = results[nb_path]
            print(f"  {nb_path.relative_to(base_dir)} ({_fmt(elapsed)})")
            for line in error.split("\n"):
                print(f"    {line}")

    if args.verbose:
        print("\n" + "=" * 60)
        print("DETAILED OUTPUT")
        print("=" * 60)
        for nb_path, (ok, msg, elapsed) in results.items():
            status = "PASS" if ok else "FAIL"
            print(f"\n{status} {nb_path.relative_to(base_dir)} ({_fmt(elapsed)}):")
            print("-" * 40)
            print(msg)

    if failed:
        return 1
    return 0 if not full_run or _check_chart_examples(chart_logs) else 1


if __name__ == "__main__":
    sys.exit(main())
