"""`mise run slice-gate` selects stages of `mise run all` from a diff.

The selector must never skip a stage a change can break.
`test_gate_parity.py` checks that its stage table stays equal to `all`.
"""

from __future__ import annotations

import os
from pathlib import Path
import re
import sys
import tomllib

import pytest
import yaml

from scripts import slice_gate

ROOT = Path(__file__).resolve().parents[2]
TASKS = tomllib.loads((ROOT / "mise.toml").read_text(encoding="utf-8"))["tasks"]
ALL = tuple(slice_gate.STAGES)
RUST_LIBRARY = ["lint", "rust-test", "wasm-test", "gen-check", "ui-check", "python-test", "python-examples"]
PYTHON = ["lint", "python-test", "python-examples"]


def _stage_wasm_tree(tmp_path: Path, *, pkg_offset: int = 200) -> Path:
    """Create a minimal synthetic repo tree with backdated inputs and WASM packages."""
    base_time = 1_700_000_000
    for rel in (
        "Cargo.toml",
        "Cargo.lock",
        "finstack-quant/core/src/lib.rs",
        "finstack-quant-wasm/Cargo.toml",
        "finstack-quant-wasm/src/lib.rs",
        "finstack-quant-wasm/index.js",
    ):
        path = tmp_path / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("// synthetic\n", encoding="utf-8")
        os.utime(path, (base_time, base_time))

    pkg_time = base_time + pkg_offset
    for pkg_name in slice_gate.WASM_PKG_DIRS:
        for artifact in slice_gate.WASM_PKG_ARTIFACTS:
            art = tmp_path / "finstack-quant-wasm" / pkg_name / artifact
            art.parent.mkdir(parents=True, exist_ok=True)
            art.write_bytes(b"synthetic")
            os.utime(art, (pkg_time, pkg_time))
    return tmp_path


def test_every_stage_task_exists() -> None:
    """The tasks the runner invokes are defined in mise.toml."""
    for task in (*slice_gate.STAGES.values(), *slice_gate.WASM_PACKAGES, "slice-gate"):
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
        ("finstack-quant/valuations/tests/golden/theta.rs", ["lint", "rust-test"]),
        ("finstack-quant/calibration/benches/calibration.rs", ["lint", "rust-test"]),
        ("finstack-quant-py/src/bindings/core/types.rs", PYTHON),
        ("finstack-quant-py/finstack_quant/core/__init__.pyi", PYTHON),
        ("finstack-quant-py/parity_contract.toml", PYTHON),
        ("finstack-quant-py/examples/notebooks/03_analytics/return_contribution.ipynb", PYTHON),
        ("finstack-quant-py/tests/test_notebook_style.py", ["lint", "python-test"]),
        ("finstack-quant-py/tests/test_core_parity.py", ["lint", "python-test"]),
        ("finstack-quant-py/tests/data/core_wasm_parity.json", ["lint", "wasm-test", "python-test"]),
        ("finstack-quant-py/wire_host_types.toml", ["lint", "gen-check", "python-test"]),
        ("finstack-quant-wasm/exports/core.js", ["lint", "wasm-test", "gen-check", "ui-check", "python-test"]),
        (
            "finstack-quant-wasm/src/api/core/types.rs",
            ["lint", "rust-test", "wasm-test", "gen-check", "ui-check", "python-test"],
        ),
        ("finstack-quant-wasm/tests/facade/core_parity.test.mjs", ["lint", "wasm-test"]),
        ("finstack-quant-wasm/tests/wasm_core_primitives.rs", ["lint", "rust-test", "wasm-test"]),
        ("finstack-quant-wasm/tests/scripts/prepare_schema.test.mjs", ["lint", "wasm-test", "gen-check"]),
        ("finstack-quant-ui/src/components/Bond.tsx", ["lint", "ui-check"]),
        ("docs-site/content/docs/index.mdx", ["lint"]),
        # The notebooks read neither the WASM facade nor the checkers.
        ("scripts/check_loc.py", ["lint", "gen-check", "python-test"]),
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
        "Cargo.lock",
        "uv.lock",
        "pyproject.toml",
        ".github/workflows/checks.yml",
        ".config/nextest.toml",
        "finstack-quant-ui/package-lock.json",
        "scripts/slice_gate.py",
        "some-new-directory/file.txt",
        "unknown.cfg",
    ],
)
def test_build_inputs_and_unknown_paths_select_everything(path: str) -> None:
    """A build input, or a path no rule names, runs every stage."""
    assert tuple(slice_gate.select([path])) == ALL


