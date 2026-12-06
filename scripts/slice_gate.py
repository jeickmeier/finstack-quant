"""Run the stages of `mise run all` that a diff can affect, cheapest first.

The per-slice gate. It selects stages from the changed paths, runs each as the
same `mise` task `all` runs, stops at the first failure and prints how long
each stage took. It never regenerates: when `gen-check` fails, run
`mise run gen-write` and resume. `mise run all` stays the pre-PR gate.

A path no rule recognises selects every stage, so a new directory is checked
in full until a rule names it.

Usage: slice_gate.py [--base REF] [--from STAGE] [--dry-run] [--paths PATH...]
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import stat
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
LOG_DIR = ROOT / "target" / "slice-gate"
GENERATED_ARTIFACTS = ROOT / "scripts" / "generated-artifacts.txt"
GIT = "/usr/bin/git"

# Run order: the stages most likely to fail on a code change come first, and
# independent read-only stages (`PARALLEL_STAGES`) sit contiguously after
# `wasm-test` so they can execute concurrently. Each value is the stage of
# `mise run all` it stands for; `lint` runs that stage's hooks on the changed
# files where possible (test_gate_parity.py keeps this table equal to `all`).
STAGES = {
    "lint": "pre-commit-run",
    "rust-test": "rust-test",
    "wasm-test": "wasm-test",
    "gen-check": "gen-check",
    "ui-check": "ui-check",
    "all-audit": "all-audit",
    "python-test": "python-test",
    # The notebooks run against the extension python-test builds, so every rule
    # that selects them selects python-test too.
    "python-examples": "python-examples",
}
# Stages that only read the workspace (after wasm-test has built pkg/pkg-node)
# and run concurrently without contending with rust-test or python-test.
PARALLEL_STAGES = frozenset({"gen-check", "ui-check", "all-audit"})
# ui-check imports the dev WASM packages (`pkg/` and `pkg-node/`). When
# wasm-test is not running and either package is missing or stale, this
# single-compile task rebuilds both before ui-check runs.
WASM_PACKAGES = ("wasm-build-dev",)
WASM_PKG_DIRS = ("pkg", "pkg-node")
WASM_PKG_ARTIFACTS = (
    "finstack_quant_wasm.js",
    "finstack_quant_wasm_bg.wasm",
    "finstack_quant_wasm.d.ts",
    "package.json",
)
WASM_INPUT_ROOT_FILES = (
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/config.toml",
    ".cargo/config",
)
WASM_INPUT_PRUNE_DIRS = frozenset({"node_modules", "target", "__pycache__", ".git", ".venv"})
# Checked-in files under `finstack-quant-wasm/` refreshed after `wasm-build-dev` by `gen-write`.
WASM_POST_BUILD_FILES = frozenset({
    "index.d.ts",
    "facade-surface.json",
    "tests/facade/schema_parity.golden.json",
})

RUST_LIBRARY = ("lint", "rust-test", "wasm-test", "gen-check", "ui-check", "python-test", "python-examples")
RUST_TESTS_ONLY = ("lint", "rust-test")
RUST_TEST_DIRS = {"tests", "benches", "examples"}
WASM_TESTS_ONLY = ("lint", "wasm-test")
WASM_RUST_TESTS_ONLY = ("lint", "rust-test", "wasm-test")

# Build, toolchain, dependency and CI inputs: any stage can change with them.
EVERYTHING = (
    "mise.toml",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "pyproject.toml",
    "uv.lock",
    ".pre-commit-config.yaml",
    ".cargo/",
    ".config/",
    ".github/",
    "scripts/slice_gate.py",
)
# Prose, assistant configuration and repository metadata: only the lint hooks read them.
LINT_ONLY = ("docs/", ".agents/", ".claude/", ".cursor/", ".kilo/", "LICENSE", ".gitignore")
# First match wins; the Rust workspace and WASM test rules are in `stages_for`.
PREFIX_RULES = (
    # Input of the Python wire-type generator (`gen-check`) and `test_wire_host_types.py`.
    ("finstack-quant-py/wire_host_types.toml", ("lint", "gen-check", "python-test")),
    # Cross-host parity JSON fixtures read by both Python and WASM facade tests.
    ("finstack-quant-py/tests/data/", ("lint", "wasm-test", "python-test")),
    ("finstack-quant-py/tests/fixtures/", ("lint", "wasm-test", "python-test")),
    # Pure Python unit tests do not affect schemas, bindings, or the 102 example notebooks.
    ("finstack-quant-py/tests/", ("lint", "python-test")),
    # The bindings, the package, and the example notebooks themselves.
    ("finstack-quant-py/", ("lint", "python-test", "python-examples")),
    # WASM generator script tests run inside `gen-check-contracts-ts`.
    ("finstack-quant-wasm/tests/scripts/", ("lint", "wasm-test", "gen-check")),
    # The Python parity ledger and schema golden read the WASM facade surface.
    ("finstack-quant-wasm/", ("lint", "wasm-test", "gen-check", "ui-check", "python-test")),
    ("finstack-quant-ui/", ("lint", "ui-check")),
    # The analyst reader; no gate stage builds it (`mise run docs-site-build` does).
    ("docs-site/", ("lint",)),
    # scripts/tests runs in the Python suite; the generators live here too.
    ("scripts/", ("lint", "gen-check", "python-test")),
)


def stages_for(path: str) -> tuple[str, ...]:
    """Return the stages one changed path selects.

    Args:
        path: Repository-relative path with forward slashes.

    Returns:
        Stage names from `STAGES`; every stage when no rule recognises the path.
    """
    result: tuple[str, ...] | None = None
    if path.startswith(EVERYTHING) or path.endswith("package-lock.json"):
        result = tuple(STAGES)
    elif path.startswith("finstack-quant/"):
        # A test, bench or example source cannot change a binding or a schema.
        tests_only = path.endswith(".rs") and not RUST_TEST_DIRS.isdisjoint(path.split("/")[:-1])
        result = RUST_TESTS_ONLY if tests_only else RUST_LIBRARY
    elif (
        path.startswith("finstack-quant-wasm/tests/")
        and not path.startswith("finstack-quant-wasm/tests/scripts/")
        and not path.endswith(".json")
    ):
        result = WASM_RUST_TESTS_ONLY if path.endswith(".rs") else WASM_TESTS_ONLY
    else:
        for prefix, stages in PREFIX_RULES:
            if path.startswith(prefix):
                # The .rs sources of the WASM binding are a workspace crate rust-test runs.
                result = (*stages, "rust-test") if prefix == "finstack-quant-wasm/" and path.endswith(".rs") else stages
                break
        if result is None and (path.startswith(LINT_ONLY) or ("/" not in path and path.endswith(".md"))):
            result = ("lint",)
    return result if result is not None else tuple(STAGES)


def select(paths: list[str], generated: frozenset[str] = frozenset()) -> dict[str, str]:
    """Map changed paths to the stages to run.

    Args:
        paths: Repository-relative changed paths.
        generated: Checked-in generated files (`scripts/generated-artifacts.txt`);
            a change to one also selects `gen-check`.

    Returns:
        Selected stages in run order, each with the first path that selected it.
    """
    reasons: dict[str, str] = {}
    for path in paths:
        stages = stages_for(path)
        if path in generated:
            stages = (*stages, "gen-check")
        for stage in stages:
            reasons.setdefault(stage, path)
    return {stage: reasons[stage] for stage in STAGES if stage in reasons}


def changed_paths(base: str) -> list[str]:
    """List the paths that differ from `base`: committed, staged, unstaged and untracked.

    Args:
        base: Git ref to diff against; `HEAD` selects only uncommitted work.

    Returns:
        Sorted repository-relative paths, including deleted files.
    """

    def git(*args: str) -> list[str]:
        result = subprocess.run([GIT, "-C", str(ROOT), *args], capture_output=True, text=True, check=True)  # noqa: S603
        return [line for line in result.stdout.splitlines() if line]

    return sorted({
        *git("diff", "--name-only", base),
        *git("ls-files", "--others", "--exclude-standard"),
    })


def lint_command(paths: list[str]) -> list[str]:
    """Return the command for the lint stage.

    Args:
        paths: Changed paths; the hooks run on those that still exist.

    Returns:
        pre-commit on the changed files, or the full `pre-commit-run` task when
        the hooks' file filters would miss the change: a deleted file, a build
        input or a Cargo manifest triggers no Rust hook by its own name.
    """
    existing = [path for path in paths if (ROOT / path).exists()]
    widened = any(path.endswith("Cargo.toml") or stages_for(path) == tuple(STAGES) for path in paths)
    if widened or len(existing) < len(paths):
        return ["mise", "run", "pre-commit-run"]
    return ["uv", "run", "--no-sync", "pre-commit", "run", "--files", *existing]


def _oldest_wasm_package_mtime_ns(root: Path) -> int | None:
    """Return the oldest regular-file mtime across `pkg` and `pkg-node`, or None if incomplete."""
    oldest_ns: int | None = None
    try:
        for pkg_name in WASM_PKG_DIRS:
            pkg_dir = root / "finstack-quant-wasm" / pkg_name
            if not stat.S_ISDIR(os.stat(pkg_dir).st_mode):
                return None
            for artifact in WASM_PKG_ARTIFACTS:
                art_st = os.stat(pkg_dir / artifact)
                if not stat.S_ISREG(art_st.st_mode) or art_st.st_size <= 0:
                    return None
                oldest_ns = art_st.st_mtime_ns if oldest_ns is None else min(oldest_ns, art_st.st_mtime_ns)
            with os.scandir(pkg_dir) as entries:
                for entry in entries:
                    entry_st = entry.stat(follow_symlinks=True)
                    if stat.S_ISREG(entry_st.st_mode) and oldest_ns is not None:
                        oldest_ns = min(oldest_ns, entry_st.st_mtime_ns)
    except OSError:
        return None
    return oldest_ns


def _input_file_mtime_ns(path: Path, lst: os.stat_result) -> int | None:
    """Return a file's effective mtime_ns, or None on directory/broken symlinks or non-files."""
    if stat.S_ISLNK(lst.st_mode):
        try:
            target_st = os.stat(path)
        except OSError:
            return None
        if not stat.S_ISREG(target_st.st_mode):
            return None
        return max(lst.st_mtime_ns, target_st.st_mtime_ns)
    return lst.st_mtime_ns if stat.S_ISREG(lst.st_mode) else None


