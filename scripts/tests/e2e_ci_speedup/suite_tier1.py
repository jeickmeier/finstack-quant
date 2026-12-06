# ruff: noqa: S101
"""Tier 1 E2E Feature Coverage Suite covering F1-F30 happy-path and contract guarantees."""

from __future__ import annotations

import ast
import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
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
    collect_local_js_imports,
    collect_task_commands,
    doctest_cargo_selection,
    find_pydoc_build_script,
    find_tier3_roadmap_docs,
    function_calls_attr_in_code,
    git_check_ignore,
    has_built_finstack_extension,
    intervals_overlap,
    load_mise_tasks,
    load_toml,
    load_yaml,
    local_helper_imports,
    parse_slice_gate_dry_run,
    read_jsonl,
    run_cmd,
    run_mise_task_stubbed,
    stage_fake_schema_generators,
    stage_script_repo,
    stage_synthetic_schema_workspace,
    stage_synthetic_slice_gate_repo,
    stage_wasm_package_copy,
    strip_js_comments,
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


# ---------------------------------------------------------------------------
# F1: Write-if-changed generators
# ---------------------------------------------------------------------------


def test_f1_embedded_defaults_write_if_changed_and_byte_identity(tmp_path: Path) -> None:
    """Verify generate_embedded_defaults.py produces byte-identical Rust and preserves mtime on no-op."""
    for rel in EMBEDDED_DEFAULT_INPUTS:
        dst = tmp_path / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel, dst)

    script = str(REPO_ROOT / "scripts" / "generate_embedded_defaults.py")
    write1 = run_cmd([sys.executable, script, "--root", str(tmp_path)])
    assert write1.returncode == 0, write1.stderr

    for rel in EMBEDDED_DEFAULT_OUTPUTS:
        generated = tmp_path / rel
        committed = REPO_ROOT / rel
        assert generated.is_file(), f"missing generated output: {rel}"
        assert generated.read_bytes() == committed.read_bytes(), f"byte drift in {rel}"

    check = run_cmd([sys.executable, script, "--root", str(tmp_path), "--check"])
    assert check.returncode == 0, check.stdout + check.stderr

    for rel in EMBEDDED_DEFAULT_OUTPUTS:
        backdate_mtime(tmp_path / rel)

    write2 = run_cmd([sys.executable, script, "--root", str(tmp_path)])
    assert write2.returncode == 0, write2.stderr

    for rel in EMBEDDED_DEFAULT_OUTPUTS:
        assert (tmp_path / rel).stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"F1 violation: generate_embedded_defaults.py unconditionally rewrote unchanged {rel}"
        )


def test_f1_sync_generated_ts_index_write_if_changed(tmp_path: Path) -> None:
    """Verify sync_generated_ts_index.py writes barrels cleanly and preserves mtime on no-op."""
    gen_dir = tmp_path / "generated"
    for crate in ("alpha", "beta"):
        crate_dir = gen_dir / crate
        crate_dir.mkdir(parents=True)
        (crate_dir / f"{crate}.ts").write_text(f"export interface {crate.title()}Type {{ id: string; }}\n")

    script = str(REPO_ROOT / "scripts" / "sync_generated_ts_index.py")
    write1 = run_cmd([sys.executable, script, "--directory", str(gen_dir)])
    assert write1.returncode == 0, write1.stderr

    barrels = [gen_dir / "alpha" / "index.ts", gen_dir / "beta" / "index.ts", gen_dir / "index.ts"]
    for barrel in barrels:
        assert barrel.is_file()

    check = run_cmd([sys.executable, script, "--directory", str(gen_dir), "--check"])
    assert check.returncode == 0, check.stdout + check.stderr

    for barrel in barrels:
        backdate_mtime(barrel)

    write2 = run_cmd([sys.executable, script, "--directory", str(gen_dir)])
    assert write2.returncode == 0, write2.stderr
    for barrel in barrels:
        assert barrel.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"F1 violation: sync_generated_ts_index.py rewrote unchanged {barrel.name}"
        )


def test_f1_python_wire_types_write_if_changed_subset(tmp_path: Path) -> None:
    """Verify generate_python_wire_types.py preserves mtime on unchanged subset outputs."""
    (tmp_path / "pyproject.toml").symlink_to(REPO_ROOT / "pyproject.toml")
    out_dir = tmp_path / "_wire"
    script = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")
    argv = [sys.executable, script, "--out", str(out_dir), "--only", "features", "--only", "analytics"]

    write1 = run_cmd(argv, cwd=REPO_ROOT, timeout=120)
    assert write1.returncode == 0, write1.stderr

    targets = ["__init__.pyi", "features.pyi", "analytics.pyi"]
    committed_root = REPO_ROOT / "finstack-quant-py" / "finstack_quant" / "_wire"
    for name in targets:
        assert (out_dir / name).read_bytes() == (committed_root / name).read_bytes(), f"byte drift in {name}"

    check = run_cmd([*argv, "--check"], cwd=REPO_ROOT, timeout=120)
    assert check.returncode == 0, check.stdout + check.stderr

    for name in targets:
        backdate_mtime(out_dir / name)

    write2 = run_cmd(argv, cwd=REPO_ROOT, timeout=120)
    assert write2.returncode == 0, write2.stderr
    for name in targets:
        assert (out_dir / name).stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"F1 violation: generate_python_wire_types.py rewrote unchanged {name}"
        )


def test_f1_contract_types_mjs_write_if_changed(tmp_path: Path) -> None:
    """Verify generate-contract-types.mjs preserves mtime on unchanged synthetic TS contract outputs."""
    stage_synthetic_schema_workspace(tmp_path)
    wasm_pkg = stage_wasm_package_copy(tmp_path)
    script = str(wasm_pkg / "scripts" / "generate-contract-types.mjs")

    write1 = run_cmd(["node", script], cwd=wasm_pkg)
    assert write1.returncode == 0, write1.stderr

    outputs = [
        wasm_pkg / "types" / "valuation-result.d.ts",
        wasm_pkg / "types" / "generated" / "alpha" / "alpha.ts",
        wasm_pkg / "types" / "generated" / "beta" / "beta.ts",
    ]
    for path in outputs:
        assert path.is_file(), f"missing output {path}"

    check = run_cmd(["node", script, "--check"], cwd=wasm_pkg)
    assert check.returncode == 0, check.stdout + check.stderr

    for path in outputs:
        backdate_mtime(path)

    write2 = run_cmd(["node", script], cwd=wasm_pkg)
    assert write2.returncode == 0, write2.stderr
    for path in outputs:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"F1 violation: generate-contract-types.mjs rewrote unchanged {path.name}"
        )


def test_f1_wire_type_fields_mjs_write_if_changed(tmp_path: Path) -> None:
    """Verify generate-wire-type-fields.mjs produces byte-identical JSON and preserves mtime on no-op."""
    wasm_pkg = stage_wasm_package_copy(tmp_path, symlink_types=True, symlink_src=True)
    script = str(wasm_pkg / "scripts" / "generate-wire-type-fields.mjs")

    write1 = run_cmd(["node", script], cwd=wasm_pkg, timeout=120)
    assert write1.returncode == 0, write1.stderr

    out_file = wasm_pkg / "wire-type-fields.json"
    committed = REPO_ROOT / "finstack-quant-wasm" / "wire-type-fields.json"
    assert out_file.read_bytes() == committed.read_bytes()

    check = run_cmd(["node", script, "--check"], cwd=wasm_pkg, timeout=120)
    assert check.returncode == 0, check.stdout + check.stderr

    backdate_mtime(out_file)
    write2 = run_cmd(["node", script], cwd=wasm_pkg, timeout=120)
    assert write2.returncode == 0, write2.stderr
    assert out_file.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
        "F1 violation: generate-wire-type-fields.mjs rewrote unchanged wire-type-fields.json"
    )


def test_f1_gen_facade_dts_mjs_write_if_changed(tmp_path: Path) -> None:
    """Verify gen-facade-dts.mjs generates index.d.ts cleanly and preserves mtime on no-op."""
    wasm_pkg = stage_wasm_package_copy(tmp_path)
    (wasm_pkg / "pkg").mkdir(parents=True, exist_ok=True)
    (wasm_pkg / "exports").mkdir(parents=True, exist_ok=True)
    (wasm_pkg / "pkg" / "finstack_quant_wasm.d.ts").write_text(
        "/** Add two numbers. */\nexport function addNumbers(a: number, b: number): number;\n"
        "export default function init(): Promise<void>;\n",
        encoding="utf-8",
    )
    (wasm_pkg / "exports" / "math.js").write_text(
        "import * as wasm from '../pkg/finstack_quant_wasm.js';\n"
        "/** Synthetic math namespace. */\n"
        "export const math = {\n"
        "  addNumbers: wasm.addNumbers,\n"
        "};\n",
        encoding="utf-8",
    )
    (wasm_pkg / "index.js").write_text(
        "export { default } from './pkg/finstack_quant_wasm.js';\nexport { math } from './exports/math.js';\n",
        encoding="utf-8",
    )

    script = str(wasm_pkg / "scripts" / "gen-facade-dts.mjs")
    write1 = run_cmd(["node", script], cwd=wasm_pkg)
    assert write1.returncode == 0, write1.stderr

    out_dts = wasm_pkg / "index.d.ts"
    assert out_dts.is_file()
    assert "readonly addNumbers: typeof wasm.addNumbers;" in out_dts.read_text(encoding="utf-8")

    check = run_cmd(["node", script, "--check"], cwd=wasm_pkg)
    assert check.returncode == 0, check.stdout + check.stderr

    backdate_mtime(out_dts)
    write2 = run_cmd(["node", script], cwd=wasm_pkg)
    assert write2.returncode == 0, write2.stderr
    assert out_dts.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
        "F1 violation: gen-facade-dts.mjs rewrote unchanged index.d.ts"
    )


def test_f1_generation_digest_manifest_write_if_changed(tmp_path: Path) -> None:
    """Verify generation_digest.py --write-manifest preserves mtime when manifest is unchanged."""
    gen_dir = tmp_path / "generated"
    gen_dir.mkdir()
    (gen_dir / "a.json").write_text('{"a": 1}\n', encoding="utf-8")
    (gen_dir / "b.ts").write_text("export const x = 1;\n", encoding="utf-8")
    manifest = tmp_path / "manifest.txt"

    script = str(REPO_ROOT / "scripts" / "generation_digest.py")
    argv = [
        sys.executable,
        script,
        "--root",
        str(tmp_path),
        "--manifest",
        str(manifest),
        "--write-manifest",
        "generated",
    ]
    first = run_cmd(argv)
    assert first.returncode == 0, first.stderr
    assert manifest.is_file()
    digest1 = first.stdout.strip()
    assert re.fullmatch(r"[0-9a-f]{64}", digest1)

    backdate_mtime(manifest)
    second = run_cmd(argv)
    assert second.returncode == 0, second.stderr
    assert second.stdout.strip() == digest1
    assert manifest.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
        "F1 violation: generation_digest.py --write-manifest rewrote unchanged manifest"
    )


def test_f1_facade_snapshot_updates_preserve_mtime(tmp_path: Path) -> None:
    """Verify schema_parity.test.mjs and surface.test.mjs update modes preserve mtime when unchanged."""
    wasm_src = REPO_ROOT / "finstack-quant-wasm"
    built_wasm = wasm_src / "pkg" / "finstack_quant_wasm_bg.wasm"
    assert built_wasm.is_file(), (
        "M3/M6 build prerequisite missing: finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm not built; "
        "run `mise run wasm-build` first"
    )

    wasm_pkg = stage_wasm_package_copy(tmp_path, symlink_pkg=True)
    for link_name in ("index.js", "index.d.ts", "exports", "types"):
        target = wasm_pkg / link_name
        if not target.exists() and (wasm_src / link_name).exists():
            target.symlink_to(wasm_src / link_name)

    facade_dir = wasm_pkg / "tests" / "facade"
    facade_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(wasm_src / "tests" / "facade" / "schema_parity.test.mjs", facade_dir / "schema_parity.test.mjs")
    shutil.copy2(wasm_src / "tests" / "facade" / "surface.test.mjs", facade_dir / "surface.test.mjs")
    golden = facade_dir / "schema_parity.golden.json"
    surface = wasm_pkg / "facade-surface.json"
    shutil.copy2(wasm_src / "tests" / "facade" / "schema_parity.golden.json", golden)
    shutil.copy2(wasm_src / "facade-surface.json", surface)

    # First run update + prettier so snapshots are normalized to exact committed form.
    env_golden = {**os.environ, "UPDATE_SCHEMA_PARITY_GOLDEN": "1"}
    env_surface = {**os.environ, "UPDATE_FACADE_SURFACE": "1"}
    r1 = run_cmd(["node", "--test", str(facade_dir / "schema_parity.test.mjs")], cwd=wasm_pkg, env=env_golden)
    assert r1.returncode == 0, r1.stdout + r1.stderr
    r2 = run_cmd(["node", "--test", str(facade_dir / "surface.test.mjs")], cwd=wasm_pkg, env=env_surface)
    assert r2.returncode == 0, r2.stdout + r2.stderr

    golden_bytes = golden.read_bytes()
    surface_bytes = surface.read_bytes()
    backdate_mtime(golden)
    backdate_mtime(surface)

    r3 = run_cmd(["node", "--test", str(facade_dir / "schema_parity.test.mjs")], cwd=wasm_pkg, env=env_golden)
    assert r3.returncode == 0, r3.stdout + r3.stderr
    r4 = run_cmd(["node", "--test", str(facade_dir / "surface.test.mjs")], cwd=wasm_pkg, env=env_surface)
    assert r4.returncode == 0, r4.stdout + r4.stderr

    assert golden.read_bytes() == golden_bytes
    assert surface.read_bytes() == surface_bytes
    assert golden.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
        "F1 violation: UPDATE_SCHEMA_PARITY_GOLDEN rewrote unchanged schema_parity.golden.json"
    )
    assert surface.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
        "F1 violation: UPDATE_FACADE_SURFACE rewrote unchanged facade-surface.json"
    )


# ---------------------------------------------------------------------------
# F2 & F3: Full parallel Python & TS contract codegen
# ---------------------------------------------------------------------------


@pytest.mark.timeout(180)
def test_f2_parallel_python_wire_codegen_byte_identical_and_deterministic(tmp_path: Path) -> None:
    """Verify full 14-crate generate_python_wire_types.py runs in-process, parallel, deterministic, and byte-identical."""
    (tmp_path / "pyproject.toml").symlink_to(REPO_ROOT / "pyproject.toml")
    script = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")
    out1 = tmp_path / "run1"
    out2 = tmp_path / "run2"

    r1 = run_cmd([sys.executable, script, "--out", str(out1)], cwd=REPO_ROOT, timeout=150)
    assert r1.returncode == 0, r1.stderr
    r2 = run_cmd([sys.executable, script, "--out", str(out2)], cwd=REPO_ROOT, timeout=150)
    assert r2.returncode == 0, r2.stderr

    committed_dir = REPO_ROOT / "finstack-quant-py" / "finstack_quant" / "_wire"
    committed_files = sorted(p.name for p in committed_dir.glob("*.pyi"))
    run1_files = sorted(p.name for p in out1.glob("*.pyi"))
    run2_files = sorted(p.name for p in out2.glob("*.pyi"))
    assert len(committed_files) == 15
    assert run1_files == committed_files
    assert run2_files == committed_files

    for name in committed_files:
        assert (out1 / name).read_bytes() == (out2 / name).read_bytes(), f"non-deterministic {name}"
        assert (out1 / name).read_bytes() == (committed_dir / name).read_bytes(), f"drift vs committed {name}"

    check = run_cmd([sys.executable, script, "--out", str(out1), "--check"], cwd=REPO_ROOT, timeout=150)
    assert check.returncode == 0, check.stdout + check.stderr

    # Opaque-box in-process proof: default invocation MUST NOT spawn `datamodel-codegen` or `uv` subprocesses.
    bad_bin = tmp_path / "blocked_codegen_bin"
    bad_bin.mkdir()
    for tool in ("datamodel-codegen", "uv"):
        stub = bad_bin / tool
        stub.write_text(f"#!/bin/sh\necho '{tool} subprocess forbidden' >&2\nexit 99\n", encoding="utf-8")
        stub.chmod(0o755)
    env_inproc = {**os.environ, "PATH": f"{bad_bin}{os.pathsep}{os.environ.get('PATH', '')}"}
    inproc_out = tmp_path / "inproc_wire"
    r_inproc = run_cmd(
        [sys.executable, script, "--out", str(inproc_out), "--only", "features"],
        cwd=REPO_ROOT,
        env=env_inproc,
        timeout=90,
    )
    assert r_inproc.returncode == 0, (
        f"F2 violation: default generate_python_wire_types.py spawned datamodel-codegen/uv subprocess:\n{r_inproc.stderr}"
    )
    assert (inproc_out / "features.pyi").read_bytes() == (committed_dir / "features.pyi").read_bytes()

    # Polarity check: explicit `--codegen datamodel-codegen` must hit our stub, proving PATH interception works.
    r_sub = run_cmd(
        [
            sys.executable,
            script,
            "--out",
            str(tmp_path / "sub_wire"),
            "--only",
            "features",
            "--codegen",
            "datamodel-codegen",
        ],
        cwd=REPO_ROOT,
        env=env_inproc,
        timeout=60,
    )
    assert r_sub.returncode != 0
    assert "datamodel-codegen subprocess forbidden" in r_sub.stderr

    gen_src = (REPO_ROOT / "scripts" / "generate_python_wire_types.py").read_text(encoding="utf-8")
    gen_tree = ast.parse(gen_src, filename=script)
    assert re.search(r"\b(?:from|import)\s+datamodel_code_generator\b", gen_src), (
        "F2 violation: generate_python_wire_types.py must import datamodel_code_generator in-process"
    )
    pool_call_names = {"ProcessPoolExecutor", "ThreadPoolExecutor"}
    has_mp_import = "multiprocessing" in gen_src
    has_pool_call = any(
        isinstance(node, ast.Call)
        and (
            (
                isinstance(node.func, ast.Name)
                and (node.func.id in pool_call_names or (has_mp_import and node.func.id == "Pool"))
            )
            or (
                isinstance(node.func, ast.Attribute)
                and (node.func.attr in pool_call_names or (has_mp_import and node.func.attr == "Pool"))
            )
        )
        for node in ast.walk(gen_tree)
    )
    assert has_pool_call, (
        "F2 violation: generate_python_wire_types.py must call ProcessPoolExecutor, "
        "ThreadPoolExecutor, or multiprocessing.Pool rather than merely importing it"
    )

    if (os.cpu_count() or 1) >= 2:
        worker_log = tmp_path / "f2_workers.jsonl"
        site_dir = tmp_path / "f2_site"
        site_dir.mkdir()
        (site_dir / "sitecustomize.py").write_text(
            "import json, os, threading, time\n"
            "_log = os.environ.get('FQ_F2_WORKER_LOG')\n"
            "if _log:\n"
            "    import datamodel_code_generator as _dcg\n"
            "    _orig_generate = _dcg.generate\n"
            "    def _probe_generate(*args, **kwargs):\n"
            "        start = time.monotonic()\n"
            "        try:\n"
            "            time.sleep(0.25)\n"
            "            return _orig_generate(*args, **kwargs)\n"
            "        finally:\n"
            "            end = time.monotonic()\n"
            "            rec = json.dumps(\n"
            "                {'pid': os.getpid(), 'tid': threading.get_ident(), 'start': start, 'end': end}\n"
            "            ) + '\\n'\n"
            "            fd = os.open(_log, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)\n"
            "            try:\n"
            "                os.write(fd, rec.encode('utf-8'))\n"
            "            finally:\n"
            "                os.close(fd)\n"
            "    _dcg.generate = _probe_generate\n",
            encoding="utf-8",
        )
        prior_pp = os.environ.get("PYTHONPATH", "")
        env_workers = {
            **env_inproc,
            "PYTHONPATH": f"{site_dir}{os.pathsep}{prior_pp}" if prior_pp else str(site_dir),
            "FQ_F2_WORKER_LOG": str(worker_log),
        }
        probe_out = tmp_path / "worker_probe_wire"
        r_workers = run_cmd(
            [sys.executable, script, "--out", str(probe_out), "--only", "features", "--only", "analytics"],
            cwd=REPO_ROOT,
            env=env_workers,
            timeout=90,
        )
        assert r_workers.returncode == 0, r_workers.stderr
        worker_events = read_jsonl(worker_log)
        distinct_workers = {(e["pid"], e["tid"]) for e in worker_events}
        assert len(distinct_workers) >= 2, (
            f"F2 violation: multi-crate generate_python_wire_types.py executed on only "
            f"{len(distinct_workers)} worker(s) instead of >=2 parallel workers: {worker_events}"
        )
        has_concurrent_overlap = any(
            intervals_overlap([first, second])
            for idx, first in enumerate(worker_events)
            for second in worker_events[idx + 1 :]
            if (first["pid"], first["tid"]) != (second["pid"], second["tid"])
        )
        assert has_concurrent_overlap, (
            "F2 violation: multi-crate generate_python_wire_types.py workers ran serially without wall-clock overlap: "
            f"{worker_events}"
        )


