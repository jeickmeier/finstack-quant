# ruff: noqa: S101
"""Tier 3 E2E Cross-Feature Combination Suite testing pairwise and multi-track invariants across F1-F30."""

from __future__ import annotations

import ast
import json
import os
from pathlib import Path
import re
import shutil
import sys
from typing import Any

import pytest

from .harness import (
    BACKDATED_MTIME_NS,
    REPO_ROOT,
    backdate_mtime,
    cargo_metadata_no_deps,
    cargo_tree_features,
    collect_task_commands,
    extract_workflow_mise_runs,
    git_check_ignore,
    git_status_porcelain,
    has_built_finstack_extension,
    load_mise_tasks,
    load_toml,
    load_yaml,
    local_helper_imports,
    make_docs_site_lesson,
    make_rustdoc_json,
    make_synthetic_notebook,
    parse_slice_gate_dry_run,
    run_cmd,
    run_mise_task_stubbed,
    stage_synthetic_docs_site,
    stage_synthetic_schema_workspace,
    stage_wasm_package_copy,
)


def test_t3_f1_f2_f3_f10_contract_codegen_chain_mtime_stability_and_digest_idempotency(tmp_path: Path) -> None:
    """Verify full TS/Python contract-codegen chain preserves every mtime and digest on no-op re-run."""
    ws = stage_synthetic_schema_workspace(tmp_path)
    wasm_pkg = stage_wasm_package_copy(ws)
    (wasm_pkg / "src").mkdir(exist_ok=True)
    (wasm_pkg / "src" / "prelude.d.ts").write_text("export interface PreludeOnly { ok: boolean; }\n", encoding="utf-8")

    py_out = ws / "finstack-quant-py" / "finstack_quant" / "_wire"
    manifest = ws / "generated-artifacts.txt"
    contract_mjs = str(wasm_pkg / "scripts" / "generate-contract-types.mjs")
    sync_py = str(REPO_ROOT / "scripts" / "sync_generated_ts_index.py")
    fields_mjs = str(wasm_pkg / "scripts" / "generate-wire-type-fields.mjs")
    wire_py = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")
    digest_py = str(REPO_ROOT / "scripts" / "generation_digest.py")

    def run_chain() -> str:
        assert run_cmd(["node", contract_mjs], cwd=wasm_pkg).returncode == 0
        assert run_cmd([sys.executable, sync_py, "--directory", str(wasm_pkg / "types" / "generated")]).returncode == 0
        assert run_cmd(["node", fields_mjs], cwd=wasm_pkg).returncode == 0
        assert run_cmd([sys.executable, wire_py, "--out", str(py_out)], cwd=ws).returncode == 0
        res_dig = run_cmd([
            sys.executable,
            digest_py,
            "--root",
            str(ws),
            "--manifest",
            str(manifest),
            "--write-manifest",
            "finstack-quant-wasm/types",
            "finstack-quant-wasm/wire-type-fields.json",
            "finstack-quant-py/finstack_quant/_wire",
        ])
        assert res_dig.returncode == 0, res_dig.stderr
        return res_dig.stdout.strip()

    first_digest = run_chain()
    tracked_files = [
        wasm_pkg / "types" / "valuation-result.d.ts",
        wasm_pkg / "types" / "generated" / "alpha" / "alpha.ts",
        wasm_pkg / "types" / "generated" / "beta" / "beta.ts",
        wasm_pkg / "types" / "generated" / "alpha" / "index.ts",
        wasm_pkg / "types" / "generated" / "beta" / "index.ts",
        wasm_pkg / "types" / "generated" / "index.ts",
        wasm_pkg / "wire-type-fields.json",
        py_out / "__init__.pyi",
        py_out / "alpha.pyi",
        py_out / "beta.pyi",
        manifest,
    ]
    for path in tracked_files:
        assert path.is_file(), f"missing chain output: {path}"
        backdate_mtime(path)

    before_chk = run_cmd([
        sys.executable,
        digest_py,
        "--root",
        str(ws),
        "--manifest",
        str(manifest),
        "--check-manifest",
        "finstack-quant-wasm/types",
        "finstack-quant-wasm/wire-type-fields.json",
        "finstack-quant-py/finstack_quant/_wire",
    ])
    assert before_chk.returncode == 0
    assert before_chk.stdout.strip() == first_digest

    second_digest = run_chain()
    assert second_digest == first_digest
    for path in tracked_files:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"T3 chain violation: unchanged `{path.relative_to(ws)}` was rewritten on no-op re-run"
        )