def test_generated_artifact_adds_gen_check() -> None:
    """A changed generated file is checked against its generator."""
    path = "finstack-quant-ui/registry.json"
    assert list(slice_gate.select([path])) == ["lint", "ui-check"]
    assert list(slice_gate.select([path], frozenset({path}))) == ["lint", "gen-check", "ui-check"]


def test_selection_is_the_union_in_run_order_with_reasons() -> None:
    """Several paths select the union of their stages, each with its first cause."""
    selected = slice_gate.select(["finstack-quant-ui/src/a.tsx", "finstack-quant-py/tests/test_a.py"])
    assert selected == {
        "lint": "finstack-quant-ui/src/a.tsx",
        "ui-check": "finstack-quant-ui/src/a.tsx",
        "python-test": "finstack-quant-py/tests/test_a.py",
    }
    assert list(selected) == ["lint", "ui-check", "python-test"]
    assert slice_gate.select([]) == {}


def test_every_tree_the_retired_key_check_reads_is_checked_by_lint() -> None:
    """Every CONTRACT_ROOTS x CONTRACT_SUFFIXES path selects lint and matches the schema-residue hook."""
    sys.path.insert(0, str(ROOT / "scripts"))
    from check_schema_residue import CONTRACT_ROOTS, CONTRACT_SUFFIXES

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
    """python-examples runs after python-test, and ui-check runs after wasm-test."""
    order = list(slice_gate.STAGES)
    assert order.index("python-test") < order.index("python-examples")
    assert order.index("wasm-test") < order.index("ui-check")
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


def test_ui_check_builds_the_wasm_packages_unless_wasm_test_does(tmp_path: Path) -> None:
    """ui-check rebuilds dev WASM packages when missing/stale and skips when fresh or after wasm-test."""
    missing_root = tmp_path / "missing"
    missing_root.mkdir()
    alone_missing = slice_gate.commands_for("ui-check", {"lint": "", "ui-check": ""}, [], root=missing_root)
    assert alone_missing == [["mise", "run", "wasm-build-dev"], ["mise", "run", "ui-check"]]

    fresh_root = _stage_wasm_tree(tmp_path / "fresh", pkg_offset=200)
    alone_fresh = slice_gate.commands_for("ui-check", {"lint": "", "ui-check": ""}, [], root=fresh_root)
    assert alone_fresh == [["mise", "run", "ui-check"]]

    after_wasm = slice_gate.commands_for("ui-check", {"wasm-test": "", "ui-check": ""}, [], root=missing_root)
    assert after_wasm == [["mise", "run", "ui-check"]]