@pytest.mark.timeout(120)
def test_f3_parallel_ts_contract_codegen_byte_identical_and_deterministic(tmp_path: Path) -> None:
    """Verify full 14-crate generate-contract-types.mjs runs with concurrent workers, deterministic, and byte-identical."""
    worker_log = tmp_path / "workers.jsonl"
    preload = tmp_path / "worker_probe.mjs"
    preload.write_text(
        "import { appendFileSync } from 'node:fs';\n"
        "import { isMainThread, parentPort, threadId } from 'node:worker_threads';\n"
        "const logPath = process.env.FQ_F3_WORKER_LOG;\n"
        "if (logPath) {\n"
        "  const nowSec = () => Number(process.hrtime.bigint()) / 1e9;\n"
        "  const preloadStart = nowSec();\n"
        "  const record = (start, end) => {\n"
        "    appendFileSync(\n"
        "      logPath,\n"
        "      JSON.stringify({ pid: process.pid, threadId, isMainThread, start, end }) + '\\n',\n"
        "    );\n"
        "  };\n"
        "  if (isMainThread) {\n"
        "    record(preloadStart, preloadStart);\n"
        "  } else if (parentPort) {\n"
        "    const starts = [];\n"
        "    let wrapping = false;\n"
        "    const invokeWithTiming = (fn, thisArg, args) => {\n"
        "      const jobStart = nowSec();\n"
        "      starts.push(jobStart);\n"
        "      const res = fn.apply(thisArg, args);\n"
        "      if (res && typeof res.then === 'function') {\n"
        "        const cleanup = () => {\n"
        "          const idx = starts.indexOf(jobStart);\n"
        "          if (idx !== -1) starts.splice(idx, 1);\n"
        "        };\n"
        "        res.then(cleanup, cleanup);\n"
        "      }\n"
        "      return res;\n"
        "    };\n"
        "    const wrapListener = (event, listener) => {\n"
        "      if (event !== 'message' || wrapping) return listener;\n"
        "      if (typeof listener === 'function') {\n"
        "        return function wrappedMessageListener(...args) {\n"
        "          return invokeWithTiming(listener, this, args);\n"
        "        };\n"
        "      }\n"
        "      if (listener && typeof listener === 'object' && typeof listener.handleEvent === 'function') {\n"
        "        return {\n"
        "          handleEvent(...args) {\n"
        "            return invokeWithTiming(listener.handleEvent, listener, args);\n"
        "          },\n"
        "        };\n"
        "      }\n"
        "      return listener;\n"
        "    };\n"
        "    const callGuarded = (fn, ...args) => {\n"
        "      wrapping = true;\n"
        "      try {\n"
        "        return fn(...args);\n"
        "      } finally {\n"
        "        wrapping = false;\n"
        "      }\n"
        "    };\n"
        "    const origOn = parentPort.on.bind(parentPort);\n"
        "    const origAddListener = parentPort.addListener.bind(parentPort);\n"
        "    const origOnce = parentPort.once.bind(parentPort);\n"
        "    const origAddEventListener = parentPort.addEventListener.bind(parentPort);\n"
        "    const origPostMessage = parentPort.postMessage.bind(parentPort);\n"
        "    parentPort.on = (event, listener) => callGuarded(origOn, event, wrapListener(event, listener));\n"
        "    parentPort.addListener = (event, listener) =>\n"
        "      callGuarded(origAddListener, event, wrapListener(event, listener));\n"
        "    parentPort.once = (event, listener) => callGuarded(origOnce, event, wrapListener(event, listener));\n"
        "    parentPort.addEventListener = (event, listener, options) =>\n"
        "      callGuarded(origAddEventListener, event, wrapListener(event, listener), options);\n"
        "    const onMsgDesc = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(parentPort), 'onmessage');\n"
        "    if (onMsgDesc && onMsgDesc.set) {\n"
        "      let currentOnMessage = null;\n"
        "      Object.defineProperty(parentPort, 'onmessage', {\n"
        "        configurable: true,\n"
        "        enumerable: true,\n"
        "        get() {\n"
        "          return currentOnMessage;\n"
        "        },\n"
        "        set(listener) {\n"
        "          currentOnMessage = listener;\n"
        "          callGuarded(\n"
        "            (fn) => onMsgDesc.set.call(parentPort, fn),\n"
        "            typeof listener === 'function' ? wrapListener('message', listener) : listener,\n"
        "          );\n"
        "        },\n"
        "      });\n"
        "    }\n"
        "    parentPort.postMessage = (...args) => {\n"
        "      const end = nowSec();\n"
        "      const start = starts.length ? starts.pop() : end;\n"
        "      starts.length = 0;\n"
        "      record(start, end);\n"
        "      return origPostMessage(...args);\n"
        "    };\n"
        "  }\n"
        "}\n",
        encoding="utf-8",
    )

    runs: list[Path] = []
    for label in ("run1", "run2"):
        root = tmp_path / label
        root.mkdir()
        (root / "finstack-quant").symlink_to(REPO_ROOT / "finstack-quant")
        wasm_pkg = stage_wasm_package_copy(root, symlink_schemas=True)
        script_path = str(wasm_pkg / "scripts" / "generate-contract-types.mjs")
        if label == "run1":
            res = run_cmd(
                ["node", "--import", preload.as_uri(), script_path],
                cwd=wasm_pkg,
                env={**os.environ, "FQ_F3_WORKER_LOG": str(worker_log)},
                timeout=120,
            )
        else:
            res = run_cmd(["node", script_path], cwd=wasm_pkg, timeout=120)
        assert res.returncode == 0, res.stderr
        runs.append(wasm_pkg)

    worker_recs = read_jsonl(worker_log)
    assert worker_recs, "F3 probe preload did not execute"
    main_pid = worker_recs[0]["pid"]
    worker_events = [rec for rec in worker_recs if (not rec["isMainThread"]) or (rec["pid"] != main_pid)]
    distinct_workers = {(rec["pid"], rec["threadId"]) for rec in worker_events}
    if (os.cpu_count() or 1) >= 2:
        assert len(distinct_workers) >= 2, (
            f"F3 violation: generate-contract-types.mjs ran without >=2 concurrent workers: {worker_recs}"
        )
        has_concurrent_overlap = any(
            intervals_overlap([first, second])
            for idx, first in enumerate(worker_events)
            for second in worker_events[idx + 1 :]
            if (first["pid"], first["threadId"]) != (second["pid"], second["threadId"])
        )
        assert has_concurrent_overlap, (
            "F3 violation: generate-contract-types.mjs workers ran serially without wall-clock overlap: "
            f"{worker_events}"
        )

    combined_js = strip_js_comments(
        collect_local_js_imports(
            REPO_ROOT / "finstack-quant-wasm" / "scripts" / "generate-contract-types.mjs",
            REPO_ROOT / "finstack-quant-wasm" / "scripts",
        )
    )
    assert re.search(r"worker_threads|new\s+Worker\s*\(|child_process", combined_js), (
        "F3 violation: generate-contract-types.mjs lacks worker_threads/Worker/child_process parallelism"
    )

    committed_wasm = REPO_ROOT / "finstack-quant-wasm"
    val_rel = Path("types/valuation-result.d.ts")
    assert (runs[0] / val_rel).read_bytes() == (runs[1] / val_rel).read_bytes()
    assert (runs[0] / val_rel).read_bytes() == (committed_wasm / val_rel).read_bytes()

    committed_ts = sorted(
        p.relative_to(committed_wasm)
        for p in (committed_wasm / "types" / "generated").rglob("*.ts")
        if p.name != "index.ts"
    )
    assert len(committed_ts) == 14
    for rel in committed_ts:
        assert (runs[0] / rel).read_bytes() == (runs[1] / rel).read_bytes(), f"non-deterministic {rel}"
        assert (runs[0] / rel).read_bytes() == (committed_wasm / rel).read_bytes(), f"drift vs committed {rel}"

    check = run_cmd(
        ["node", str(runs[0] / "scripts" / "generate-contract-types.mjs"), "--check"],
        cwd=runs[0],
        timeout=120,
    )
    assert check.returncode == 0, check.stdout + check.stderr


# ---------------------------------------------------------------------------
# F4-F7: Static Rust & Schema Checkers
# ---------------------------------------------------------------------------