def test_t3_f8_f9_f11_pre_commit_hook_coverage_and_mise_wiring() -> None:
    """Verify .pre-commit-config.yaml and mise.toml preserve every required lint hook without dropping filters."""
    pre_commit = load_yaml(".pre-commit-config.yaml")
    tasks = load_mise_tasks()
    check_hooks = [
        hook
        for repo in pre_commit.get("repos", [])
        for hook in repo.get("hooks", [])
        if "stages" not in hook or "pre-commit" in hook["stages"]
    ]
    all_entries = "\n".join(str(h.get("entry", "")) for h in check_hooks)
    pre_commit_run_text = "\n".join(collect_task_commands(tasks, "pre-commit-run"))
    combined = f"{all_entries}\n{pre_commit_run_text}"

    text_hooks = [h for h in check_hooks if "check_text_format.py" in str(h.get("entry", ""))]
    assert len(text_hooks) == 1, f"expected 1 combined check_text_format.py hook, found {len(text_hooks)}"

    for required in (
        "check_lint_suppressions.py",
        "check_mod_rs_purity.py",
        "check_recalibration_boundary.py",
        "python-lint",
        "wasm-lint",
        "python-typecheck",
        "rust-lint",
    ):
        assert required in combined, f"T3 wiring violation: pre-commit/mise lost `{required}`"


def _snapshot_cache(cache_dir: Path) -> dict[str, tuple[int, int]]:
    """Snapshot file sizes and mtimes under a cache directory to detect any side-effect mutation."""
    if not cache_dir.is_dir():
        return {}
    return {
        p.relative_to(cache_dir).as_posix(): (p.stat().st_size, p.stat().st_mtime_ns)
        for p in sorted(cache_dir.rglob("*"))
        if p.is_file()
    }


@pytest.mark.timeout(120)
def test_t3_f9_warm_wasm_lint_cache_and_git_cleanliness(tmp_path: Path) -> None:
    """Verify consecutive real WASM lint/format runs populate/reuse caches in tmp_path with zero REPO_ROOT pollution."""
    before_status = git_status_porcelain()
    repo_cache_dir = REPO_ROOT / "finstack-quant-wasm" / "node_modules" / ".cache"
    before_repo_cache = _snapshot_cache(repo_cache_dir)

    src_wasm = REPO_ROOT / "finstack-quant-wasm"
    wasm_pkg = stage_wasm_package_copy(tmp_path, copy_lint_configs=True)
    for subdir in ("exports", "scripts", "benchmarks", "tests"):
        shutil.copytree(src_wasm / subdir, wasm_pkg / subdir, dirs_exist_ok=True)
    for fname in ("index.js", "README.md"):
        if (src_wasm / fname).is_file():
            shutil.copy2(src_wasm / fname, wasm_pkg / fname)

    for pass_num in (1, 2):
        r_fmt = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg, timeout=120)
        assert r_fmt.returncode == 0, f"pass {pass_num} format failed:\n{r_fmt.stdout}{r_fmt.stderr}"
        r_lint = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg, timeout=120)
        assert r_lint.returncode == 0, f"pass {pass_num} lint failed:\n{r_lint.stdout}{r_lint.stderr}"

        created = [
            p
            for p in wasm_pkg.rglob("*")
            if p.is_file() and (".cache" in p.parts or "eslintcache" in p.name or "prettiercache" in p.name)
        ]
        eslint_c = [p for p in created if "eslint" in p.as_posix().lower() and p.stat().st_size > 0]
        prettier_c = [p for p in created if "prettier" in p.as_posix().lower() and p.stat().st_size > 0]
        assert eslint_c, f"T3 F9 pass {pass_num}: missing non-empty ESLint cache under {wasm_pkg}"
        assert prettier_c, f"T3 F9 pass {pass_num}: missing non-empty Prettier cache under {wasm_pkg}"
        for cache_path in (*eslint_c, *prettier_c):
            rel_in_repo = f"finstack-quant-wasm/{cache_path.relative_to(wasm_pkg).as_posix()}"
            assert git_check_ignore(rel_in_repo), f"T3 F9: cache path not gitignored: {rel_in_repo}"

    pkg_scripts = json.loads((src_wasm / "package.json").read_text(encoding="utf-8"))["scripts"]
    for key in ("lint", "format"):
        loc = re.search(r"--cache-location\s+([^\s\"']+)", pkg_scripts[key])
        assert loc is not None, f"T3 F9: package.json scripts.{key} missing --cache-location"
        assert git_check_ignore(f"finstack-quant-wasm/{loc.group(1)}"), (
            f"T3 F9: configured --cache-location not gitignored: {loc.group(1)}"
        )

    assert _snapshot_cache(repo_cache_dir) == before_repo_cache, (
        "T3 F9 isolation violation: REPO_ROOT/finstack-quant-wasm/node_modules/.cache was mutated"
    )
    assert git_status_porcelain() == before_status, "T3 F9 violation: REPO_ROOT git status changed"