def test_wasm_packages_fresh_edge_cases(tmp_path: Path) -> None:
    """Freshness fails closed on stale/empty/missing/symlink inputs and ignores post-build outputs."""
    root = _stage_wasm_tree(tmp_path / "base", pkg_offset=200)
    assert slice_gate.wasm_packages_fresh(root) is True

    # Post-build files, caches, and 0-byte .npmignore do not invalidate freshness.
    for rel in (
        "finstack-quant-wasm/index.d.ts",
        "finstack-quant-wasm/facade-surface.json",
        "finstack-quant-wasm/tests/facade/schema_parity.golden.json",
        "finstack-quant-wasm/node_modules/.cache/eslint",
    ):
        post = root / rel
        post.parent.mkdir(parents=True, exist_ok=True)
        post.write_text("newer\n", encoding="utf-8")
    (root / "finstack-quant-wasm" / "pkg" / ".npmignore").write_bytes(b"")
    assert slice_gate.wasm_packages_fresh(root) is True

    # Equal mtime is treated as stale (strict `<`).
    equal_root = _stage_wasm_tree(tmp_path / "equal", pkg_offset=0)
    assert slice_gate.wasm_packages_fresh(equal_root) is False

    # Missing pkg-node fails closed.
    no_node = _stage_wasm_tree(tmp_path / "no_node", pkg_offset=200)
    for item in (no_node / "finstack-quant-wasm" / "pkg-node").iterdir():
        item.unlink()
    (no_node / "finstack-quant-wasm" / "pkg-node").rmdir()
    assert slice_gate.wasm_packages_fresh(no_node) is False

    # Empty required artifact fails closed.
    empty_art = _stage_wasm_tree(tmp_path / "empty_art", pkg_offset=200)
    art = empty_art / "finstack-quant-wasm" / "pkg" / "finstack_quant_wasm_bg.wasm"
    art.write_bytes(b"")
    os.utime(art, (1_700_000_200, 1_700_000_200))
    assert slice_gate.wasm_packages_fresh(empty_art) is False

    # Stale extra file inside pkg fails closed.
    stale_extra = _stage_wasm_tree(tmp_path / "stale_extra", pkg_offset=200)
    extra = stale_extra / "finstack-quant-wasm" / "pkg" / "extra.js"
    extra.write_text("old\n", encoding="utf-8")
    os.utime(extra, (1_699_999_000, 1_699_999_000))
    assert slice_gate.wasm_packages_fresh(stale_extra) is False

    # Touched Rust source invalidates freshness.
    stale_src = _stage_wasm_tree(tmp_path / "stale_src", pkg_offset=200)
    os.utime(stale_src / "finstack-quant/core/src/lib.rs", (1_700_000_500, 1_700_000_500))
    assert slice_gate.wasm_packages_fresh(stale_src) is False

    # Broken symlink in inputs fails closed.
    broken_link = _stage_wasm_tree(tmp_path / "broken_link", pkg_offset=200)
    (broken_link / "finstack-quant/core/src/dangling.rs").symlink_to(broken_link / "does_not_exist.rs")
    assert slice_gate.wasm_packages_fresh(broken_link) is False

    # Directory symlink in inputs fails closed.
    dir_link = _stage_wasm_tree(tmp_path / "dir_link", pkg_offset=200)
    ext_dir = tmp_path / "external_dir"
    ext_dir.mkdir()
    (dir_link / "finstack-quant/core/src/linked").symlink_to(ext_dir)
    assert slice_gate.wasm_packages_fresh(dir_link) is False


def test_execution_groups_parallelize_independent_stages() -> None:
    """Consecutive read-only stages group into a single parallel wave."""
    assert slice_gate.execution_groups(list(ALL)) == [
        ["lint"],
        ["rust-test"],
        ["wasm-test"],
        ["gen-check", "ui-check", "all-audit"],
        ["python-test"],
        ["python-examples"],
    ]
    assert slice_gate.execution_groups(["lint", "gen-check", "ui-check"]) == [
        ["lint"],
        ["gen-check", "ui-check"],
    ]
    assert slice_gate.execution_groups(["ui-check", "all-audit", "python-test"]) == [
        ["ui-check", "all-audit"],
        ["python-test"],
    ]
    assert slice_gate.execution_groups([]) == []


def test_lint_runs_the_hooks_on_changed_files_or_everywhere_when_they_would_miss() -> None:
    """Hooks see the changed files; a deletion, build input or manifest runs the full Lint stage."""
    existing = ["AGENTS.md", "scripts/check_loc.py"]
    full = ["mise", "run", "pre-commit-run"]
    assert slice_gate.lint_command(existing)[-3:] == ["--files", *existing]
    assert slice_gate.lint_command([*existing, "no/such/file.rs"]) == full
    assert slice_gate.lint_command([*existing, "mise.toml"]) == full
    assert slice_gate.lint_command([*existing, "finstack-quant-py/Cargo.toml"]) == full


def test_the_gate_never_regenerates() -> None:
    """Like `all`, the slice gate only checks generated files."""
    commands = [slice_gate.commands_for(stage, dict.fromkeys(ALL, ""), []) for stage in ALL]
    assert "gen-write" not in str(commands)