def test_f4_check_schema_residue_clean_pass(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify check_schema_residue.py passes on the real repo and on an isolated clean synthetic workspace."""
    real = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_schema_residue.py")], timeout=120)
    assert real.returncode == 0, real.stdout + real.stderr
    assert "passed" in real.stdout.lower()

    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import check_schema_residue as csr

    stage_script_repo(tmp_path, ["check_schema_residue.py"])
    (tmp_path / "scripts" / "generated-artifacts.txt").write_text("", encoding="utf-8")
    for rel_path, _enum_name in csr.ENUM_NAMING_EXCEPTIONS:
        dst = tmp_path / rel_path
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel_path, dst)

    clean_rs = tmp_path / "finstack-quant" / "demo" / "src" / "lib.rs"
    clean_rs.parent.mkdir(parents=True, exist_ok=True)
    clean_rs.write_text(
        '#[derive(Serialize, Deserialize)]\n#[serde(rename_all = "snake_case")]\npub enum GoodEnum { Alpha }\n',
        encoding="utf-8",
    )

    isolated = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_schema_residue.py")], cwd=tmp_path)
    assert isolated.returncode == 0, isolated.stdout + isolated.stderr


def test_f5_serde_audit_clean_repo_and_multicrate_workspace(tmp_path: Path) -> None:
    """Verify scripts.serde_audit passes on real repo CLI and on a clean 3-crate synthetic workspace."""
    real = run_cmd(
        [sys.executable, "-m", "scripts.serde_audit", "--check", "--root", str(REPO_ROOT)],
        timeout=120,
    )
    assert real.returncode == 0, real.stdout + real.stderr
    assert "Per-crate summary:" in real.stdout
    assert "failures=0 stale=0" in real.stdout

    from scripts.serde_audit import audit_workspace

    for crate, code in (
        (
            "alpha",
            "#[derive(Serialize, Deserialize, JsonSchema)]\npub struct BaseSpec { pub id: String }\n",
        ),
        (
            "beta",
            "pub use finstack_quant_alpha::BaseSpec;\npub type AliasSpec = BaseSpec;\n",
        ),
        (
            "gamma",
            "mod extra;\npub struct ManualResult { pub x: f64 }\n",
        ),
    ):
        crate_dir = tmp_path / "finstack-quant" / crate
        (crate_dir / "src").mkdir(parents=True, exist_ok=True)
        (crate_dir / "Cargo.toml").write_text(
            f'[package]\nname = "finstack-quant-{crate}"\nversion = "0.1.0"\n\n'
            f'[lib]\nname = "finstack_quant_{crate}"\n',
            encoding="utf-8",
        )
        (crate_dir / "src" / "lib.rs").write_text(code, encoding="utf-8")

    (tmp_path / "finstack-quant" / "gamma" / "src" / "extra.rs").write_text(
        "impl Serialize for ManualResult {}\nimpl Deserialize for ManualResult {}\nimpl JsonSchema for ManualResult {}\n",
        encoding="utf-8",
    )

    report = audit_workspace(tmp_path, allowlist=())
    assert not report.failed, f"unexpected serde_audit failures: {report.diagnostics}"


def test_f6_check_lint_suppressions_clean_pass(tmp_path: Path) -> None:
    """Verify check_lint_suppressions.py passes on repo and on legal test/comment/non-forbidden constructs."""
    real = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_lint_suppressions.py")])
    assert real.returncode == 0, real.stdout + real.stderr

    stage_script_repo(tmp_path, ["check_lint_suppressions.py"])
    src = tmp_path / "finstack-quant" / "core" / "src" / "lib.rs"
    src.parent.mkdir(parents=True)
    src.write_text(
        "#[allow(clippy::module_inception)]\npub fn ok() {\n    // #[allow(dead_code)]\n"
        '    let _s = r#"#[allow(clippy::unwrap_used)]"#;\n}\n'
        "#[cfg(test)]\nmod tests {\n    #[allow(clippy::unwrap_used)]\n    fn t() {}\n}\n",
        encoding="utf-8",
    )
    dev_file = tmp_path / "finstack-quant" / "test-utils" / "src" / "lib.rs"
    dev_file.parent.mkdir(parents=True)
    dev_file.write_text("#[allow(dead_code)]\npub fn helper() {}\n", encoding="utf-8")

    isolated = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_lint_suppressions.py")], cwd=tmp_path)
    assert isolated.returncode == 0, isolated.stdout + isolated.stderr


def test_f7_rust_static_scanners_clean_pass(tmp_path: Path) -> None:
    """Verify check_recalibration_boundary, check_mod_rs_purity, and check_wasm_boundary pass on repo and clean tmp."""
    for name in ("check_recalibration_boundary.py", "check_mod_rs_purity.py", "check_wasm_boundary.py"):
        real = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / name)])
        assert real.returncode == 0, f"{name} failed on repo: {real.stdout}{real.stderr}"

    stage_script_repo(
        tmp_path,
        ["check_recalibration_boundary.py", "check_mod_rs_purity.py", "check_wasm_boundary.py"],
    )

    provider = tmp_path / "finstack-quant" / "calibration" / "src" / "recalibration" / "provider.rs"
    provider.parent.mkdir(parents=True)
    provider.write_text("pub trait RecalibrationProvider { fn pricing_options(&self); }\n", encoding="utf-8")
    other_crate = tmp_path / "finstack-quant" / "attribution" / "src" / "lib.rs"
    other_crate.parent.mkdir(parents=True)
    other_crate.write_text("pub fn pricing_options() {}\n", encoding="utf-8")

    mod_rs = tmp_path / "finstack-quant" / "core" / "src" / "demo" / "mod.rs"
    mod_rs.parent.mkdir(parents=True)
    mod_rs.write_text(
        "/* nested /* comment fn ignored() {} */ */\n"
        "pub mod sub;\npub use sub::Item;\n"
        '#[cfg(doctest)]\n#[doc = r#"fn example() {}"#]\nstruct ReadmeDoctests;\n',
        encoding="utf-8",
    )
    py_mod = tmp_path / "finstack-quant-py" / "src" / "bindings" / "demo" / "mod.rs"
    py_mod.parent.mkdir(parents=True)
    py_mod.write_text(
        "use pyo3::prelude::*;\nconst EXPORTS: &[&str] = &[];\npub fn register(_m: &Bound<'_, PyModule>) {}\n",
        encoding="utf-8",
    )

    wasm_ser = tmp_path / "finstack-quant-wasm" / "src" / "utils" / "serialize.rs"
    wasm_ser.parent.mkdir(parents=True)
    wasm_ser.write_text("pub fn to_js_value() { let _ = serde_wasm_bindgen::to_value(&1); }\n", encoding="utf-8")
    wasm_api = tmp_path / "finstack-quant-wasm" / "src" / "api" / "core" / "clean.rs"
    wasm_api.parent.mkdir(parents=True)
    wasm_api.write_text("// JsValue::from_str is ignored in comments\npub fn ok() {}\n", encoding="utf-8")

    for name in ("check_recalibration_boundary.py", "check_mod_rs_purity.py", "check_wasm_boundary.py"):
        iso = run_cmd([sys.executable, str(tmp_path / "scripts" / name)], cwd=tmp_path)
        assert iso.returncode == 0, f"{name} failed on clean fixture: {iso.stdout}{iso.stderr}"


# ---------------------------------------------------------------------------
# F8-F11: python-lint, wasm-lint, gen-check, check_text_format
# ---------------------------------------------------------------------------


def test_f8_python_lint_contract_and_clean_pass(tmp_path: Path) -> None:
    """Verify python-lint wires all 5 required checks and the 3 custom Python checkers pass cleanly."""
    tasks = load_mise_tasks()
    combined = "\n".join(collect_task_commands(tasks, "python-lint"))
    for token in (
        "ruff format",
        "ruff check",
        "check_python_api_input_docs.py",
        "check_pyo3_no_inline_docs.py",
        "check_python_input_forms.py",
    ):
        assert token in combined, f"python-lint missing required check: {token}"

    # Verify concurrent execution of independent python-lint checks via stubbed mise runner.
    rc, events, _out, err = run_mise_task_stubbed(
        tmp_path,
        "python-lint",
        delay_tools={
            "ruff": 0.25,
            "check_python_api_input_docs.py": 0.25,
            "check_pyo3_no_inline_docs.py": 0.25,
            "check_python_input_forms.py": 0.25,
        },
    )
    assert rc == 0, err
    tool_events = [e for e in events if e["kind"] == "tool"]
    tool_joined = [e["joined"] for e in tool_events]
    for token in (
        "ruff format",
        "ruff check",
        "check_python_api_input_docs.py",
        "check_pyo3_no_inline_docs.py",
        "check_python_input_forms.py",
    ):
        assert any(token in cmd for cmd in tool_joined), (
            f"F8 violation: python-lint did not execute required check `{token}`: {tool_joined}"
        )
    ruff_cmds = [shlex.split(e["joined"]) for e in tool_events if e["name"] == "ruff"]
    ruff_fmt_runs = [
        toks for toks in ruff_cmds if next((t for t in toks[1:] if not t.startswith("-")), None) == "format"
    ]
    assert ruff_fmt_runs, f"F8 violation: python-lint did not execute `ruff format`: {tool_joined}"
    assert all("--check" in toks[2:] for toks in ruff_fmt_runs), (
        f"F8 violation: python-lint `ruff format` must run check-only (`--check`): {ruff_fmt_runs}"
    )
    ruff_chk_runs = [
        toks for toks in ruff_cmds if next((t for t in toks[1:] if not t.startswith("-")), None) == "check"
    ]
    assert ruff_chk_runs, f"F8 violation: python-lint did not execute `ruff check`: {tool_joined}"
    assert all(
        "--no-fix" in toks[2:]
        and not any(t == "--fix" or t.startswith("--fix-") or t == "--unsafe-fixes" for t in toks[2:])
        for toks in ruff_chk_runs
    ), f"F8 violation: python-lint `ruff check` must pass `--no-fix` without `--fix`: {ruff_chk_runs}"
    assert intervals_overlap(tool_events), (
        "F8 violation: python-lint checks ran strictly serially instead of concurrently"
    )

    for script_name in (
        "check_python_api_input_docs.py",
        "check_pyo3_no_inline_docs.py",
        "check_python_input_forms.py",
    ):
        res = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / script_name)], timeout=120)
        assert res.returncode == 0, f"{script_name} failed on repo: {res.stdout}{res.stderr}"


def _split_shell_subcommands(cmd: str) -> list[list[str]]:
    """Split a POSIX shell command string into argv lists separated by `&&`, `||`, `;`, `|`, or `&`."""
    lexer = shlex.shlex(cmd, posix=True, punctuation_chars=";&|")
    lexer.whitespace_split = True
    subcommands: list[list[str]] = [[]]
    for tok in lexer:
        if tok in {"&&", "||", ";", "|", "&"}:
            if subcommands[-1]:
                subcommands.append([])
        else:
            subcommands[-1].append(tok)
    return [sub for sub in subcommands if sub]


def _subcommand_tool_and_args(tokens: list[str]) -> tuple[str, list[str]]:
    """Return `(tool_basename, args)` for a single shell subcommand after skipping leading env assignments."""
    idx = 0
    while idx < len(tokens) and re.fullmatch(r"[A-Za-z_]\w*=.*", tokens[idx]):
        idx += 1
    if idx >= len(tokens):
        return "", []
    return Path(tokens[idx]).name, tokens[idx + 1 :]


def _cli_option_value(tokens: list[str], flag: str) -> str | None:
    """Return the effective value of `--flag <val>` or `--flag=<val>` before `--`, or None."""
    end = tokens.index("--") if "--" in tokens else len(tokens)
    opts = tokens[:end]
    value: str | None = None
    idx = 0
    while idx < len(opts):
        tok = opts[idx]
        if tok == flag:
            if idx + 1 < len(opts) and not opts[idx + 1].startswith("-"):
                value = opts[idx + 1]
                idx += 2
                continue
            value = None
        elif tok.startswith(f"{flag}="):
            value = tok.split("=", 1)[1]
        idx += 1
    return value or None


def test_f9_wasm_lint_cache_config_and_clean_isolated_run(tmp_path: Path) -> None:
    """Verify wasm-lint enables ESLint/Prettier --cache, runs concurrently, and keeps repo gitignored."""
    pkg_json = json.loads((REPO_ROOT / "finstack-quant-wasm" / "package.json").read_text(encoding="utf-8"))
    scripts = pkg_json["scripts"]
    lint_cmd = scripts["lint"]
    fmt_cmd = scripts["format"]
    lint_subs = _split_shell_subcommands(lint_cmd)
    eslint_subs = [args for sub in lint_subs for tool, args in [_subcommand_tool_and_args(sub)] if tool == "eslint"]
    assert eslint_subs, f"F9 violation: package.json lint script missing eslint subcommand: {lint_cmd!r}"
    assert any(any(tok.endswith("check-exports-boundary.mjs") for tok in sub) for sub in lint_subs), (
        f"F9 violation: package.json lint script missing check-exports-boundary.mjs: {lint_cmd!r}"
    )

    fmt_subs = _split_shell_subcommands(fmt_cmd)
    prettier_subs = [args for sub in fmt_subs for tool, args in [_subcommand_tool_and_args(sub)] if tool == "prettier"]
    assert prettier_subs, f"F9 violation: package.json format script missing prettier subcommand: {fmt_cmd!r}"

    for script_name, tool_name, cmd_text, tool_subs in (
        ("lint", "eslint", lint_cmd, eslint_subs),
        ("format", "prettier", fmt_cmd, prettier_subs),
    ):
        for args in tool_subs:
            opts = args[: args.index("--")] if "--" in args else args
            if tool_name == "prettier":
                assert "--check" in opts, (
                    f"F9 violation: package.json `{script_name}` {tool_name} subcommand must pass --check: {cmd_text!r}"
                )
            assert "--cache" in opts, (
                f"F9 violation: package.json `{script_name}` {tool_name} subcommand must enable --cache: {cmd_text!r}"
            )
            loc = _cli_option_value(args, "--cache-location")
            assert loc is not None, (
                f"F9 violation: package.json `{script_name}` {tool_name} subcommand must set explicit "
                f"--cache-location: {cmd_text!r}"
            )
            assert not Path(loc).is_absolute(), (
                f"F9 violation: package.json `{script_name}` --cache-location must be repo-relative: {loc!r}"
            )
            norm_rel = os.path.normpath(f"finstack-quant-wasm/{loc}")
            assert not norm_rel.startswith(".."), (
                f"F9 violation: package.json `{script_name}` --cache-location escapes repo: {loc!r}"
            )
            assert git_check_ignore(norm_rel), f"configured cache path is not gitignored: {norm_rel}"
            strategy = _cli_option_value(args, "--cache-strategy")
            assert strategy == "content", (
                f"F9 violation: package.json `{script_name}` {tool_name} subcommand must set "
                f"--cache-strategy content, got {strategy!r}: {cmd_text!r}"
            )

    tasks = load_mise_tasks()
    wasm_lint_cmds = "\n".join(collect_task_commands(tasks, "wasm-lint"))
    for token in ("format", "lint", "check_wasm_boundary.py"):
        assert token in wasm_lint_cmds

    rc, events, _out, err = run_mise_task_stubbed(
        tmp_path / "mise_par",
        "wasm-lint",
        delay_tools={"npm": 0.25, "check_wasm_boundary.py": 0.25},
    )
    assert rc == 0, err
    tool_events = [e for e in events if e["kind"] == "tool"]
    tool_joined = [e["joined"] for e in tool_events]
    for token in ("run format", "run lint", "check_wasm_boundary.py"):
        assert any(token in cmd for cmd in tool_joined), (
            f"F9 violation: wasm-lint did not execute required check `{token}`: {tool_joined}"
        )
    assert intervals_overlap(tool_events), "F9 violation: wasm-lint checks ran strictly serially"

    # Run clean isolated lint + format in tmp_path/finstack-quant-wasm (real non-.cache node_modules).
    wasm_pkg = stage_wasm_package_copy(tmp_path / "iso", copy_lint_configs=True)
    exports_dir = wasm_pkg / "exports"
    exports_dir.mkdir(parents=True, exist_ok=True)
    (exports_dir / "sample.js").write_text("export const sample = { value: 1 };\n", encoding="utf-8")

    r_fmt = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg)
    assert r_fmt.returncode == 0, r_fmt.stdout + r_fmt.stderr
    r_lint = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg)
    assert r_lint.returncode == 0, r_lint.stdout + r_lint.stderr


def test_f10_gen_check_single_digest_and_schema_generation_clean(tmp_path: Path) -> None:
    """Verify gen-check captures single pre-check digest and check_schema_generation passes without cargo."""
    gen_dir = tmp_path / "digest_root" / "generated"
    gen_dir.mkdir(parents=True)
    (gen_dir / "x.json").write_text('{"x": 1}\n', encoding="utf-8")
    manifest = tmp_path / "digest_root" / "manifest.txt"
    digest_script = str(REPO_ROOT / "scripts" / "generation_digest.py")

    w = run_cmd([
        sys.executable,
        digest_script,
        "--root",
        str(tmp_path / "digest_root"),
        "--manifest",
        str(manifest),
        "--write-manifest",
        "generated",
    ])
    assert w.returncode == 0, w.stderr
    chk = run_cmd([
        sys.executable,
        digest_script,
        "--root",
        str(tmp_path / "digest_root"),
        "--manifest",
        str(manifest),
        "--check-manifest",
        "generated",
    ])
    assert chk.returncode == 0, chk.stderr
    bare = run_cmd([sys.executable, digest_script, "--root", str(tmp_path / "digest_root"), "generated"])
    assert bare.returncode == 0, bare.stderr
    assert chk.stdout.strip() == bare.stdout.strip()

    # Check mise.toml gen-check does not invoke generation_digest.py twice before checks.
    tasks = load_mise_tasks()
    gen_check_run = tasks["gen-check"]["run"]
    assert isinstance(gen_check_run, (str, list))
    raw_gen_check_text = (
        gen_check_run
        if isinstance(gen_check_run, str)
        else "\n".join(item for item in gen_check_run if isinstance(item, str))
    )
    gen_check_text = "\n".join(line for line in raw_gen_check_text.splitlines() if not line.lstrip().startswith("#"))
    digest_calls = re.findall(r"generation_digest\.py[^\n]*", gen_check_text)
    assert len(digest_calls) == 2, (
        f"F10 violation: gen-check should call generation_digest.py exactly 2 times "
        f"(1 before via --check-manifest + 1 after), found {len(digest_calls)}: {digest_calls}"
    )
    assert any("--check-manifest" in call for call in digest_calls), (
        f"F10 violation: gen-check must validate the manifest via `--check-manifest`: {digest_calls}"
    )

    rc_gc, ev_gc, _o_gc, err_gc = run_mise_task_stubbed(
        tmp_path / "mise_gc",
        "gen-check",
        delay_tools={
            "check_schema_generation.py": 0.25,
            "generate_python_wire_types.py": 0.25,
            "generate_reference_data.py": 0.25,
        },
    )
    assert rc_gc == 0, err_gc
    gc_digests = [e["joined"] for e in ev_gc if e["kind"] == "tool" and "generation_digest.py" in e["joined"]]
    assert len(gc_digests) == 2, (
        f"F10 violation: gen-check executed generation_digest.py {len(gc_digests)} times (expected 2): {gc_digests}"
    )
    assert "--check-manifest" in gc_digests[0], (
        f"F10 violation: first gen-check generation_digest.py call must pass --check-manifest: {gc_digests}"
    )
    assert "--check-manifest" not in gc_digests[1], (
        f"F10 violation: second gen-check generation_digest.py call should be plain digest: {gc_digests}"
    )
    gc_cargos = [e["joined"] for e in ev_gc if e["kind"] == "tool" and e["name"] == "cargo" and "build" in e["argv"]]
    assert len(gc_cargos) == 1, (
        f"F10 violation: gen-check should hoist exactly 1 cargo build, got {len(gc_cargos)}: {gc_cargos}"
    )
    expected_gc_tasks = {"rust-check-schemas", "gen-check-contracts", "gen-check-sources"}
    gc_tasks = [e for e in ev_gc if e["kind"] == "task" and e["name"] in expected_gc_tasks]
    assert len(gc_tasks) == 3, f"F10 violation: gen-check missing expected subtasks: {gc_tasks}"
    assert {e["name"] for e in gc_tasks} == expected_gc_tasks, (
        f"F10 violation: gen-check did not run all 3 distinct subtasks: {gc_tasks}"
    )
    assert max(e["start"] for e in gc_tasks) < min(e["end"] for e in gc_tasks), (
        f"F10 violation: all 3 gen-check subtasks must overlap concurrently (no partial serialization): {gc_tasks}"
    )

    # Test check_schema_generation.py with 14 fake deterministic binaries and CARGO_TARGET_DIR without cargo.
    fake_root, bin_dir = stage_fake_schema_generators(tmp_path / "schemas_case")
    res = run_cmd(
        [sys.executable, str(fake_root / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_dir)],
        cwd=fake_root,
    )
    assert res.returncode == 0, res.stdout + res.stderr
    assert "byte-reproducible" in res.stdout

    # Place fake binaries in CARGO_TARGET_DIR/debug and put a failing cargo stub earlier on PATH.
    target_dir = tmp_path / "fake_target"
    shutil.copytree(bin_dir, target_dir / "debug")
    bad_bin = tmp_path / "bad_cargo_bin"
    bad_bin.mkdir()
    bad_cargo = bad_bin / "cargo"
    bad_cargo.write_text("#!/bin/sh\necho 'cargo should not be invoked' >&2\nexit 99\n", encoding="utf-8")
    bad_cargo.chmod(0o755)
    env_no_cargo = {
        **os.environ,
        "CARGO_TARGET_DIR": str(target_dir),
        "PATH": f"{bad_bin}{os.pathsep}{os.environ.get('PATH', '')}",
    }
    res_target = run_cmd(
        [sys.executable, str(fake_root / "scripts" / "check_schema_generation.py")],
        cwd=fake_root,
        env=env_no_cargo,
    )
    assert res_target.returncode == 0, (
        f"F10 violation: check_schema_generation.py invoked cargo metadata despite CARGO_TARGET_DIR: "
        f"{res_target.stdout}{res_target.stderr}"
    )

    # Unset CARGO_TARGET_DIR with isolated CARGO_HOME: default target/debug must ALSO avoid cargo metadata.
    shutil.copytree(bin_dir, fake_root / "target" / "debug")
    env_default_target = {
        k: v for k, v in os.environ.items() if k not in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR")
    }
    env_default_target["PATH"] = f"{bad_bin}{os.pathsep}{env_default_target.get('PATH', '')}"
    env_default_target["CARGO_HOME"] = str(tmp_path / "empty_cargo_home")
    res_default = run_cmd(
        [sys.executable, str(fake_root / "scripts" / "check_schema_generation.py")],
        cwd=fake_root,
        env=env_default_target,
    )
    assert res_default.returncode == 0, (
        f"F10 violation: check_schema_generation.py invoked cargo metadata with default target/debug: "
        f"{res_default.stdout}{res_default.stderr}"
    )

    # Opaque-box concurrency proof for gen-check-contracts (TS & Python contract checks overlap).
    rc_gcc, ev_gcc, _o1, err_gcc = run_mise_task_stubbed(
        tmp_path / "mise_gcc",
        "gen-check-contracts",
        delay_tools={
            "generate_contracts": 0.3,
            "prepare_schema.test.mjs": 0.3,
            "generate-contract-types.mjs": 0.3,
            "generate_python_wire_types.py": 0.5,
        },
    )
    assert rc_gcc == 0, err_gcc
    ts_gcc = [
        e
        for e in ev_gcc
        if e["kind"] == "tool"
        and e["name"] != "cargo"
        and any(
            tok in e["joined"]
            for tok in ("generate_contracts", "prepare_schema.test.mjs", "generate-contract-types.mjs")
        )
    ]
    py_gcc = [e for e in ev_gcc if e["kind"] == "tool" and "generate_python_wire_types.py" in e["joined"]]
    assert ts_gcc
    assert py_gcc
    assert any(max(a["start"], b["start"]) < min(a["end"], b["end"]) for a in ts_gcc for b in py_gcc), (
        "F10 violation: gen-check-contracts TS and Python verification ran serially"
    )

    # Opaque-box concurrency proof for gen-write parallel stages.
    rc_gw, ev_gw, _o2, err_gw = run_mise_task_stubbed(
        tmp_path / "mise_gw",
        "gen-write",
        delay_tools={
            "check_schema_generation.py": 0.3,
            "gen_registry_snapshot": 0.3,
            "generate_contracts": 0.3,
            "generate-contract-types.mjs": 0.3,
            "generate_python_wire_types.py": 0.3,
            "schema_parity.test.mjs": 0.3,
            "surface.test.mjs": 0.3,
        },
    )
    assert rc_gw == 0, err_gw
    non_cargo = [e for e in ev_gw if e["kind"] == "tool" and e["name"] != "cargo"]
    for label, tokens in (
        ("schema/snapshot/contracts", ("check_schema_generation.py", "gen_registry_snapshot", "generate_contracts")),
        ("ts/py contract codegen", ("generate-contract-types.mjs", "generate_python_wire_types.py")),
        ("facade snapshots", ("schema_parity.test.mjs", "surface.test.mjs")),
    ):
        stage_ev = [e for e in non_cargo if any(t in e["joined"] for t in tokens)]
        assert len(stage_ev) >= len(tokens), (
            f"F10 violation: gen-write `{label}` missing expected tool runs: {stage_ev}"
        )
        for token in tokens:
            assert any(token in e["joined"] for e in stage_ev), (
                f"F10 violation: gen-write `{label}` did not execute expected tool `{token}`: {stage_ev}"
            )
        assert intervals_overlap(stage_ev), f"F10 violation: gen-write `{label}` stage ran serially: {stage_ev}"


def test_f11_check_text_format_single_pre_commit_hook_and_subcommands(tmp_path: Path) -> None:
    """Verify .pre-commit-config.yaml combines check_text_format.py into 1 hook while preserving subcommands."""
    pre_commit = load_yaml(".pre-commit-config.yaml")
    text_hooks = [
        hook
        for repo in pre_commit.get("repos", [])
        for hook in repo.get("hooks", [])
        if "check_text_format.py" in str(hook.get("entry", ""))
    ]
    assert len(text_hooks) == 1, (
        f"F11 violation: expected exactly 1 single-pass check_text_format.py hook in .pre-commit-config.yaml, "
        f"found {len(text_hooks)}: {[h.get('id') for h in text_hooks]}"
    )
    hook = text_hooks[0]
    assert "text" in hook.get("types", []), "combined check_text_format.py hook must restrict to types: [text]"
    effective_stages = hook.get("stages", pre_commit.get("default_stages"))
    assert effective_stages is None or (isinstance(effective_stages, list) and "pre-commit" in effective_stages), (
        f"F11 violation: combined check_text_format.py hook must run on stage `pre-commit`, got {effective_stages!r}"
    )

    clean = tmp_path / "clean.txt"
    clean.write_bytes(b"hello world\n")
    empty = tmp_path / "empty.txt"
    empty.write_bytes(b"")

    script = str(REPO_ROOT / "scripts" / "check_text_format.py")
    for mode in ("trailing-whitespace", "end-of-file", "lf"):
        res = run_cmd([sys.executable, script, mode, str(clean), str(empty)])
        assert res.returncode == 0, f"subcommand {mode} failed on clean files: {res.stdout}{res.stderr}"

    entry_tokens = shlex.split(hook["entry"])
    idx = next(i for i, tok in enumerate(entry_tokens) if tok.endswith("check_text_format.py"))
    hook_args = [str(a) for a in hook.get("args", [])]
    hook_cmd_args = [*entry_tokens[idx + 1 :], *hook_args]
    prefix_args = hook_cmd_args[: hook_cmd_args.index("--")] if "--" in hook_cmd_args else hook_cmd_args
    assert "all" in prefix_args, (
        f"F11 violation: combined check_text_format.py hook must run subcommand `all`, got {prefix_args!r}"
    )
    for single_mode in ("trailing-whitespace", "end-of-file", "lf"):
        assert single_mode not in prefix_args, (
            f"F11 violation: combined hook narrowed to single subcommand `{single_mode}`: {prefix_args!r}"
        )
    combined_prefix = [
        sys.executable,
        str(REPO_ROOT / entry_tokens[idx]),
        *hook_cmd_args,
    ]
    combined_res = run_cmd([*combined_prefix, str(clean), str(empty)])
    assert combined_res.returncode == 0, combined_res.stdout + combined_res.stderr

    for mode, filename, content in (
        ("trailing-whitespace", "dirty_ws.txt", b"hello   \n"),
        ("end-of-file", "dirty_eof.txt", b"hello"),
        ("lf", "dirty_lf.txt", b"hello\r\n"),
    ):
        dirty = tmp_path / filename
        dirty.write_bytes(content)
        dirty_res = run_cmd([*combined_prefix, str(dirty)])
        assert dirty_res.returncode != 0, (
            f"F11 violation: combined check_text_format.py hook failed to catch {mode} defect"
        )
        assert mode in dirty_res.stdout, (
            f"F11 violation: combined hook did not report `{mode}` failure: {dirty_res.stdout}{dirty_res.stderr}"
        )


# ---------------------------------------------------------------------------
# F12-F17: Cargo Feature Alignment, Dev Profile, generate_contracts, pydoc, rust-doc, nextest
# ---------------------------------------------------------------------------


def test_f12_cargo_feature_alignment_matrix() -> None:
    """Verify 0 feature drift across rust-test, python-build, scoped crate builds, and doctests."""
    baseline = cargo_tree_features("--workspace", "--exclude", "finstack-quant-py", "-e", "normal,build,dev")
    comparisons = {
        "python-build": cargo_tree_features(
            "-p", "finstack-quant-py", "--features", "extension-module", "-e", "normal,build"
        ),
        "rust-test-crate:core": cargo_tree_features("-p", "finstack-quant-core", "-e", "normal,build,dev"),
        "rust-test-crate:valuations": cargo_tree_features("-p", "finstack-quant-valuations", "-e", "normal,build,dev"),
        "rust-test:doctest": cargo_tree_features(*doctest_cargo_selection(), "-e", "normal,build,dev"),
    }
    all_drift: dict[str, dict[str, tuple[list[str], list[str]]]] = {}
    for label, feats in comparisons.items():
        shared = sorted(set(baseline) & set(feats))
        drift = {
            pkg: (sorted(feats[pkg] - baseline[pkg]), sorted(baseline[pkg] - feats[pkg]))
            for pkg in shared
            if feats[pkg] != baseline[pkg]
        }
        if drift:
            all_drift[label] = drift
    assert not all_drift, f"F12 feature alignment drift vs workspace test build: {all_drift}"


def test_f12_arrow_interchange_enables_ffi_and_ipc() -> None:
    """Verify finstack-quant-arrow enables both arrow ffi and ipc features matching finstack-quant-py."""
    arrow_tree = cargo_tree_features("-p", "finstack-quant-arrow", "-e", "normal,build")
    arrow_entries = {pkg: feats for pkg, feats in arrow_tree.items() if pkg.startswith("arrow ")}
    assert arrow_entries, "expected `arrow` crate in finstack-quant-arrow dependency tree"
    for pkg, feats in arrow_entries.items():
        assert "ffi" in feats, f"F12 violation: {pkg} in finstack-quant-arrow missing `ffi` feature ({sorted(feats)})"
        assert "ipc" in feats, f"F12 violation: {pkg} in finstack-quant-arrow missing `ipc` feature ({sorted(feats)})"


def test_f12_existing_alignment_test_expanded() -> None:
    """Verify scripts/tests/test_build_feature_alignment.py passes and no longer exempts finstack-quant-arrow."""
    res = run_cmd([sys.executable, "-m", "pytest", "-q", "scripts/tests/test_build_feature_alignment.py"], timeout=120)
    assert res.returncode == 0, res.stdout + res.stderr
    alignment_path = REPO_ROOT / "scripts" / "tests" / "test_build_feature_alignment.py"
    mod_name = "_e2e_f12_build_feature_alignment"
    spec = importlib.util.spec_from_file_location(mod_name, alignment_path)
    assert spec is not None, f"F12 violation: could not create import spec for {alignment_path}"
    assert spec.loader is not None, f"F12 violation: import spec for {alignment_path} has no loader"
    alignment_mod = importlib.util.module_from_spec(spec)
    sys.modules[mod_name] = alignment_mod
    try:
        spec.loader.exec_module(alignment_mod)
    finally:
        sys.modules.pop(mod_name, None)
    assert hasattr(alignment_mod, "BINDING_ONLY"), (
        "F12 violation: expected module-level BINDING_ONLY in scripts/tests/test_build_feature_alignment.py"
    )
    binding_only = alignment_mod.BINDING_ONLY
    assert isinstance(binding_only, (tuple, list, set, frozenset)), (
        f"F12 violation: expected BINDING_ONLY to be a collection, got {type(binding_only).__name__}"
    )
    assert binding_only, "F12 violation: expected non-empty BINDING_ONLY collection"
    assert "finstack-quant-arrow" not in binding_only, (
        f"F12 violation: finstack-quant-arrow is still excluded in BINDING_ONLY: {binding_only!r}"
    )


def test_f13_dev_profile_optimization_contract() -> None:
    """Verify root Cargo.toml configures optimized build-override, external deps, and effective opt-level=0 bindings."""
    cargo = load_toml("Cargo.toml")
    dev = cargo["profile"]["dev"]
    assert dev.get("incremental") is True
    default_opt = dev.get("opt-level", 0)
    assert default_opt in (0, 1)
    assert dev.get("debug") in ("line-tables-only", 0, False, "none"), (
        f"F13 violation: profile.dev debug={dev.get('debug')!r} must avoid full DWARF bloat"
    )

    build_override = dev.get("build-override", {})
    assert build_override.get("opt-level") == 2, f"F13 violation: dev.build-override opt-level={build_override}"
    assert build_override.get("debug") in (0, False), f"F13 violation: dev.build-override debug={build_override}"

    packages = dev.get("package", {})
    wildcard = packages.get("*", {})
    assert wildcard.get("opt-level") == 2, f"F13 violation: dev.package.'*' opt-level={wildcard}"
    assert wildcard.get("debug") in (0, False), f"F13 violation: dev.package.'*' debug={wildcard}"

    for binding_pkg in ("finstack-quant-py", "finstack-quant-wasm"):
        pkg_profile = packages.get(binding_pkg, {})
        effective_opt = pkg_profile.get("opt-level", default_opt)
        assert effective_opt == 0, (
            f"F13 violation: effective dev opt-level for {binding_pkg} is {effective_opt}, expected 0"
        )
        pkg_debug = pkg_profile.get("debug")
        assert pkg_debug in (None, "line-tables-only", 0, False, "none"), (
            f"F13 violation: profile.dev.package.{binding_pkg} debug={pkg_debug!r} must avoid full DWARF bloat"
        )

    for table_name, table in (
        ("profile.dev", dev),
        ("profile.dev.build-override", build_override),
        ('profile.dev.package."*"', wildcard),
        ("profile.dev.package.finstack-quant-py", packages.get("finstack-quant-py", {})),
        ("profile.dev.package.finstack-quant-wasm", packages.get("finstack-quant-wasm", {})),
    ):
        assert table.get("strip") == "none", (
            f"F13 violation: {table_name} must explicitly set strip = 'none', got {table.get('strip')!r}"
        )


def test_f14_generate_contracts_owned_by_valuations() -> None:
    """Verify generate_contracts moved from finstack-quant-wasm to finstack-quant-valuations."""
    metadata = cargo_metadata_no_deps()
    by_name = {pkg["name"]: pkg for pkg in metadata["packages"]}
    val_targets = [t for t in by_name["finstack-quant-valuations"]["targets"] if t["name"] == "generate_contracts"]
    wasm_targets = [t for t in by_name["finstack-quant-wasm"]["targets"] if t["name"] == "generate_contracts"]

    assert val_targets, "F14 violation: finstack-quant-valuations must own target `generate_contracts`"
    assert not wasm_targets, "F14 violation: finstack-quant-wasm must no longer own `generate_contracts`"
    assert not (REPO_ROOT / "finstack-quant-wasm" / "examples" / "generate_contracts.rs").exists(), (
        "F14 violation: legacy finstack-quant-wasm/examples/generate_contracts.rs must be removed"
    )
    val_deps = {dep["name"] for dep in by_name["finstack-quant-valuations"]["dependencies"]}
    assert "finstack-quant-wasm" not in val_deps

    tasks = load_mise_tasks()
    wasm_cross_tasks = frozenset({"wasm-build", "wasm-build-node"})
    for task_name in ("gen-write", "gen-check", "gen-check-contracts"):
        skip = wasm_cross_tasks if task_name == "gen-write" else None
        cmds = "\n".join(collect_task_commands(tasks, task_name, skip_tasks=skip))
        cargo_cmds = re.findall(r"cargo\s+[^\n&|;]+", cmds)
        assert cargo_cmds, f"expected at least one cargo command in mise task `{task_name}`"
        for cmd in cargo_cmds:
            if "wasm32-unknown-unknown" in cmd:
                continue
            if "--workspace" in cmd:
                assert "--exclude finstack-quant-wasm" in cmd or "--exclude=finstack-quant-wasm" in cmd, (
                    f"F14 violation: `{task_name}` still builds host finstack-quant-wasm: `{cmd}`"
                )
            else:
                assert "finstack-quant-wasm" not in cmd, (
                    f"F14 violation: `{task_name}` directly targets finstack-quant-wasm: `{cmd}`"
                )
    rbt_cmds = "\n".join(collect_task_commands(tasks, "rust-build-tests"))
    for cmd in re.findall(r"cargo\s+[^\n&|;]+", rbt_cmds):
        if "generate_contracts" in cmd:
            if "--workspace" in cmd:
                assert "--exclude finstack-quant-wasm" in cmd or "--exclude=finstack-quant-wasm" in cmd, (
                    f"F14 violation: `rust-build-tests` generate_contracts build includes finstack-quant-wasm: `{cmd}`"
                )
            else:
                assert "finstack-quant-wasm" not in cmd, (
                    f"F14 violation: `rust-build-tests` targets finstack-quant-wasm for generate_contracts: `{cmd}`"
                )


def test_f15_pydoc_incremental_manifest_contract(tmp_path: Path) -> None:
    """Verify finstack-quant-py/build/pydoc.rs emits per-file rerun-if-changed and tracks content hashes."""
    pydoc_src = (REPO_ROOT / "finstack-quant-py" / "build" / "pydoc.rs").read_text(encoding="utf-8")
    assert ".ancestors()" not in pydoc_src, (
        "F15 violation: pydoc.rs still collapses rerun-if-changed via .ancestors() instead of per-.pyi-file tracking"
    )
    assert "cargo:rerun-if-changed=" in pydoc_src
    assert re.search(
        r"\b(?:hash|hasher|sha256|sha2|fnv|blake\d*|digest|manifest|fingerprint)\w*\b",
        pydoc_src,
        re.IGNORECASE,
    ), "F15 violation: pydoc.rs must implement content-hash/fingerprint incremental tracking"

    build_script = find_pydoc_build_script()
    assert build_script is not None, (
        "M2/M6 build prerequisite missing: compiled finstack-quant-py build-script-build not found; "
        "run `mise run python-build` first"
    )
    manifest_dir = tmp_path / "pkg"
    pkg_dir = manifest_dir / "finstack_quant"
    pkg_dir.mkdir(parents=True)
    stub_a = pkg_dir / "alpha.pyi"
    stub_b = pkg_dir / "beta.pyi"
    stub_nested = pkg_dir / "sub" / "nested.pyi"
    stub_nested.parent.mkdir(parents=True)
    stub_a.write_text('"""Alpha module."""\ndef foo() -> None:\n    """Alpha foo docstring."""\n', encoding="utf-8")
    stub_b.write_text('"""Beta module."""\ndef bar() -> None:\n    """Beta bar docstring."""\n', encoding="utf-8")
    stub_nested.write_text(
        '"""Nested module."""\ndef baz() -> None:\n    """Nested baz docstring."""\n', encoding="utf-8"
    )
    out_dir = tmp_path / "out"
    out_dir.mkdir()

    env = {**os.environ, "CARGO_MANIFEST_DIR": str(manifest_dir), "OUT_DIR": str(out_dir), "PROFILE": "debug"}
    cold = run_cmd([str(build_script)], cwd=manifest_dir, env=env)
    assert cold.returncode == 0, cold.stderr
    rerun_paths = [
        line.removeprefix("cargo:rerun-if-changed=").strip()
        for line in cold.stdout.splitlines()
        if line.startswith("cargo:rerun-if-changed=")
    ]
    assert any(p.endswith("alpha.pyi") for p in rerun_paths)
    assert any(p.endswith("beta.pyi") for p in rerun_paths)
    assert any(p.replace("\\", "/").endswith("sub/nested.pyi") for p in rerun_paths), (
        f"F15 violation: pydoc.rs did not emit per-file rerun-if-changed for nested stub: {rerun_paths}"
    )
    dir_watches = [p for p in rerun_paths if (Path(p) if Path(p).is_absolute() else (manifest_dir / p)).is_dir()]
    assert not dir_watches, (
        f"F15 violation: pydoc.rs emitted directory rerun-if-changed watch(es) {dir_watches}: {rerun_paths}"
    )

    pydoc_root = out_dir / "pydoc"
    state_files = [
        p
        for p in out_dir.rglob("*")
        if p.is_file()
        and (not p.is_relative_to(pydoc_root) or p.suffix != ".txt" or len(p.relative_to(pydoc_root).parts) < 2)
    ]
    assert state_files, "F15 violation: expected an incremental state/cache file under OUT_DIR"

    txt_files = sorted(pydoc_root.rglob("*.txt"))
    assert len(txt_files) >= 3
    for path in txt_files:
        backdate_mtime(path)

    warm = run_cmd([str(build_script)], cwd=manifest_dir, env=env)
    assert warm.returncode == 0, warm.stderr
    for path in txt_files:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS, (
            f"F15 violation: warm pydoc build rewrote unchanged {path.name}"
        )

    stub_a.write_text(
        '"""Alpha module."""\ndef foo() -> None:\n    """Updated alpha foo docstring."""\n', encoding="utf-8"
    )
    partial = run_cmd([str(build_script)], cwd=manifest_dir, env=env)
    assert partial.returncode == 0, partial.stderr
    alpha_txts = [p for p in pydoc_root.rglob("*.txt") if "alpha" in p.as_posix()]
    beta_txts = [p for p in pydoc_root.rglob("*.txt") if "beta" in p.as_posix()]
    nested_txts = [p for p in pydoc_root.rglob("*.txt") if "nested" in p.as_posix()]
    assert alpha_txts, "missing alpha pydoc outputs after partial rebuild"
    assert beta_txts, "missing beta pydoc outputs after partial rebuild"
    assert nested_txts, "missing nested pydoc outputs after partial rebuild"
    assert any(p.stat().st_mtime_ns > BACKDATED_MTIME_NS for p in alpha_txts)
    assert any("Updated alpha foo docstring." in p.read_text(encoding="utf-8") for p in alpha_txts), (
        f"F15 violation: partial rebuild did not update alpha foo docstring content in {alpha_txts}"
    )
    assert all(p.stat().st_mtime_ns == BACKDATED_MTIME_NS for p in beta_txts)
    assert all(p.stat().st_mtime_ns == BACKDATED_MTIME_NS for p in nested_txts)


def _strip_shell_comments(script: str) -> str:
    """Strip unquoted `# ...` shell comments from `script` while preserving quotes and `$#`."""
    out: list[str] = []
    in_single = False
    in_double = False
    escaped = False
    in_comment = False
    for idx, ch in enumerate(script):
        if in_comment:
            if ch == "\n":
                in_comment = False
                out.append(ch)
            continue
        if escaped:
            out.append(ch)
            escaped = False
            continue
        if ch == "\\" and not in_single:
            out.append(ch)
            escaped = True
            continue
        if ch == "'" and not in_double:
            in_single = not in_single
            out.append(ch)
            continue
        if ch == '"' and not in_single:
            in_double = not in_double
            out.append(ch)
            continue
        if ch == "#" and not in_single and not in_double:
            prev = script[idx - 1] if idx > 0 else "\n"
            if prev in "\n \t;&|()":
                in_comment = True
                continue
        out.append(ch)
    return "".join(out)


def _has_non_docstring_pattern(path: Path, pattern: str) -> bool:
    """Return True if a Python file contains a non-docstring string/bytes literal matching regex `pattern`."""
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    docstring_ids: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)) and node.body:
            first = node.body[0]
            if (
                isinstance(first, ast.Expr)
                and isinstance(first.value, ast.Constant)
                and isinstance(first.value.value, str)
            ):
                docstring_ids.add(id(first.value))
    compiled = re.compile(pattern)
    return any(
        isinstance(node, ast.Constant)
        and isinstance(node.value, (str, bytes))
        and id(node) not in docstring_ids
        and compiled.search(node.value if isinstance(node.value, str) else node.value.decode("utf-8", errors="ignore"))
        is not None
        for node in ast.walk(tree)
    )


def _extract_single_path_doc_dir(args: list[str]) -> str | None:
    """Return the rustdoc JSON directory passed to `check_single_path.py` (`--doc-dir` or 1st positional)."""
    flag_val = _cli_option_value(args, "--doc-dir")
    if flag_val is not None:
        return flag_val
    idx = 0
    while idx < len(args):
        tok = args[idx]
        if tok == "--":
            return args[idx + 1] if idx + 1 < len(args) else None
        if tok == "--compare":
            idx += 2
            continue
        if tok.startswith("-"):
            idx += 1
            continue
        return tok
    return None


def test_f16_single_pass_nightly_rust_doc_contract() -> None:
    """Verify rust-doc builds workspace rustdoc JSON once in isolated target dir without cargo public-api loops."""
    checker_path = REPO_ROOT / "scripts" / "check_public_api_input_docs.py"
    assert not _has_non_docstring_pattern(checker_path, r"\bpublic-api\b"), (
        "F16 violation: scripts/check_public_api_input_docs.py still invokes per-crate `cargo public-api`"
    )

    tasks = load_mise_tasks()
    rust_doc_cmds = collect_task_commands(tasks, "rust-doc")
    cleaned_cmds = [re.sub(r"\\\n", "", _strip_shell_comments(cmd)) for cmd in rust_doc_cmds]
    rust_doc_text = "\n".join(cleaned_cmds)
    assert "check_public_api_input_docs.py" in rust_doc_text
    assert "check_deprecated_annotations.py" in rust_doc_text
    assert "check_single_path.py" in rust_doc_text
    assert "-D warnings" in rust_doc_text

    nightly_calls = re.findall(r"cargo\s+\+nightly[^\n]*\bdoc\b", rust_doc_text)
    assert len(nightly_calls) == 1, f"F16 violation: expected 1 workspace nightly rustdoc build, found {nightly_calls}"

    nightly_blocks = [cmd for cmd in cleaned_cmds if re.search(r"cargo\s+\+nightly[^\n]*\bdoc\b", cmd)]
    assert len(nightly_blocks) == 1, f"F16 violation: expected 1 nightly rustdoc block, found {nightly_blocks}"
    target_dir_match = re.search(
        r"""(?:CARGO_TARGET_DIR=|--target-dir(?:=|\s+))['"]?([^\s'"&|;]+)['"]?""",
        nightly_blocks[0],
    )
    assert target_dir_match is not None, (
        "F16 violation: rust-doc nightly JSON build must use an isolated target directory"
    )
    isolated_target = target_dir_match.group(1)
    resolved_target = (REPO_ROOT / isolated_target).resolve()
    assert resolved_target != (REPO_ROOT / "target").resolve(), (
        f"F16 violation: rust-doc nightly JSON target dir `{isolated_target}` is not isolated from default `target/`"
    )
    assert resolved_target != REPO_ROOT.resolve(), (
        f"F16 violation: rust-doc nightly JSON target dir `{isolated_target}` must be a dedicated subdirectory"
    )
    expected_doc_dir = (resolved_target / "doc").resolve()

    input_docs_matches = list(re.finditer(r"check_public_api_input_docs\.py([^\n&|;]*)", rust_doc_text))
    assert input_docs_matches, "F16 violation: rust-doc missing check_public_api_input_docs.py invocation"
    for input_docs_match in input_docs_matches:
        input_docs_args = shlex.split(input_docs_match.group(1), comments=True)
        input_opts = input_docs_args[: input_docs_args.index("--")] if "--" in input_docs_args else input_docs_args
        assert "--skip-build" in input_opts, (
            f"F16 violation: rust-doc check_public_api_input_docs.py must pass --skip-build to avoid a 2nd nightly "
            f"build: {input_docs_match.group(0)!r}"
        )
        doc_dir_val = _cli_option_value(input_docs_args, "--doc-dir")
        assert doc_dir_val is not None, (
            f"F16 violation: rust-doc check_public_api_input_docs.py must pass --doc-dir: {input_docs_match.group(0)!r}"
        )
        assert (REPO_ROOT / doc_dir_val).resolve() == expected_doc_dir, (
            f"F16 violation: rust-doc check_public_api_input_docs.py --doc-dir={doc_dir_val!r} does not match "
            f"isolated nightly doc dir `{isolated_target}/doc`"
        )

    single_path_matches = list(re.finditer(r"check_single_path\.py([^\n&|;]*)", rust_doc_text))
    assert single_path_matches, "F16 violation: rust-doc missing check_single_path.py invocation"
    for single_path_match in single_path_matches:
        single_path_args = shlex.split(single_path_match.group(1), comments=True)
        sp_doc_dir = _extract_single_path_doc_dir(single_path_args)
        assert sp_doc_dir is not None, (
            f"F16 violation: rust-doc check_single_path.py must pass isolated doc dir: {single_path_match.group(0)!r}"
        )
        assert (REPO_ROOT / sp_doc_dir).resolve() == expected_doc_dir, (
            f"F16 violation: rust-doc check_single_path.py doc dir `{sp_doc_dir}` does not match "
            f"isolated nightly doc dir `{isolated_target}/doc`"
        )


def test_f17_nextest_slow_profile_and_coverage_wiring(tmp_path: Path) -> None:
    """Verify nextest slow/coverage profiles preserve timeout caps and rust-test routes fast, slow, and coverage."""
    nextest = load_toml(".config/nextest.toml")
    profiles = nextest["profile"]
    for name in ("default", "ci", "coverage", "slow"):
        assert name in profiles, f"F17 violation: .config/nextest.toml missing [profile.{name}]"
    assert profiles["default"].get("fail-fast") is False
    assert profiles["default"]["junit"]["path"] == "junit.xml"

    slow_timeout = profiles["slow"]["slow-timeout"]
    assert slow_timeout.get("period") == "60s", (
        f"F17 violation: [profile.slow] slow-timeout.period must be '60s', got {slow_timeout.get('period')!r}"
    )
    assert slow_timeout["terminate-after"] >= 10
    slow_overrides = profiles["slow"].get("overrides", [])
    assert isinstance(slow_overrides, list)
    assert slow_overrides, "F17 violation: [profile.slow] must preserve [[profile.slow.overrides]]"
    assert any(ov.get("threads-required") == "num-cpus" for ov in slow_overrides), (
        f"F17 violation: [profile.slow] missing threads-required='num-cpus' override: {slow_overrides}"
    )
    assert any(
        isinstance(ov.get("slow-timeout"), dict)
        and ov["slow-timeout"].get("period") == "60s"
        and ov["slow-timeout"].get("terminate-after", 0) >= 15
        for ov in slow_overrides
    ), (
        "F17 violation: [profile.slow] missing 15-minute slow-timeout override "
        f"(period='60s', terminate-after>=15): {slow_overrides}"
    )
    cov_timeout = profiles["coverage"]["slow-timeout"]
    assert cov_timeout.get("period") == "60s", (
        f"F17 violation: [profile.coverage] slow-timeout.period must be '60s', got {cov_timeout.get('period')!r}"
    )
    assert cov_timeout["terminate-after"] >= 10, (
        f"F17 violation: [profile.coverage] slow-timeout.terminate-after must be >= 10, got {cov_timeout!r}"
    )

    tasks = load_mise_tasks()
    all_run = tasks["all"]["run"]
    raw_all_run = all_run if isinstance(all_run, str) else "\n".join(str(item) for item in all_run)
    all_run_code = _strip_shell_comments(raw_all_run)
    assert re.search(r"\b(?:mise\s+run|run_stage)\b[^\n;&|]*\brust-test\s+--slow\b", all_run_code), (
        "F17 violation: mise.toml `[tasks.all]` must invoke `rust-test --slow` in executable code"
    )
    rust_test_code = re.sub(r"\\\n", "", _strip_shell_comments(str(tasks["rust-test"]["run"])))
    assert re.search(
        r"""\bexport[ \t]+[^\n;&|]*\bNEXTEST_PROFILE=(?:coverage|"coverage"|'coverage')(?=$|[\s;&|)])"""
        r"""[\s\S]*\bcargo[ \t]+llvm-cov[ \t]+nextest\b"""
        r"""|\bNEXTEST_PROFILE=(?:coverage|"coverage"|'coverage')[ \t]+"""
        r"""(?:[A-Za-z_]\w*=\S+[ \t]+)*cargo[ \t]+llvm-cov[ \t]+nextest\b"""
        r"""|\bcargo[ \t]+llvm-cov[ \t]+nextest\b[^\n;&|]*"""
        r"""--profile(?:=|[ \t]+)(?:coverage|"coverage"|'coverage')(?=$|[\s;&|)])""",
        rust_test_code,
    ), (
        "F17 violation: mise.toml rust-test --coverage must pass NEXTEST_PROFILE=coverage "
        "(exported or inline on cargo llvm-cov nextest) or --profile coverage"
    )

    rc_slow, events_slow, _out, err_slow = run_mise_task_stubbed(tmp_path / "slow", "rust-test", ["--slow"])
    assert rc_slow == 0, err_slow
    cargo_slow = [e["joined"] for e in events_slow if e["kind"] == "tool" and e["name"] == "cargo"]
    assert any("--profile slow" in cmd and "--run-ignored" in cmd for cmd in cargo_slow), (
        f"rust-test --slow did not invoke nextest with --profile slow and --run-ignored: {cargo_slow}"
    )

    rc_cov, events_cov, _out_cov, err_cov = run_mise_task_stubbed(tmp_path / "coverage", "rust-test", ["--coverage"])
    assert rc_cov == 0, err_cov
    cargo_cov = [e["joined"] for e in events_cov if e["kind"] == "tool" and e["name"] == "cargo"]
    assert any("llvm-cov nextest" in cmd for cmd in cargo_cov), (
        f"F17 violation: rust-test --coverage did not invoke cargo llvm-cov nextest: {cargo_cov}"
    )

    rc_fast, events_fast, _out2, err_fast = run_mise_task_stubbed(tmp_path / "fast", "rust-test")
    assert rc_fast == 0, err_fast
    cargo_fast = [e["joined"] for e in events_fast if e["kind"] == "tool" and e["name"] == "cargo"]
    nextest_fast = [cmd for cmd in cargo_fast if "nextest run" in cmd]
    assert nextest_fast, f"F17 violation: default fast rust-test did not invoke cargo nextest run: {cargo_fast}"
    assert all(not re.search(r"--profile(?:=|\s+)slow\b", cmd) for cmd in nextest_fast), (
        f"F17 violation: default fast rust-test unexpectedly used --profile slow: {nextest_fast}"
    )
    assert all("--run-ignored" not in cmd for cmd in nextest_fast), (
        f"F17 violation: default fast rust-test must not pass --run-ignored: {nextest_fast}"
    )


# ---------------------------------------------------------------------------
# F18-F23: WASM & UI Build/Test Pipelines
# ---------------------------------------------------------------------------


def test_f18_single_compile_dual_wasm_bindgen_contract(tmp_path: Path) -> None:
    """Verify dev WASM build compiles wasm32 once and runs dual wasm-bindgen in parallel with version-locked CLI."""
    mise = load_toml("mise.toml")
    tasks = mise["tasks"]
    assert "wasm-build" in tasks
    assert "wasm-build-node" in tasks

    wasm_cargo = load_toml("finstack-quant-wasm/Cargo.toml")
    wb_dep = wasm_cargo["dependencies"]["wasm-bindgen"]
    crate_ver = wb_dep["version"] if isinstance(wb_dep, dict) else str(wb_dep)
    crate_ver = crate_ver.lstrip("=^~")
    tools = mise.get("tools", {})
    cli_ver = None
    for key, val in tools.items():
        if "wasm-bindgen" in key:
            cli_ver = val["version"] if isinstance(val, dict) else str(val)
    assert cli_ver == crate_ver, f"wasm-bindgen CLI version ({cli_ver}) != Cargo.toml ({crate_ver})"

    for task_name in ("wasm-test", "gen-write"):
        cmds = "\n".join(collect_task_commands(tasks, task_name))
        wasm_pack_dev_count = len(re.findall(r"wasm-pack\s+build[^\n]*--dev", cmds))
        assert wasm_pack_dev_count == 0, (
            f"F18 violation: `{task_name}` still runs {wasm_pack_dev_count} wasm-pack --dev builds "
            "instead of 1 cargo build + parallel wasm-bindgen --target web & --target nodejs"
        )
        assert "wasm-bindgen" in cmds, f"F18 violation: `{task_name}` must invoke wasm-bindgen"

        rc, events, _out, err = run_mise_task_stubbed(
            tmp_path / task_name,
            task_name,
            delay_tools={"wasm-bindgen": 0.25},
        )
        assert rc == 0, f"{task_name} failed under stubbed mise runner:\n{err}"
        tool_events = [e for e in events if e["kind"] == "tool"]

        wasm_cargo_builds = [
            e
            for e in tool_events
            if e["name"] == "cargo"
            and "build" in e["argv"]
            and "--workspace" not in e["argv"]
            and (
                "wasm32-unknown-unknown" in e["joined"]
                or str(e.get("cwd", "")).endswith("/finstack-quant-wasm")
                or bool(re.search(r"(?:-p|--package|--manifest-path)(?:=|\s+)\S*finstack-quant-wasm", e["joined"]))
            )
        ]
        assert len(wasm_cargo_builds) == 1, (
            f"F18 violation: `{task_name}` ran {len(wasm_cargo_builds)} wasm32 cargo builds "
            f"(expected exactly 1): {[e['joined'] for e in wasm_cargo_builds]}"
        )

        wb_web = [
            e for e in tool_events if e["name"] == "wasm-bindgen" and re.search(r"--target(?:=|\s+)web\b", e["joined"])
        ]
        wb_node = [
            e
            for e in tool_events
            if e["name"] == "wasm-bindgen" and re.search(r"--target(?:=|\s+)nodejs\b", e["joined"])
        ]
        assert len(wb_web) == 1, f"F18 violation: `{task_name}` expected 1 wasm-bindgen web call, got {wb_web}"
        assert len(wb_node) == 1, f"F18 violation: `{task_name}` expected 1 wasm-bindgen nodejs call, got {wb_node}"
        assert intervals_overlap([wb_web[0], wb_node[0]]), (
            f"F18 violation: `{task_name}` ran wasm-bindgen --target web and --target nodejs serially"
        )


def test_f19_wasm_facade_sharded_complete_discovery(tmp_path: Path) -> None:
    """Verify WASM test:facade delegates to a sharded --test-isolation=none runner with dynamic discovery."""
    wasm_dir = REPO_ROOT / "finstack-quant-wasm"
    pkg_json = json.loads((wasm_dir / "package.json").read_text(encoding="utf-8"))
    facade_cmd = pkg_json["scripts"]["test:facade"]

    all_facade_files = sorted(
        p.relative_to(wasm_dir).as_posix() for p in (wasm_dir / "tests" / "facade").rglob("*.test.mjs")
    )
    assert len(all_facade_files) >= 99

    script_match = re.search(r"(?:^|\s)node\s+[^\n]*?(scripts/[^\s'\"&|;]+\.m?js)", facade_cmd)
    assert script_match is not None, (
        f"F19 violation: test:facade must invoke a dedicated sharded runner script under scripts/, got: {facade_cmd!r}"
    )
    runner_path = wasm_dir / script_match.group(1)
    assert runner_path.is_file(), f"referenced facade runner missing: {runner_path}"
    runner_text = strip_js_comments(collect_local_js_imports(runner_path, wasm_dir / "scripts"))

    assert "--test-isolation=none" in runner_text, (
        "F19 violation: facade runner must use `--test-isolation=none` batched execution"
    )
    assert re.search(r"""tests[/\\]facade|['"]tests['"]\s*,\s*['"]facade['"]""", runner_text), (
        "F19 violation: facade runner must discover tests from tests/facade"
    )
    assert re.search(r"\b(?:readdir|readdirSync|glob|globSync)\b", runner_text), (
        "F19 violation: facade runner must dynamically discover test files rather than hardcoding a subset"
    )
    assert ".test.mjs" in runner_text, "F19 violation: facade runner must discover *.test.mjs files"
    assert re.search(r"\b(?:spawn|execFile|fork|Promise\.all|Promise\.allSettled|Worker)\b", runner_text), (
        "F19 violation: facade runner must shard facade tests across multiple workers"
    )
    assert re.search(r"\b(?:availableParallelism|cpus)\b", runner_text), (
        "F19 violation: facade runner must default shard count from available CPU parallelism"
    )

    staged = stage_wasm_package_copy(tmp_path / "facade_shards")
    facade_dir = staged / "tests" / "facade"
    trace_log = tmp_path / "facade_trace.jsonl"
    synthetic_names = (
        "t01.test.mjs",
        "t02.test.mjs",
        "t03.test.mjs",
        "t04.test.mjs",
        "t05.test.mjs",
        "t06.test.mjs",
        "golden/g01.test.mjs",
        "golden/g02.test.mjs",
        "golden/g03.test.mjs",
        "golden/sub/g04.test.mjs",
    )
    for rel in synthetic_names:
        dest = facade_dir / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(
            "import { appendFileSync } from 'node:fs';\n"
            "import { performance } from 'node:perf_hooks';\n"
            "import test from 'node:test';\n"
            "import assert from 'node:assert/strict';\n"
            f"test({json.dumps(rel)}, async () => {{\n"
            "  const start = (performance.timeOrigin + performance.now()) / 1000;\n"
            "  await new Promise((resolve) => setTimeout(resolve, 50));\n"
            "  const end = (performance.timeOrigin + performance.now()) / 1000;\n"
            f"  appendFileSync({json.dumps(str(trace_log))}, JSON.stringify({{\n"
            f"    file: {json.dumps(rel)},\n"
            "    pid: process.pid,\n"
            "    execArgv: process.execArgv,\n"
            "    start,\n"
            "    end,\n"
            "  }) + '\\n');\n"
            "  assert.equal(1 + 1, 2);\n"
            "});\n",
            encoding="utf-8",
        )

    env = {k: v for k, v in os.environ.items() if k != "FQ_WASM_FACADE_SHARDS"}
    cpu_count = os.cpu_count() or 1
    if cpu_count < 2:
        env["FQ_WASM_FACADE_SHARDS"] = "2"
    res = run_cmd(["npm", "--prefix", str(staged), "run", "test:facade"], cwd=tmp_path, env=env, timeout=30)
    assert res.returncode == 0, res.stdout + res.stderr

    records = read_jsonl(trace_log)
    executed = [rec["file"] for rec in records]
    assert set(executed) == set(synthetic_names), (
        f"F19 violation: facade runner executed {len(executed)}/{len(synthetic_names)} synthetic tests; "
        f"missing={sorted(set(synthetic_names) - set(executed))}"
    )
    assert len(executed) == len(synthetic_names), (
        f"F19 violation: duplicate facade test executions detected: {executed}"
    )
    assert all("--test-isolation=none" in rec["execArgv"] for rec in records), (
        f"F19 violation: facade shards ran without --test-isolation=none: {[r['execArgv'] for r in records[:2]]}"
    )

    by_pid: dict[int, list[dict[str, Any]]] = {}
    for rec in records:
        by_pid.setdefault(int(rec["pid"]), []).append(rec)
    shard_mode = "default CPU-derived sharding" if cpu_count >= 2 else "FQ_WASM_FACADE_SHARDS=2"
    assert len(by_pid) >= 2, f"F19 violation: expected >= 2 shard processes with {shard_mode}, got {len(by_pid)}"
    assert len(by_pid) < len(synthetic_names), (
        f"F19 violation: facade runner spawned {len(by_pid)} processes for {len(synthetic_names)} files "
        "(expected batched --test-isolation=none shards)"
    )
    shard_intervals = [
        {"start": min(r["start"] for r in grp), "end": max(r["end"] for r in grp)} for grp in by_pid.values()
    ]
    assert intervals_overlap(shard_intervals), (
        f"F19 violation: facade shards executed serially instead of concurrently: {shard_intervals}"
    )