def test_t3_f10_all_gen_check_build_skip_coordination_and_gate_parity(tmp_path: Path) -> None:
    """Verify `all` coordinates build-skip into gen-check after rust-build-tests while standalone gen-check builds Cargo."""
    parity = run_cmd([sys.executable, "-m", "pytest", "-q", "scripts/tests/test_gate_parity.py"])
    assert parity.returncode == 0, parity.stdout + parity.stderr

    # Standalone gen-check MUST invoke cargo.
    rc_sa, events_sa, _o1, err_sa = run_mise_task_stubbed(tmp_path / "standalone", "gen-check")
    assert rc_sa == 0, err_sa
    assert any(e["kind"] == "tool" and e["name"] == "cargo" for e in events_sa)

    # Under `all`, cargo nextest --no-run should NOT run a second time inside gen-check after rust-build-tests.
    rc_all, events_all, _o2, err_all = run_mise_task_stubbed(tmp_path / "all", "all")
    assert rc_all == 0, err_all
    cargo_cmds = [e["joined"] for e in events_all if e["kind"] == "tool" and e["name"] == "cargo"]
    norun_cmds = [cmd for cmd in cargo_cmds if "--no-run" in cmd]
    assert len(norun_cmds) <= 1, f"T3 F10 violation: `all` ran duplicate cargo --no-run builds: {norun_cmds}"


def test_t3_f12_f13_f14_cargo_profile_alignment_and_contracts_coherence(tmp_path: Path) -> None:
    """Verify Cargo dev profiles, feature alignment across builds, and generate_contracts binary output byte-identity."""
    cargo = load_toml("Cargo.toml")
    dev = cargo["profile"]["dev"]
    packages = dev.get("package", {})
    default_opt = dev.get("opt-level", 0)
    assert dev.get("build-override", {}).get("opt-level") == 2
    assert packages.get("*", {}).get("opt-level") == 2
    for binding_pkg in ("finstack-quant-py", "finstack-quant-wasm"):
        effective_opt = packages.get(binding_pkg, {}).get("opt-level", default_opt)
        assert effective_opt == 0, (
            f"T3 F13 violation: effective dev opt-level for {binding_pkg} is {effective_opt}, expected 0"
        )

    baseline = cargo_tree_features("--workspace", "--exclude", "finstack-quant-py", "-e", "normal,build,dev")
    for label, sel in (
        ("python-build", ("-p", "finstack-quant-py", "--features", "extension-module", "-e", "normal,build")),
        ("core", ("-p", "finstack-quant-core", "-e", "normal,build,dev")),
        ("valuations", ("-p", "finstack-quant-valuations", "-e", "normal,build,dev")),
    ):
        feats = cargo_tree_features(*sel)
        drift = {
            pkg: (sorted(feats[pkg]), sorted(baseline[pkg]))
            for pkg in set(baseline) & set(feats)
            if feats[pkg] != baseline[pkg]
        }
        assert not drift, f"T3 Cargo alignment drift on {label}: {drift}"

    metadata = cargo_metadata_no_deps()
    by_name = {pkg["name"]: pkg for pkg in metadata["packages"]}
    val_targets = [t for t in by_name["finstack-quant-valuations"]["targets"] if t["name"] == "generate_contracts"]
    assert val_targets, "T3 F14 violation: finstack-quant-valuations does not own generate_contracts"
    assert not any(t["name"] == "generate_contracts" for t in by_name["finstack-quant-wasm"]["targets"])

    # When compiled binary exists (at M2/M6), run it into tmp_path and confirm byte-identical schema output.
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", str(REPO_ROOT / "target")))
    candidates = [target_dir / "debug" / "generate_contracts", target_dir / "debug" / "examples" / "generate_contracts"]
    built_bin = next((p for p in candidates if p.is_file() and os.access(p, os.X_OK)), None)
    assert built_bin is not None, (
        "M2/M6 build prerequisite missing: compiled generate_contracts binary not found under target/debug; "
        "run `mise run rust-build-tests` first"
    )
    out_root = tmp_path / "contracts_out"
    res = run_cmd([str(built_bin), "--write", "--output-root", str(out_root)], cwd=REPO_ROOT)
    assert res.returncode == 0, res.stdout + res.stderr
    generated = out_root / "schemas" / "host" / "1" / "valuation_result.schema.json"
    committed = REPO_ROOT / "finstack-quant-wasm" / "schemas" / "host" / "1" / "valuation_result.schema.json"
    assert generated.read_bytes() == committed.read_bytes()


