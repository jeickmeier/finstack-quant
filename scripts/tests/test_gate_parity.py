"""`mise run all` and CI run the same checks.

`all` is the one pre-PR gate. `checks.yml` runs the same stages split across
runners, and `full-checks.yml` the `--full` tier. These tests fail when either
side gains or loses a stage, so the two cannot drift apart. `mise run slice-gate`
runs a diff-selected subset of the same stages (`test_slice_gate.py`).
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
from typing import NamedTuple

import pytest

from scripts import slice_gate

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
TASKS = tomllib.loads((ROOT / "mise.toml").read_text(encoding="utf-8"))["tasks"]
# Local build-order stages of `all`: they compile what later stages run; each
# CI job builds what it runs itself.
LOCAL_BUILD = {"rust-build-tests"}
MISE_RUN = re.compile(r"mise run ([a-z0-9-]+(?: --[a-z-]+)*)")


class _GateCall(NamedTuple):
    command: str
    gen_skip: str
    skip_build: str
    dts_passed: str
    pytest_passed: str


@pytest.mark.parametrize(("coverage", "slow"), [(False, False), (True, False), (True, True)])
def test_rust_coverage_selects_its_budget_without_changing_test_selection(
    tmp_path: Path, coverage: bool, slow: bool
) -> None:
    """Coverage overrides the fast timeout profile, not the ignored-test filter."""
    cargo = tmp_path / "cargo"
    cargo.write_text(
        '#!/bin/sh\nprintf "%s\\t%s\\n" "${NEXTEST_PROFILE:-default}" "$*" >> "$FQ_TEST_CARGO_CALLS"\n',
        encoding="utf-8",
    )
    cargo.chmod(0o755)
    calls = tmp_path / "calls"
    env = {key: value for key, value in os.environ.items() if not key.startswith("usage_")}
    env.update({
        "PATH": f"{tmp_path}{os.pathsep}{env.get('PATH', '')}",
        "FQ_TEST_CARGO_CALLS": str(calls),
        "NEXTEST_PROFILE": "ci",
        "CI": "true",
        "usage_coverage": str(coverage).lower(),
        "usage_slow": str(slow).lower(),
    })
    shell = shutil.which("sh")
    assert shell, "a POSIX shell is required"
    result = subprocess.run(  # noqa: S603 -- fixed repository task, with a recording Cargo stub.
        [shell, "-eu", "-c", TASKS["rust-test"]["run"]],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    test_calls = [line.split("\t") for line in calls.read_text().splitlines() if "nextest" in line]
    assert len(test_calls) == 1
    profile, command = test_calls[0]
    assert profile == ("coverage" if coverage else "ci")
    assert command.startswith("llvm-cov nextest" if coverage else "nextest run")
    assert "--workspace --exclude finstack-quant-py --tests" in command
    assert ("--run-ignored only" in command) == slow
    assert ("--profile slow" in command) == slow


def test_nextest_limits_macos_spawners_without_limiting_test_processes(tmp_path: Path) -> None:
    """Exercise the workspace and scoped launchers with a recording Cargo stub."""
    shell = shutil.which("sh")
    assert shell
    cargo = tmp_path / "cargo"
    cargo.write_text(
        '#!/bin/sh\nprintf "%s %s\\n" "${TOKIO_WORKER_THREADS-unset}" "$NEXTEST_TEST_THREADS"\n',
        encoding="utf-8",
    )
    cargo.chmod(0o755)
    env = {key: value for key, value in os.environ.items() if not key.startswith("usage_")}
    env.update({
        "PATH": f"{tmp_path}{os.pathsep}{env['PATH']}",
        "NEXTEST_TEST_THREADS": "8",
        "usage_package": "test-package",
        "usage_test": "integration",
        "usage_filter": "example",
    })
    for system, override, expected in (("Darwin", None, "1"), ("Darwin", "4", "4"), ("Linux", None, "unset")):
        if override is None:
            env.pop("TOKIO_WORKER_THREADS", None)
        else:
            env["TOKIO_WORKER_THREADS"] = override
        for task in ("rust-test", "rust-test-crate", "rust-test-integration", "rust-test-filter"):
            command = f"uname() {{ echo {system}; }}\n" + TASKS[task]["run"]
            result = subprocess.run(  # noqa: S603 -- fixed local task with a recording stub.
                [shell, "-eu", "-c", command], cwd=tmp_path, env=env, capture_output=True, text=True, check=True
            )
            assert result.stdout.strip() == f"{expected} 8", (system, task, override)


def _stage_groups(records: list[_GateCall]) -> list[list[str]]:
    return [call.command.removeprefix("run ").split(" ::: ") for call in records]


def _record_gate_calls(
    tmp_path: Path,
    resume_from: str = "",
    failing_stage: str = "",
    *,
    full: bool = False,
    release: bool = False,
    skip_build: str = "",
) -> tuple[list[_GateCall], subprocess.CompletedProcess[str]]:
    """Record stage commands, build reuse and proof of completed checks."""
    tmp_path.mkdir(parents=True, exist_ok=True)
    mise = tmp_path / "mise"
    mise.write_text(
        "#!/bin/sh\n"
        'printf "%s\\t%s\\t%s\\t%s\\t%s\\n" "$*" "${FQ_GEN_SKIP_BUILD:-}" "${FQ_SKIP_BUILD:-}" '
        '"${FQ_ALL_DTS_PASSED:-}" "${FQ_ALL_PYTEST_PASSED:-}" >> "$FQ_TEST_MISE_CALLS"\n'
        '[ "$2" != "$FQ_TEST_FAILING_STAGE" ]\n',
        encoding="utf-8",
    )
    mise.chmod(0o755)
    if release:
        for command, output in (("git", "echo v0.1.0"), ("cargo", 'echo "$@"')):
            stub = tmp_path / command
            stub.write_text(f"#!/bin/sh\n{output}\n", encoding="utf-8")
            stub.chmod(0o755)
    calls = tmp_path / "mise-calls"
    calls.write_text("", encoding="utf-8")
    env = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith(("usage_", "FQ_ALL_")) and key not in {"FQ_GEN_SKIP_BUILD", "FQ_SKIP_BUILD"}
    }
    env.update({
        "PATH": f"{tmp_path}{os.pathsep}{env.get('PATH', '')}",
        "FQ_TEST_MISE_CALLS": str(calls),
        "FQ_TEST_FAILING_STAGE": failing_stage,
        "usage_from": resume_from,
        "usage_full": str(full).lower(),
        "usage_release": str(release).lower(),
        "FQ_SKIP_BUILD": skip_build,
    })
    shell = shutil.which("sh")
    assert shell, "a POSIX shell is required"
    result = subprocess.run(  # noqa: S603 -- fixed repository task with a recording mise stub.
        [shell, "-c", TASKS["all"]["run"]],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    return [_GateCall(*line.split("\t")) for line in calls.read_text(encoding="utf-8").splitlines()], result


def _workflow_runs(name: str) -> list[str]:
    """Every `mise run <task> [--flags]` a workflow executes (comment lines excluded)."""
    lines = (WORKFLOWS / name).read_text(encoding="utf-8").splitlines()
    return MISE_RUN.findall("\n".join(line for line in lines if not line.lstrip().startswith("#")))


def test_all_runs_exactly_the_checks_workflow(tmp_path: Path) -> None:
    """The full gate, CI and the slice gate have the same check stages."""
    records, result = _record_gate_calls(tmp_path)
    assert result.returncode == 0, result.stderr
    groups = _stage_groups(records)
    assert [call.gen_skip for call in records if call.command == "run gen-check"] == ["1"]
    local = {task for group in groups for task in group} - LOCAL_BUILD
    ci = {run.split()[0] for run in _workflow_runs("checks.yml")}
    assert local == ci, f"only in `all`: {sorted(local - ci)}; only in checks.yml: {sorted(ci - local)}"
    assert local == set(slice_gate.STAGES.values())
    assert groups == [
        ["pre-commit-run", "all-audit"],
        ["wasm-test"],
        ["rust-build-tests"],
        ["gen-check"],
        ["rust-test"],
        ["python-test"],
        ["python-examples"],
    ]


@pytest.mark.parametrize(
    ("start", "expected"),
    [
        (
            "all-audit",
            [
                ["all-audit"],
                ["wasm-test"],
                ["rust-build-tests"],
                ["gen-check"],
                ["rust-test"],
                ["python-test"],
                ["python-examples"],
            ],
        ),
        ("gen-check", [["gen-check"], ["rust-test"], ["python-test"], ["python-examples"]]),
        ("rust-test", [["rust-test"], ["python-test"], ["python-examples"]]),
        ("python-test", [["python-test"], ["python-examples"]]),
        ("python-examples", [["python-examples"]]),
    ],
)
def test_all_resumes_at_the_selected_pr_stage(tmp_path: Path, start: str, expected: list[list[str]]) -> None:
    """Earlier stages are skipped, including earlier members of a parallel group."""
    records, result = _record_gate_calls(tmp_path, resume_from=start)
    assert result.returncode == 0, result.stderr
    assert _stage_groups(records) == expected
    if start == "gen-check":
        assert records[0].gen_skip == ""


@pytest.mark.parametrize("stage", ["typo", ":::"])
def test_all_rejects_an_unknown_stage(tmp_path: Path, stage: str) -> None:
    """An invalid stage or parallel separator token fails before invoking any checks."""
    records, result = _record_gate_calls(tmp_path, resume_from=stage)
    assert result.returncode == 2
    assert f"Unknown PR gate stage: {stage}" in result.stderr
    assert records == []


@pytest.mark.parametrize("stage", ["wasm-test", "python-test"])
def test_all_stops_on_stage_failure(tmp_path: Path, stage: str) -> None:
    """A failing stage prevents later groups, including documentation, from starting."""
    records, result = _record_gate_calls(tmp_path, failing_stage=stage, full=True)
    groups = _stage_groups(records)
    assert result.returncode == 1
    assert groups[-1] == [stage]
    assert ["all-doc"] not in groups


def test_full_tier_runs_the_full_checks_workflow() -> None:
    """Every `full-checks.yml` step except coverage instrumentation runs under `all --full`.

    The fast stages count: `--full` runs them first, and in the nightly run
    Python coverage runs `python-examples` in place of the skipped Test Python.
    """
    local = set(MISE_RUN.findall(TASKS["all"]["run"])) | set(slice_gate.STAGES.values())
    ci = {run for run in _workflow_runs("full-checks.yml") if "--coverage" not in run}
    assert ci <= local, f"full-checks.yml runs {sorted(ci - local)}, which `all --full` does not"


def test_fast_tests_in_full_tier_is_set_on_both_tiers() -> None:
    """A caller that skips Test Rust and Test Python must have the full tier stand in for them."""
    flag = "fast-tests-in-full-tier: true"
    for workflow in sorted(WORKFLOWS.glob("*.yml")):
        if workflow.name in {"checks.yml", "full-checks.yml"}:
            continue
        text = workflow.read_text(encoding="utf-8")
        calls = {
            name: flag in text.split(f"uses: ./.github/workflows/{name}", 1)[1].split("\n\n", 1)[0]
            for name in ("checks.yml", "full-checks.yml")
            if f"uses: ./.github/workflows/{name}" in text
        }
        if any(calls.values()):
            assert calls == {"checks.yml": True, "full-checks.yml": True}, (
                f"{workflow.name} sets `{flag}` on one tier only: {calls}"
            )


def test_all_does_not_regenerate() -> None:
    """A check gate must not rewrite generated files first: `gen-write` stays out of `all`."""
    assert "depends" not in TASKS["all"]
    assert "gen-write" not in TASKS["all"]["run"]


def test_retired_gates_are_gone() -> None:
    """Gates replaced by `all` do not come back under their old names."""
    for name in ("all-ci", "all-lint", "phase-gate", "gen-check-ui", "python-doc"):
        assert name not in TASKS, f"`{name}` was folded into `mise run all`; do not reintroduce it"


def test_checks_workflow_skips_no_hooks() -> None:
    """CI and the local workspace gate run all check-stage hooks."""
    assert "SKIP:" not in (WORKFLOWS / "checks.yml").read_text(encoding="utf-8")


@pytest.mark.parametrize(
    ("check", "invalid"),
    [
        ("trailing-whitespace", b"text \n"),
        ("end-of-file", b"text"),
        ("end-of-file", b"text\n\n"),
        ("lf", b"text\r\n"),
    ],
)
def test_text_format_checks_report_without_editing(tmp_path: Path, check: str, invalid: bytes) -> None:
    """Each text check reports invalid input and leaves the bytes intact."""
    clean = tmp_path / "clean.txt"
    clean.write_bytes(b"text\n")
    dirty = tmp_path / "dirty.txt"
    dirty.write_bytes(invalid)
    result = subprocess.run(  # noqa: S603 -- fixed local checker with test files.
        [sys.executable, str(ROOT / "scripts" / "check_text_format.py"), check, str(clean), str(dirty)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 1
    assert str(dirty) in result.stdout
    assert str(clean) not in result.stdout
    assert dirty.read_bytes() == invalid


def test_text_format_all_mode_reports_every_violation_and_respects_excludes(tmp_path: Path) -> None:
    """Combined `all` mode reports every rule broken in one pass and applies per-rule excludes."""
    clean = tmp_path / "clean.txt"
    clean.write_bytes(b"ok\n")
    empty = tmp_path / "empty.txt"
    empty.write_bytes(b"")
    multi = tmp_path / "multi.txt"
    multi.write_bytes(b"trailing \r\n\r\n")
    canonical = tmp_path / "canonical" / "fixture.json"
    canonical.parent.mkdir()
    canonical.write_bytes(b'{"a": 1}')
    canonical_crlf = tmp_path / "canonical" / "crlf.json"
    canonical_crlf.write_bytes(b'{"a": 1} \r\n')

    result = subprocess.run(  # noqa: S603 -- fixed local checker with test files.
        [
            sys.executable,
            str(ROOT / "scripts" / "check_text_format.py"),
            "all",
            "--exclude-end-of-file",
            r"/canonical/",
            "--",
            str(clean),
            str(empty),
            str(multi),
            str(canonical),
            str(canonical_crlf),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 1
    assert str(clean) not in result.stdout
    assert str(empty) not in result.stdout
    assert str(canonical) not in result.stdout
    assert f"{multi}: failed trailing-whitespace check" in result.stdout
    assert f"{multi}: failed end-of-file check" in result.stdout
    assert f"{multi}: failed lf check" in result.stdout
    assert f"{canonical_crlf}: failed trailing-whitespace check" in result.stdout
    assert f"{canonical_crlf}: failed lf check" in result.stdout
    assert f"{canonical_crlf}: failed end-of-file check" not in result.stdout
    assert multi.read_bytes() == b"trailing \r\n\r\n"


def test_every_generated_root_is_marked_generated() -> None:
    """Each path `gen-check` digests carries `linguist-generated` in `.gitattributes`."""
    sys.path.insert(0, str(ROOT / "scripts"))
    from generation_digest import DEFAULT_PATHS

    probes = []
    for path in DEFAULT_PATHS:
        target = ROOT / path
        if target.is_dir():
            files = sorted(p for p in target.rglob("*") if p.is_file())
            assert files, f"{path} has no files"
            target = files[0]
        probes.append(str(target.relative_to(ROOT)))
    vcs = shutil.which("git")
    assert vcs, "git is required"
    out = subprocess.run(  # noqa: S603 -- fixed check-attr subcommand on repository paths; no shell.
        [vcs, "check-attr", "linguist-generated", "--", *probes],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    unmarked = [line.split(":")[0] for line in out.splitlines() if not line.endswith(": true")]
    assert unmarked == [], f"add a linguist-generated pattern to .gitattributes for: {unmarked}"


@pytest.mark.parametrize(
    ("start", "release", "skip_build", "dts", "fast_pytest"),
    [
        ("", False, "", "1", "1"),
        ("", True, "", "1", "1"),
        ("python-test", False, "", "0", "1"),
        ("python-examples", False, "", "0", "0"),
        ("python-examples", False, "1", "0", "0"),
    ],
)
def test_docs_reuse_only_checks_completed_in_this_gate(
    tmp_path: Path, start: str, release: bool, skip_build: str, dts: str, fast_pytest: str
) -> None:
    """Resuming after a stage cannot substitute its build for a successful test run."""
    records, result = _record_gate_calls(tmp_path, start, full=not release, release=release, skip_build=skip_build)
    assert result.returncode == 0, result.stderr
    assert [call for call in records if call.dts_passed or call.pytest_passed] == [
        _GateCall("run all-doc", "", skip_build or dts, dts, fast_pytest)
    ]
    skips = {call.command: call.skip_build for call in records}
    assert skips["run python-test --doctest"] == (skip_build or fast_pytest)
    assert skips["run wasm-test --doctest"] == "1"
    assert skips["run python-test --slow"] == "1"
    if release:
        assert "run rust-publish-checks" in skips
        assert "semver-checks check-release" in result.stdout


@pytest.mark.parametrize(
    ("skip_build", "passed", "expected"),
    [
        ("0", "0", ["run wasm-build", "docs:check"]),
        ("1", "0", ["docs:check"]),
        ("1", "1", ["docs:lint"]),
        ("0", "1", ["run wasm-build", "docs:check"]),
    ],
)
def test_wasm_docs_recheck_declarations_on_rebuild(
    tmp_path: Path, skip_build: str, passed: str, expected: list[str]
) -> None:
    """Standalone or rebuilt packages require the declaration suite as well as the docs checks."""
    for command, output in (("mise", "$*"), ("npm", "$4")):
        stub = tmp_path / command
        stub.write_text(f'#!/bin/sh\necho "{output}"\n', encoding="utf-8")
        stub.chmod(0o755)
    shell = shutil.which("sh")
    assert shell
    result = subprocess.run(  # noqa: S603 -- fixed task against recording tools.
        [shell, "-c", TASKS["wasm-doc"]["run"]],
        cwd=tmp_path,
        env={
            "PATH": str(tmp_path),
            "FQ_SKIP_BUILD": skip_build,
            "FQ_ALL_DTS_PASSED": passed,
        },
        capture_output=True,
        text=True,
        check=True,
    )
    assert result.stdout.splitlines() == expected


def test_standalone_docs_keep_both_declaration_and_tooling_tests() -> None:
    """The separate docs CI job must remain complete without a preceding gate."""
    scripts = json.loads((ROOT / "finstack-quant-wasm/package.json").read_text(encoding="utf-8"))["scripts"]
    assert "wasm-doc" in TASKS["all-doc"]["depends"]
    assert scripts["docs:check"] == "npm run docs:lint && npm run test:dts"
    assert "npm run test:docs-tools" in scripts["docs:lint"]
    assert "test:dts" not in scripts["docs:lint"]


def test_pre_commit_run_overlaps_domain_linters_without_dropping_hooks() -> None:
    """`pre-commit-run` overlaps the four domain tasks with `pre-commit-hooks` skipping only those four IDs."""
    run_spec = TASKS["pre-commit-run"]["run"]
    assert run_spec == [{"tasks": ["pre-commit-hooks", "rust-lint", "python-lint", "python-typecheck", "wasm-lint"]}]
    hooks_cmd = TASKS["pre-commit-hooks"]["run"]
    assert 'SKIP="${SKIP:+$SKIP,}rust-lint,python-lint,python-typecheck,wasm-lint"' in hooks_cmd
    assert "pre-commit run --all-files --hook-stage pre-commit" in hooks_cmd