def test_f20_wasm_test_dts_parallel_and_deduped(tmp_path: Path) -> None:
    """Verify test:dts removes tsconfig.es2020.json, runs tsc in parallel, and wasm-test/wasm-test-built overlap."""
    wasm_dir = REPO_ROOT / "finstack-quant-wasm"
    pkg_json = json.loads((wasm_dir / "package.json").read_text(encoding="utf-8"))
    dts_cmd = pkg_json["scripts"]["test:dts"]
    script_match = re.search(r"(?:^|\s)node\s+[^\n]*?(scripts/[^\s'\"&|;]+\.m?js)", dts_cmd)
    if script_match is not None:
        runner_path = wasm_dir / script_match.group(1)
        assert runner_path.is_file(), f"referenced test:dts runner missing: {runner_path}"
        dts_text = strip_js_comments(collect_local_js_imports(runner_path, wasm_dir / "scripts"))
    else:
        dts_text = dts_cmd

    assert "tsconfig.es2020.json" not in dts_text, (
        "F20 violation: strictly redundant tsconfig.es2020.json is still invoked by test:dts"
    )
    required_cfgs = ("tsconfig.libcheck.json", "tsconfig.esnext-disposable.json", "tsconfig.nodenext.json")
    for cfg in required_cfgs:
        assert cfg in dts_text, f"F20 violation: test:dts dropped required config {cfg}"
        assert (wasm_dir / "tests" / "typescript" / cfg).is_file()

    if script_match is not None:
        assert not re.search(r"\b(?:execFileSync|spawnSync|execSync)\b", dts_text), (
            "F20 violation: test:dts runner script invokes synchronous child_process instead of parallel execution"
        )
        assert re.search(r"\bPromise\.(?:all|allSettled)\b", dts_text), (
            "F20 violation: test:dts runner script must run tsc configs concurrently via Promise.all/allSettled"
        )
        assert re.search(r"\b(?:spawn|execFile|Worker)\b", dts_text), (
            "F20 violation: test:dts runner script must spawn tsc workers asynchronously"
        )
    else:
        assert "&&" not in dts_cmd, "F20 violation: test:dts still chains tsc invocations serially with &&"
        assert re.search(r"(?<!&)&(?!&)", dts_cmd), "F20 violation: inline test:dts must run tsc jobs concurrently"
        assert "wait" in dts_cmd, "F20 violation: inline backgrounded test:dts must wait on child exits"

    libcheck = json.loads((wasm_dir / "tests" / "typescript" / "tsconfig.libcheck.json").read_text(encoding="utf-8"))
    assert libcheck["compilerOptions"].get("skipLibCheck") is False
    assert "es2020.ts" in libcheck.get("files", [])
    nodenext = json.loads((wasm_dir / "tests" / "typescript" / "tsconfig.nodenext.json").read_text(encoding="utf-8"))
    assert nodenext["compilerOptions"].get("skipLibCheck") is False
    assert "../../types/generated/index.ts" in nodenext.get("files", [])

    # Behavioral stubbed-tsc overlap proof on the real npm `test:dts` script.
    staged = stage_wasm_package_copy(tmp_path / "dts_par")
    src_nm = wasm_dir / "node_modules"
    dst_nm = staged / "node_modules"
    bin_link = dst_nm / ".bin"
    if bin_link.is_symlink():
        bin_link.unlink()
    bin_link.mkdir(exist_ok=True)
    for entry in (src_nm / ".bin").iterdir():
        if entry.name == "tsc":
            continue
        target = bin_link / entry.name
        if not target.exists():
            target.symlink_to(entry)

    ts_link = dst_nm / "typescript"
    if ts_link.is_symlink():
        ts_link.unlink()
    ts_link.mkdir(exist_ok=True)
    for entry in (src_nm / "typescript").iterdir():
        if entry.name == "bin":
            continue
        target = ts_link / entry.name
        if not target.exists():
            target.symlink_to(entry)
    (ts_link / "bin").mkdir(exist_ok=True)
    tsc_stub = ts_link / "bin" / "tsc"
    tsc_stub.write_text(
        "#!/usr/bin/env node\n"
        "const fs = require('node:fs');\n"
        "const { performance } = require('node:perf_hooks');\n"
        "const start = (performance.timeOrigin + performance.now()) / 1000;\n"
        "setTimeout(() => {\n"
        "  const end = (performance.timeOrigin + performance.now()) / 1000;\n"
        "  fs.appendFileSync(\n"
        "    process.env.FQ_TSC_TRACE,\n"
        "    JSON.stringify({ argv: process.argv.slice(2), start, end }) + '\\n',\n"
        "  );\n"
        "}, 250);\n",
        encoding="utf-8",
    )
    tsc_stub.chmod(0o755)
    (bin_link / "tsc").symlink_to("../typescript/bin/tsc")

    tsc_trace = tmp_path / "tsc_trace.jsonl"
    r_dts = run_cmd(
        ["npm", "--prefix", str(staged), "run", "test:dts"],
        cwd=tmp_path,
        env={**os.environ, "FQ_TSC_TRACE": str(tsc_trace)},
        timeout=30,
    )
    assert r_dts.returncode == 0, r_dts.stdout + r_dts.stderr
    tsc_events = read_jsonl(tsc_trace)
    assert len(tsc_events) == 3, f"F20 violation: expected 3 tsc invocations, got {len(tsc_events)}: {tsc_events}"
    joined_tsc = [" ".join(ev["argv"]) for ev in tsc_events]
    for cfg in required_cfgs:
        assert any(cfg in cmd for cmd in joined_tsc), f"F20 violation: stubbed test:dts missed {cfg}: {joined_tsc}"
    assert not any("tsconfig.es2020.json" in cmd for cmd in joined_tsc)
    assert intervals_overlap(tsc_events), (
        f"F20 violation: test:dts ran tsc configs serially instead of in parallel: {tsc_events}"
    )

    # Behavioral overlap proof for BOTH wasm-test-built and wasm-test via stubbed mise runner.
    delays = {"test:facade": 0.25, "gen-facade-dts.mjs": 0.25, "test:dts": 0.25}
    for task_name in ("wasm-test-built", "wasm-test"):
        rc, events, _out, err = run_mise_task_stubbed(tmp_path / task_name, task_name, delay_tools=delays)
        assert rc == 0, f"{task_name} failed under stubbed mise runner:\n{err}"
        tools = [e for e in events if e["kind"] == "tool"]
        facade_ev = [e for e in tools if "test:facade" in e["joined"]]
        gen_dts_ev = [e for e in tools if "gen-facade-dts.mjs" in e["joined"] and "--check" in e["joined"]]
        test_dts_ev = [e for e in tools if "test:dts" in e["joined"]]
        assert len(facade_ev) == 1, f"{task_name}: expected 1 test:facade call, got {facade_ev}"
        assert len(gen_dts_ev) == 1, f"{task_name}: expected 1 gen-facade-dts --check call, got {gen_dts_ev}"
        assert len(test_dts_ev) == 1, f"{task_name}: expected 1 test:dts call, got {test_dts_ev}"
        assert intervals_overlap([facade_ev[0], gen_dts_ev[0]]), (
            f"F20 violation: `{task_name}` did not overlap test:facade and gen-facade-dts --check"
        )
        assert intervals_overlap([facade_ev[0], test_dts_ev[0]]), (
            f"F20 violation: `{task_name}` did not overlap test:facade and test:dts"
        )


