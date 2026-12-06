# ruff: noqa: S101
"""Tier 4 E2E Real-World Developer CI Workflow Scenarios across F1-F30."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import sys

import pytest

from .harness import (
    BACKDATED_MTIME_NS,
    REPO_ROOT,
    backdate_mtime,
    cargo_metadata_no_deps,
    cargo_tree_features,
    collect_task_commands,
    doctest_cargo_selection,
    find_pydoc_build_script,
    find_tier3_roadmap_docs,
    function_calls_attr_in_code,
    git_status_porcelain,
    has_built_finstack_extension,
    load_mise_tasks,
    load_toml,
    load_yaml,
    make_docs_site_lesson,
    make_rustdoc_json,
    parse_slice_gate_dry_run,
    read_jsonl,
    run_cmd,
    run_mise_task_stubbed,
    stage_script_repo,
    stage_synthetic_docs_site,
    stage_synthetic_schema_workspace,
    stage_synthetic_slice_gate_repo,
    stage_wasm_package_copy,
)

EMBEDDED_DEFAULT_INPUTS = (
    "finstack-quant/margin/data/margin/ccp_methodologies.v1.json",
    "finstack-quant/margin/data/margin/collateral_schedules.v1.json",
    "finstack-quant/models/data/defaults/pricer_defaults.v1.json",
    "finstack-quant/statements-analytics/data/accounting/ecl_policy.v1.json",
)
EMBEDDED_DEFAULT_OUTPUTS = (
    "finstack-quant/margin/src/registry/generated_defaults.rs",
    "finstack-quant/models/src/monte_carlo/generated_defaults.rs",
    "finstack-quant/statements-analytics/src/analysis/ecl/generated_defaults.rs",
)


def test_t4_noop_regeneration_workflow_preserves_cargo_and_codegen_mtimes(tmp_path: Path) -> None:
    """Simulate a no-op gen-write loop verifying zero Cargo Rust mtime or TS/Python wire mtime churn."""
    ws = stage_synthetic_schema_workspace(tmp_path)
    wasm_pkg = stage_wasm_package_copy(ws)
    for rel in EMBEDDED_DEFAULT_INPUTS:
        dst = ws / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel, dst)

    emb_py = str(REPO_ROOT / "scripts" / "generate_embedded_defaults.py")
    contract_mjs = str(wasm_pkg / "scripts" / "generate-contract-types.mjs")
    sync_py = str(REPO_ROOT / "scripts" / "sync_generated_ts_index.py")
    wire_py = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")
    digest_py = str(REPO_ROOT / "scripts" / "generation_digest.py")
    py_out = ws / "finstack-quant-py" / "finstack_quant" / "_wire"
    manifest = ws / "manifest.txt"

    def run_gen_write_subset() -> None:
        assert run_cmd([sys.executable, emb_py, "--root", str(ws)]).returncode == 0
        assert run_cmd(["node", contract_mjs], cwd=wasm_pkg).returncode == 0
        assert run_cmd([sys.executable, sync_py, "--directory", str(wasm_pkg / "types" / "generated")]).returncode == 0
        assert run_cmd([sys.executable, wire_py, "--out", str(py_out)], cwd=ws).returncode == 0
        assert (
            run_cmd([
                sys.executable,
                digest_py,
                "--root",
                str(ws),
                "--manifest",
                str(manifest),
                "--write-manifest",
                "finstack-quant/margin/src/registry/generated_defaults.rs",
                "finstack-quant-wasm/types",
                "finstack-quant-py/finstack_quant/_wire",
            ]).returncode
            == 0
        )

    run_gen_write_subset()
    outputs = [
        *(ws / rel for rel in EMBEDDED_DEFAULT_OUTPUTS),
        wasm_pkg / "types" / "valuation-result.d.ts",
        wasm_pkg / "types" / "generated" / "alpha" / "alpha.ts",
        wasm_pkg / "types" / "generated" / "index.ts",
        py_out / "__init__.pyi",
        py_out / "alpha.pyi",
        manifest,
    ]
    for path in outputs:
        assert path.is_file()
        backdate_mtime(path)

    run_gen_write_subset()
    for path in outputs:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"T4 no-op gen-write busted mtime on unchanged `{path.relative_to(ws)}`"
        )

    assert run_cmd([sys.executable, emb_py, "--root", str(ws), "--check"]).returncode == 0
    assert run_cmd(["node", contract_mjs, "--check"], cwd=wasm_pkg).returncode == 0
    assert run_cmd([sys.executable, wire_py, "--out", str(py_out), "--check"], cwd=ws).returncode == 0


def test_t4_edit_fix_recheck_developer_lint_loop_across_languages(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Simulate introducing, catching, fixing, and rechecking violations across Rust, Python, WASM, schema, and text."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import check_schema_residue as csr

    # 1. Stage isolated workspace for Rust + schema residue + PyO3 + text format
    ws = tmp_path / "ws"
    stage_script_repo(ws, ["check_lint_suppressions.py", "check_schema_residue.py"])
    (ws / "scripts" / "generated-artifacts.txt").write_text("", encoding="utf-8")
    for rel_path, _enum_name in csr.ENUM_NAMING_EXCEPTIONS:
        dst = ws / rel_path
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel_path, dst)

    rs_file = ws / "finstack-quant" / "core" / "src" / "demo.rs"
    rs_file.parent.mkdir(parents=True, exist_ok=True)
    pyo3_file = ws / "finstack-quant-py" / "src" / "demo.rs"
    pyo3_file.parent.mkdir(parents=True, exist_ok=True)
    doc_file = ws / "docs" / "note.json"
    doc_file.parent.mkdir(parents=True, exist_ok=True)
    txt_file = ws / "notes.txt"

    wasm_pkg = stage_wasm_package_copy(tmp_path / "wasm_loop", copy_lint_configs=True)
    js_file = wasm_pkg / "exports" / "sample.js"
    js_file.parent.mkdir(parents=True, exist_ok=True)

    # Warm WASM lint cache first on clean file
    js_file.write_text("export const sample = { value: 1 };\n", encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode == 0
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode == 0

    # Inject violations across all 5 checkers
    retired_key = '"' + "fr" + "eq" + '": 1'  # schema-rejection-test
    rs_file.write_text("#[allow(clippy::unwrap_used)]\npub fn bad() {}\n", encoding="utf-8")
    pyo3_file.write_text("/// Inline PyO3 doc\n#[pyfunction]\npub fn f() {}\n", encoding="utf-8")
    doc_file.write_text("{" + retired_key + "}\n", encoding="utf-8")  # schema-rejection-test
    js_file.write_text("var broken = 1;\nexport const sample = { broken };\n", encoding="utf-8")
    txt_file.write_bytes(b"line with space \r\n")

    assert run_cmd([sys.executable, str(ws / "scripts" / "check_lint_suppressions.py")], cwd=ws).returncode == 1
    assert (
        run_cmd([
            sys.executable,
            str(REPO_ROOT / "scripts" / "check_pyo3_no_inline_docs.py"),
            str(pyo3_file),
        ]).returncode
        == 1
    )
    assert run_cmd([sys.executable, str(ws / "scripts" / "check_schema_residue.py")], cwd=ws).returncode == 1
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode != 0
    assert (
        run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_text_format.py"), "lf", str(txt_file)]).returncode
        == 1
    )

    # Developer fixes every violation -> all 5 checkers transition to exit 0
    rs_file.write_text("pub fn good() {}\n", encoding="utf-8")
    pyo3_file.write_text('#[doc = pydoc!("demo", "f")]\n#[pyfunction]\npub fn f() {}\n', encoding="utf-8")
    doc_file.write_text('{"status": "ok"}\n', encoding="utf-8")
    js_file.write_text("export const sample = { value: 1 };\n", encoding="utf-8")
    txt_file.write_bytes(b"clean line\n")

    assert run_cmd([sys.executable, str(ws / "scripts" / "check_lint_suppressions.py")], cwd=ws).returncode == 0
    assert (
        run_cmd([
            sys.executable,
            str(REPO_ROOT / "scripts" / "check_pyo3_no_inline_docs.py"),
            str(pyo3_file),
        ]).returncode
        == 0
    )
    assert run_cmd([sys.executable, str(ws / "scripts" / "check_schema_residue.py")], cwd=ws).returncode == 0
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode == 0
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode == 0
    for mode in ("trailing-whitespace", "end-of-file", "lf"):
        assert (
            run_cmd([
                sys.executable,
                str(REPO_ROOT / "scripts" / "check_text_format.py"),
                mode,
                str(txt_file),
            ]).returncode
            == 0
        )


@pytest.mark.timeout(180)
def test_t4_end_to_end_gen_check_readonly_digest_idempotency() -> None:
    """Run all read-only non-Cargo gen-check verifiers on the repo and confirm digest + git status stability."""
    before_status = git_status_porcelain()
    dig_script = str(REPO_ROOT / "scripts" / "generation_digest.py")
    before = run_cmd([sys.executable, dig_script, "--check-manifest"], cwd=REPO_ROOT, timeout=60)
    assert before.returncode == 0, before.stdout + before.stderr
    before_digest = before.stdout.strip()

    verifiers = [
        [sys.executable, str(REPO_ROOT / "scripts" / "generate_embedded_defaults.py"), "--check"],
        ["node", str(REPO_ROOT / "finstack-quant-wasm" / "scripts" / "generate-contract-types.mjs"), "--check"],
        [sys.executable, str(REPO_ROOT / "scripts" / "sync_generated_ts_index.py"), "--check"],
        ["node", str(REPO_ROOT / "finstack-quant-wasm" / "scripts" / "generate-wire-type-fields.mjs"), "--check"],
        [sys.executable, str(REPO_ROOT / "scripts" / "generate_python_wire_types.py"), "--check"],
        [sys.executable, str(REPO_ROOT / "scripts" / "check_schema_residue.py")],
        [sys.executable, "-m", "scripts.serde_audit", "--check"],
    ]
    for argv in verifiers:
        res = run_cmd(argv, cwd=REPO_ROOT, timeout=150)
        assert res.returncode == 0, f"verifier failed ({argv}):\n{res.stdout}{res.stderr}"

    after = run_cmd([sys.executable, dig_script], cwd=REPO_ROOT, timeout=60)
    assert after.returncode == 0, after.stderr
    assert after.stdout.strip() == before_digest
    assert git_status_porcelain() == before_status


def test_t4_rust_inner_loop_zero_thrash_workflow() -> None:
    """Simulate scoped crate -> workspace test -> python-build -> doctest -> generate_contracts with zero Cargo thrash."""
    baseline = cargo_tree_features("--workspace", "--exclude", "finstack-quant-py", "-e", "normal,build,dev")
    for label, sel in (
        ("core", ("-p", "finstack-quant-core", "-e", "normal,build,dev")),
        ("valuations", ("-p", "finstack-quant-valuations", "-e", "normal,build,dev")),
        ("python-build", ("-p", "finstack-quant-py", "--features", "extension-module", "-e", "normal,build")),
        ("doctest", (*doctest_cargo_selection(), "-e", "normal,build,dev")),
    ):
        feats = cargo_tree_features(*sel)
        drift = {
            pkg: (sorted(feats[pkg]), sorted(baseline[pkg]))
            for pkg in set(baseline) & set(feats)
            if feats[pkg] != baseline[pkg]
        }
        assert not drift, f"T4 Rust inner-loop feature thrash on {label}: {drift}"

    cargo = load_toml("Cargo.toml")
    dev = cargo["profile"]["dev"]
    packages = dev.get("package", {})
    default_opt = dev.get("opt-level", 0)
    assert packages.get("*", {}).get("opt-level") == 2
    for binding_pkg in ("finstack-quant-py", "finstack-quant-wasm"):
        effective_opt = packages.get(binding_pkg, {}).get("opt-level", default_opt)
        assert effective_opt == 0, (
            f"T4 F13 violation: effective dev opt-level for {binding_pkg} is {effective_opt}, expected 0"
        )

    meta = cargo_metadata_no_deps()
    by_name = {pkg["name"]: pkg for pkg in meta["packages"]}
    assert any(t["name"] == "generate_contracts" for t in by_name["finstack-quant-valuations"]["targets"])
    assert not any(t["name"] == "generate_contracts" for t in by_name["finstack-quant-wasm"]["targets"])

    nextest = load_toml(".config/nextest.toml")
    assert "slow" in nextest["profile"]


def test_t4_nightly_rust_doc_workflow(tmp_path: Path) -> None:
    """Verify rust-doc orchestrates 1 stable doc + 1 isolated nightly JSON pass feeding all 3 doc checkers."""
    rc, events, _out, err = run_mise_task_stubbed(tmp_path / "doc_run", "rust-doc")
    assert rc == 0, err
    tool_cmds = [e["joined"] for e in events if e["kind"] == "tool"]

    stable_docs = [c for c in tool_cmds if c.startswith("cargo doc")]
    nightly_docs = [c for c in tool_cmds if c.startswith("cargo +nightly") and "doc" in c]
    public_api_calls = [c for c in tool_cmds if "public-api" in c]

    assert len(stable_docs) == 1, f"expected 1 stable cargo doc call, got {stable_docs}"
    assert len(nightly_docs) == 1, f"expected 1 nightly cargo +nightly doc call, got {nightly_docs}"
    assert len(public_api_calls) == 0, f"T4 F16 violation: cargo public-api still invoked: {public_api_calls}"
    checker_src = (REPO_ROOT / "scripts" / "check_public_api_input_docs.py").read_text(encoding="utf-8")
    assert '"public-api"' not in checker_src, (
        "T4 F16 violation: check_public_api_input_docs.py still calls `cargo public-api`"
    )

    for checker in ("check_public_api_input_docs.py", "check_deprecated_annotations.py", "check_single_path.py"):
        assert any(checker in c for c in tool_cmds), f"rust-doc dropped {checker}"

    nightly_idx = next(i for i, c in enumerate(tool_cmds) if c.startswith("cargo +nightly") and "doc" in c)
    input_idx = next(i for i, c in enumerate(tool_cmds) if "check_public_api_input_docs.py" in c)
    assert nightly_idx < input_idx, (
        "T4 F16 violation: check_public_api_input_docs.py ran before the single workspace nightly rustdoc JSON build"
    )

    # Verify synthetic shared JSON works with both checkers end-to-end.
    doc_dir = tmp_path / "syn" / "doc"
    doc_dir.mkdir(parents=True)
    doc = make_rustdoc_json(
        "finstack_quant_core",
        functions=[
            {
                "id": 10,
                "name": "wf_fn",
                "params": ["rate"],
                "docs": "Summary.\n\n# Arguments\n\n- `rate` - Annual continuously compounded decimal interest rate.\n",
            }
        ],
    )
    (doc_dir / "finstack_quant_core.json").write_text(json.dumps(doc), encoding="utf-8")
    in_script = str(REPO_ROOT / "scripts" / "check_public_api_input_docs.py")
    argv = [sys.executable, in_script, "--skip-build", "-p", "finstack-quant-core"]
    if "--doc-dir" in run_cmd([sys.executable, in_script, "--help"]).stdout:
        argv.extend(["--doc-dir", str(doc_dir)])
    assert run_cmd(argv, env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "syn")}).returncode == 0
    assert (
        run_cmd([
            sys.executable,
            str(REPO_ROOT / "scripts" / "check_single_path.py"),
            str(doc_dir),
            str(tmp_path / "syn" / "report.md"),
        ]).returncode
        == 0
    )


@pytest.mark.timeout(180)
def test_t4_wasm_and_ui_dev_gate_workflow() -> None:
    """Verify full WASM + UI built-artifact dev gate workflow passes with clean git status."""
    wasm_dir = REPO_ROOT / "finstack-quant-wasm"
    ui_dir = REPO_ROOT / "finstack-quant-ui"
    for rel in ("pkg/finstack_quant_wasm_bg.wasm", "pkg-node/finstack_quant_wasm.js"):
        assert (wasm_dir / rel).is_file(), (
            f"M3/M6 build prerequisite missing: finstack-quant-wasm/{rel}; run `mise run wasm-test` first"
        )

    before_status = git_status_porcelain()
    for argv, cwd in (
        (["npm", "--prefix", str(wasm_dir), "run", "test:facade"], REPO_ROOT),
        (["node", str(wasm_dir / "scripts" / "gen-facade-dts.mjs"), "--check"], wasm_dir),
        (["npm", "--prefix", str(wasm_dir), "run", "test:dts"], REPO_ROOT),
        (["node", str(ui_dir / "scripts" / "gen.mjs"), "--check"], ui_dir),
        (["node", str(ui_dir / "scripts" / "run-fixtures.mjs"), "--check"], ui_dir),
    ):
        res = run_cmd(argv, cwd=cwd, timeout=150)
        assert res.returncode == 0, f"T4 WASM/UI workflow step failed ({argv}):\n{res.stdout}{res.stderr}"

    after_status = git_status_porcelain()
    new_lines = sorted(set(after_status.splitlines()) - set(before_status.splitlines()))
    assert not new_lines, f"T4 WASM/UI workflow left untracked/dirty files in git: {new_lines}"


@pytest.mark.timeout(180)
def test_t4_python_binding_and_notebook_workflow() -> None:
    """Verify incremental pydoc, collapsed stub tests, batched ty wire tests, parity tests, and notebook runner."""
    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )
    assert find_pydoc_build_script() is not None, (
        "M2/M6 build prerequisite missing: finstack-quant-py build-script-build not found"
    )

    py_tests = [
        "finstack-quant-py/tests/test_runtime_docs.py",
        "finstack-quant-py/tests/parity/test_keyword_calls.py",
        "finstack-quant-py/tests/test_wire_types.py",
        "finstack-quant-py/tests/test_wire_host_types.py",
        "finstack-quant-py/tests/parity/test_rust_names.py",
        "finstack-quant-py/tests/parity/test_zero_trace_invariants.py",
    ]
    res = run_cmd([sys.executable, "-m", "pytest", "-q", *py_tests], cwd=REPO_ROOT, timeout=150)
    assert res.returncode == 0, res.stdout + res.stderr

    runner_src = (REPO_ROOT / "finstack-quant-py" / "examples" / "notebooks" / "run_all_notebooks.py").read_text(
        encoding="utf-8"
    )
    assert not function_calls_attr_in_code(runner_src, "run_notebook", "read_bytes"), (
        "T4 F26 violation: run_notebook() still calls .read_bytes() per notebook"
    )
    assert "FINSTACK_EXPECTED_EXTENSION_SHA256" in runner_src


@pytest.mark.timeout(120)
def test_t4_docs_site_incremental_rebuild_workflow(tmp_path: Path) -> None:
    """Simulate cold parallel -> warm no-op -> 1-file edit -> --force docs-site developer rebuild loop."""
    help_out = run_cmd([sys.executable, str(REPO_ROOT / "docs-site/gen/run_lesson_snippets.py"), "--help"]).stdout
    assert "--jobs" in help_out, "F27 violation: docs-site/gen/run_lesson_snippets.py does not yet accept --jobs"
    assert "--force" in help_out, "F27 violation: docs-site/gen/run_lesson_snippets.py does not yet accept --force"

    l1, nb1 = make_docs_site_lesson(
        "1.1",
        "b1",
        "l1.ipynb",
        displayed_code="x = 2 + 2\nprint(x)\n",
        canonical_code="x = 2 + 2\nassert x == 4\nprint(x)\n",
        title="Lesson 1",
    )
    l2, nb2 = make_docs_site_lesson(
        "1.2",
        "b2",
        "l2.ipynb",
        displayed_code="y = 3 + 3\nprint(y)\n",
        canonical_code="y = 3 + 3\nassert y == 6\nprint(y)\n",
        title="Lesson 2",
    )
    staged = stage_synthetic_docs_site(tmp_path, lessons=[l1, l2], notebooks={"l1.ipynb": nb1, "l2.ipynb": nb2})
    rls_script = str(staged["site"] / "gen" / "run_lesson_snippets.py")
    ev1 = staged["build"] / "snippets" / "1.1.json"
    ev2 = staged["build"] / "snippets" / "1.2.json"

    def run_rls(*extra: str) -> None:
        proc = run_cmd([sys.executable, rls_script, *extra], cwd=staged["site"], env=staged["env"], timeout=90)
        assert proc.returncode == 0, proc.stdout + proc.stderr

    # 1. Cold parallel build (--jobs 2) -> produces valid evidence for 2/2 lessons
    run_rls("--jobs", "2")
    assert ev1.is_file()
    assert ev2.is_file()
    assert json.loads(ev1.read_text(encoding="utf-8"))["status"] == "passed"
    assert json.loads(ev2.read_text(encoding="utf-8"))["status"] == "passed"

    # 2. Warm no-op re-run -> both evidence files keep backdated mtime (2/2 skipped!)
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    run_rls("--jobs", "2")
    assert ev1.stat().st_mtime_ns == BACKDATED_MTIME_NS, "warm docs-site re-ran unchanged lesson 1.1"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS, "warm docs-site re-ran unchanged lesson 1.2"

    # 3. Edit ONLY lesson 1.1 -> ONLY 1.1 rebuilds, 1.2 stays skipped!
    (staged["content"] / "1/1.1.mdx").write_text(l1["mdx"] + "\nUpdated prose.\n", encoding="utf-8")
    run_rls("--jobs", "2")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS, "edited lesson 1.1 did not rebuild"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS, "untouched lesson 1.2 unexpectedly rebuilt"

    # 4. --force re-run -> BOTH 1.1 and 1.2 rebuild!
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    run_rls("--jobs", "2", "--force")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS

    # 5. mise docs-site-build no longer unconditionally runs docs-site-install
    tasks = load_mise_tasks()
    assert "docs-site-install" not in tasks["docs-site-build"].get("depends", [])


def test_t4_workflow_docs_only_edit_fast_slice_loop(tmp_path: Path) -> None:
    """Simulate a docs-only edit running ONLY lint via slice-gate while still running check_schema_residue."""
    rc, selected, _o, _e = parse_slice_gate_dry_run(["docs/index.md"])
    assert rc == 0
    assert selected == ["lint"], f"docs-only edit over-triggered stages: {selected}"

    repo, log, env = stage_synthetic_slice_gate_repo(tmp_path)
    res = run_cmd(
        [sys.executable, str(repo / "scripts" / "slice_gate.py"), "--paths", "docs/index.md"], cwd=repo, env=env
    )
    assert res.returncode == 0, res.stdout + res.stderr
    calls = read_jsonl(log)
    assert calls
    assert all(c["tool"] == "uv" and "pre-commit" in c["argv"] for c in calls), f"unexpected stages invoked: {calls}"

    # Confirm check_schema_residue.py is routed via pre-commit for docs/index.md.
    pre_commit = load_yaml(".pre-commit-config.yaml")
    tasks = load_mise_tasks()
    has_residue_in_lint = False
    for hook in [h for r in pre_commit.get("repos", []) for h in r.get("hooks", [])]:
        entry = str(hook.get("entry", ""))
        if "check_schema_residue.py" in entry:
            has_residue_in_lint = True
        else:
            m = re.search(r"mise\s+run\s+([a-z0-9-]+)", entry)
            if m and "check_schema_residue.py" in "\n".join(collect_task_commands(tasks, m.group(1))):
                has_residue_in_lint = True
    assert has_residue_in_lint


def test_t4_workflow_rust_unit_test_edit_fast_slice_loop(tmp_path: Path) -> None:
    """Simulate editing a Rust golden test running ONLY lint + rust-test without gen-check."""
    path = "finstack-quant/valuations/tests/golden/theta.rs"
    rc, selected, _o, _e = parse_slice_gate_dry_run([path])
    assert rc == 0
    assert set(selected) == {"lint", "rust-test"}, f"Rust test edit selected unexpected stages: {selected}"

    repo, log, env = stage_synthetic_slice_gate_repo(tmp_path)
    res = run_cmd([sys.executable, str(repo / "scripts" / "slice_gate.py"), "--paths", path], cwd=repo, env=env)
    assert res.returncode == 0, res.stdout + res.stderr
    stages = {c["stage"] for c in read_jsonl(log)}
    assert "rust-test" in stages
    assert "gen-check" not in stages
    assert "python-test" not in stages


def test_t4_workflow_python_unit_test_vs_notebook_edit_loop() -> None:
    """Verify Python unit-test edit skips notebooks and gen-check while notebook edit runs python-test -> python-examples."""
    rc_unit, sel_unit, _o1, _e1 = parse_slice_gate_dry_run(["finstack-quant-py/tests/test_core_parity.py"])
    assert rc_unit == 0
    assert set(sel_unit) == {"lint", "python-test"}, f"Python unit test edit over-triggered: {sel_unit}"

    rc_nb, sel_nb, _o2, _e2 = parse_slice_gate_dry_run([
        "finstack-quant-py/examples/notebooks/03_analytics/return_contribution.ipynb"
    ])
    assert rc_nb == 0
    assert {"lint", "python-test", "python-examples"} <= set(sel_nb)
    assert sel_nb.index("python-test") < sel_nb.index("python-examples")


def test_t4_workflow_ui_component_edit_fresh_to_stale_wasm_transition(tmp_path: Path) -> None:
    """Simulate UI edit reusing fresh WASM packages, then rebuilding immediately after a WASM source touch."""
    repo, log, env = stage_synthetic_slice_gate_repo(tmp_path, wasm_pkg_state="fresh")
    ui_path = "finstack-quant-ui/src/components/Bond.tsx"

    # Step 1: fresh WASM -> 0 wasm-build calls
    r1 = run_cmd([sys.executable, str(repo / "scripts" / "slice_gate.py"), "--paths", ui_path], cwd=repo, env=env)
    assert r1.returncode == 0, r1.stdout + r1.stderr
    stages1 = [c["stage"] for c in read_jsonl(log)]
    assert "ui-check" in stages1
    assert not any(s.startswith("wasm-build") for s in stages1)

    # Step 2: touch finstack-quant-wasm/src/lib.rs to make pkg/pkg-node stale -> MUST rebuild WASM before ui-check!
    log.unlink()
    wasm_src = repo / "finstack-quant-wasm" / "src" / "lib.rs"
    os.utime(wasm_src, (1_700_005_000, 1_700_005_000))
    r2 = run_cmd([sys.executable, str(repo / "scripts" / "slice_gate.py"), "--paths", ui_path], cwd=repo, env=env)
    assert r2.returncode == 0, r2.stdout + r2.stderr
    stages2 = [c["stage"] for c in read_jsonl(log)]
    assert "ui-check" in stages2
    assert any(s.startswith("wasm-build") for s in stages2), f"stale WASM failed to trigger rebuild: {stages2}"


def test_t4_workflow_core_rust_fanout_full_gate_and_tier3_roadmap(tmp_path: Path) -> None:
    """Simulate core Rust cross-language fanout, full pre-PR + nightly gate, CI parity, and Tier-3 roadmap."""
    rc, selected, _o, _e = parse_slice_gate_dry_run(["finstack-quant/core/src/money/rounding.rs"])
    assert rc == 0
    assert {"lint", "rust-test", "gen-check", "python-test", "python-examples", "wasm-test", "ui-check"} <= set(
        selected
    )

    rc_full, events, _out, err = run_mise_task_stubbed(tmp_path, "all", ["--full"])
    assert rc_full == 0, err
    tool_events = [e for e in events if e["kind"] == "tool"]
    assert len([e for e in tool_events if e["name"] == "maturin"]) == 1
    assert (
        len([
            e
            for e in tool_events
            if e["name"] in {"wasm-pack", "wasm-bindgen"} and re.search(r"--target(?:=|\s+)web\b", e["joined"])
        ])
        == 1
    )
    assert len([e for e in tool_events if e["name"] == "cargo" and "--no-run" in e["joined"]]) <= 1

    parity = run_cmd([sys.executable, "-m", "pytest", "-q", "scripts/tests/test_gate_parity.py"])
    assert parity.returncode == 0, parity.stdout + parity.stderr

    roadmap_docs = find_tier3_roadmap_docs()
    assert roadmap_docs, "Tier-3 architectural roadmap document missing under docs/ or benchmarks/"