def _tree_invalidates_wasm(tree_root: Path, threshold_ns: int, *, is_wasm_tree: bool) -> bool:
    """Return True if any input file under `tree_root` is >= `threshold_ns` or unreadable."""
    try:
        root_lst = os.lstat(tree_root)
    except OSError as exc:
        return not isinstance(exc, FileNotFoundError)
    if stat.S_ISLNK(root_lst.st_mode) or not stat.S_ISDIR(root_lst.st_mode):
        return True
    stack = [tree_root]
    try:
        while stack:
            current = stack.pop()
            with os.scandir(current) as entries:
                for entry in entries:
                    lst = entry.stat(follow_symlinks=False)
                    if stat.S_ISDIR(lst.st_mode):
                        if entry.name in WASM_INPUT_PRUNE_DIRS:
                            continue
                        if is_wasm_tree and current == tree_root and entry.name in WASM_PKG_DIRS:
                            continue
                        stack.append(Path(entry.path))
                        continue
                    if is_wasm_tree:
                        rel_in_wasm = Path(entry.path).relative_to(tree_root).as_posix()
                        if rel_in_wasm in WASM_POST_BUILD_FILES:
                            continue
                    mtime_ns = _input_file_mtime_ns(Path(entry.path), lst)
                    if mtime_ns is None or mtime_ns >= threshold_ns:
                        return True
    except OSError:
        return True
    return False