def test_f21_ui_vitest_shared_wasm_module_contract() -> None:
    """Verify UI Vitest worker harness compiles WebAssembly.Module once and passes it via workerData."""
    worker_dir = REPO_ROOT / "finstack-quant-ui" / "tests" / "shared" / "worker"
    harness_code = strip_js_comments(collect_local_js_imports(worker_dir / "harness.mjs", worker_dir))
    node_code = strip_js_comments((worker_dir / "node.mjs").read_text(encoding="utf-8"))

    assert re.search(r"\bnew\s+WebAssembly\.Module\s*\(|\bWebAssembly\.compile\s*\(", harness_code), (
        "F21 violation: tests/shared/worker/harness.mjs must precompile a shared WebAssembly.Module "
        "once per Vitest worker"
    )
    assert "new Worker(" in harness_code
    assert "failMarketSerialization" in harness_code
    assert re.search(
        r"\bnew\s+Worker\s*\([\s\S]*?\bworkerData\s*:\s*\{[^}]*\b(?!wasmPath\b)\w*module\w*\b",
        harness_code,
        re.IGNORECASE,
    ), "F21 violation: harness.mjs must pass the precompiled WebAssembly.Module in Worker workerData"

    assert "readFileSync(workerData.wasmPath)" not in node_code, (
        "F21 violation: node.mjs still reads and recompiles wasmPath per worker instead of using shared WebAssembly.Module"
    )
    assert "readFile(workerData.wasmPath)" not in node_code, (
        "F21 violation: node.mjs still async-reads wasmPath per worker instead of using shared WebAssembly.Module"
    )
    assert not re.search(r"\bmodule_or_path\s*:\s*readFile(?:Sync)?\s*\(", node_code), (
        "F21 violation: node.mjs passes readFileSync/readFile unconditionally to init(module_or_path)"
    )
    assert re.search(r"\bworkerData\.(?!wasmPath\b)\w*module\w*\b", node_code, re.IGNORECASE), (
        "F21 violation: node.mjs must consume the precompiled WebAssembly.Module from workerData"
    )
    node_init_uses_module = bool(
        re.search(
            r"\binit\s*\(\s*\{[^}]*\bworkerData\.(?!wasmPath\b)\w*module\w*\b",
            node_code,
            re.IGNORECASE,
        )
        or re.search(
            r"\binit\s*\(\s*workerData\.(?!wasmPath\b)\w*module\w*\b",
            node_code,
            re.IGNORECASE,
        )
        or re.search(
            r"\bconst\s+(\w+)\s*=\s*workerData\.(?!wasmPath\b)\w*module\w*\b[\s\S]*?\binit\s*\(\s*(?:\{[^}]*)?\b\1\b",
            node_code,
            re.IGNORECASE,
        )
    )
    assert node_init_uses_module, (
        "F21 violation: node.mjs init() must initialize WASM from the shared workerData WebAssembly.Module"
    )

    ui_root = REPO_ROOT / "finstack-quant-ui"
    harness_probe = f"""
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';

const EMPTY_WASM = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
const OrigModule = WebAssembly.Module;
const origCompile = WebAssembly.compile.bind(WebAssembly);
let compileCount = 0;
WebAssembly.Module = new Proxy(OrigModule, {{
  construct(target, args, newTarget) {{
    compileCount += 1;
    return Reflect.construct(target, args, newTarget);
  }},
}});
WebAssembly.compile = async (...args) => {{
  compileCount += 1;
  return origCompile(...args);
}};

globalThis.__EMPTY_WASM = EMPTY_WASM;
globalThis.__fsReads = 0;
globalThis.__workers = [];
globalThis.__releaseSym = Symbol('releaseProxy');

class FakeWorker {{
  constructor(script, opts) {{
    this.script = script;
    this.opts = opts;
    globalThis.__workers.push(opts?.workerData ?? null);
  }}
  once() {{}}
  async terminate() {{ return 0; }}
}}
globalThis.__FakeWorker = FakeWorker;

registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if (specifier === 'node:fs' || specifier === 'fs') return {{ url: 'mock:fs', shortCircuit: true }};
    if (specifier === 'node:fs/promises' || specifier === 'fs/promises') {{
      return {{ url: 'mock:fsp', shortCircuit: true }};
    }}
    if (specifier === 'node:worker_threads' || specifier === 'worker_threads') {{
      return {{ url: 'mock:wt', shortCircuit: true }};
    }}
    if (specifier === 'vitest') return {{ url: 'mock:vitest', shortCircuit: true }};
    if (specifier === 'comlink') return {{ url: 'mock:comlink', shortCircuit: true }};
    if (specifier === 'comlink/dist/esm/node-adapter.mjs') return {{ url: 'mock:adapter', shortCircuit: true }};
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:fs') {{
      return {{
        format: 'module',
        source: 'export const readFileSync = () => {{ globalThis.__fsReads += 1; return globalThis.__EMPTY_WASM; }}; export default {{ readFileSync }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:fsp') {{
      return {{
        format: 'module',
        source: 'export const readFile = async () => {{ globalThis.__fsReads += 1; return globalThis.__EMPTY_WASM; }}; export default {{ readFile }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:wt') {{
      return {{ format: 'module', source: 'export const Worker = globalThis.__FakeWorker;', shortCircuit: true }};
    }}
    if (url === 'mock:vitest') {{
      return {{
        format: 'module',
        source: 'export const inject = (k) => (k === "workerBundle" ? "/fake/worker.mjs" : undefined);',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:comlink') {{
      return {{
        format: 'module',
        source: 'export const releaseProxy = globalThis.__releaseSym; export const wrap = () => ({{ initialize: async () => ({{ ok: true }}), [releaseProxy]() {{}} }});',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:adapter') {{
      return {{ format: 'module', source: 'export default (w) => w;', shortCircuit: true }};
    }}
    return nextLoad(url, context);
  }},
}});

const {{ startWorker }} = await import(pathToFileURL({json.dumps(str(worker_dir / "harness.mjs"))}).href);
const w1 = await startWorker();
const w2 = await startWorker();
await w1.close();
await w2.close();

const m1 = globalThis.__workers[0]?.wasmModule;
const m2 = globalThis.__workers[1]?.wasmModule;
console.log(JSON.stringify({{
  workerCount: globalThis.__workers.length,
  compileCount,
  fsReads: globalThis.__fsReads,
  firstIsWasmModule: m1 instanceof OrigModule,
  secondIsWasmModule: m2 instanceof OrigModule,
  sameInstance: m1 !== undefined && m1 === m2,
}}));
"""
    r_harness = run_cmd(["node", "--input-type=module", "-e", harness_probe], cwd=ui_root, timeout=30)
    assert r_harness.returncode == 0, r_harness.stdout + r_harness.stderr
    harness_res = json.loads(r_harness.stdout)
    assert harness_res["workerCount"] == 2, f"F21 violation: expected 2 workers started, got {harness_res}"
    assert harness_res["firstIsWasmModule"], (
        f"F21 violation: harness.mjs worker 1 did not receive a WebAssembly.Module: {harness_res}"
    )
    assert harness_res["secondIsWasmModule"], (
        f"F21 violation: harness.mjs worker 2 did not receive a WebAssembly.Module: {harness_res}"
    )
    assert harness_res["sameInstance"], (
        f"F21 violation: harness.mjs did not share the same WebAssembly.Module instance across workers: {harness_res}"
    )
    assert harness_res["compileCount"] == 1, (
        f"F21 violation: harness.mjs compiled WebAssembly.Module {harness_res['compileCount']} times "
        f"across 2 startWorker() calls (expected 1): {harness_res}"
    )
    assert harness_res["fsReads"] == 1, (
        f"F21 violation: harness.mjs read WASM bytes {harness_res['fsReads']} times "
        f"across 2 startWorker() calls (expected 1): {harness_res}"
    )

    node_probe = f"""
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';

const EMPTY_WASM = new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
const sharedMod = new WebAssembly.Module(EMPTY_WASM);
const fakeFacadePath = '/fake/finstack-facade.mjs';
const fakeFacadeUrl = pathToFileURL(fakeFacadePath).href;

globalThis.__EMPTY_WASM = EMPTY_WASM;
globalThis.__fsReads = 0;
globalThis.__initCalls = [];
globalThis.__exposed = null;
globalThis.__workerData = {{
  fail: false,
  failMarketSerialization: false,
  facadePath: fakeFacadePath,
  wasmPath: '/fake/finstack_quant_wasm_bg.wasm',
  wasmModule: sharedMod,
}};

registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if (specifier === 'node:fs' || specifier === 'fs') return {{ url: 'mock:fs', shortCircuit: true }};
    if (specifier === 'node:fs/promises' || specifier === 'fs/promises') {{
      return {{ url: 'mock:fsp', shortCircuit: true }};
    }}
    if (specifier === 'node:worker_threads' || specifier === 'worker_threads') {{
      return {{ url: 'mock:wt', shortCircuit: true }};
    }}
    if (specifier === 'comlink') return {{ url: 'mock:comlink', shortCircuit: true }};
    if (specifier === 'comlink/dist/esm/node-adapter.mjs') return {{ url: 'mock:adapter', shortCircuit: true }};
    if (specifier === '@/workers/finstack-service') return {{ url: 'mock:service', shortCircuit: true }};
    if (specifier === fakeFacadeUrl) return {{ url: 'mock:facade', shortCircuit: true }};
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:fs') {{
      return {{
        format: 'module',
        source: 'export const readFileSync = () => {{ globalThis.__fsReads += 1; return globalThis.__EMPTY_WASM; }}; export default {{ readFileSync }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:fsp') {{
      return {{
        format: 'module',
        source: 'export const readFile = async () => {{ globalThis.__fsReads += 1; return globalThis.__EMPTY_WASM; }}; export default {{ readFile }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:wt') {{
      return {{
        format: 'module',
        source: 'export const parentPort = {{}}; export const workerData = globalThis.__workerData;',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:comlink') {{
      return {{
        format: 'module',
        source: 'export const expose = (api) => {{ globalThis.__exposed = api; }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:adapter') {{
      return {{ format: 'module', source: 'export default (p) => p;', shortCircuit: true }};
    }}
    if (url === 'mock:service') {{
      return {{
        format: 'module',
        source: 'export const createService = (deps) => ({{ initialize: deps.initialize }});',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:facade') {{
      return {{
        format: 'module',
        source: `
class DummyBase {{
  get scale() {{ return null; }}
}}
function makeNs() {{
  return new Proxy(DummyBase, {{
    get(target, prop, receiver) {{
      if (prop in target) return Reflect.get(target, prop, receiver);
      if (typeof prop === 'symbol') return undefined;
      return makeNs();
    }},
  }});
}}
export default async function init(arg) {{
  globalThis.__initCalls.push(arg);
}}
export const core = makeNs();
export const analytics = makeNs();
export const covenants = makeNs();
export const portfolio = makeNs();
export const margin = makeNs();
export const models = makeNs();
export const valuations = makeNs();
`,
        shortCircuit: true,
      }};
    }}
    return nextLoad(url, context);
  }},
}});

await import(pathToFileURL({json.dumps(str(worker_dir / "node.mjs"))}).href);
await globalThis.__exposed.initialize();
const firstArg = globalThis.__initCalls[0];
const passed = firstArg && typeof firstArg === 'object' && 'module_or_path' in firstArg
  ? firstArg.module_or_path
  : firstArg;
console.log(JSON.stringify({{
  fsReads: globalThis.__fsReads,
  initCallCount: globalThis.__initCalls.length,
  passedSharedModule: passed === sharedMod,
}}));
"""
    r_node = run_cmd(["node", "--input-type=module", "-e", node_probe], cwd=ui_root, timeout=30)
    assert r_node.returncode == 0, r_node.stdout + r_node.stderr
    node_res = json.loads(r_node.stdout)
    assert node_res["initCallCount"] == 1, f"F21 violation: node.mjs did not invoke init() once: {node_res}"
    assert node_res["fsReads"] == 0, (
        f"F21 violation: node.mjs read WASM bytes from disk ({node_res['fsReads']} reads) "
        f"despite receiving workerData.wasmModule: {node_res}"
    )
    assert node_res["passedSharedModule"], (
        f"F21 violation: node.mjs init() did not receive workerData.wasmModule as module_or_path: {node_res}"
    )


def test_f22_ui_run_fixtures_check_mode_pool_and_dag() -> None:
    """Verify run-fixtures.mjs keeps all 41 scripts, bypasses DAG in --check, and uses a persistent worker pool."""
    ui_scripts = REPO_ROOT / "finstack-quant-ui" / "scripts"
    runner_path = ui_scripts / "run-fixtures.mjs"
    runner_src = runner_path.read_text(encoding="utf-8")
    runner_code = strip_js_comments(runner_src)
    all_text = strip_js_comments(collect_local_js_imports(runner_path, ui_scripts))

    # Verify all 40 tests/**/generate.mjs + scripts/gen-gallery.mjs remain registered in executable code
    # (excluding comments and the checkPriority ordering hint list).
    reg_code = re.sub(r"\bconst\s+checkPriority\s*=\s*\[[^\]]*\]\s*;?", "", runner_code)
    on_disk = sorted(
        p.relative_to(REPO_ROOT / "finstack-quant-ui").as_posix()
        for p in (REPO_ROOT / "finstack-quant-ui" / "tests").rglob("generate.mjs")
    )
    assert len(on_disk) >= 40
    for rel in on_disk:
        assert rel in reg_code, f"F22 violation: fixture generator missing from run-fixtures.mjs: {rel}"
    assert "scripts/gen-gallery.mjs" in reg_code, (
        "F22 violation: scripts/gen-gallery.mjs missing from run-fixtures.mjs generator registry"
    )

    assert "worker_threads" in all_text, (
        "F22 violation: run-fixtures.mjs must use a persistent worker_threads pool instead of 41 node spawns"
    )
    assert "Worker" in all_text, "F22 violation: run-fixtures.mjs must instantiate worker_threads Worker instances"
    assert "checking" in runner_code or "--check" in runner_code
    dag_bypass = bool(
        re.search(r"\b\w*check\w*\b\s*\?\s*\[\s*\]", runner_code, re.IGNORECASE)
        or re.search(
            r"(?:!\s*\b\w*check\w*\b\s*&&|\b\w*check\w*\b\s*\|\|)[^\n;]*\.every\s*\(",
            runner_code,
            re.IGNORECASE,
        )
        or re.search(
            r"if\s*\(\s*!\s*\b\w*check\w*\b\s*\)\s*\{[^}]*\.every\s*\(",
            runner_code,
            re.IGNORECASE | re.DOTALL,
        )
        or re.search(
            r"if\s*\(\s*\b\w*check\w*\b\s*\)\s*\{[^}]*(?:Promise\.all|generators\.keys\(\)|\[\s*\])",
            runner_code,
            re.IGNORECASE | re.DOTALL,
        )
    )
    assert dag_bypass, "F22 violation: run-fixtures.mjs --check mode must bypass write-order DAG dependencies"
    assert re.search(r"\b(?:availableParallelism|cpus)\b", all_text), (
        "F22 violation: run-fixtures.mjs must derive default worker slots from available CPU parallelism"
    )
    assert not re.search(r"\b(?:const|let|var)\s+(?:slots|defaultSlots)\s*=\s*1\s*;", runner_code), (
        "F22 violation: run-fixtures.mjs hardcodes serial slots/defaultSlots = 1"
    )

    ui_root = REPO_ROOT / "finstack-quant-ui"
    fixtures_probe = f"""
import {{ EventEmitter }} from 'node:events';
import {{ realpathSync }} from 'node:fs';
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';

globalThis.__workersCreated = 0;
globalThis.__dispatched = [];
globalThis.__finished = 0;
globalThis.__galleryFinishedAtDispatch = null;

class FakeWorker extends EventEmitter {{
  constructor(script, opts) {{
    super();
    globalThis.__workersCreated += 1;
    this.opts = opts;
  }}
  postMessage(msg) {{
    globalThis.__dispatched.push(msg.script);
    if (msg.script === 'scripts/gen-gallery.mjs') {{
      globalThis.__galleryFinishedAtDispatch = globalThis.__finished;
    }}
    setImmediate(() => {{
      globalThis.__finished += 1;
      this.emit('message', {{ script: msg.script, ok: true, output: '', reason: 'exit 0' }});
    }});
  }}
  async terminate() {{ return 0; }}
}}
globalThis.__FakeWorker = FakeWorker;

const runnerRawPath = {json.dumps(str(runner_path))};
const runnerUrl = pathToFileURL(runnerRawPath).href;
const runnerRealUrl = pathToFileURL(realpathSync(runnerRawPath)).href;
const isRunner = (parentURL) => parentURL === runnerUrl || parentURL === runnerRealUrl;
const origOut = process.stdout.write.bind(process.stdout);
process.stdout.write = () => true;
process.argv = [process.execPath, runnerRawPath, '--check'];

registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if ((specifier === 'node:os' || specifier === 'os') && isRunner(context.parentURL)) {{
      return {{ url: 'mock:os', shortCircuit: true }};
    }}
    if (
      (specifier === 'node:worker_threads' || specifier === 'worker_threads')
      && isRunner(context.parentURL)
    ) {{
      return {{ url: 'mock:wt', shortCircuit: true }};
    }}
    if (specifier.endsWith('require-wasm.mjs')) {{
      return {{ url: 'mock:require-wasm', shortCircuit: true }};
    }}
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:os') {{
      return {{
        format: 'module',
        source: 'export const availableParallelism = () => 4; export const cpus = () => Array.from({{ length: 4 }}, () => ({{}}));',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:wt') {{
      return {{
        format: 'module',
        source: 'export const isMainThread = true; export const parentPort = null; export const workerData = null; export const Worker = globalThis.__FakeWorker;',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:require-wasm') {{
      return {{ format: 'module', source: 'export const requireWasm = () => {{}};', shortCircuit: true }};
    }}
    return nextLoad(url, context);
  }},
}});

await import(runnerUrl);
process.stdout.write = origOut;
console.log(JSON.stringify({{
  workersCreated: globalThis.__workersCreated,
  dispatched: globalThis.__dispatched,
  galleryFinishedAtDispatch: globalThis.__galleryFinishedAtDispatch,
}}));
"""
    fixtures_env = {k: v for k, v in os.environ.items() if k not in {"FQ_UI_FIXTURE_WORKERS", "CI"}}
    r_fix = run_cmd(["node", "--input-type=module", "-e", fixtures_probe], cwd=ui_root, env=fixtures_env, timeout=30)
    assert r_fix.returncode == 0, r_fix.stdout + r_fix.stderr
    fix_res = json.loads(r_fix.stdout)
    expected_scripts = {*on_disk, "scripts/gen-gallery.mjs"}
    assert fix_res["workersCreated"] >= 2, (
        f"F22 violation: run-fixtures.mjs created only {fix_res['workersCreated']} worker(s) on 4-vCPU host"
    )
    assert fix_res["workersCreated"] < len(expected_scripts), (
        f"F22 violation: run-fixtures.mjs created {fix_res['workersCreated']} workers for "
        f"{len(expected_scripts)} scripts instead of reusing a persistent worker pool"
    )
    assert set(fix_res["dispatched"]) == expected_scripts, (
        f"F22 violation: run-fixtures.mjs --check missed scripts: "
        f"{sorted(expected_scripts - set(fix_res['dispatched']))}"
    )
    assert len(fix_res["dispatched"]) == len(expected_scripts), (
        f"F22 violation: run-fixtures.mjs --check ran duplicate scripts "
        f"({len(fix_res['dispatched'])} != {len(expected_scripts)})"
    )
    assert fix_res["galleryFinishedAtDispatch"] is not None, (
        "F22 violation: run-fixtures.mjs --check did not dispatch scripts/gen-gallery.mjs"
    )
    assert fix_res["galleryFinishedAtDispatch"] < len(on_disk), (
        f"F22 violation: run-fixtures.mjs --check waited for {fix_res['galleryFinishedAtDispatch']} upstream "
        "generators before dispatching gen-gallery.mjs instead of bypassing the DAG"
    )