def test_t3_f12_f16_rust_doc_isolated_nightly_target_and_shared_json_checkers(tmp_path: Path) -> None:
    """Verify rust-doc uses isolated target dir and ONE shared JSON v61 graph satisfies both input-docs and single-path."""
    tasks = load_mise_tasks()
    rust_doc_text = "\n".join(collect_task_commands(tasks, "rust-doc"))
    assert "CARGO_TARGET_DIR=" in rust_doc_text or "--target-dir" in rust_doc_text
    assert '"public-api"' not in (REPO_ROOT / "scripts" / "check_public_api_input_docs.py").read_text(encoding="utf-8")

    # Feed ONE shared `--document-private-items --document-hidden-items` v61 JSON dir through BOTH checkers.
    doc_dir = tmp_path / "doc"
    doc_dir.mkdir(parents=True)
    shared_doc = make_rustdoc_json(
        "finstack_quant_core",
        functions=[
            {
                "id": 10,
                "name": "public_clean",
                "params": ["rate"],
                "docs": "Compute rate.\n\n# Arguments\n\n- `rate` - Continuously compounded annual decimal rate.\n",
            },
            {
                "id": 11,
                "name": "hidden_internal",
                "params": ["x"],
                "docs": "",
                "attrs": ["#[doc(hidden)]"],
            },
            {
                "id": 21,
                "name": "inside_hidden_mod",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "hidden_mod", "inside_hidden_mod"],
                "in_root": False,
            },
            {
                "id": 31,
                "name": "unexported_in_private",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "private_mod", "unexported_in_private"],
                "in_root": False,
            },
            {
                "id": 32,
                "name": "exported_clean",
                "params": ["tenor"],
                "docs": "Compute tenor.\n\n# Arguments\n\n- `tenor` - Positive year fraction under Act/365F.\n",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "private_mod", "exported_clean"],
                "in_root": False,
            },
        ],
        extra_index={
            "20": {
                "id": 20,
                "crate_id": 0,
                "name": "hidden_mod",
                "visibility": "public",
                "docs": "",
                "attrs": [{"other": "#[doc(hidden)]"}],
                "inner": {"module": {"is_crate": False, "items": [21], "is_stripped": False}},
            },
            "30": {
                "id": 30,
                "crate_id": 0,
                "name": "private_mod",
                "visibility": "crate",
                "docs": "",
                "attrs": [],
                "inner": {"module": {"is_crate": False, "items": [31, 32], "is_stripped": False}},
            },
            "40": {
                "id": 40,
                "crate_id": 0,
                "name": None,
                "visibility": "public",
                "docs": None,
                "attrs": [],
                "inner": {
                    "use": {
                        "source": "private_mod::exported_clean",
                        "name": "exported_clean",
                        "id": 32,
                        "is_glob": False,
                    }
                },
            },
        },
        extra_paths={
            "20": {"crate_id": 0, "path": ["finstack_quant_core", "hidden_mod"], "kind": "module"},
            "30": {"crate_id": 0, "path": ["finstack_quant_core", "private_mod"], "kind": "module"},
        },
        root_children=[20, 30, 40],
    )
    (doc_dir / "finstack_quant_core.json").write_text(json.dumps(shared_doc), encoding="utf-8")

    input_script = str(REPO_ROOT / "scripts" / "check_public_api_input_docs.py")
    help_text = run_cmd([sys.executable, input_script, "--help"]).stdout
    argv = [sys.executable, input_script, "-p", "finstack-quant-core"]
    if "--skip-build" in help_text:
        argv.append("--skip-build")
    if "--doc-dir" in help_text:
        argv.extend(["--doc-dir", str(doc_dir)])
    r_in = run_cmd(argv, env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path)})
    assert r_in.returncode == 0, (
        f"check_public_api_input_docs failed on shared hidden-enabled v61 JSON:\n{r_in.stdout}{r_in.stderr}"
    )

    report = tmp_path / "single_path.md"
    r_sp = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_single_path.py"), str(doc_dir), str(report)])
    assert r_sp.returncode == 0, r_sp.stdout + r_sp.stderr
    assert report.is_file()