def wasm_packages_fresh(root: Path | None = None) -> bool:
    """Return True when both dev WASM packages exist and are strictly newer than all inputs.

    Compares file mtimes only (never directory mtimes) and fails closed on missing
    or empty required artifacts, broken or directory symlinks, equal mtimes, or any
    I/O error.

    Args:
        root: Repository root containing `finstack-quant/` and `finstack-quant-wasm/`.
            Defaults to `ROOT` when omitted.

    Returns:
        True if `pkg/` and `pkg-node/` are complete and strictly fresher than every
        Rust/WASM input file; False otherwise.
    """
    base = ROOT if root is None else root
    oldest_pkg_mtime_ns = _oldest_wasm_package_mtime_ns(base)
    if oldest_pkg_mtime_ns is None:
        return False
    for rel in WASM_INPUT_ROOT_FILES:
        path = base / rel
        try:
            lst = os.lstat(path)
        except FileNotFoundError:
            continue
        except OSError:
            return False
        mtime_ns = _input_file_mtime_ns(path, lst)
        if mtime_ns is None or mtime_ns >= oldest_pkg_mtime_ns:
            return False
    return not any(
        _tree_invalidates_wasm(base / tree_name, oldest_pkg_mtime_ns, is_wasm_tree=(tree_name == "finstack-quant-wasm"))
        for tree_name in ("finstack-quant", "finstack-quant-wasm")
    )