def test_f23_ui_tsconfig_gen_and_worker_budget_contract(tmp_path: Path) -> None:
    """Verify UI tsconfig incremental build, gen.mjs dedup, shared ts.Program, Prettier cache, and worker budgeting."""
    ui_root = REPO_ROOT / "finstack-quant-ui"
    tsconfig = json.loads((ui_root / "tsconfig.json").read_text(encoding="utf-8"))
    opts = tsconfig["compilerOptions"]
    assert opts.get("incremental") is True, "F23 violation: finstack-quant-ui/tsconfig.json must set incremental: true"
    build_info = opts.get("tsBuildInfoFile")
    assert isinstance(build_info, str), "F23 violation: finstack-quant-ui/tsconfig.json must specify tsBuildInfoFile"
    assert build_info, "F23 violation: finstack-quant-ui/tsconfig.json tsBuildInfoFile must be non-empty"
    assert git_check_ignore(f"finstack-quant-ui/{build_info.lstrip('./')}"), (
        f"F23 violation: tsBuildInfoFile `{build_info}` is not gitignored"
    )

    gen_src = (ui_root / "scripts" / "gen.mjs").read_text(encoding="utf-8")
    gen_code = strip_js_comments(gen_src)
    rc_calls = re.findall(r"(?<!function\s)\breadContracts\s*\(", gen_code)
    cli_match = re.search(r"if\s*\(\s*process\.argv\[1\]", gen_code)
    cli_block = gen_code[cli_match.start() :] if cli_match else ""
    gen_sig = re.search(r"export\s+async\s+function\s+generate\s*\(([^)]*)\)", gen_code)
    gen_accepts_contracts = bool(gen_sig and "contracts" in gen_sig.group(1))
    shared_in_cli = (
        gen_accepts_contracts
        and len(re.findall(r"\breadContracts\s*\(", cli_block)) == 1
        and bool(re.search(r"\bgenerate\s*\([^)]*contracts", cli_block))
        and bool(re.search(r"\bgenerateProvenance\s*\([^)]*contracts", cli_block))
    )
    assert len(rc_calls) == 1 or shared_in_cli, (
        f"F23 violation: gen.mjs calls readContracts() {len(rc_calls)} times without sharing a single "
        "readContracts() result between generate() and generateProvenance()"
    )
    assert "worker_threads" in gen_code, (
        "F23 violation: gen.mjs must import node:worker_threads for parallel per-root schema compilation"
    )
    assert re.search(r"\bnew\s+Worker\s*\(", gen_code), (
        "F23 violation: gen.mjs must instantiate worker_threads Worker instances for parallel schema compilation"
    )
    assert re.search(r"\b(?:availableParallelism|cpus)\b", gen_code), (
        "F23 violation: gen.mjs must derive defaultWorkers from available CPU parallelism"
    )
    assert not re.search(r"\b(?:const|let|var)\s+(?:workerCount|defaultWorkers)\s*=\s*1\s*;", gen_code), (
        "F23 violation: gen.mjs hardcodes workerCount/defaultWorkers = 1, disabling worker_threads parallelism"
    )

    empty_repo = tmp_path / "f23_gen_repo"
    empty_repo.mkdir()
    gen_probe = f"""
import {{ EventEmitter }} from 'node:events';
import {{ realpathSync }} from 'node:fs';
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';

globalThis.__workersCreated = 0;
globalThis.__dispatchedJobs = [];

class FakeWorker extends EventEmitter {{
  constructor(script, opts) {{
    super();
    globalThis.__workersCreated += 1;
    this.opts = opts;
  }}
  postMessage(job) {{
    globalThis.__dispatchedJobs.push(job);
    queueMicrotask(() => {{
      const result = job.kind === 'shared'
        ? {{ kind: 'shared', file: ['types/shared.ts', '// mock'] }}
        : {{
            kind: 'root',
            order: job.order,
            fileEntries: [
              [`schemas/${{job.name}}.json`, '{{}}'],
              [`meta/${{job.name}}.ts`, 'export default [];'],
              [`types/${{job.name}}.ts`, 'export type T = unknown;'],
            ],
            catalogueEntry: null,
            catalogueMetadataEntry: null,
          }};
      this.emit('message', {{ ok: true, result }});
    }});
  }}
  async terminate() {{ return 0; }}
}}
globalThis.__FakeWorker = FakeWorker;

const genRawPath = {json.dumps(str(ui_root / "scripts" / "gen.mjs"))};
const genUrl = pathToFileURL(genRawPath).href;
const genRealUrl = pathToFileURL(realpathSync(genRawPath)).href;
const isGen = (parentURL) => parentURL === genUrl || parentURL === genRealUrl;

registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if ((specifier === 'node:os' || specifier === 'os') && isGen(context.parentURL)) {{
      return {{ url: 'mock:os', shortCircuit: true }};
    }}
    if (
      (specifier === 'node:worker_threads' || specifier === 'worker_threads')
      && isGen(context.parentURL)
    ) {{
      return {{ url: 'mock:wt', shortCircuit: true }};
    }}
    if (specifier === 'json-schema-to-typescript') return {{ url: 'mock:jstt', shortCircuit: true }};
    if (specifier === 'zod') return {{ url: 'mock:zod', shortCircuit: true }};
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:os') {{
      return {{
        format: 'module',
        source: 'export const availableParallelism = () => 4; export const cpus = () => Array.from({{ length: 4 }}, () => ({{}}));',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:wt') {{
      return {{
        format: 'module',
        source: 'export const isMainThread = true; export const parentPort = null; export const workerData = null; export const Worker = globalThis.__FakeWorker;',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:jstt') {{
      return {{
        format: 'module',
        source: 'export const compile = async () => "export type T = unknown;";',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:zod') {{
      return {{
        format: 'module',
        source: 'export const z = {{ fromJSONSchema: () => ({{ safeParse: () => ({{ success: true }}) }}) }};',
        shortCircuit: true,
      }};
    }}
    return nextLoad(url, context);
  }},
}});

const {{ generate }} = await import(genUrl);
const contracts = new Map([
  ...['oas_config', 'dcf_options', 'csa_spec'].map((n) => [
    `https://finstack.dev/schemas/${{n}}.schema.json`,
    {{
      $id: `https://finstack.dev/schemas/${{n}}.schema.json`,
      title: n,
      source: `finstack-quant/valuations/schemas/${{n}}.schema.json`,
      schema: {{ $id: `https://finstack.dev/schemas/${{n}}.schema.json`, type: 'object', properties: {{}} }},
    }},
  ]),
  ...['decimal', 'day_count', 'business_day_convention', 'tenor', 'bond_quote_input'].map((n) => [
    `https://finstack.dev/schemas/common/1/${{n}}.schema.json`,
    {{
      $id: `https://finstack.dev/schemas/common/1/${{n}}.schema.json`,
      title: n,
      source: `finstack-quant/core/schemas/common/1/${{n}}.schema.json`,
      schema: {{ $id: `https://finstack.dev/schemas/common/1/${{n}}.schema.json`, type: 'string' }},
    }},
  ]),
]);
await generate({json.dumps(str(empty_repo))}, contracts);
console.log(JSON.stringify({{
  workersCreated: globalThis.__workersCreated,
  dispatched: globalThis.__dispatchedJobs.length,
}}));
"""
    gen_env = {k: v for k, v in os.environ.items() if k != "FQ_UI_GEN_WORKERS"}
    r_gen = run_cmd(["node", "--input-type=module", "-e", gen_probe], cwd=ui_root, env=gen_env, timeout=30)
    assert r_gen.returncode == 0, r_gen.stdout + r_gen.stderr
    gen_res = json.loads(r_gen.stdout)
    assert gen_res["workersCreated"] >= 2, (
        f"F23 violation: gen.mjs generate() instantiated {gen_res['workersCreated']} Worker(s) on a 4-vCPU host "
        "(expected >= 2 parallel workers)"
    )
    assert gen_res["dispatched"] == 3, f"F23 violation: gen.mjs worker pool dispatched {gen_res['dispatched']}/3 jobs"

    check_code = strip_js_comments((ui_root / "scripts" / "check.mjs").read_text(encoding="utf-8"))
    prettier_match = re.search(r"""\bbin\s*\(\s*['"]prettier['"]([^)]*)\)""", check_code)
    assert prettier_match is not None, "F23 violation: check.mjs must invoke Prettier via bin('prettier', ...)"
    prettier_args = re.findall(r"""['"]([^'"]*)['"]""", prettier_match.group(1))
    assert "--cache" in prettier_args, "F23 violation: check.mjs must pass standalone --cache flag to Prettier"
    if "--cache-location" in prettier_args:
        loc_idx = prettier_args.index("--cache-location")
        assert loc_idx + 1 < len(prettier_args), (
            "F23 violation: check.mjs Prettier --cache-location is missing its path argument"
        )
        assert prettier_args[loc_idx + 1], "F23 violation: check.mjs Prettier --cache-location path argument is empty"
        prettier_cache_loc = prettier_args[loc_idx + 1]
    else:
        loc_eq = next((arg.split("=", 1)[1] for arg in prettier_args if arg.startswith("--cache-location=")), "")
        assert loc_eq, "F23 violation: check.mjs must pass explicit --cache-location to Prettier"
        prettier_cache_loc = loc_eq
    assert git_check_ignore(f"finstack-quant-ui/{prettier_cache_loc.removeprefix('./')}"), (
        f"F23 violation: check.mjs Prettier cache location `{prettier_cache_loc}` is not gitignored"
    )
    has_content_strategy = "--cache-strategy=content" in prettier_args or (
        "--cache-strategy" in prettier_args
        and prettier_args.index("--cache-strategy") + 1 < len(prettier_args)
        and prettier_args[prettier_args.index("--cache-strategy") + 1] == "content"
    )
    assert has_content_strategy, (
        f"F23 violation: check.mjs Prettier must pass --cache-strategy content, got {prettier_args}"
    )

    spawns_compose_separately = bool(re.search(r"""node\s*\([^)]*check-worker-compose\.mjs""", check_code))
    spawns_coverage_separately = bool(re.search(r"""node\s*\([^)]*coverage\.mjs""", check_code))
    assert not (spawns_compose_separately and spawns_coverage_separately), (
        "F23 violation: check.mjs still spawns check-worker-compose.mjs and coverage.mjs as two separate "
        "Node processes instead of sharing one ts.createProgram"
    )
    check_mjs = ui_root / "scripts" / "check.mjs"
    referenced_scripts = [
        ui_root / rel
        for rel in re.findall(r"""['"](scripts/[^'"]+\.mjs)['"]""", check_code)
        if (ui_root / rel).is_file()
    ]
    static_entry_scripts = [check_mjs, *referenced_scripts]
    combined_static = "\n".join(
        strip_js_comments(collect_local_js_imports(p, ui_root / "scripts")) for p in static_entry_scripts
    )
    assert "checkWorkerCompose" in combined_static or "finstack-compose" in combined_static, (
        "F23 violation: worker-compose check is no longer wired into check.mjs"
    )
    assert "checkLedger" in combined_static or "facade-coverage.json" in combined_static, (
        "F23 violation: facade-coverage check is no longer wired into check.mjs"
    )
    compose_code = strip_js_comments((ui_root / "scripts" / "check-worker-compose.mjs").read_text(encoding="utf-8"))
    assert "checkerFor(" not in compose_code, (
        "F23 violation: check-worker-compose.mjs reverted to per-file checkerFor() ts.createProgram"
    )
    assert re.search(r"\bcheckWorkerCompose\s*\([^)]*program\b", compose_code), (
        "F23 violation: check-worker-compose.mjs checkWorkerCompose() must accept a shared ts.Program parameter"
    )
    assert re.search(r"\bscanSourceFile\s*\(", compose_code), (
        "F23 violation: check-worker-compose.mjs must reuse parsed source files via scanSourceFile()"
    )
    check_worker_path = ui_root / "scripts" / "check-worker.mjs"
    assert check_worker_path.is_file(), "F23 violation: check-worker.mjs missing"
    check_worker_code = strip_js_comments(check_worker_path.read_text(encoding="utf-8"))
    assert len(re.findall(r"\bcreateWorkerProgram\s*\(", check_worker_code)) == 1, (
        "F23 violation: check-worker.mjs must create exactly one shared ts.Program via createWorkerProgram()"
    )
    assert re.search(r"\bcheckWorkerCompose\s*\([^)]*program\b", check_worker_code), (
        "F23 violation: check-worker.mjs must pass the shared program into checkWorkerCompose()"
    )
    assert re.search(r"\bcheckCoverage\s*\([^)]*program\b", check_worker_code), (
        "F23 violation: check-worker.mjs must pass the shared program into checkCoverage()"
    )
    wasm_pkg_dts = REPO_ROOT / "finstack-quant-wasm" / "pkg" / "finstack_quant_wasm.d.ts"
    assert wasm_pkg_dts.is_file(), (
        "M2/M6 build prerequisite missing: finstack-quant-wasm/pkg/finstack_quant_wasm.d.ts not found; "
        "run `mise run wasm-build` first"
    )
    worker_program_probe = f"""
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';

globalThis.__tsCreateProgramCalls = 0;
let realTsUrl = null;
const origOut = process.stdout.write.bind(process.stdout);
process.stdout.write = () => true;

registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if (specifier === 'typescript' && !context.parentURL?.startsWith('mock:')) {{
      realTsUrl = nextResolve(specifier, context).url;
      return {{ url: 'mock:typescript-wrapped', shortCircuit: true }};
    }}
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:typescript-wrapped') {{
      return {{
        format: 'module',
        source: `
import realTs from ${{JSON.stringify(realTsUrl)}};
const wrapped = new Proxy(realTs, {{
  get(target, prop, receiver) {{
    if (prop === 'createProgram') {{
      return function createProgram(...args) {{
        globalThis.__tsCreateProgramCalls += 1;
        return target.createProgram.apply(target, args);
      }};
    }}
    return Reflect.get(target, prop, receiver);
  }},
}});
export const createProgram = wrapped.createProgram;
export default wrapped;
`,
        shortCircuit: true,
      }};
    }}
    return nextLoad(url, context);
  }},
}});

await import(pathToFileURL({json.dumps(str(check_worker_path))}).href);
process.stdout.write = origOut;
console.log(JSON.stringify({{ createProgramCalls: globalThis.__tsCreateProgramCalls }}));
"""
    r_worker = run_cmd(["node", "--input-type=module", "-e", worker_program_probe], cwd=ui_root, timeout=60)
    assert r_worker.returncode == 0, r_worker.stdout + r_worker.stderr
    worker_res = json.loads(r_worker.stdout)
    assert worker_res["createProgramCalls"] == 1, (
        f"F23 violation: check-worker.mjs called ts.createProgram {worker_res['createProgramCalls']} times "
        "(expected exactly 1 shared ts.Program across checkWorkerCompose and checkCoverage)"
    )
    assert re.search(r"\bprocess\.env\.CI\b|\bavailableParallelism\b|\bos\.cpus\b", check_code), (
        "F23 violation: check.mjs lacks CI/CPU-aware concurrency budgeting across static, fixtures, typecheck, and vitest"
    )

    vitest_probe = f"""
import {{ registerHooks }} from 'node:module';
import {{ pathToFileURL }} from 'node:url';
registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if (specifier === 'node:os' || specifier === 'os') return {{ url: 'mock:os', shortCircuit: true }};
    if (specifier === 'vitest/config') return {{ url: 'mock:vitest-config', shortCircuit: true }};
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:os') {{
      return {{
        format: 'module',
        source: 'export const availableParallelism = () => globalThis.__CPUS__; export const cpus = () => Array.from({{ length: globalThis.__CPUS__ }}, () => ({{}})); export default {{ availableParallelism, cpus }};',
        shortCircuit: true,
      }};
    }}
    if (url === 'mock:vitest-config') {{
      return {{
        format: 'module',
        source: 'export const defineConfig = (c) => c; export const configDefaults = {{ exclude: [] }};',
        shortCircuit: true,
      }};
    }}
    return nextLoad(url, context);
  }},
}});
const cfgUrl = pathToFileURL({json.dumps(str(ui_root / "vitest.config.mts"))}).href;
const results = [];
for (const [ci, cpus] of [[null, 2], ['true', 2], ['true', 16], [null, 16]]) {{
  globalThis.__CPUS__ = cpus;
  if (ci === null) delete process.env.CI;
  else process.env.CI = ci;
  const mod = await import(`${{cfgUrl}}?case=${{ci}}_${{cpus}}`);
  results.push({{ ci, cpus, maxWorkers: mod.default.test.maxWorkers }});
}}
console.log(JSON.stringify(results));
"""
    r_vitest = run_cmd(["node", "--input-type=module", "-e", vitest_probe], cwd=ui_root, timeout=30)
    assert r_vitest.returncode == 0, r_vitest.stdout + r_vitest.stderr
    cases = {(c["ci"], c["cpus"]): c["maxWorkers"] for c in json.loads(r_vitest.stdout)}
    for key in ((None, 2), ("true", 2)):
        mw = cases[key]
        assert isinstance(mw, int), f"expected integer maxWorkers for {key}, got {mw!r}"
        assert 1 <= mw <= 2, (
            f"F23 violation: vitest.config.mts oversubscribes 2-vCPU host for CI={key[0]}: maxWorkers={mw}"
        )
    ci_16 = cases[("true", 16)]
    assert isinstance(ci_16, int), f"expected integer maxWorkers for CI=true,16, got {ci_16!r}"
    assert 1 <= ci_16 <= 4, f"F23 violation: vitest.config.mts CI cap exceeded on 16-vCPU host: maxWorkers={ci_16}"
    local_16 = cases[(None, 16)]
    assert isinstance(local_16, int), f"expected integer maxWorkers for CI=None,16, got {local_16!r}"
    assert 2 <= local_16 <= 16, f"F23 violation: vitest.config.mts local 16-vCPU maxWorkers out of bounds: {local_16}"


# ---------------------------------------------------------------------------
# F24-F27: Python Tests, Notebooks & Docs-Site
# ---------------------------------------------------------------------------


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


def _has_non_docstring_str_literal(path: Path, needle: str) -> bool:
    """Return True if a Python file contains a non-docstring string literal containing `needle`."""
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    docstring_ids: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)) and node.body:
            first = node.body[0]
            if (
                isinstance(first, ast.Expr)
                and isinstance(first.value, ast.Constant)
                and isinstance(first.value.value, str)
            ):
                docstring_ids.add(id(first.value))
    return any(
        isinstance(node, ast.Constant)
        and isinstance(node.value, str)
        and id(node) not in docstring_ids
        and needle in node.value
        for node in ast.walk(tree)
    )


def test_f24_python_stub_cache_wire_exclusion_and_per_module_collection(monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify _wire exclusion, shared stub-AST cache across 4 test files, and per-module parametrization."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import run_python_stub_doctests as doctests

    doctest_paths = list(doctests.api_paths())
    assert len(doctest_paths) > 100
    assert not any("_wire" in p.parts for p in doctest_paths), (
        "F24 violation: run_python_stub_doctests.api_paths() must exclude _wire/"
    )

    tests_root = REPO_ROOT / "finstack-quant-py" / "tests"
    test_files = [
        tests_root / "test_runtime_docs.py",
        tests_root / "parity" / "test_keyword_calls.py",
        tests_root / "test_wire_types.py",
        tests_root / "test_literal_vocabularies.py",
    ]
    shared_helpers = set.intersection(*(local_helper_imports(p, tests_root) for p in test_files))
    assert shared_helpers, (
        "F24 violation: the 4 stub-reading test files do not import a shared local stub-AST helper module"
    )
    helper_texts = {p: p.read_text(encoding="utf-8") for p in shared_helpers}
    has_cached_ast = any(
        "ast.parse" in txt and bool(re.search(r"@(?:functools\.)?(?:lru_)?cache\b|cache\s*[:=]\s*\{", txt))
        for txt in helper_texts.values()
    )
    assert has_cached_ast, (
        f"F24 violation: shared helper(s) {[p.name for p in sorted(shared_helpers)]} do not cache parsed stub ASTs"
    )

    kw_path = tests_root / "parity" / "test_keyword_calls.py"
    rt_path = tests_root / "test_runtime_docs.py"
    assert _has_non_docstring_str_literal(kw_path, "_wire") or any(
        _has_non_docstring_str_literal(helper, "_wire") for helper in shared_helpers
    ), "F24 violation: neither test_keyword_calls.py nor its shared stub helper excludes _wire/ in executable code"
    for candidate in sorted({*test_files, *shared_helpers}):
        if _file_globs_pyi(candidate):
            assert _has_non_docstring_str_literal(candidate, "_wire"), (
                f"F24 violation: {candidate.relative_to(REPO_ROOT)} globs *.pyi without excluding _wire/ in code"
            )
    kw_tree = ast.parse(kw_path.read_text(encoding="utf-8"), filename=str(kw_path))
    rt_tree = ast.parse(rt_path.read_text(encoding="utf-8"), filename=str(rt_path))
    assert _node_has_call_name(kw_tree, "iter_stub_files"), (
        "F24 violation: test_keyword_calls.py must discover stubs via shared iter_stub_files()"
    )
    assert _node_has_call_name(rt_tree, "parse_stub"), (
        "F24 violation: test_runtime_docs.py must read stubs via shared parse_stub()"
    )

    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )
    pkg_dir = REPO_ROOT / "finstack-quant-py" / "finstack_quant"
    assert list((pkg_dir / "_wire").rglob("*.pyi")), "expected generated _wire/*.pyi files for F24 exclusion proof"

    invoked_iter_stub_files = False
    invoked_parse_stub = False
    invoked_read_stub_text = False
    for helper_path in sorted(shared_helpers):
        spec = importlib.util.spec_from_file_location("_e2e_f24_stub_helper", helper_path)
        assert spec is not None, f"Could not load shared helper {helper_path}"
        assert spec.loader is not None, f"Shared helper {helper_path} has no loader"
        helper_mod = importlib.util.module_from_spec(spec)
        sys.modules["_e2e_f24_stub_helper"] = helper_mod
        try:
            spec.loader.exec_module(helper_mod)
        finally:
            sys.modules.pop("_e2e_f24_stub_helper", None)
        iter_fn = getattr(helper_mod, "iter_stub_files", None)
        stub_files: list[Path] = []
        if callable(iter_fn):
            invoked_iter_stub_files = True
            stub_files = list(iter_fn(pkg_dir))
            assert len(stub_files) >= 300, (
                f"F24 violation: {helper_path.name}.iter_stub_files() returned too few stubs ({len(stub_files)})"
            )
            leaked_wire = [p for p in stub_files if "_wire" in p.relative_to(pkg_dir).parts]
            assert not leaked_wire, (
                f"F24 violation: {helper_path.name}.iter_stub_files() leaked {len(leaked_wire)} _wire stubs: "
                f"{[p.relative_to(pkg_dir).as_posix() for p in leaked_wire[:5]]}"
            )
        sample_stub = stub_files[0] if stub_files else (pkg_dir / "__init__.pyi")
        parse_fn = getattr(helper_mod, "parse_stub", None)
        if callable(parse_fn):
            invoked_parse_stub = True
            tree1 = parse_fn(sample_stub)
            tree2 = parse_fn(sample_stub)
            assert isinstance(tree1, ast.Module), (
                f"F24 violation: {helper_path.name}.parse_stub() did not return ast.Module"
            )
            assert tree1 is tree2, (
                f"F24 violation: {helper_path.name}.parse_stub() did not return cached AST identity on repeated call"
            )
        read_fn = getattr(helper_mod, "read_stub_text", None)
        if callable(read_fn):
            invoked_read_stub_text = True
            cache_clear = getattr(read_fn, "cache_clear", None)
            if callable(cache_clear):
                cache_clear()
            text1 = read_fn(sample_stub)
            text2 = read_fn(sample_stub)
            assert text1 is text2, (
                f"F24 violation: {helper_path.name}.read_stub_text() did not return cached text identity on repeat"
            )
            cache_info = getattr(read_fn, "cache_info", None)
            assert callable(cache_info), (
                f"F24 violation: {helper_path.name}.read_stub_text() is missing functools cache instrumentation"
            )
            assert cache_info().hits >= 1, (
                f"F24 violation: {helper_path.name}.read_stub_text() recorded {cache_info().hits} cache hits on repeat"
            )
    assert invoked_iter_stub_files, (
        f"F24 violation: shared helper(s) {[p.name for p in sorted(shared_helpers)]} do not expose iter_stub_files()"
    )
    assert invoked_parse_stub, (
        f"F24 violation: shared helper(s) {[p.name for p in sorted(shared_helpers)]} do not expose parse_stub()"
    )
    assert invoked_read_stub_text, (
        f"F24 violation: shared helper(s) {[p.name for p in sorted(shared_helpers)]} do not expose read_stub_text()"
    )
    collect = run_cmd([
        sys.executable,
        "-m",
        "pytest",
        "--collect-only",
        "-q",
        "finstack-quant-py/tests/test_runtime_docs.py",
        "finstack-quant-py/tests/parity/test_keyword_calls.py",
    ])
    assert collect.returncode == 0, collect.stdout + collect.stderr
    count_match = re.search(r"(\d+)\s+tests?\s+collected", collect.stdout)
    assert count_match is not None, collect.stdout
    collected_count = int(count_match.group(1))
    assert 10 <= collected_count < 1000, (
        f"F24 violation: expected per-module collapsed collection (< 1000 tests), got {collected_count}"
    )


