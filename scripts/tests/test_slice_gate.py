"""`mise run slice-gate` selects stages of `mise run all` from a diff.

The selector must never skip a stage a change can break.
`test_gate_parity.py` checks that its stage table stays equal to `all`.
"""

from __future__ import annotations

from pathlib import Path
import re
import tomllib

import pytest
import yaml

from scripts.ci import slice_gate

ROOT = Path(__file__).resolve().parents[2]
TASKS = tomllib.loads((ROOT / "mise-tasks.toml").read_text(encoding="utf-8"))
ALL = tuple(slice_gate.STAGES)
RUST_LIBRARY = ["lint", "rust-test", "wasm-test", "gen-check", "python-test", "python-examples"]
PYTHON = ["lint", "python-test", "python-examples"]


def test_every_stage_task_exists() -> None:
    """The tasks the runner invokes are defined in the mise task file."""
    for task in (*slice_gate.STAGES.values(), "slice-gate"):
        assert task in TASKS


@pytest.mark.parametrize(
    ("path", "expected"),
    [
        ("finstack-quant/core/src/money/rounding.rs", RUST_LIBRARY),
        ("finstack-quant/valuations/rates/src/swaption/pricer.rs", RUST_LIBRARY),
        ("finstack-quant/core/Cargo.toml", RUST_LIBRARY),
        ("finstack-quant/core/data/calendars/asx.json", RUST_LIBRARY),
        # A JSON fixture under tests/ can be a generated artifact other hosts read.
        ("finstack-quant/valuations/tests/instruments/json_examples/bond.json", RUST_LIBRARY),
        # Pure Rust tests/benches run lint (including schema-residue) + rust-test only.
        ("finstack-quant/valuations/tests/metrics/theta_horizons.rs", ["lint", "rust-test"]),
        ("finstack-quant/calibration/benches/calibration.rs", ["lint", "rust-test"]),
        ("finstack-quant-py/src/bindings/core/types.rs", PYTHON),
        ("finstack-quant-py/finstack_quant/core/__init__.pyi", PYTHON),
        ("finstack-quant-py/parity_contract.toml", PYTHON),
        ("finstack-quant-py/examples/notebooks/03_analytics/return_contribution.ipynb", PYTHON),
        ("finstack-quant-py/tests/test_notebook_style.py", ["lint", "python-test"]),
        ("finstack-quant-py/tests/data/core_wasm_parity.json", ["lint", "wasm-test", "python-test"]),
        ("finstack-quant-py/wire_host_types.toml", ["lint", "gen-check", "python-test"]),
        ("finstack-quant-wasm/exports/core.js", ["lint", "wasm-test", "gen-check", "python-test"]),
        ("finstack-quant-wasm/src/api/core/types.rs", ["lint", "rust-test", "wasm-test", "gen-check", "python-test"]),
        ("finstack-quant-wasm/tests/facade/core_parity.test.mjs", ["lint", "wasm-test"]),
        ("finstack-quant-wasm/tests/wasm/wasm_core_primitives.rs", ["lint", "rust-test", "wasm-test"]),
        ("finstack-quant-wasm/tests/scripts/prepare_schema.test.mjs", ["lint", "wasm-test", "gen-check"]),
        ("docs-site/content/docs/index.mdx", ["lint"]),
        ("goldens/README.md", ["lint"]),
        ("goldens/data/pricing/bloomberg/cds_option/RECONCILIATION.md", ["lint"]),
        ("goldens/rust/tests/core.rs", ["lint", "rust-test"]),
        ("goldens/python/test_core.py", ["lint", "python-test"]),
        ("goldens/wasm/core.test.mjs", ["lint", "wasm-test"]),
        ("goldens/generators/quantlib/common.py", ["lint", "python-test"]),
        ("goldens/data/core/realized_variance.json", ["lint", "rust-test", "wasm-test", "python-test"]),
        ("goldens/fixtures.toml", ["lint", "rust-test", "wasm-test", "python-test"]),
        # The notebooks read neither the WASM facade nor the checkers.
        ("scripts/checks/check_loc.py", ["lint", "gen-check", "python-test"]),
        ("docs/decisions/financial/README.md", ["lint"]),
        ("INVARIANTS.md", ["lint"]),
        (".agents/rules/selective-test-running.mdc", ["lint"]),
    ],
)
def test_one_path_selects_its_stages(path: str, expected: list[str]) -> None:
    """Each area of the repository selects the stages that read it."""
    assert list(slice_gate.select([path])) == expected


@pytest.mark.parametrize(
    "path",
    [
        "mise.toml",
        "mise-tasks.toml",
        "Cargo.lock",
        "uv.lock",
        "pyproject.toml",
        ".github/workflows/checks.yml",
        ".config/nextest.toml",
        "finstack-quant-wasm/package-lock.json",
        "scripts/ci/slice_gate.py",
        "some-new-directory/file.txt",
        "unknown.cfg",
    ],
)
def test_build_inputs_and_unknown_paths_select_everything(path: str) -> None:
    """A build input, or a path no rule names, runs every stage."""
    assert tuple(slice_gate.select([path])) == ALL


def test_generated_artifact_adds_gen_check() -> None:
    """A changed generated file is checked against its generator."""
    path = "finstack-quant-py/tests/test_core_parity.py"
    assert list(slice_gate.select([path])) == ["lint", "python-test"]
    assert list(slice_gate.select([path], frozenset({path}))) == ["lint", "gen-check", "python-test"]