def commands_for(
    stage: str,
    selected: dict[str, str],
    paths: list[str],
    *,
    root: Path | None = None,
) -> list[list[str]]:
    """Return the commands one stage runs, in order.

    Args:
        stage: Stage name from `STAGES`.
        selected: Planned stages to execute, to tell whether wasm-test builds the packages.
        paths: Changed paths, for the lint stage.
        root: Repository root used to check WASM package freshness. Defaults to `ROOT` when omitted.

    Returns:
        Argument lists to run from the repository root.
    """
    if stage == "lint":
        return [lint_command(paths)]
    base = ROOT if root is None else root
    commands = [["mise", "run", STAGES[stage]]]
    if stage == "ui-check" and "wasm-test" not in selected and not wasm_packages_fresh(base):
        commands = [*(["mise", "run", task] for task in WASM_PACKAGES), *commands]
    return commands


def execution_groups(stages: list[str]) -> list[list[str]]:
    """Group consecutive independent stages that may run concurrently.

    Args:
        stages: Selected stages in run order.

    Returns:
        Ordered waves; each wave has one stage or multiple `PARALLEL_STAGES`.
    """
    groups: list[list[str]] = []
    for stage in stages:
        if stage in PARALLEL_STAGES and groups and groups[-1][0] in PARALLEL_STAGES:
            groups[-1].append(stage)
        else:
            groups.append([stage])
    return groups


def run_stage(stage: str, commands: list[list[str]], env: dict[str, str]) -> tuple[bool, float]:
    """Run one stage, logging its output to `target/slice-gate/<stage>.log`.

    Args:
        stage: Stage name, used for the log file.
        commands: Argument lists to run in order; the first failure stops the stage.
        env: Environment for the commands.

    Returns:
        Whether every command exited 0, and the elapsed seconds.
    """
    start = time.monotonic()
    with (LOG_DIR / f"{stage}.log").open("w", encoding="utf-8") as log:
        for command in commands:
            log.write(f"$ {' '.join(command[:8])}\n")
            log.flush()
            code = subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, check=False)  # noqa: S603
            if code.returncode != 0:
                return False, time.monotonic() - start
    return True, time.monotonic() - start


def main() -> int:
    """Select the stages for the diff and run them until one fails."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--base", default="HEAD", help="Diff base ref (default: HEAD, the uncommitted slice)")
    parser.add_argument("--from", dest="start", choices=tuple(STAGES), help="Skip the stages before this one")
    parser.add_argument("--dry-run", action="store_true", help="Print the selection without running it")
    parser.add_argument("--paths", nargs="*", help="Use these paths instead of the git diff")
    args = parser.parse_args()

    paths = args.paths if args.paths is not None else changed_paths(args.base)
    generated = frozenset(GENERATED_ARTIFACTS.read_text(encoding="utf-8").split())
    selected = select(paths, generated)
    print(f"slice-gate: {len(paths)} changed paths against {args.base}")
    for stage in STAGES:
        print(f"  {stage:<15} " + (f"run   ({selected[stage]})" if stage in selected else "skip"))
    if args.dry_run or not selected:
        return 0

    todo = list(selected)
    if args.start:
        todo = todo[todo.index(args.start) :] if args.start in todo else []
    planned = {stage: selected[stage] for stage in todo}
    # A worktree under the main checkout would otherwise also load its mise.toml.
    env = {"MISE_CEILING_PATHS": str(ROOT.parent), **os.environ}
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    gate_start = time.monotonic()
    for group in execution_groups(todo):
        if len(group) == 1:
            stage = group[0]
            results = [(stage, *run_stage(stage, commands_for(stage, planned, paths), env))]
        else:
            with ThreadPoolExecutor(max_workers=len(group)) as pool:
                futures = {
                    stage: pool.submit(run_stage, stage, commands_for(stage, planned, paths), env) for stage in group
                }
                results = [(stage, *futures[stage].result()) for stage in group]
        for stage, passed, seconds in results:
            print(f"  {stage:<15} {'ok' if passed else 'FAILED':<6} {seconds:6.1f}s", flush=True)
        failed = [stage for stage, passed, _ in results if not passed]
        if failed:
            first_failed = failed[0]
            for stage in failed:
                log = LOG_DIR / f"{stage}.log"
                if len(failed) > 1:
                    print(f"\n--- {stage} ({log.relative_to(ROOT)}) ---")
                print("\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-40:]))
            elapsed = time.monotonic() - gate_start
            first_log = LOG_DIR / f"{first_failed}.log"
            print(f"\nslice-gate: {first_failed} failed after {elapsed:.0f}s; full log: {first_log.relative_to(ROOT)}")
            if "gen-check" in failed:
                print("If a generated file is stale, run `mise run gen-write` first.")
            print(f"Resume with: mise run slice-gate --from {first_failed}")
            return 1
    print(f"slice-gate: {len(todo)} stages passed in {time.monotonic() - gate_start:.0f}s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