def _node_has_call_name(node: ast.AST, target: str) -> bool:
    """Return True if an AST subtree calls `<target>(...)` or `*.<target>(...)`."""
    for child in ast.walk(node):
        if not isinstance(child, ast.Call):
            continue
        if isinstance(child.func, ast.Name) and child.func.id == target:
            return True
        if isinstance(child.func, ast.Attribute) and child.func.attr == target:
            return True
    return False


def test_f25_python_wire_and_parity_optimizations_contract() -> None:
    """Verify batched ty check, cached validator/batch Registry, linear test_rust_names, and zero-trace optimizations."""
    # 1. test_wire_types.py: batched ty check over multiple targets (<=1 uncached subprocess.run helper).
    wire_path = REPO_ROOT / "finstack-quant-py" / "tests" / "test_wire_types.py"
    wire_src = wire_path.read_text(encoding="utf-8")
    wire_tree = ast.parse(wire_src, filename=str(wire_path))

    def _is_subprocess_run(call: ast.Call) -> bool:
        return (
            isinstance(call.func, ast.Attribute)
            and call.func.attr == "run"
            and isinstance(call.func.value, ast.Name)
            and call.func.value.id == "subprocess"
        )

    def _is_cached_or_module_fixture(fn: ast.FunctionDef | ast.AsyncFunctionDef) -> bool:
        for dec in fn.decorator_list:
            target = dec.func if isinstance(dec, ast.Call) else dec
            name = (
                target.attr
                if isinstance(target, ast.Attribute)
                else (target.id if isinstance(target, ast.Name) else "")
            )
            if name in {"cache", "lru_cache"}:
                return True
            if name == "fixture" and isinstance(dec, ast.Call):
                scope_node = next((kw.value for kw in dec.keywords if kw.arg == "scope"), None)
                if scope_node is None and dec.args:
                    scope_node = dec.args[0]
                if isinstance(scope_node, ast.Constant) and scope_node.value in {"module", "package", "session"}:
                    return True
        return False

    def _list_is_multi_target(elts: list[ast.expr]) -> bool:
        if any(isinstance(elt, ast.Starred) for elt in elts):
            return True
        target_args = 0
        idx = 1
        while idx < len(elts):
            elt = elts[idx]
            if isinstance(elt, ast.Constant) and isinstance(elt.value, str):
                if idx == 1 and elt.value == "check":
                    idx += 1
                    continue
                if elt.value.startswith("-"):
                    if "=" not in elt.value and idx + 1 < len(elts):
                        nxt = elts[idx + 1]
                        if not (
                            isinstance(nxt, ast.Constant) and isinstance(nxt.value, str) and nxt.value.startswith("-")
                        ):
                            idx += 2
                            continue
                    idx += 1
                    continue
            target_args += 1
            idx += 1
        return target_args >= 2

    for node in ast.walk(wire_tree):
        if isinstance(
            node,
            (ast.For, ast.AsyncFor, ast.While, ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp),
        ):
            loop_runs = [c for c in ast.walk(node) if isinstance(c, ast.Call) and _is_subprocess_run(c)]
            assert not loop_runs, (
                "F25 violation: test_wire_types.py invokes subprocess.run inside a loop instead of one batched `ty check`"
            )

    top_funcs = {
        node.name: node for node in wire_tree.body if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
    }
    cached_helpers = {name for name, fn in top_funcs.items() if _is_cached_or_module_fixture(fn)}
    subproc_helpers: set[str] = set()
    multi_target_run = False
    for name, node in top_funcs.items():
        calls_run = [c for c in ast.walk(node) if isinstance(c, ast.Call) and _is_subprocess_run(c)]
        if calls_run:
            subproc_helpers.add(name)
            for call in calls_run:
                if not call.args:
                    continue
                cmd_arg = call.args[0]
                if isinstance(cmd_arg, (ast.List, ast.Tuple)):
                    if _list_is_multi_target(list(cmd_arg.elts)):
                        multi_target_run = True
                elif isinstance(cmd_arg, (ast.BinOp, ast.Name, ast.Call)):
                    multi_target_run = True

    uncached_subproc_helpers = subproc_helpers - cached_helpers
    changed = True
    while changed:
        changed = False
        for name, fn in top_funcs.items():
            if name.startswith("test_") or name in uncached_subproc_helpers or name in cached_helpers:
                continue
            param_names = {arg.arg for arg in (*fn.args.posonlyargs, *fn.args.args, *fn.args.kwonlyargs)}
            called_names = {
                child.func.id
                for child in ast.walk(fn)
                if isinstance(child, ast.Call) and isinstance(child.func, ast.Name)
            }
            if (param_names | called_names) & uncached_subproc_helpers:
                uncached_subproc_helpers.add(name)
                changed = True

    direct_uncached_test_calls = 0
    for node in wire_tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name.startswith("test_"):
            if node.name in uncached_subproc_helpers:
                direct_uncached_test_calls += 1
            for arg in (*node.args.posonlyargs, *node.args.args, *node.args.kwonlyargs):
                if arg.arg in uncached_subproc_helpers:
                    direct_uncached_test_calls += 1
            for child in ast.walk(node):
                if (
                    isinstance(child, ast.Call)
                    and isinstance(child.func, ast.Name)
                    and child.func.id in uncached_subproc_helpers
                ):
                    direct_uncached_test_calls += 1
    assert multi_target_run, (
        "F25 violation: test_wire_types.py subprocess.run must batch multiple target paths in one `ty check` call"
    )
    assert direct_uncached_test_calls <= 1, (
        f"F25 violation: test_wire_types.py still calls uncached ty subprocess helper {direct_uncached_test_calls} "
        "times across separate tests instead of batching once"
    )

    # 2. prove_python_wire_host_types.py: no .with_resource() in loop; no Draft202012Validator() in hook_encode loop.
    prove_path = REPO_ROOT / "scripts" / "prove_python_wire_host_types.py"
    prove_tree = ast.parse(prove_path.read_text(encoding="utf-8"), filename=str(prove_path))
    for node in ast.walk(prove_tree):
        if isinstance(node, (ast.For, ast.While)):
            assert not _node_has_call_name(node, "with_resource"), (
                "F25 violation: prove_python_wire_host_types.py still calls Registry.with_resource() inside a loop"
            )
            if _node_has_call_name(node, "hook_encode"):
                assert not _node_has_call_name(node, "Draft202012Validator"), (
                    "F25 violation: prove_python_wire_host_types.py constructs Draft202012Validator inside hook_encode loop"
                )

    # 3. test_rust_names.py: no quadratic re.search loop and no char-by-char `while i < n:` _code_only loop.
    rust_names_src = (REPO_ROOT / "finstack-quant-py" / "tests" / "parity" / "test_rust_names.py").read_text(
        encoding="utf-8"
    )
    assert "while (match := re.search(" not in rust_names_src, (
        "F25 violation: test_rust_names.py still uses quadratic while re.search() string slicing in _without_test_items"
    )
    assert "while i < n:" not in rust_names_src, (
        "F25 violation: test_rust_names.py still uses char-by-char `while i < n:` scanning instead of scripts.rust_source"
    )

    # 4. test_zero_trace_invariants.py: preserve _SOURCE_DIRS & _SOURCE_TYPES and drop redundant subprocess or prefilter.
    zt_path = REPO_ROOT / "finstack-quant-py" / "tests" / "parity" / "test_zero_trace_invariants.py"
    zero_trace_src = zt_path.read_text(encoding="utf-8")
    zt_tree = ast.parse(zero_trace_src, filename=str(zt_path))
    assignments: dict[str, Any] = {}
    for node in zt_tree.body:
        if isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and target.id in {"_SOURCE_DIRS", "_SOURCE_TYPES"}:
                    assignments[target.id] = ast.literal_eval(node.value)
    assert "_SOURCE_DIRS" in assignments, "F25 zero-weakening violation: _SOURCE_DIRS missing"
    assert "_SOURCE_TYPES" in assignments, "F25 zero-weakening violation: _SOURCE_TYPES missing"
    assert {"finstack-quant", "finstack-quant-py", "finstack-quant-wasm", "finstack-quant-ui"} <= set(
        assignments["_SOURCE_DIRS"]
    ), f"F25 zero-weakening violation: _SOURCE_DIRS dropped a source root: {assignments['_SOURCE_DIRS']}"
    assert {".rs", ".py", ".pyi", ".js", ".mjs", ".ts", ".tsx", ".ipynb"} <= set(assignments["_SOURCE_TYPES"]), (
        f"F25 zero-weakening violation: _SOURCE_TYPES dropped a file suffix: {assignments['_SOURCE_TYPES']}"
    )
    runs_pyo3_subprocess = bool(
        re.search(r"check_pyo3_no_inline_docs\.py[^\n]*\n[^\n]*subprocess\.run", zero_trace_src)
        or (
            "check_pyo3_no_inline_docs.py" in zero_trace_src
            and re.search(
                r"def\s+test_no_legacy_runtime_documentation\b.*?subprocess\.run",
                zero_trace_src,
                re.DOTALL,
            )
        )
    )
    has_prefilter_or_pool = bool(
        re.search(r"\b(?:ThreadPoolExecutor|ProcessPoolExecutor)\b", zero_trace_src)
        or re.search(r"if\s+not\s+[^\n]*:\s*\n\s*(?:continue|return\s+\[\])", zero_trace_src)
    )
    assert not runs_pyo3_subprocess or has_prefilter_or_pool, (
        "F25 violation: test_zero_trace_invariants.py still runs redundant check_pyo3_no_inline_docs.py subprocess "
        "with no raw-text prefilter or worker pool"
    )


def test_f26_notebook_runner_single_hash_and_cpu_jobs() -> None:
    """Verify run_all_notebooks.py hashes extension once in parent and uses CPU-aware / FQ_NOTEBOOK_JOBS jobs."""
    tasks = load_mise_tasks()
    py_ex = "\n".join(collect_task_commands(tasks, "python-examples"))
    assert not re.search(r"--jobs(?:=|\s+)\d+", py_ex), (
        "F26 violation: mise.toml python-examples still hardcodes --jobs N instead of CPU-aware / FQ_NOTEBOOK_JOBS"
    )
    assert not re.search(r"\bFQ_NOTEBOOK_JOBS\s*=\s*\d+", py_ex), (
        "F26 violation: mise.toml python-examples hardcodes FQ_NOTEBOOK_JOBS=N instead of CPU-aware default"
    )
    py_ex_env = tasks["python-examples"].get("env") or {}
    assert "FQ_NOTEBOOK_JOBS" not in py_ex_env, (
        f"F26 violation: mise.toml python-examples sets static FQ_NOTEBOOK_JOBS={py_ex_env['FQ_NOTEBOOK_JOBS']!r}"
    )

    runner_path = REPO_ROOT / "finstack-quant-py" / "examples" / "notebooks" / "run_all_notebooks.py"
    runner_src = runner_path.read_text(encoding="utf-8")
    assert "FQ_NOTEBOOK_JOBS" in runner_src or "FQ_NOTEBOOK_JOBS" in py_ex, (
        "F26 violation: FQ_NOTEBOOK_JOBS env override not supported"
    )
    assert not function_calls_attr_in_code(runner_src, "run_notebook", "read_bytes"), (
        "F26 violation: run_notebook() still calls .read_bytes() per notebook instead of hashing once in parent"
    )
    runner_tree = ast.parse(runner_src, filename=str(runner_path))
    top_funcs = {
        node.name: node for node in runner_tree.body if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
    }
    hash_helpers = {name: fn for name, fn in top_funcs.items() if _node_has_call_name(fn, "read_bytes")}
    run_nb_fn = top_funcs.get("run_notebook")
    assert run_nb_fn is not None, "F26 violation: run_all_notebooks.py missing run_notebook()"
    for helper_name in (name for name in hash_helpers if _node_has_call_name(run_nb_fn, name)):
        helper_fn = hash_helpers[helper_name]
        dec_names = {
            sub.id if isinstance(sub, ast.Name) else sub.attr
            for dec in helper_fn.decorator_list
            for sub in ast.walk(dec)
            if isinstance(sub, (ast.Name, ast.Attribute))
        }
        assert dec_names & {"cache", "lru_cache"}, (
            f"F26 violation: run_notebook() fallback helper `{helper_name}` reads extension bytes without @cache"
        )
    main_fn = top_funcs.get("main")
    assert main_fn is not None, "F26 violation: run_all_notebooks.py missing main()"

    def _is_hash_helper_call(expr: ast.AST | None) -> bool:
        return isinstance(expr, ast.Call) and isinstance(expr.func, ast.Name) and expr.func.id in hash_helpers

    digest_vars: set[str] = set()
    invalidated_vars: set[str] = set()
    for stmt in ast.walk(main_fn):
        if isinstance(stmt, ast.Assign):
            is_digest = _is_hash_helper_call(stmt.value)
            for target_node in stmt.targets:
                if isinstance(target_node, ast.Name):
                    if is_digest:
                        digest_vars.add(target_node.id)
                    else:
                        invalidated_vars.add(target_node.id)
        elif (
            (isinstance(stmt, ast.AnnAssign) and stmt.value is not None) or isinstance(stmt, ast.NamedExpr)
        ) and isinstance(stmt.target, ast.Name):
            if _is_hash_helper_call(stmt.value):
                digest_vars.add(stmt.target.id)
            else:
                invalidated_vars.add(stmt.target.id)
    valid_digest_vars = digest_vars - invalidated_vars

    if hash_helpers:
        assert any(_node_has_call_name(main_fn, name) for name in hash_helpers), (
            f"F26 violation: main() must compute extension SHA-256 once in parent via {sorted(hash_helpers)}"
        )
    run_notebook_calls = 0
    for call in ast.walk(main_fn):
        if not isinstance(call, ast.Call):
            continue
        is_direct_run = isinstance(call.func, ast.Name) and call.func.id == "run_notebook"
        is_pool_run = (
            isinstance(call.func, ast.Attribute)
            and call.func.attr == "submit"
            and bool(call.args)
            and isinstance(call.args[0], ast.Name)
            and call.args[0].id == "run_notebook"
        )
        if not (is_direct_run or is_pool_run):
            continue
        run_notebook_calls += 1
        passed_args = call.args[1:] if is_pool_run else call.args
        sha_kw = next((kw.value for kw in call.keywords if kw.arg == "expected_extension_sha256"), None)
        sha_arg = sha_kw if sha_kw is not None else (passed_args[4] if len(passed_args) >= 5 else None)
        assert sha_arg is not None, (
            "F26 violation: main() invokes run_notebook() without passing precomputed expected_extension_sha256"
        )
        is_literal_none = isinstance(sha_arg, ast.Constant) and sha_arg.value is None
        assert not is_literal_none, (
            "F26 violation: main() passes expected_extension_sha256=None to run_notebook(), re-hashing per notebook"
        )
        if hash_helpers:
            uses_valid_digest = _is_hash_helper_call(sha_arg) or (
                isinstance(sha_arg, ast.Name) and sha_arg.id in valid_digest_vars
            )
            assert uses_valid_digest, (
                "F26 violation: main() must pass a variable assigned from "
                f"{sorted(hash_helpers)} without reassignment (valid={sorted(valid_digest_vars)}, "
                f"got={ast.unparse(sha_arg)!r})"
            )
    assert run_notebook_calls >= 1, "F26 violation: main() did not invoke run_notebook()"
    assert "FINSTACK_EXPECTED_EXTENSION_SHA256" in runner_src, (
        "F26 zero-weakening violation: run_all_notebooks.py must keep FINSTACK_EXPECTED_EXTENSION_SHA256 kernel guard"
    )

    help_res = run_cmd([sys.executable, str(runner_path), "--help"])
    assert help_res.returncode == 0
    assert "--jobs" in help_res.stdout

    clean_env = {k: v for k, v in os.environ.items() if k != "FQ_NOTEBOOK_JOBS"}
    jobs_probe = (
        "import argparse, importlib.util, json, os\n"
        f"spec = importlib.util.spec_from_file_location('_e2e_nb_runner', {str(runner_path)!r})\n"
        "assert spec is not None and spec.loader is not None\n"
        "mod = importlib.util.module_from_spec(spec)\n"
        "spec.loader.exec_module(mod)\n"
        "parser = argparse.ArgumentParser()\n"
        "default_jobs = mod._resolve_jobs(None, parser)\n"
        "avail = len(os.sched_getaffinity(0)) if hasattr(os, 'sched_getaffinity') else (os.cpu_count() or 1)\n"
        "print(json.dumps({'default_jobs': default_jobs, 'avail': avail}))\n"
    )
    jobs_res = run_cmd([sys.executable, "-c", jobs_probe], env=clean_env, timeout=30)
    assert jobs_res.returncode == 0, jobs_res.stdout + jobs_res.stderr
    jobs_info = json.loads(jobs_res.stdout)
    assert isinstance(jobs_info["default_jobs"], int), f"expected int default_jobs, got {jobs_info}"
    assert jobs_info["default_jobs"] >= 1, f"expected default_jobs >= 1, got {jobs_info}"
    if jobs_info["avail"] >= 2:
        assert jobs_info["default_jobs"] >= 2, (
            f"F26 violation: _resolve_jobs(None, parser) returned {jobs_info['default_jobs']} on a "
            f"{jobs_info['avail']}-vCPU host with FQ_NOTEBOOK_JOBS unset (expected >= 2)"
        )

    bad_jobs_res = run_cmd(
        [sys.executable, str(runner_path)],
        env={**os.environ, "FQ_NOTEBOOK_JOBS": "0"},
    )
    assert bad_jobs_res.returncode == 2, (
        f"F26 violation: FQ_NOTEBOOK_JOBS=0 did not fail-closed with exit 2: {bad_jobs_res.stdout}{bad_jobs_res.stderr}"
    )
    assert "FQ_NOTEBOOK_JOBS" in bad_jobs_res.stderr


def test_f27_docs_site_cli_flags_and_mise_dedup(tmp_path: Path) -> None:
    """Verify docs-site generators expose --jobs and --force and mise docs-site-build removes redundant steps."""
    for script_rel in ("docs-site/gen/run_lesson_snippets.py", "docs-site/gen/build_labs.py"):
        res = run_cmd([sys.executable, str(REPO_ROOT / script_rel), "--help"])
        assert res.returncode == 0, res.stderr
        assert "--jobs" in res.stdout, f"F27 violation: {script_rel} missing --jobs flag"
        assert "--force" in res.stdout, f"F27 violation: {script_rel} missing --force flag"

    tasks = load_mise_tasks()
    build_spec = tasks["docs-site-build"]
    assert "docs-site-install" not in build_spec.get("depends", []), (
        "F27 violation: docs-site-build still unconditionally depends on docs-site-install (rerunning npm ci & build_references.py)"
    )

    local_docs = tmp_path / "local" / "work" / "docs-site"
    local_docs.mkdir(parents=True, exist_ok=True)
    (local_docs / "package-lock.json").write_text("{}", encoding="utf-8")
    rc_local, ev_local, _o1, err_local = run_mise_task_stubbed(tmp_path / "local", "docs-site-build")
    assert rc_local == 0, err_local
    local_tasks = {e["name"] for e in ev_local if e["kind"] == "task"}
    local_tools = [e["joined"] for e in ev_local if e["kind"] == "tool"]
    assert "docs-site-install" not in local_tasks, "F27 violation: docs-site-build still invokes docs-site-install"
    assert "python-sync" not in local_tasks, "F27 violation: docs-site-build still invokes python-sync"
    assert not any("build_references.py" in cmd for cmd in local_tools), (
        f"F27 violation: docs-site-build still runs redundant build_references.py: {local_tools}"
    )
    assert any(e["name"] == "npm" and "ci" in e["argv"] for e in ev_local if e["kind"] == "tool"), (
        f"F27 violation: docs-site-build did not run npm ci when node_modules/.package-lock.json is missing: {local_tools}"
    )
    local_maturin = [cmd for cmd in local_tools if cmd.startswith("maturin ")]
    assert len(local_maturin) == 1, f"expected 1 maturin call in local docs-site-build, got {local_maturin}"
    assert "--release" not in local_maturin[0], (
        f"F27 violation: local docs-site-build still hard-locks fat-LTO --release: {local_maturin}"
    )

    fresh_docs = tmp_path / "fresh_nm" / "work" / "docs-site"
    (fresh_docs / "node_modules").mkdir(parents=True, exist_ok=True)
    fresh_lock = fresh_docs / "package-lock.json"
    fresh_lock.write_text("{}", encoding="utf-8")
    backdate_mtime(fresh_lock)
    fresh_installed = fresh_docs / "node_modules" / ".package-lock.json"
    fresh_installed.write_text("{}", encoding="utf-8")
    os.utime(fresh_installed, (1_700_000_100, 1_700_000_100))
    rc_fresh, ev_fresh, _o_fresh, err_fresh = run_mise_task_stubbed(tmp_path / "fresh_nm", "docs-site-build")
    assert rc_fresh == 0, err_fresh
    fresh_npm_ci = [e["joined"] for e in ev_fresh if e["kind"] == "tool" and e["name"] == "npm" and "ci" in e["argv"]]
    assert not fresh_npm_ci, (
        "F27 violation: docs-site-build ran npm ci even when docs-site/node_modules/.package-lock.json is newer than "
        f"docs-site/package-lock.json: {fresh_npm_ci}"
    )

    stale_docs = tmp_path / "release" / "work" / "docs-site"
    (stale_docs / "node_modules").mkdir(parents=True, exist_ok=True)
    stale_installed = stale_docs / "node_modules" / ".package-lock.json"
    stale_installed.write_text("{}", encoding="utf-8")
    backdate_mtime(stale_installed)
    stale_lock = stale_docs / "package-lock.json"
    stale_lock.write_text("{}", encoding="utf-8")
    os.utime(stale_lock, (1_700_000_100, 1_700_000_100))
    rc_rel, ev_rel, _o2, err_rel = run_mise_task_stubbed(tmp_path / "release", "docs-site-build", ["--release"])
    assert rc_rel == 0, err_rel
    rel_npm_ci = [e["joined"] for e in ev_rel if e["kind"] == "tool" and e["name"] == "npm" and "ci" in e["argv"]]
    assert rel_npm_ci, (
        "F27 violation: docs-site-build skipped npm ci even when docs-site/package-lock.json is newer than "
        "docs-site/node_modules/.package-lock.json"
    )
    rel_maturin = [e["joined"] for e in ev_rel if e["kind"] == "tool" and e["name"] == "maturin"]
    assert any("--release" in cmd for cmd in rel_maturin), (
        f"F27 violation: docs-site-build --release did not pass --release to maturin: {rel_maturin}"
    )