def test_pydoc_sources_reach_the_standalone_rust_harness() -> None:
    """A Rust-only edit must reach python-lint through the changed-file hook."""
    config = yaml.safe_load((ROOT / ".pre-commit-config.yaml").read_text(encoding="utf-8"))
    (hook,) = [hook for repo in config["repos"] for hook in repo["hooks"] if hook["id"] == "python-lint"]
    assert "pre-commit" in hook.get("stages", config["default_stages"])
    assert hook["entry"] == "mise run python-lint"
    harness = "finstack-quant-py/build/pydoc.rs"
    for path in ("finstack-quant-py/build.rs", harness):
        assert "lint" in slice_gate.select([path])
        assert re.search(hook["files"], path)
        assert not re.search(hook.get("exclude", r"^$"), path)
    assert TASKS["python-lint"]["run"].count(harness) == 1


def test_ccm_harness_reaches_the_contract_check() -> None:
    """A script test under tests/ must reach its Node runner through gen-check."""
    path = "finstack-quant-wasm/tests/scripts/ccm_benchmarks.test.mjs"
    assert "gen-check" in slice_gate.select([path])
    assert "gen-check-contracts" in TASKS["gen-check"]["run"].split()
    assert "gen-check-contracts-ts" in TASKS["gen-check-contracts"]["run"][0]["tasks"]
    assert TASKS["gen-check-contracts-ts"]["run"].split().count(path) == 1


def test_selection_is_the_union_in_run_order_with_reasons() -> None:
    """Several paths select the union of their stages, each with its first cause."""
    selected = slice_gate.select(["finstack-quant-wasm/tests/facade/a.test.mjs", "finstack-quant-py/tests/test_a.py"])
    assert selected == {
        "lint": "finstack-quant-wasm/tests/facade/a.test.mjs",
        "wasm-test": "finstack-quant-wasm/tests/facade/a.test.mjs",
        "python-test": "finstack-quant-py/tests/test_a.py",
    }
    assert list(selected) == ["lint", "wasm-test", "python-test"]
    assert slice_gate.select([]) == {}


def test_every_tree_the_retired_key_check_reads_is_checked_by_lint() -> None:
    """Every CONTRACT_ROOTS x CONTRACT_SUFFIXES path selects lint and matches the schema-residue hook."""
    from scripts.codegen.check_schema_residue import CONTRACT_ROOTS, CONTRACT_SUFFIXES

    pre_commit = yaml.safe_load((ROOT / ".pre-commit-config.yaml").read_text(encoding="utf-8"))
    residue_hooks = [
        hook
        for repo in pre_commit.get("repos", [])
        for hook in repo.get("hooks", [])
        if ("stages" not in hook or "pre-commit" in hook["stages"])
        and "check_schema_residue.py" in str(hook.get("entry", ""))
    ]
    assert residue_hooks, "expected a check-stage pre-commit hook running check_schema_residue.py"

    for root in CONTRACT_ROOTS:
        relative = root.relative_to(ROOT).as_posix()
        for ext in sorted(CONTRACT_SUFFIXES):
            for name in (f"src/sample{ext}", f"tests/sample{ext}", f"notes{ext}"):
                sample = f"{relative}/{name}"
                assert "lint" in slice_gate.select([sample]), sample
                matched = any(
                    hook.get("always_run")
                    or (
                        (not hook.get("files") or re.search(hook["files"], sample))
                        and (not hook.get("exclude") or not re.search(hook["exclude"], sample))
                    )
                    for hook in residue_hooks
                )
                assert matched, f"schema-residue hook missed {sample}"


def test_the_notebooks_run_after_python_test_builds_the_extension() -> None:
    """python-examples runs after python-test."""
    order = list(slice_gate.STAGES)
    assert order.index("python-test") < order.index("python-examples")
    rules = [
        slice_gate.RUST_LIBRARY,
        slice_gate.RUST_TESTS_ONLY,
        slice_gate.WASM_TESTS_ONLY,
        slice_gate.WASM_RUST_TESTS_ONLY,
        *(stages for _, stages in slice_gate.PREFIX_RULES),
    ]
    for stages in rules:
        assert "python-examples" not in stages or "python-test" in stages, stages
    assert "mise run python-build" not in TASKS["python-examples"]["run"]
    assert "mise run python-build" in TASKS["python-test"]["run"]


def test_execution_groups_parallelize_independent_stages() -> None:
    """Consecutive read-only stages group into a single parallel wave."""
    assert slice_gate.execution_groups(list(ALL)) == [
        ["lint"],
        ["rust-test"],
        ["wasm-test"],
        ["gen-check", "all-audit"],
        ["python-test"],
        ["python-examples"],
    ]
    assert slice_gate.execution_groups(["lint", "gen-check", "all-audit"]) == [
        ["lint"],
        ["gen-check", "all-audit"],
    ]
    assert slice_gate.execution_groups(["all-audit", "python-test"]) == [
        ["all-audit"],
        ["python-test"],
    ]
    assert slice_gate.execution_groups([]) == []


def test_lint_runs_the_hooks_on_changed_files_or_everywhere_when_they_would_miss() -> None:
    """Hooks see the changed files; a deletion, build input or manifest runs the full Lint stage."""
    existing = ["AGENTS.md", "scripts/checks/check_loc.py"]
    full = ["mise", "run", "pre-commit-run"]
    assert slice_gate.lint_command(existing)[-3:] == ["--files", *existing]
    assert slice_gate.lint_command([*existing, "no/such/file.rs"]) == full
    assert slice_gate.lint_command([*existing, "mise.toml"]) == full
    assert slice_gate.lint_command([*existing, "finstack-quant-py/Cargo.toml"]) == full


def test_the_gate_never_regenerates() -> None:
    """Like `all`, the slice gate only checks generated files."""
    commands = [slice_gate.commands_for(stage, []) for stage in ALL]
    assert "gen-write" not in str(commands)
