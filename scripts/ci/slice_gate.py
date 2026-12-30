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
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
LOG_DIR = ROOT / "target" / "slice-gate"
GENERATED_ARTIFACTS = ROOT / "scripts" / "codegen" / "generated-artifacts.txt"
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
    "all-audit": "all-audit",
    "python-test": "python-test",
    # The notebooks run against the extension python-test builds, so every rule
    # that selects them selects python-test too.
    "python-examples": "python-examples",
}
# Stages that only read the workspace (after wasm-test has built pkg/pkg-node)
# and run concurrently without contending with rust-test or python-test.
PARALLEL_STAGES = frozenset({"gen-check", "all-audit"})

RUST_LIBRARY = ("lint", "rust-test", "wasm-test", "gen-check", "python-test", "python-examples")
RUST_TESTS_ONLY = ("lint", "rust-test")
RUST_TEST_DIRS = {"tests", "benches", "examples"}
WASM_TESTS_ONLY = ("lint", "wasm-test")
WASM_RUST_TESTS_ONLY = ("lint", "rust-test", "wasm-test")

# Build, toolchain, dependency and CI inputs: any stage can change with them.
EVERYTHING = (
    "mise.toml",
    "mise-tasks.toml",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "pyproject.toml",
    "uv.lock",
    ".pre-commit-config.yaml",
    ".cargo/",
    ".config/",
    ".github/",
    "scripts/ci/slice_gate.py",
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
    ("finstack-quant-wasm/", ("lint", "wasm-test", "gen-check", "python-test")),
    # The documentation site; no gate stage builds it (`mise run docs-site-build` does).
    ("docs-site/", ("lint",)),
    # The goldens harness. `stages_for` sends its prose to lint alone.
    ("goldens/rust/", ("lint", "rust-test")),
    ("goldens/python/", ("lint", "python-test")),
    ("goldens/wasm/", ("lint", "wasm-test")),
    ("goldens/generators/", ("lint", "python-test")),
    # Fixtures, the origin ledger and the discrepancy list: every host reads them.
    ("goldens/", ("lint", "rust-test", "wasm-test", "python-test")),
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
    elif path.startswith("goldens/") and path.endswith(".md"):
        result = ("lint",)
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
        generated: Checked-in generated files (`scripts/codegen/generated-artifacts.txt`);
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


def commands_for(stage: str, paths: list[str]) -> list[list[str]]:
    """Return the commands one stage runs, in order.

    Args:
        stage: Stage name from `STAGES`.
        paths: Changed paths, for the lint stage.

    Returns:
        Argument lists to run from the repository root.
    """
    if stage == "lint":
        return [lint_command(paths)]
    return [["mise", "run", STAGES[stage]]]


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
    # A worktree under the main checkout would otherwise also load its mise.toml.
    env = {"MISE_CEILING_PATHS": str(ROOT.parent), **os.environ}
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    gate_start = time.monotonic()
    for group in execution_groups(todo):
        if len(group) == 1:
            stage = group[0]
            results = [(stage, *run_stage(stage, commands_for(stage, paths), env))]
        else:
            with ThreadPoolExecutor(max_workers=len(group)) as pool:
                futures = {stage: pool.submit(run_stage, stage, commands_for(stage, paths), env) for stage in group}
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