# ---------------------------------------------------------------------------
# F28-F30: slice_gate.py, mise run all/pre-commit-run, CI workflows & Tier-3 roadmap
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("paths", "must_include", "must_exclude"),
    [
        (
            ["docs/decisions/financial/README.md"],
            {"lint"},
            {"gen-check", "rust-test", "python-test", "python-examples", "wasm-test", "ui-check", "all-audit"},
        ),
        (
            ["finstack-quant/valuations/tests/golden/theta.rs"],
            {"lint", "rust-test"},
            {"gen-check", "python-test", "python-examples", "wasm-test", "ui-check"},
        ),
        (
            ["finstack-quant/calibration/benches/calibration.rs"],
            {"lint", "rust-test"},
            {"gen-check", "python-test", "python-examples", "wasm-test", "ui-check"},
        ),
        (
            ["finstack-quant-py/tests/test_core_parity.py"],
            {"lint", "python-test"},
            {"gen-check", "python-examples", "rust-test", "wasm-test", "ui-check"},
        ),
        (
            ["finstack-quant-ui/src/components/Bond.tsx"],
            {"lint", "ui-check"},
            {"gen-check", "rust-test", "python-test", "python-examples", "wasm-test"},
        ),
        (
            ["finstack-quant/core/src/money/rounding.rs"],
            {"lint", "rust-test", "gen-check", "python-test", "python-examples", "wasm-test", "ui-check"},
            set(),
        ),
        (
            ["finstack-quant-py/examples/notebooks/03_analytics/return_contribution.ipynb"],
            {"lint", "python-test", "python-examples"},
            {"rust-test", "wasm-test", "ui-check"},
        ),
        (
            ["finstack-quant-py/wire_host_types.toml"],
            {"lint", "gen-check", "python-test"},
            {"rust-test", "wasm-test", "ui-check"},
        ),
    ],
)
def test_f28_slice_gate_precision_by_domain(paths: list[str], must_include: set[str], must_exclude: set[str]) -> None:
    """Verify slice_gate.py selects precise affected stages without over-triggering gen-check or notebooks."""
    rc, selected, stdout, stderr = parse_slice_gate_dry_run(paths)
    assert rc == 0, stdout + stderr
    selected_set = set(selected)
    assert must_include <= selected_set, f"missing expected stages {must_include - selected_set} for {paths}"
    assert not (must_exclude & selected_set), (
        f"F28 over-trigger: unexpected stages {sorted(must_exclude & selected_set)} selected for {paths}"
    )
    if {"python-test", "python-examples"} <= selected_set:
        assert selected.index("python-test") < selected.index("python-examples")


def test_f28_slice_gate_ui_only_skips_fresh_wasm_rebuild(tmp_path: Path) -> None:
    """Verify UI-only slice-gate skips wasm-build when pkg and pkg-node are newer than all WASM sources."""
    repo, calls_log, env = stage_synthetic_slice_gate_repo(tmp_path, wasm_pkg_state="fresh")
    res = run_cmd(
        [
            sys.executable,
            str(repo / "scripts" / "slice_gate.py"),
            "--paths",
            "finstack-quant-ui/src/components/Bond.tsx",
        ],
        cwd=repo,
        env=env,
    )
    assert res.returncode == 0, res.stdout + res.stderr
    calls = read_jsonl(calls_log)
    stages = [c["stage"] for c in calls]
    assert "ui-check" in stages
    assert not any(stage.startswith("wasm-build") for stage in stages), (
        f"F28 violation: fresh WASM packages triggered redundant rebuild on UI-only diff: {stages}"
    )


def test_f28_slice_gate_parallelizes_independent_stages(tmp_path: Path) -> None:
    """Verify slice_gate.py runs independent selected stages concurrently."""
    repo, calls_log, env = stage_synthetic_slice_gate_repo(
        tmp_path,
        wasm_pkg_state="fresh",
        delay_map={"gen-check": 0.35, "ui-check": 0.35, "all-audit": 0.35},
    )
    res = run_cmd(
        [sys.executable, str(repo / "scripts" / "slice_gate.py"), "--paths", "Cargo.toml"],
        cwd=repo,
        env=env,
    )
    assert res.returncode == 0, res.stdout + res.stderr
    calls = [c for c in read_jsonl(calls_log) if c["stage"] in {"gen-check", "ui-check", "all-audit"}]
    assert len(calls) >= 3
    assert intervals_overlap(calls), (
        "F28 violation: slice_gate.py executed gen-check, ui-check, and all-audit strictly serially"
    )


def test_f29_all_gate_parity_and_all_audit_overlap(tmp_path: Path) -> None:
    """Verify test_gate_parity.py passes and all-audit preserves all lockfiles while overlapping work."""
    parity = run_cmd([sys.executable, "-m", "pytest", "-q", "scripts/tests/test_gate_parity.py"])
    assert parity.returncode == 0, parity.stdout + parity.stderr

    rc, events, _out, err = run_mise_task_stubbed(
        tmp_path,
        "all",
        delay_tools={"pre-commit": 0.3, "osv-scanner": 0.3, "cargo": 0.3, "gen-check": 0.35, "ui-check": 0.35},
    )
    assert rc == 0, err

    tool_cmds = [e["joined"] for e in events if e["kind"] == "tool"]
    assert any("deny" in cmd for cmd in tool_cmds), "all-audit lost cargo deny check"
    osv_cmds = [cmd for cmd in tool_cmds if "osv-scanner" in cmd]
    assert osv_cmds, "all-audit lost osv-scanner"
    all_osv = "\n".join(osv_cmds)
    for lockfile in (
        "Cargo.lock",
        "uv.lock",
        "docs-site/package-lock.json",
        "finstack-quant-ui/package-lock.json",
        "finstack-quant-ui/site/package-lock.json",
        "finstack-quant-wasm/package-lock.json",
    ):
        assert lockfile in all_osv, f"all-audit dropped lockfile: {lockfile}"

    # Verify all-audit either overlaps stage 1 (pre-commit-run) OR internally overlaps cargo deny & osv-scanner.
    audit_events = [
        e for e in events if e["kind"] == "tool" and ("deny" in e["joined"] or "osv-scanner" in e["joined"])
    ]
    stage1_tasks = [e for e in events if e["kind"] == "task" and e["name"] in {"pre-commit-run", "all-audit"}]
    assert intervals_overlap(audit_events) or intervals_overlap(stage1_tasks), (
        "F29 violation: all-audit neither overlaps pre-commit-run nor parallelizes rust-audit & osv-scanner"
    )

    gen_tasks = [e for e in events if e["kind"] == "task" and e["name"] == "gen-check"]
    ui_tasks = [e for e in events if e["kind"] == "task" and e["name"] == "ui-check"]
    assert len(gen_tasks) == 1, f"F29 violation: expected 1 gen-check task in all, got {gen_tasks}"
    assert len(ui_tasks) == 1, f"F29 violation: expected 1 ui-check task in all, got {ui_tasks}"
    assert intervals_overlap([gen_tasks[0], ui_tasks[0]]), (
        "F29 violation: mise run all executed gen-check and ui-check serially instead of concurrently: "
        f"gen={gen_tasks[0]}, ui={ui_tasks[0]}"
    )


def test_f29_all_full_skips_redundant_rebuilds_while_running_all_nightly_stages(tmp_path: Path) -> None:
    """Verify `all --full` runs all 6 nightly stages without redundant Python, WASM, or gen-check Cargo rebuilds."""
    rc, events, _out, err = run_mise_task_stubbed(tmp_path, "all", ["--full"])
    assert rc == 0, err

    task_calls = [" ".join(e["argv"]) for e in events if e["kind"] == "task"]
    for required in (
        "all-doc",
        "rust-doc",
        "wasm-doc",
        "rust-test --doctest",
        "python-test --doctest",
        "wasm-test --doctest",
        "rust-test --slow",
        "python-test --slow",
    ):
        assert any(required in call for call in task_calls), f"all --full dropped nightly stage: {required}"

    tool_events = [e for e in events if e["kind"] == "tool"]
    assert any("materialization_bench.sh" in e["joined"] for e in tool_events)

    py_builds = [e for e in tool_events if e["name"] == "maturin"]
    assert len(py_builds) == 1, f"F29 violation: all --full invoked maturin {len(py_builds)} times (expected 1)"

    wasm_web_builds = [
        e
        for e in tool_events
        if e["name"] in {"wasm-pack", "wasm-bindgen"} and re.search(r"--target(?:=|\s+)web\b", e["joined"])
    ]
    assert len(wasm_web_builds) == 1, (
        f"F29 violation: all --full built WASM web target {len(wasm_web_builds)} times (expected 1)"
    )

    # Check gen-check does not re-run cargo nextest --no-run or cargo build generate_contracts after rust-build-tests.
    nextest_norun = [e for e in tool_events if e["name"] == "cargo" and "--no-run" in e["joined"]]
    assert len(nextest_norun) <= 1, (
        f"F29/F10 violation: all invoked cargo nextest --no-run {len(nextest_norun)} times (expected <= 1)"
    )
    host_cargo_builds = [
        e
        for e in tool_events
        if e["name"] == "cargo" and "build" in e["argv"] and "wasm32-unknown-unknown" not in e["joined"]
    ]
    assert len(host_cargo_builds) == 0, (
        f"F29/F10 violation: all --full ran redundant host cargo build(s) after rust-build-tests: "
        f"{[e['joined'] for e in host_cargo_builds]}"
    )


def test_f29_pre_commit_run_parallelizes_independent_lint_domains(tmp_path: Path) -> None:
    """Verify pre-commit-run overlaps independent lint domains without dropping any check-stage hook."""
    rc, events, _out, err = run_mise_task_stubbed(
        tmp_path,
        "pre-commit-run",
        delay_tools={
            "rust-lint": 0.3,
            "python-lint": 0.3,
            "python-typecheck": 0.3,
            "wasm-lint": 0.3,
            "pre-commit": 0.3,
        },
    )
    assert rc == 0, err
    executed_tasks = {e["name"] for e in events if e["kind"] == "task"}
    executed_tools = {e["name"] for e in events if e["kind"] == "tool"}
    required_domains = {"rust-lint", "python-lint", "python-typecheck", "wasm-lint"}
    assert required_domains <= executed_tasks, (
        f"F29 zero-weakening violation: pre-commit-run dropped lint domain(s): {required_domains - executed_tasks}"
    )
    assert "pre-commit" in executed_tools, "F29 zero-weakening violation: pre-commit-run did not run pre-commit"
    domain_events = [
        e
        for e in events
        if (e["kind"] == "task" and e["name"] in required_domains)
        or (e["kind"] == "tool" and e["name"] == "pre-commit")
    ]
    assert intervals_overlap(domain_events), (
        "F29 violation: pre-commit-run executed lint domains strictly serially instead of concurrently"
    )


def _assert_valid_workflow_dag(workflow: dict[str, object], name: str) -> dict[str, dict[str, object]]:
    """Validate workflow jobs map, acyclic needs graph, and absence of top-level concurrency."""
    assert "concurrency" not in workflow, f"{name} must not define top-level concurrency:"
    jobs = workflow.get("jobs")
    assert isinstance(jobs, dict), f"{name} jobs must be a mapping"
    assert jobs, f"{name} has no jobs"

    # Validate needs references and check for cycles via DFS.
    visiting: set[str] = set()
    visited: set[str] = set()

    def dfs(job_id: str) -> None:
        assert job_id not in visiting, f"cyclic needs graph in {name} at {job_id}"
        if job_id in visited:
            return
        visiting.add(job_id)
        needs = jobs[job_id].get("needs", [])
        dep_list = [needs] if isinstance(needs, str) else list(needs)
        for dep in dep_list:
            assert dep in jobs, f"{name} job `{job_id}` references missing dependency `{dep}`"
            dfs(dep)
        visiting.remove(job_id)
        visited.add(job_id)

    for jid in jobs:
        dfs(jid)
    return jobs


_ACTIVE_MISE_RUN_RE = re.compile(
    r"(?m)(?:^|[;&|()]|\b(?:then|do|exec)\b)\s*"
    r"""(?:[A-Za-z_][A-Za-z0-9_]*=(?:'[^']*'|"[^"]*"|\S+)\s+)*"""
    r"mise\s+(?:run|r)\s+([a-z0-9-]+(?:\s+--[a-z-]+)*)"
)
_FORBIDDEN_TEST_UI_WASM_BUILD_RE = re.compile(
    r"\bmise\s+(?:run|r)\s+(?:wasm-build(?:-node|-dev)?|wasm-pkg|wasm-compile-dev|wasm-bindgen-(?:web|node))\b"
    r"|\bwasm-pack\s+build\b|\bwasm-bindgen\b|\bcargo\s+build\b[^\n]*wasm32|\bbuild-web\.mjs\b"
)


def _is_disabled_workflow_item(item: dict[str, Any]) -> bool:
    """Return True when a GitHub Actions job/step `if:` unconditionally disables execution."""
    raw_if = item.get("if")
    if raw_if is False:
        return True
    if isinstance(raw_if, str):
        norm = raw_if.strip()
        if norm.startswith("${{") and norm.endswith("}}"):
            norm = norm[3:-2].strip()
        if norm.lower() == "false":
            return True
    return False


def _extract_active_workflow_mise_runs(workflow: dict[str, Any]) -> list[str]:
    """Extract active `mise run` / `mise r` commands from parsed workflow job steps."""
    runs: list[str] = []
    jobs = workflow.get("jobs")
    if not isinstance(jobs, dict):
        return runs
    for job in jobs.values():
        if not isinstance(job, dict) or _is_disabled_workflow_item(job):
            continue
        steps = job.get("steps")
        if not isinstance(steps, list):
            continue
        for step in steps:
            if not isinstance(step, dict) or _is_disabled_workflow_item(step):
                continue
            run_s = step.get("run")
            if not isinstance(run_s, str):
                continue
            cleaned = _strip_shell_comments(run_s)
            runs.extend(" ".join(match.group(1).split()) for match in _ACTIVE_MISE_RUN_RE.finditer(cleaned))
    return runs


def test_f30_workflows_valid_yaml_and_wasm_shared_between_test_wasm_and_test_ui() -> None:
    """Verify checks.yml and full-checks.yml are valid YAML and share built WASM packages between WASM and UI."""
    tasks = load_mise_tasks()
    checks = load_yaml(".github/workflows/checks.yml")
    full_checks = load_yaml(".github/workflows/full-checks.yml")
    checks_jobs = _assert_valid_workflow_dag(checks, "checks.yml")
    _assert_valid_workflow_dag(full_checks, "full-checks.yml")

    checks_text = (REPO_ROOT / ".github" / "workflows" / "checks.yml").read_text(encoding="utf-8")
    assert "SKIP:" not in checks_text

    for wf_rel, wf_doc in (
        (".github/workflows/checks.yml", checks),
        (".github/workflows/full-checks.yml", full_checks),
    ):
        runs = _extract_active_workflow_mise_runs(wf_doc)
        assert runs, f"{wf_rel} has no active `mise run` invocations"
        for run_expr in runs:
            task_name = run_expr.split()[0]
            assert task_name in tasks, f"{wf_rel} invokes unknown mise task `{task_name}`"

    assert "test-wasm" in checks_jobs
    assert "test-ui" in checks_jobs
    ui_job = checks_jobs["test-ui"]
    ui_steps_list = ui_job.get("steps", [])
    assert isinstance(ui_steps_list, list)
    ui_steps_json = json.dumps(ui_steps_list)
    assert "mise run ui-check" in ui_steps_json
    assert "ui-check" in _extract_active_workflow_mise_runs({"jobs": {"test-ui": ui_job}}), (
        "F30 violation: checks.yml test-ui has no active `mise run ui-check` step"
    )

    for step in ui_steps_list:
        if not isinstance(step, dict) or _is_disabled_workflow_item(step):
            continue
        run_s = _strip_shell_comments(str(step.get("run", "")))
        if _FORBIDDEN_TEST_UI_WASM_BUILD_RE.search(run_s):
            step_if = str(step.get("if", ""))
            assert "cache-hit" in step_if, (
                f"F30 violation: checks.yml test-ui unconditionally builds WASM instead of reusing shared packages: {step}"
            )
            assert "true" in step_if, (
                f"F30 violation: checks.yml test-ui wasm-build fallback lacks cache-hit != true guard: {step}"
            )

    raw_needs = ui_job.get("needs", [])
    ui_needs = [raw_needs] if isinstance(raw_needs, str) else list(raw_needs)
    ui_downloads_artifact = any("actions/download-artifact" in str(step.get("uses", "")) for step in ui_steps_list)
    upstream_uploads_artifact = any(
        "actions/upload-artifact" in str(step.get("uses", ""))
        for dep_id in ui_needs
        for step in (checks_jobs[dep_id].get("steps", []) if isinstance(checks_jobs[dep_id].get("steps"), list) else [])
    )
    ui_caches_pkg = any(
        "actions/cache" in str(step.get("uses", "")) and "pkg" in json.dumps(step.get("with", {}))
        for step in ui_steps_list
    )
    assert (ui_downloads_artifact and upstream_uploads_artifact) or ui_caches_pkg, (
        "F30 violation: checks.yml test-ui must reuse WASM pkg/pkg-node via upstream artifact upload+download "
        "or an explicit actions/cache step covering pkg"
    )


def test_f30_full_checks_docs_updated_and_cache_alignment() -> None:
    """Verify full-checks.yml drops retired cargo-public-api reference and aligns rust-cache across both workflows."""
    full_text = (REPO_ROOT / ".github" / "workflows" / "full-checks.yml").read_text(encoding="utf-8")
    full_runs = _extract_active_workflow_mise_runs(load_yaml(".github/workflows/full-checks.yml"))
    for req in ("all-doc", "rust-test --doctest", "python-test --doctest", "wasm-test --doctest"):
        assert req in full_runs, f"full-checks.yml dropped required doc check: mise run {req}"
    assert "cargo-public-api" not in full_text, (
        "F30 violation: full-checks.yml still references retired cargo-public-api"
    )

    shared_key_writers: dict[str, list[str]] = {}
    shared_key_envs: dict[str, list[tuple[str, str, str, str]]] = {}

    for wf_rel in (".github/workflows/checks.yml", ".github/workflows/full-checks.yml"):
        wf = load_yaml(wf_rel)
        wf_env = wf.get("env", {}) or {}

        for job_id, job in wf["jobs"].items():
            steps = job.get("steps", [])
            job_env = {**wf_env, **(job.get("env", {}) or {})}
            uninstalled_idx: int | None = None
            for idx, step in enumerate(steps):
                uses = str(step.get("uses", ""))
                run_s = str(step.get("run", ""))
                step_env = {**job_env, **(step.get("env", {}) or {})}
                if "jdx/mise-action" in uses:
                    assert str(step_env.get("MISE_JOBS", "")) == "1", (
                        f"{wf_rel}:{job_id} jdx/mise-action missing MISE_JOBS=1"
                    )
                if "rustup toolchain uninstall stable" in run_s and uninstalled_idx is None:
                    uninstalled_idx = idx
                if "Swatinem/rust-cache" in uses:
                    assert uninstalled_idx is not None, (
                        f"{wf_rel}:{job_id} uses Swatinem/rust-cache without uninstalling stable rustup toolchain"
                    )
                    assert uninstalled_idx < idx, (
                        f"{wf_rel}:{job_id} uses Swatinem/rust-cache before uninstalling stable rustup toolchain"
                    )
                    with_cfg = step.get("with", {}) or {}
                    skey = str(with_cfg.get("shared-key", ""))
                    if skey:
                        qualified_job = f"{wf_rel}:{job_id}"
                        save_if = with_cfg.get("save-if", True)
                        if str(save_if).lower() != "false":
                            shared_key_writers.setdefault(skey, []).append(qualified_job)
                        host_rustflags = str(
                            step_env.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS", "")
                            or step_env.get("RUSTFLAGS", "")
                        )
                        wasm_rustflags = str(step_env.get("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", ""))
                        shared_key_envs.setdefault(skey, []).append((
                            qualified_job,
                            str(step_env.get("CARGO_INCREMENTAL", "")),
                            host_rustflags,
                            wasm_rustflags,
                        ))

    for skey, writers in shared_key_writers.items():
        assert len(writers) <= 1, f"cross-workflow shared-key `{skey}` has multiple writers: {writers}"
    for skey, env_rows in shared_key_envs.items():
        unique_cfg = {(inc, host_rf, wasm_rf) for _jid, inc, host_rf, wasm_rf in env_rows}
        assert len(unique_cfg) == 1, f"cross-workflow shared-key `{skey}` has mismatched env: {env_rows}"


def _validate_tier3_roadmap_doc(doc: Path) -> list[str]:
    """Validate a candidate Tier-3 roadmap Markdown doc; return a list of failure reasons (empty means valid)."""
    errors: list[str] = []
    text = doc.read_text(encoding="utf-8")
    non_empty_lines = [line for line in text.splitlines() if line.strip()]
    if len(non_empty_lines) < 20:
        errors.append(f"fewer than 20 non-empty lines ({len(non_empty_lines)})")
    if len(text) < 1500:
        errors.append(f"document too short ({len(text)} < 1500 chars)")

    heading_matches = list(re.finditer(r"(?m)^(#{2,3})\s+(\S.*)$", text))
    if len(heading_matches) < 7:
        errors.append(f"fewer than 7 Markdown ##/### headings ({len(heading_matches)})")

    sections: list[tuple[str, str]] = []
    for idx, match in enumerate(heading_matches):
        start = match.start()
        end = heading_matches[idx + 1].start() if idx + 1 < len(heading_matches) else len(text)
        sections.append((match.group(2).strip(), text[start:end]))

    metric_re = re.compile(r"\b\d[\d,.]*\s*(?:k\b|K\b|LOC|s\b|min|%|x\b|\u00d7|crates|wheels|derives|files|MB|GB|jobs)")
    rationale_re = re.compile(r"\b(?:effort|impact|trade-?off|savings?|speedup|cost|risk|benefit|latency)\b", re.I)

    required_topics = [
        (
            "JsonSchema decoupling",
            r"jsonschema|schemars",
            [r"jsonschema|schemars", r"decoupl|include_str|static|schema-gen"],
        ),
        (
            "models/py/wasm crate splits",
            r"split|sub-?crate|decompos|monolithic|models",
            [r"models", r"finstack-quant-py|py\b", r"finstack-quant-wasm|wasm\b", r"split|sub-?crate|decompos"],
        ),
        (
            "$defs wire dedup",
            r"\$defs|wire\s+codegen|wire\s+dedup",
            [r"\$defs", r"dedup|duplicat|externaliz|shar"],
        ),
        ("mold linker", r"\bmold\b|linker", [r"\bmold\b", r"link"]),
        ("abi3-py312", r"abi3|wheel\s+matrix|py312", [r"abi3", r"py312|wheel|numpy"]),
        (
            "core/build.rs offline calendars",
            r"build\.rs|calendar",
            [r"core/build\.rs|generate_calendars", r"offline|calendar|build-dependenc"],
        ),
        ("syn 2/3 unification", r"\bsyn\b", [r"\bsyn\b", r"\b2\b", r"\b3\b"]),
    ]

    matched_headings: set[str] = set()
    for label, heading_pat, patterns in required_topics:
        matching_sec = next(
            (
                (heading, body)
                for heading, body in sections
                if heading not in matched_headings
                and len(body) >= 120
                and re.search(heading_pat, heading, re.IGNORECASE)
                and all(re.search(pat, body, re.IGNORECASE) for pat in patterns)
                and (metric_re.search(body) or rationale_re.search(body))
            ),
            None,
        )
        if matching_sec is None:
            errors.append(f"missing dedicated substantive headed section (>=120 chars + metric/rationale) for {label}")
        else:
            matched_headings.add(matching_sec[0])

    if len(matched_headings) < len(required_topics):
        errors.append(
            f"topics collapsed into fewer than {len(required_topics)} distinct dedicated sections "
            f"({len(matched_headings)})"
        )

    metrics = set(metric_re.findall(text))
    if len(metrics) < 5:
        errors.append(f"fewer than 5 unique quantitative metrics (found {sorted(metrics)})")

    for mode in ("trailing-whitespace", "end-of-file", "lf"):
        fmt = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_text_format.py"), mode, str(doc)])
        if fmt.returncode != 0:
            errors.append(f"text format error ({mode}): {fmt.stdout}{fmt.stderr}")
    return errors


def test_f30_tier3_architectural_roadmap_quantified_and_complete() -> None:
    """Verify a substantive quantified Tier-3 architectural CI speedup roadmap covers all 7 required topics."""
    docs = find_tier3_roadmap_docs()
    assert docs, (
        "F30 violation: no Tier-3 architectural CI speedup roadmap Markdown document found under docs/ or benchmarks/"
    )
    failures: dict[str, list[str]] = {}
    for doc in docs:
        errs = _validate_tier3_roadmap_doc(doc)
        if not errs:
            return
        failures[doc.relative_to(REPO_ROOT).as_posix()] = errs
    raise AssertionError(f"F30 violation: no candidate roadmap satisfied quality/completeness checks: {failures}")