def _file_globs_pyi(path: Path) -> bool:
    """Return True if a Python file contains an AST call to `.rglob('*.pyi')` or `.glob('*.pyi')`."""
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Attribute)
            and node.func.attr in {"rglob", "glob"}
            and node.args
            and isinstance(node.args[0], ast.Constant)
            and isinstance(node.args[0].value, str)
            and ".pyi" in node.args[0].value
        ):
            return True
    return False


def test_t3_f15_f24_pydoc_and_python_stub_suites_consistent_wire_exclusion(monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify pydoc.rs, stub doctests, shared stub helper, and all 4 stub tests consistently exclude _wire/."""
    pydoc_src = (REPO_ROOT / "finstack-quant-py" / "build" / "pydoc.rs").read_text(encoding="utf-8")
    assert '"_wire"' in pydoc_src

    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import run_python_stub_doctests as doctests

    doctest_stubs = [p for p in doctests.api_paths() if p.suffix == ".pyi"]
    assert doctest_stubs
    assert not any("_wire" in p.parts for p in doctest_stubs)

    tests_root = REPO_ROOT / "finstack-quant-py" / "tests"
    test_files = [
        tests_root / "parity" / "test_keyword_calls.py",
        tests_root / "test_runtime_docs.py",
        tests_root / "test_wire_types.py",
        tests_root / "test_literal_vocabularies.py",
    ]
    shared_helpers = set.intersection(*(local_helper_imports(p, tests_root) for p in test_files))
    assert shared_helpers, "T3 F24 violation: the 4 Python stub test files do not import a shared local stub-AST helper"
    for candidate in sorted({*test_files, *shared_helpers}):
        if _file_globs_pyi(candidate):
            assert "_wire" in candidate.read_text(encoding="utf-8"), (
                f"T3 F24 violation: {candidate.relative_to(REPO_ROOT)} walks *.pyi without excluding _wire/"
            )

    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )
    res = run_cmd([sys.executable, "-m", "pytest", "-q", "finstack-quant-py/tests/test_runtime_docs.py"], timeout=120)
    assert res.returncode == 0, res.stdout + res.stderr


def test_t3_f18_f19_f20_f21_f22_dual_wasm_layout_and_shared_module_worker_isolation() -> None:
    """Verify built pkg/ + pkg-node/ layout works with require-wasm, gen-facade-dts, CJS/ESM, and isolated workers."""
    wasm_dir = REPO_ROOT / "finstack-quant-wasm"
    for rel in (
        "pkg/finstack_quant_wasm.js",
        "pkg/finstack_quant_wasm_bg.wasm",
        "pkg/finstack_quant_wasm.d.ts",
        "pkg-node/finstack_quant_wasm.js",
        "pkg-node/finstack_quant_wasm_bg.wasm",
        "pkg-node/finstack_quant_wasm.d.ts",
    ):
        assert (wasm_dir / rel).is_file(), (
            f"M3/M6 build prerequisite missing: finstack-quant-wasm/{rel}; run `mise run wasm-test` or `wasm-build` first"
        )

    r_req = run_cmd(
        ["node", str(REPO_ROOT / "finstack-quant-ui" / "scripts" / "require-wasm.mjs"), "pkg", "pkg-node"],
        cwd=REPO_ROOT / "finstack-quant-ui",
    )
    assert r_req.returncode == 0, r_req.stdout + r_req.stderr

    r_dts = run_cmd(["node", str(wasm_dir / "scripts" / "gen-facade-dts.mjs"), "--check"], cwd=wasm_dir)
    assert r_dts.returncode == 0, r_dts.stdout + r_dts.stderr

    # Verify ESM index.js + shared WebAssembly.Module + CJS pkg-node + 2 isolated workers survive sibling termination.
    probe = f"""
import {{ readFileSync }} from 'node:fs';
import {{ createRequire }} from 'node:module';
import {{ Worker }} from 'node:worker_threads';
import init, {{ core }} from {(wasm_dir / "index.js").as_uri()!r};

const bytes = readFileSync({str(wasm_dir / "pkg" / "finstack_quant_wasm_bg.wasm")!r});
const mod = new WebAssembly.Module(bytes);
await init({{ module_or_path: mod }});
if (!core) throw new Error('missing core namespace');

const require = createRequire(import.meta.url);
const nodePkg = require({str(wasm_dir / "pkg-node" / "finstack_quant_wasm.js")!r});
if (typeof nodePkg !== 'object' || Object.keys(nodePkg).length === 0) {{
  throw new Error('pkg-node CJS export is empty');
}}

const workerCode = `
  import {{ parentPort, workerData }} from 'node:worker_threads';
  import init, {{ core }} from '{(wasm_dir / "index.js").as_uri()}';
  await init({{ module_or_path: workerData.mod }});
  parentPort.on('message', (msg) => {{
    if (msg === 'ping') {{
      const ok = Boolean(core) && core.realizedVariance([100, 100]) === 0;
      parentPort.postMessage({{ ok, id: workerData.id }});
    }}
  }});
`;
const w1 = new Worker(workerCode, {{ eval: true, workerData: {{ mod, id: 1 }} }});
const w2 = new Worker(workerCode, {{ eval: true, workerData: {{ mod, id: 2 }} }});
const ask = (w) => new Promise((res, rej) => {{
  w.once('message', res);
  w.once('error', rej);
  w.postMessage('ping');
}});
const r1 = await ask(w1);
await w1.terminate();
const r2 = await ask(w2);
await w2.terminate();
if (!r1.ok || !r2.ok) throw new Error('worker shared-module isolation failed');
console.log('DUAL_WASM_SHARED_MODULE_OK');
"""
    r_probe = run_cmd(["node", "--input-type=module", "-e", probe], cwd=wasm_dir, timeout=60)
    assert r_probe.returncode == 0, r_probe.stdout + r_probe.stderr
    assert "DUAL_WASM_SHARED_MODULE_OK" in r_probe.stdout


def test_t3_f22_f23_ui_caches_gitignored_and_gen_single_read_contracts(tmp_path: Path) -> None:
    """Verify UI incremental caches are gitignored and gen.mjs --check calls readContracts() exactly once at runtime."""
    ui_root = REPO_ROOT / "finstack-quant-ui"
    tsconfig = json.loads((ui_root / "tsconfig.json").read_text(encoding="utf-8"))
    build_info = tsconfig["compilerOptions"].get("tsBuildInfoFile")
    assert isinstance(build_info, str)
    assert build_info
    assert git_check_ignore(f"finstack-quant-ui/{build_info.lstrip('./')}")

    check_src = (ui_root / "scripts" / "check.mjs").read_text(encoding="utf-8")
    assert "--cache" in check_src
    loc_match = re.search(r"--cache-location[=,\s'\"`]+([^\s'\"`]+)", check_src)
    if loc_match:
        assert git_check_ignore(f"finstack-quant-ui/{loc_match.group(1).lstrip('./')}")

    hook = tmp_path / "count_read_contracts.mjs"
    hook.write_text(
        "import { registerHooks } from 'node:module';\n"
        "import { readFileSync } from 'node:fs';\n"
        "import { fileURLToPath } from 'node:url';\n"
        "globalThis.__RC_COUNT__ = 0;\n"
        "registerHooks({\n"
        "  load(url, context, nextLoad) {\n"
        "    if (url.endsWith('/finstack-quant-ui/scripts/schema.mjs')) {\n"
        "      const src = readFileSync(fileURLToPath(url), 'utf8');\n"
        "      const wrapped = src.replace(\n"
        "        'export async function readContracts(',\n"
        "        'async function __origReadContracts('\n"
        "      ) + '\\nexport async function readContracts(...args) { globalThis.__RC_COUNT__ += 1; return __origReadContracts(...args); }\\n';\n"
        "      return { format: 'module', source: wrapped, shortCircuit: true };\n"
        "    }\n"
        "    return nextLoad(url, context);\n"
        "  },\n"
        "});\n"
        "process.on('exit', () => { console.log(`READ_CONTRACTS_CALL_COUNT=${globalThis.__RC_COUNT__}`); });\n",
        encoding="utf-8",
    )
    r_gen = run_cmd(
        ["node", "--import", str(hook), str(ui_root / "scripts" / "gen.mjs"), "--check"],
        cwd=ui_root,
        timeout=120,
    )
    assert r_gen.returncode == 0, r_gen.stdout + r_gen.stderr
    assert "READ_CONTRACTS_CALL_COUNT=1" in r_gen.stdout, (
        f"F23 violation: gen.mjs --check did not call readContracts() exactly once:\n{r_gen.stdout}"
    )


@pytest.mark.timeout(120)
def test_t3_f26_f27_docs_site_labs_and_notebook_runner_parallel_isolation(tmp_path: Path) -> None:
    """Verify build_labs.py --jobs 2 runs 2 notebooks concurrently in isolated working trees and skips on warm re-run."""
    help_res = run_cmd([sys.executable, str(REPO_ROOT / "docs-site" / "gen" / "build_labs.py"), "--help"])
    assert help_res.returncode == 0, help_res.stderr
    assert "--jobs" in help_res.stdout, "T3 F27 violation: docs-site/gen/build_labs.py missing --jobs flag"
    assert "--force" in help_res.stdout, "T3 F27 violation: docs-site/gen/build_labs.py missing --force flag"

    nb_dep = make_synthetic_notebook(["HELPER_VAL = 10\nassert HELPER_VAL == 10\nprint(HELPER_VAL)\n"])
    l1, nb_main = make_docs_site_lesson(
        "1.1",
        "s1",
        "main.ipynb",
        displayed_code="x = 2 + 3\nprint(x)\n",
        canonical_code="x = 2 + 3\nassert x == 5\nprint(x)\n",
        title="Parallel Lab Main",
        dependencies=["helper.ipynb"],
    )
    l2, nb_indep = make_docs_site_lesson(
        "1.2",
        "s2",
        "indep.ipynb",
        displayed_code="y = 4 * 5\nprint(y)\n",
        canonical_code="y = 4 * 5\nassert y == 20\nprint(y)\n",
        title="Parallel Lab Indep",
    )
    staged = stage_synthetic_docs_site(
        tmp_path,
        lessons=[l1, l2],
        notebooks={"helper.ipynb": nb_dep, "main.ipynb": nb_main, "indep.ipynb": nb_indep},
    )
    bl_script = str(staged["site"] / "gen" / "build_labs.py")

    # 1. Cold parallel build (--jobs 2) via real subprocess
    r_cold = run_cmd(
        [sys.executable, bl_script, "--jobs", "2", "--timeout", "45"],
        cwd=staged["site"],
        env=staged["env"],
        timeout=90,
    )
    assert r_cold.returncode == 0, r_cold.stdout + r_cold.stderr

    # 2. Validate lab evidence report via bl.lab_report_errors(common.read_lab_report()) in subprocess
    verify_code = (
        "import json, sys\n"
        f"sys.path.insert(0, {json.dumps(str(staged['site'] / 'gen'))})\n"
        "import build_labs as bl, common\n"
        "report = common.read_lab_report()\n"
        "errors = bl.lab_report_errors(report)\n"
        "print(json.dumps(errors))\n"
    )
    r_ver = run_cmd([sys.executable, "-c", verify_code], cwd=staged["site"], env=staged["env"], timeout=30)
    assert r_ver.returncode == 0, r_ver.stdout + r_ver.stderr
    assert json.loads(r_ver.stdout) == [], f"T3 build_labs evidence validation errors: {r_ver.stdout}"

    # 3. Warm re-run: backdate all executed copies & HTML assets, confirm 0 re-executions!
    warm_targets = [
        staged["build"] / "notebooks" / "helper.ipynb",
        staged["build"] / "notebooks" / "main.ipynb",
        staged["build"] / "notebooks" / "indep.ipynb",
        staged["build"] / "canonical-notebooks" / "helper.ipynb",
        staged["build"] / "canonical-notebooks" / "main.ipynb",
        staged["build"] / "canonical-notebooks" / "indep.ipynb",
        staged["site"] / "public" / "lab-assets" / "main.html",
        staged["site"] / "public" / "lab-assets" / "indep.html",
    ]
    for path in warm_targets:
        assert path.is_file(), f"missing expected build_labs output: {path}"
        backdate_mtime(path)

    r_warm = run_cmd(
        [sys.executable, bl_script, "--jobs", "2", "--timeout", "45"],
        cwd=staged["site"],
        env=staged["env"],
        timeout=90,
    )
    assert r_warm.returncode == 0, r_warm.stdout + r_warm.stderr
    for path in warm_targets:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"T3 F27 violation: warm build_labs re-executed/rewrote unchanged {path.relative_to(staged['site'])}"
        )


def test_t3_f28_relocated_schema_residue_covers_all_contract_roots_via_lint(monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify check_schema_residue.py runs under pre-commit lint for EVERY CONTRACT_ROOTS x CONTRACT_SUFFIXES path."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import check_schema_residue as csr

    pre_commit = load_yaml(".pre-commit-config.yaml")
    tasks = load_mise_tasks()
    check_hooks = [
        hook
        for repo in pre_commit.get("repos", [])
        for hook in repo.get("hooks", [])
        if "stages" not in hook or "pre-commit" in hook["stages"]
    ]

    residue_hooks: list[dict[str, Any]] = []
    for hook in check_hooks:
        entry = str(hook.get("entry", ""))
        if "check_schema_residue.py" in entry:
            residue_hooks.append(hook)
            continue
        mise_match = re.search(r"mise\s+run\s+([a-z0-9-]+)", entry)
        if mise_match is not None:
            cmds = "\n".join(collect_task_commands(tasks, mise_match.group(1)))
            if "check_schema_residue.py" in cmds:
                residue_hooks.append(hook)

    assert residue_hooks, (
        "T3 F28 violation: no check-stage hook in .pre-commit-config.yaml runs scripts/check_schema_residue.py"
    )

    for root in csr.CONTRACT_ROOTS:
        rel_root = root.relative_to(REPO_ROOT).as_posix()
        for ext in sorted(csr.CONTRACT_SUFFIXES):
            for subpath in (f"src/sample{ext}", f"tests/sample{ext}", f"notes{ext}"):
                sample = f"{rel_root}/{subpath}"
                rc, selected, _o, _e = parse_slice_gate_dry_run([sample])
                assert rc == 0
                assert "lint" in selected, f"slice_gate did not select `lint` for contract path `{sample}`"
                matched = False
                for hook in residue_hooks:
                    if hook.get("always_run"):
                        matched = True
                        break
                    files_re = hook.get("files")
                    exclude_re = hook.get("exclude")
                    if files_re and not re.search(files_re, sample):
                        continue
                    if exclude_re and re.search(exclude_re, sample):
                        continue
                    matched = True
                    break
                assert matched, f"T3 F28 blind spot: `{sample}` is not matched by any check_schema_residue lint hook"


def test_t3_f28_f29_f30_three_way_gate_parity_across_all_slice_gate_and_workflows(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Verify exact 3-way parity across mise run all, slice_gate.py, checks.yml, and full-checks.yml."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import slice_gate as sg

    rc_pr, events_pr, _o, err_pr = run_mise_task_stubbed(tmp_path / "pr", "all")
    assert rc_pr == 0, err_pr

    runner_setup = {"ui-sync", "wasm-build", "wasm-build-node"}
    local_build = {"rust-build-tests"}

    slice_tasks = set(sg.STAGES.values())
    pr_tasks = {e["name"] for e in events_pr if e["kind"] == "task" and e["name"] in slice_tasks}
    checks_runs = extract_workflow_mise_runs(".github/workflows/checks.yml")
    assert checks_runs, ".github/workflows/checks.yml has no `mise run` invocations"
    checks_tasks = {run.split()[0] for run in checks_runs} - runner_setup

    assert pr_tasks - local_build == slice_tasks, f"all vs slice_gate mismatch: {pr_tasks ^ slice_tasks}"
    assert slice_tasks == checks_tasks, f"slice_gate vs checks.yml mismatch: {slice_tasks ^ checks_tasks}"

    # Nightly parity: every non-coverage mise run in full-checks.yml runs under `all --full`.
    rc_full, events_full, _o2, err_full = run_mise_task_stubbed(tmp_path / "full", "all", ["--full"])
    assert rc_full == 0, err_full
    executed_full = {" ".join(e["argv"]) for e in events_full if e["kind"] == "task"}
    full_runs = extract_workflow_mise_runs(".github/workflows/full-checks.yml")
    assert full_runs, ".github/workflows/full-checks.yml has no `mise run` invocations"
    for wf_run in full_runs:
        if "--coverage" in wf_run:
            continue
        assert any(wf_run in call for call in executed_full), (
            f"T3 parity violation: full-checks.yml runs `{wf_run}` which `all --full` did not execute"
        )
