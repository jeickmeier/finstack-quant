# ruff: noqa: S101
"""Tier 2 E2E Boundary, Corner Cases, and Zero-Weakening Negative Proofs covering F1-F30."""

from __future__ import annotations

import ast
import concurrent.futures
import hashlib
import importlib.util
import inspect
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import sys
import tomllib
from types import SimpleNamespace
from typing import Any

import pytest

from .harness import (
    BACKDATED_MTIME_NS,
    REPO_ROOT,
    backdate_mtime,
    cargo_metadata_no_deps,
    cargo_tree_features,
    collect_local_js_imports,
    find_pydoc_build_script,
    has_built_finstack_extension,
    load_mise_tasks,
    load_toml,
    load_yaml,
    make_docs_site_lesson,
    make_rustdoc_json,
    make_synthetic_notebook,
    parse_slice_gate_dry_run,
    read_jsonl,
    run_cmd,
    run_mise_task_stubbed,
    stage_fake_schema_generators,
    stage_script_repo,
    stage_synthetic_docs_site,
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


class _E2eFakeHost:
    """Module-level picklable synthetic host class whose example() passes but documented_instances() fails.

    Examples:
        >>> _E2eFakeHost.invalid()
    """

    def __init__(self, count: int) -> None:
        """Create a synthetic host instance."""
        self.count = count

    @classmethod
    def example(cls) -> _E2eFakeHost:
        """Return a valid example instance."""
        return cls(1)

    @classmethod
    def invalid(cls) -> _E2eFakeHost:
        """Return an instance that violates the schema minimum constraint."""
        return cls(-5)

    def to_json(self) -> str:
        """Serialize to JSON."""
        return json.dumps({"count": self.count})


# ---------------------------------------------------------------------------
# F1-F3: Generators write-on-change, missing target, drift, corrupt input, orphans
# ---------------------------------------------------------------------------


def test_f1_generators_write_on_change_missing_and_corrupt_input(tmp_path: Path) -> None:
    """Verify F1 generators detect drift without mutating on --check, rewrite on drift/missing, and fail on corrupt input."""
    # 1. generate_embedded_defaults.py
    emb_root = tmp_path / "embedded"
    for rel in EMBEDDED_DEFAULT_INPUTS:
        dst = emb_root / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel, dst)
    emb_script = str(REPO_ROOT / "scripts" / "generate_embedded_defaults.py")
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root)]).returncode == 0
    emb_target = emb_root / "finstack-quant/margin/src/registry/generated_defaults.rs"
    good_bytes = emb_target.read_bytes()
    emb_target.write_text("// tampered\n", encoding="utf-8")
    backdate_mtime(emb_target)
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root), "--check"]).returncode != 0
    assert emb_target.read_text(encoding="utf-8") == "// tampered\n"
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root)]).returncode == 0
    assert emb_target.read_bytes() == good_bytes
    assert emb_target.stat().st_mtime_ns > BACKDATED_MTIME_NS
    emb_target.unlink()
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root), "--check"]).returncode != 0
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root)]).returncode == 0
    assert emb_target.read_bytes() == good_bytes
    (emb_root / EMBEDDED_DEFAULT_INPUTS[0]).write_text("{corrupt json", encoding="utf-8")
    assert run_cmd([sys.executable, emb_script, "--root", str(emb_root)]).returncode != 0

    # 2. sync_generated_ts_index.py
    ts_dir = tmp_path / "ts_barrels"
    (ts_dir / "alpha").mkdir(parents=True)
    (ts_dir / "alpha" / "alpha.ts").write_text("export interface Alpha { a: number; }\n", encoding="utf-8")
    sync_script = str(REPO_ROOT / "scripts" / "sync_generated_ts_index.py")
    assert run_cmd([sys.executable, sync_script, "--directory", str(ts_dir)]).returncode == 0
    barrel = ts_dir / "index.ts"
    barrel_bytes = barrel.read_bytes()
    barrel.write_text("// stale\n", encoding="utf-8")
    backdate_mtime(barrel)
    assert run_cmd([sys.executable, sync_script, "--directory", str(ts_dir), "--check"]).returncode != 0
    assert barrel.read_text(encoding="utf-8") == "// stale\n"
    assert run_cmd([sys.executable, sync_script, "--directory", str(ts_dir)]).returncode == 0
    assert barrel.read_bytes() == barrel_bytes
    assert barrel.stat().st_mtime_ns > BACKDATED_MTIME_NS
    barrel.unlink()
    assert run_cmd([sys.executable, sync_script, "--directory", str(ts_dir), "--check"]).returncode != 0
    assert run_cmd([sys.executable, sync_script, "--directory", str(ts_dir)]).returncode == 0
    assert barrel.is_file()

    # 3. generate_python_wire_types.py (synthetic 2-crate workspace)
    py_ws = stage_synthetic_schema_workspace(tmp_path / "py_ws")
    py_out = py_ws / "_wire"
    py_script = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")
    assert run_cmd([sys.executable, py_script, "--out", str(py_out)], cwd=py_ws).returncode == 0
    alpha_pyi = py_out / "alpha.pyi"
    alpha_bytes = alpha_pyi.read_bytes()
    alpha_pyi.write_text("# drifted\n", encoding="utf-8")
    backdate_mtime(alpha_pyi)
    assert run_cmd([sys.executable, py_script, "--out", str(py_out), "--check"], cwd=py_ws).returncode != 0
    assert alpha_pyi.read_text(encoding="utf-8") == "# drifted\n"
    assert run_cmd([sys.executable, py_script, "--out", str(py_out)], cwd=py_ws).returncode == 0
    assert alpha_pyi.read_bytes() == alpha_bytes
    assert alpha_pyi.stat().st_mtime_ns > BACKDATED_MTIME_NS
    alpha_pyi.unlink()
    assert run_cmd([sys.executable, py_script, "--out", str(py_out), "--check"], cwd=py_ws).returncode != 0
    assert run_cmd([sys.executable, py_script, "--out", str(py_out)], cwd=py_ws).returncode == 0
    assert alpha_pyi.is_file()

    # 4. generate-contract-types.mjs, generate-wire-type-fields.mjs, gen-facade-dts.mjs
    wasm_ws = stage_synthetic_schema_workspace(tmp_path / "wasm_ws")
    wasm_pkg = stage_wasm_package_copy(wasm_ws)
    contract_mjs = str(wasm_pkg / "scripts" / "generate-contract-types.mjs")
    assert run_cmd(["node", contract_mjs], cwd=wasm_pkg).returncode == 0
    ts_alpha = wasm_pkg / "types" / "generated" / "alpha" / "alpha.ts"
    ts_alpha_bytes = ts_alpha.read_bytes()
    ts_alpha.write_text("// drifted\n", encoding="utf-8")
    backdate_mtime(ts_alpha)
    assert run_cmd(["node", contract_mjs, "--check"], cwd=wasm_pkg).returncode != 0
    assert ts_alpha.read_text(encoding="utf-8") == "// drifted\n"
    assert run_cmd(["node", contract_mjs], cwd=wasm_pkg).returncode == 0
    assert ts_alpha.read_bytes() == ts_alpha_bytes
    assert ts_alpha.stat().st_mtime_ns > BACKDATED_MTIME_NS
    ts_alpha.unlink()
    assert run_cmd(["node", contract_mjs, "--check"], cwd=wasm_pkg).returncode != 0
    assert run_cmd(["node", contract_mjs], cwd=wasm_pkg).returncode == 0
    assert ts_alpha.is_file()

    # generate-wire-type-fields.mjs drift & conflict (requires TS barrels first so cross-crate imports resolve)
    assert run_cmd([sys.executable, sync_script, "--directory", str(wasm_pkg / "types" / "generated")]).returncode == 0
    (wasm_pkg / "src").mkdir(exist_ok=True)
    (wasm_pkg / "src" / "prelude.d.ts").write_text(
        "export interface PreludeType { flag: boolean; }\n", encoding="utf-8"
    )
    fields_mjs = str(wasm_pkg / "scripts" / "generate-wire-type-fields.mjs")
    assert run_cmd(["node", fields_mjs], cwd=wasm_pkg).returncode == 0
    fields_out = wasm_pkg / "wire-type-fields.json"
    fields_bytes = fields_out.read_bytes()
    fields_out.write_text("{}\n", encoding="utf-8")
    backdate_mtime(fields_out)
    assert run_cmd(["node", fields_mjs, "--check"], cwd=wasm_pkg).returncode != 0
    assert fields_out.read_text(encoding="utf-8") == "{}\n"
    assert run_cmd(["node", fields_mjs], cwd=wasm_pkg).returncode == 0
    assert fields_out.read_bytes() == fields_bytes
    assert fields_out.stat().st_mtime_ns > BACKDATED_MTIME_NS
    # Conflicting direct fields in two TS files must fail non-zero.
    (wasm_pkg / "src" / "prelude.d.ts").write_text(
        "export interface AlphaSpec { otherField: number; }\n", encoding="utf-8"
    )
    assert run_cmd(["node", fields_mjs], cwd=wasm_pkg).returncode != 0

    # gen-facade-dts.mjs drift & missing pkg d.ts
    dts_pkg = stage_wasm_package_copy(tmp_path / "dts_ws")
    (dts_pkg / "pkg").mkdir(exist_ok=True)
    (dts_pkg / "exports").mkdir(exist_ok=True)
    (dts_pkg / "pkg" / "finstack_quant_wasm.d.ts").write_text(
        "/** Ping. */\nexport function ping(): number;\nexport default function init(): Promise<void>;\n",
        encoding="utf-8",
    )
    (dts_pkg / "exports" / "core.js").write_text(
        "import * as wasm from '../pkg/finstack_quant_wasm.js';\n"
        "/** Core. */\nexport const core = { ping: wasm.ping };\n",
        encoding="utf-8",
    )
    (dts_pkg / "index.js").write_text(
        "export { default } from './pkg/finstack_quant_wasm.js';\nexport { core } from './exports/core.js';\n",
        encoding="utf-8",
    )
    dts_mjs = str(dts_pkg / "scripts" / "gen-facade-dts.mjs")
    assert run_cmd(["node", dts_mjs], cwd=dts_pkg).returncode == 0
    idx_dts = dts_pkg / "index.d.ts"
    idx_bytes = idx_dts.read_bytes()
    idx_dts.write_text("// stale\n", encoding="utf-8")
    backdate_mtime(idx_dts)
    assert run_cmd(["node", dts_mjs, "--check"], cwd=dts_pkg).returncode != 0
    assert idx_dts.read_text(encoding="utf-8") == "// stale\n"
    assert run_cmd(["node", dts_mjs], cwd=dts_pkg).returncode == 0
    assert idx_dts.read_bytes() == idx_bytes
    assert idx_dts.stat().st_mtime_ns > BACKDATED_MTIME_NS
    (dts_pkg / "pkg" / "finstack_quant_wasm.d.ts").unlink()
    assert run_cmd(["node", dts_mjs], cwd=dts_pkg).returncode != 0

    # 5. generation_digest.py drift + missing manifest
    dig_root = tmp_path / "dig_ws"
    (dig_root / "gen").mkdir(parents=True)
    (dig_root / "gen" / "a.txt").write_text("hello\n", encoding="utf-8")
    manifest = dig_root / "manifest.txt"
    dig_script = str(REPO_ROOT / "scripts" / "generation_digest.py")
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--write-manifest",
            "gen",
        ]).returncode
        == 0
    )
    manifest.write_text("stale.txt\n", encoding="utf-8")
    backdate_mtime(manifest)
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--check-manifest",
            "gen",
        ]).returncode
        == 2
    )
    assert manifest.read_text(encoding="utf-8") == "stale.txt\n"
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--write-manifest",
            "gen",
        ]).returncode
        == 0
    )
    assert manifest.stat().st_mtime_ns > BACKDATED_MTIME_NS


def test_f2_python_wire_codegen_errors_and_orphan_handling(tmp_path: Path) -> None:
    """Verify generate_python_wire_types.py fails on conflicting $defs, broken $ref, and flags/prunes orphan .pyi."""
    script = str(REPO_ROOT / "scripts" / "generate_python_wire_types.py")

    ws_conflict = stage_synthetic_schema_workspace(tmp_path / "conflict", conflict_def=True)
    r_conf = run_cmd([sys.executable, script, "--out", str(ws_conflict / "_wire")], cwd=ws_conflict)
    assert r_conf.returncode != 0

    ws_ref = stage_synthetic_schema_workspace(tmp_path / "broken_ref", broken_ref=True)
    r_ref = run_cmd([sys.executable, script, "--out", str(ws_ref / "_wire")], cwd=ws_ref)
    assert r_ref.returncode != 0

    ws_ok = stage_synthetic_schema_workspace(tmp_path / "orphan")
    out_dir = ws_ok / "_wire"
    assert run_cmd([sys.executable, script, "--out", str(out_dir)], cwd=ws_ok).returncode == 0
    orphan = out_dir / "obsolete.pyi"
    orphan.write_text("# orphan\n", encoding="utf-8")
    chk = run_cmd([sys.executable, script, "--out", str(out_dir), "--check"], cwd=ws_ok)
    assert chk.returncode != 0
    assert "obsolete.pyi" in (chk.stdout + chk.stderr)
    write = run_cmd([sys.executable, script, "--out", str(out_dir)], cwd=ws_ok)
    assert write.returncode == 0, write.stderr
    assert not orphan.exists()


def test_f3_ts_contract_codegen_errors_orphans_and_rust_fence_strip(tmp_path: Path) -> None:
    """Verify generate-contract-types.mjs catches conflicting $defs, broken $ref, prunes orphans, and strips ```rust."""
    ws_conflict = stage_synthetic_schema_workspace(tmp_path / "conflict", conflict_def=True)
    pkg_conflict = stage_wasm_package_copy(ws_conflict)
    assert (
        run_cmd(["node", str(pkg_conflict / "scripts" / "generate-contract-types.mjs")], cwd=pkg_conflict).returncode
        != 0
    )

    ws_ref = stage_synthetic_schema_workspace(tmp_path / "broken_ref", broken_ref=True)
    pkg_ref = stage_wasm_package_copy(ws_ref)
    assert run_cmd(["node", str(pkg_ref / "scripts" / "generate-contract-types.mjs")], cwd=pkg_ref).returncode != 0

    ws_fence = stage_synthetic_schema_workspace(tmp_path / "fence", rust_doc_fence=True)
    pkg_fence = stage_wasm_package_copy(ws_fence)
    r_fence = run_cmd(["node", str(pkg_fence / "scripts" / "generate-contract-types.mjs")], cwd=pkg_fence)
    assert r_fence.returncode == 0, r_fence.stderr
    emitted = (pkg_fence / "types" / "generated" / "alpha" / "alpha.ts").read_text(encoding="utf-8")
    assert "```rust" not in emitted

    # Orphan handling while preserving index.ts barrels.
    barrel = pkg_fence / "types" / "generated" / "index.ts"
    barrel.write_text("export * as alpha from './alpha/index.js';\n", encoding="utf-8")
    stale_ts = pkg_fence / "types" / "generated" / "stale" / "stale.ts"
    stale_ts.parent.mkdir(parents=True)
    stale_ts.write_text("export interface Stale {}\n", encoding="utf-8")
    assert (
        run_cmd(
            ["node", str(pkg_fence / "scripts" / "generate-contract-types.mjs"), "--check"], cwd=pkg_fence
        ).returncode
        != 0
    )
    assert run_cmd(["node", str(pkg_fence / "scripts" / "generate-contract-types.mjs")], cwd=pkg_fence).returncode == 0
    assert not stale_ts.exists()
    assert barrel.is_file()


# ---------------------------------------------------------------------------
# F4-F7: Zero-weakening negative proofs for Rust & schema static checkers
# ---------------------------------------------------------------------------


def test_f4_check_schema_residue_catches_all_categories(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify check_schema_residue.py catches all 8+ residue categories and preserves rejection-test exemption."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import check_schema_residue as csr

    stage_script_repo(tmp_path, ["check_schema_residue.py"])
    (tmp_path / "scripts" / "generated-artifacts.txt").write_text("", encoding="utf-8")
    for rel_path, _enum_name in csr.ENUM_NAMING_EXCEPTIONS:
        dst = tmp_path / rel_path
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel_path, dst)

    # Dynamically construct retired tokens so this test file itself never triggers check_schema_residue.py.
    retired_freq = '"' + "fr" + "eq" + '": 1'  # schema-rejection-test
    retired_hzd = '"' + "hazard_curve_" + "id" + '": "x"'  # schema-rejection-test
    retired_spd = '"' + "spread_" + "bps" + '": 5'  # schema-rejection-test
    retired_dc1 = '"' + "Act" + "360" + '"'  # schema-rejection-test
    retired_dc2 = '"' + "thirty_" + "360" + '"'  # schema-rejection-test
    retired_disc = '"' + "ty" + "pe" + '": "' + "Fixed" + "Rate" + '"'  # schema-rejection-test
    forbidden_impl = "impl " + "schemars::" + "JsonSchema for BadStruct {}"  # schema-rejection-test
    binding_bad = "serde_json::" + "from_str::<" + "Instrument" + "Json>(s);"  # schema-rejection-test

    # 1-3. Retired contract keys, day-count spellings, PascalCase discriminator in docs/
    (tmp_path / "docs").mkdir(parents=True, exist_ok=True)
    (tmp_path / "docs" / "bad.json").write_text(
        "{\n"
        f"  {retired_freq},\n"
        f"  {retired_hzd},\n"
        f"  {retired_spd},\n"
        f'  "day_count": {retired_dc1},\n'
        f'  "alt_dc": {retired_dc2},\n'
        f"  {retired_disc}\n"
        "}\n",
        encoding="utf-8",
    )

    # 4-6 & 9. Uncanonical serde enum, optional wire adapter without default, asymmetric bounded adapter, FORBIDDEN
    bad_rs = tmp_path / "finstack-quant" / "demo" / "src" / "bad.rs"
    bad_rs.parent.mkdir(parents=True, exist_ok=True)
    bad_rs.write_text(
        "#[derive(Serialize, Deserialize)]\n"
        "pub enum BadWire { Alpha }\n"
        "pub struct BadFields {\n"
        '    #[serde(with = "wire::optional_date")]\n'
        "    pub d: Option<Date>,\n"
        '    #[serde(deserialize_with = "deserialize_positive_f64")]\n'
        "    pub x: f64,\n"
        "}\n"
        f"{forbidden_impl}\n",
        encoding="utf-8",
    )

    # 9b. BINDING_FORBIDDEN in finstack-quant-py/src
    bad_py_rs = tmp_path / "finstack-quant-py" / "src" / "bad.rs"
    bad_py_rs.parent.mkdir(parents=True, exist_ok=True)
    bad_py_rs.write_text(f"pub fn f(s: &str) {{ let _ = {binding_bad} }}\n", encoding="utf-8")

    # 7 & 8 & 9c. Undeclared enum spelling, conflicting $defs, positional $defs collision
    s1 = tmp_path / "finstack-quant" / "alpha" / "schemas" / "alpha" / "1" / "one.schema.json"
    s2 = tmp_path / "finstack-quant" / "beta" / "schemas" / "beta" / "1" / "two.schema.json"
    s1.parent.mkdir(parents=True, exist_ok=True)
    s2.parent.mkdir(parents=True, exist_ok=True)
    s1.write_text(
        json.dumps({
            "$id": "https://finstack_quant.dev/schemas/alpha/1/one.schema.json",
            "type": "object",
            "$defs": {
                "Severity": {"type": "string", "enum": ["low"]},
                "Foo": {"type": "string"},
                "Foo2": {"type": "integer"},
                "BadDc": {
                    "description": "Use `act/360` for money market.",
                    "oneOf": [{"const": "act_360"}],
                },
            },
        }),
        encoding="utf-8",
    )
    s2.write_text(
        json.dumps({
            "$id": "https://finstack_quant.dev/schemas/beta/1/two.schema.json",
            "type": "object",
            "$defs": {
                "Severity": {"type": "integer"},
            },
        }),
        encoding="utf-8",
    )

    res = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_schema_residue.py")], cwd=tmp_path)
    assert res.returncode == 1
    out = res.stdout + res.stderr
    expected_snippets = [
        "retired JSON contract key",
        "retired persisted day-count spelling",
        "retired PascalCase type discriminator",
        "lacks canonical snake_case naming",
        "lacks a serde default",
        "without serialize_positive_f64",
        "description advertises 'act/360'",
        "describes 2 different types",
        "manual JsonSchema impl",
        "InstrumentJson",
        "Foo2",
    ]
    for snippet in expected_snippets:
        assert snippet in out, f"F4 zero-weakening violation: missing diagnostic `{snippet}` in:\n{out}"

    # Verify `# schema-rejection-test` exemption still allows intentional rejection fixtures.
    exempt_root = tmp_path / "exempt"
    stage_script_repo(exempt_root, ["check_schema_residue.py"])
    (exempt_root / "scripts" / "generated-artifacts.txt").write_text("", encoding="utf-8")
    for rel_path, _enum_name in csr.ENUM_NAMING_EXCEPTIONS:
        dst = exempt_root / rel_path
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / rel_path, dst)
    (exempt_root / "docs").mkdir(parents=True, exist_ok=True)
    (exempt_root / "docs" / "exempt.py").write_text(
        f"BAD = '{retired_freq}'  # schema-rejection-test\n",  # schema-rejection-test
        encoding="utf-8",
    )
    ex_res = run_cmd([sys.executable, str(exempt_root / "scripts" / "check_schema_residue.py")], cwd=exempt_root)
    assert ex_res.returncode == 0, ex_res.stdout + ex_res.stderr


def test_f5_serde_audit_catches_missing_traits_stale_allowlist_inline_mod_and_bad_root(tmp_path: Path) -> None:
    """Verify scripts.serde_audit detects missing derives, stale allowlist, inline mods, and bad root exit 2."""
    from scripts.serde_audit import ExceptionEntry, audit_workspace

    ws = tmp_path / "ws"
    for crate, code in (
        (
            "alpha",
            "pub struct UnapprovedSpec { pub x: i32 }\n#[derive(Serialize)]\npub struct PartialResult { pub y: f64 }\n",
        ),
        (
            "beta",
            "pub mod live {\n    pub struct BadSpec { pub z: i32 }\n}\n"
            '#[cfg(feature = "extra")]\npub mod disabled {\n    pub struct HiddenSpec { pub h: i32 }\n}\n',
        ),
        (
            "gamma",
            "#[derive(Serialize, Deserialize, JsonSchema)]\npub struct GoodSpec { pub ok: bool }\n",
        ),
    ):
        cdir = ws / "finstack-quant" / crate
        (cdir / "src").mkdir(parents=True)
        (cdir / "Cargo.toml").write_text(
            f'[package]\nname = "finstack-quant-{crate}"\nversion = "0.1.0"\n\n'
            f'[lib]\nname = "finstack_quant_{crate}"\n',
            encoding="utf-8",
        )
        (cdir / "src" / "lib.rs").write_text(code, encoding="utf-8")

    stale_entry = ExceptionEntry(
        crate="finstack-quant-gamma",
        path="src/lib.rs",
        type_name="NonExistentSpec",
        category="non-contract",
        rationale="intentional stale test entry",
        allowed_missing=frozenset({"JsonSchema"}),
    )
    report = audit_workspace(ws, allowlist=(stale_entry,))
    assert report.failed
    diag_names = {d.type_name for d in report.diagnostics}
    assert "UnapprovedSpec" in diag_names
    assert "PartialResult" in diag_names
    assert "BadSpec" in diag_names
    assert "HiddenSpec" not in diag_names, "disabled #[cfg(feature = ...)] inline mod must remain masked"
    assert report.stale_exceptions, "stale allowlist entry was not detected"

    cli = run_cmd([sys.executable, "-m", "scripts.serde_audit", "--check", "--root", str(ws)])
    assert cli.returncode == 1
    assert "UnapprovedSpec" in cli.stdout

    empty_root = tmp_path / "empty_root"
    empty_root.mkdir()
    bad_cli = run_cmd([sys.executable, "-m", "scripts.serde_audit", "--check", "--root", str(empty_root)])
    assert bad_cli.returncode == 2
    (empty_root / "finstack-quant").mkdir()
    no_crates_cli = run_cmd([sys.executable, "-m", "scripts.serde_audit", "--check", "--root", str(empty_root)])
    assert no_crates_cli.returncode == 2


def test_f6_check_lint_suppressions_catches_all_six_lints_and_both_test_file_patterns(tmp_path: Path) -> None:
    """Verify check_lint_suppressions.py catches all 6 FORBIDDEN lints and both *_tests.rs and tests_*.rs."""
    stage_script_repo(tmp_path, ["check_lint_suppressions.py"])
    src = tmp_path / "finstack-quant" / "core" / "src"
    src.mkdir(parents=True)
    (src / "lib.rs").write_text(
        "#![allow(missing_docs)]\n"
        "#[allow(dead_code)]\npub fn f1() {}\n"
        "#[expect(unused_imports)]\npub fn f2() {}\n"
        "#[cfg_attr(not(test), allow(clippy::expect_used))]\npub fn f3() {}\n"
        "#[allow(clippy /* x */ :: unwrap_used)]\npub fn f4() {}\n"
        "#[allow(clippy::too_many_arguments)]\npub fn f5() {}\n",
        encoding="utf-8",
    )
    (src / "foo_tests.rs").write_text("fn t1() {}\n", encoding="utf-8")
    (src / "tests_foo.rs").write_text("fn t2() {}\n", encoding="utf-8")

    res = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_lint_suppressions.py")], cwd=tmp_path)
    assert res.returncode == 1
    combined = res.stdout + res.stderr
    for expected in (
        "missing_docs",
        "dead_code",
        "unused_imports",
        "clippy::expect_used",
        "clippy::unwrap_used",
        "clippy::too_many_arguments",
        "foo_tests.rs",
        "tests_foo.rs",
    ):
        assert expected in combined, f"F6 zero-weakening violation: missed `{expected}` in:\n{combined}"

    rep = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_lint_suppressions.py"), "--report"], cwd=tmp_path)
    assert rep.returncode == 0
    assert "clippy::unwrap_used" in (rep.stdout + rep.stderr)


def test_f7_rust_static_scanners_catch_all_violations(tmp_path: Path) -> None:
    """Verify check_recalibration_boundary, check_mod_rs_purity, and check_wasm_boundary catch every injected violation."""
    stage_script_repo(
        tmp_path,
        ["check_recalibration_boundary.py", "check_mod_rs_purity.py", "check_wasm_boundary.py"],
    )

    # 1. check_recalibration_boundary.py
    cal_file = tmp_path / "finstack-quant" / "calibration" / "src" / "solver" / "fit.rs"
    cal_file.parent.mkdir(parents=True)
    cal_file.write_text(
        "pub fn run() {\n"
        "    let _a = CachedRecalibrationProvider::new();\n"
        "    let _b = with_recalibration_provider();\n"
        "    let _c = recalibration_provider();\n"
        "    let _d = pricing_options();\n"
        "}\n",
        encoding="utf-8",
    )
    r_cal = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_recalibration_boundary.py")], cwd=tmp_path)
    assert r_cal.returncode == 1
    cal_out = r_cal.stdout + r_cal.stderr
    for token in (
        "CachedRecalibrationProvider",
        "with_recalibration_provider",
        "recalibration_provider",
        "pricing_options",
    ):
        assert token in cal_out

    # 2. check_mod_rs_purity.py (separate raw-string non-FP + all 8 exact violation categories)
    mod_file = tmp_path / "finstack-quant" / "core" / "src" / "badmod" / "mod.rs"
    mod_file.parent.mkdir(parents=True)
    mod_file.write_text(
        "use a::*;\n"
        "use crate::u1;\nuse crate::u2;\nuse crate::u3;\nuse crate::u4;\n"
        "pub fn real_leak() {}\n"
        "pub struct BadStruct;\n"
        "const BAD_CONST: usize = 1;\n"
        "#[cfg(test)]\nmod tests {}\n",
        encoding="utf-8",
    )
    rawdoc_mod = tmp_path / "finstack-quant" / "core" / "src" / "rawdoc_only" / "mod.rs"
    rawdoc_mod.parent.mkdir(parents=True)
    rawdoc_mod.write_text(
        '#[doc = r#"fn fake_in_raw_string() {} struct FakeStruct; const FAKE_CONST: usize = 1;"#]\npub mod sub;\n',
        encoding="utf-8",
    )
    mixed_base = tmp_path / "finstack-quant" / "core" / "src"
    (mixed_base / "foo.rs").write_text("pub mod sub;\n", encoding="utf-8")
    (mixed_base / "foo").mkdir(exist_ok=True)
    (mixed_base / "foo" / "sub.rs").write_text("pub fn f() {}\n", encoding="utf-8")
    (mixed_base / "tests.rs").write_text("// tests\n", encoding="utf-8")
    (mixed_base / "tests").mkdir(exist_ok=True)
    (mixed_base / "tests" / "a.rs").write_text("// tests\n", encoding="utf-8")

    r_mod = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_mod_rs_purity.py")], cwd=tmp_path)
    assert r_mod.returncode == 1
    mod_out = r_mod.stdout + r_mod.stderr
    assert "rawdoc_only/mod.rs" not in mod_out, f"F7 false positive on raw string doc:\n{mod_out}"
    for expected in (
        "private glob `use ...::*;` in mod.rs",
        "`fn` item in mod.rs",
        "`struct` item in mod.rs",
        "`const` item in mod.rs",
        "inline #[cfg(test)] mod `tests` in mod.rs",
        "private `use` statements in mod.rs",
        "foo.rs: mixed module root alongside `foo/`",
        "tests.rs: mixed module root alongside `tests/`",
    ):
        assert expected in mod_out, (
            f"F7 zero-weakening violation: check_mod_rs_purity.py missed `{expected}` in:\n{mod_out}"
        )
    assert (
        run_cmd(
            [sys.executable, str(tmp_path / "scripts" / "check_mod_rs_purity.py"), "--report"], cwd=tmp_path
        ).returncode
        == 0
    )

    # 3. check_wasm_boundary.py (separate serializer and error files + comment non-FP + all 5 error patterns)
    wasm_ser = tmp_path / "finstack-quant-wasm" / "src" / "api" / "core" / "bad_ser.rs"
    wasm_ser.parent.mkdir(parents=True)
    wasm_ser.write_text("pub fn s() { let _ = serde_wasm_bindgen::to_value(&1); }\n", encoding="utf-8")
    wasm_err = tmp_path / "finstack-quant-wasm" / "src" / "api" / "core" / "bad_err.rs"
    wasm_err.write_text(
        '// JsValue::from_str("commented_out_should_ignore")\n'
        'pub fn e1() -> JsValue { JsValue::from_str("bad") }\n'
        'pub fn e2() -> js_sys::Error { js_sys::Error::new("bad") }\n'
        'pub fn e3() -> Result<(), JsValue> { Err(JsValue::from("bad")) }\n'
        'pub fn e4() -> JsValue { JsValue::from(format!("bad")) }\n'
        "pub fn e5() -> Result<f64, String> { Ok(1.0) }\n",
        encoding="utf-8",
    )
    wasm_non_api = tmp_path / "finstack-quant-wasm" / "src" / "helper.rs"
    wasm_non_api.write_text("pub fn h() { let _ = serde_wasm_bindgen::to_value(&2); }\n", encoding="utf-8")
    r_wasm = run_cmd([sys.executable, str(tmp_path / "scripts" / "check_wasm_boundary.py")], cwd=tmp_path)
    assert r_wasm.returncode == 1
    wasm_out = r_wasm.stdout + r_wasm.stderr
    assert "to_js_value" in wasm_out
    assert "to_js_err" in wasm_out
    assert "api/core/bad_ser.rs" in wasm_out
    assert "api/core/bad_err.rs" in wasm_out
    assert "helper.rs" in wasm_out
    assert "commented_out_should_ignore" not in wasm_out
    for err_marker in (
        "JsValue::from_str",
        "js_sys::Error::new",
        "Err(JsValue::from",
        "JsValue::from(format!",
        "Result<f64, String>",
    ):
        assert err_marker in wasm_out, (
            f"F7 zero-weakening violation: check_wasm_boundary.py missed `{err_marker}` in:\n{wasm_out}"
        )


# ---------------------------------------------------------------------------
# F8-F11: Python checkers, WASM lint caches, gen-check/schema-gen, check_text_format
# ---------------------------------------------------------------------------


def test_f8_python_checkers_catch_violations_and_concurrent_failure_propagates(tmp_path: Path) -> None:
    """Verify all 3 Python doc/PyO3/form checkers catch violations and python-lint propagates any single failure."""
    # 1. check_python_api_input_docs.py (copied into tmp_path so relative_to(REPO_ROOT) works cleanly)
    doc_repo = tmp_path / "doc_repo"
    stage_script_repo(doc_repo, ["check_python_api_input_docs.py"])
    bad_stub = doc_repo / "finstack-quant-py" / "finstack_quant" / "bad_api.pyi"
    bad_stub.parent.mkdir(parents=True)
    bad_stub.write_text(
        '"""Synthetic API stub."""\n\n'
        "def compute_rate(rate: float, tenor: float) -> float:\n"
        '    """Compute a synthetic rate.\n\n'
        "    Parameters\n"
        "    ----------\n"
        "    rate : float\n"
        "        The input value.\n"
        '    """\n'
        "    ...\n",
        encoding="utf-8",
    )
    r_doc = run_cmd(
        [sys.executable, str(doc_repo / "scripts" / "check_python_api_input_docs.py"), str(bad_stub)], cwd=doc_repo
    )
    assert r_doc.returncode == 1
    doc_err = r_doc.stdout + r_doc.stderr
    assert "tenor" in doc_err
    assert "rate" in doc_err
    bad_txt = doc_repo / "not_a_stub.txt"
    bad_txt.write_text("hi\n", encoding="utf-8")
    assert (
        run_cmd(
            [sys.executable, str(doc_repo / "scripts" / "check_python_api_input_docs.py"), str(bad_txt)], cwd=doc_repo
        ).returncode
        == 2
    )

    # 2. check_pyo3_no_inline_docs.py
    bad_pyo3 = tmp_path / "bad_pyo3.rs"
    bad_pyo3.write_text(
        "/// Inline doc on pyclass\n#[pyclass]\npub struct PyFoo {\n"
        "    /// Inline doc on field\n    #[pyo3(get)]\n    pub x: f64,\n}\n"
        "#[pymethods]\nimpl PyFoo {\n    /// Inline method doc\n    fn bar(&self) {}\n}\n"
        "/// Inline function doc\n#[pyfunction]\npub fn baz() {}\n"
        'const MODULE_DOC: &str = "inline";\n'
        'fn reg(m: &Bound<PyModule>) { m.setattr("__doc__", "inline"); }\n'
        'create_exception!(m, MyErr, PyException, "inline err");\n',
        encoding="utf-8",
    )
    r_pyo3 = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_pyo3_no_inline_docs.py"), str(bad_pyo3)])
    assert r_pyo3.returncode == 1
    assert "7 inline doc finding(s)" in r_pyo3.stdout, (
        f"F8 zero-weakening violation: expected 7 PyO3 inline doc findings:\n{r_pyo3.stdout}{r_pyo3.stderr}"
    )
    escaped = re.escape(str(bad_pyo3))
    for label, pattern in (
        ("pyclass PyFoo", rf"{escaped}:1: PyFoo:"),
        ("pyo3(get) field x", rf"{escaped}:4: (?:pub|x):"),
        ("pymethods bar", rf"{escaped}:10: bar:"),
        ("pyfunction baz", rf"{escaped}:13: baz:"),
        ("const MODULE_DOC", rf"{escaped}:16: MODULE_DOC:"),
        ("setattr __doc__", rf"{escaped}:17: module __doc__:"),
        ("create_exception! MyErr", rf"{escaped}:18: create_exception!:"),
    ):
        assert re.search(pattern, r_pyo3.stderr), (
            f"F8 zero-weakening violation: check_pyo3_no_inline_docs.py missed `{label}` in:\n{r_pyo3.stderr}"
        )
    assert (
        run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "check_pyo3_no_inline_docs.py"), str(bad_txt)]).returncode
        == 2
    )

    # 3. check_python_input_forms.py
    forms_dir = tmp_path / "forms"
    forms_dir.mkdir()
    (forms_dir / "bad.pyi").write_text(
        "from typing import Any, TypedDict\n\n"
        "class Spec:\n    pass\n\n"
        "class BadDict(TypedDict):\n    x: int\n\n"
        "def accept(spec: Spec | str, opts: dict[str, Any]) -> None: ...\n"
        "def dump_json() -> str: ...\n",
        encoding="utf-8",
    )
    r_forms = run_cmd([
        sys.executable,
        str(REPO_ROOT / "scripts" / "check_python_input_forms.py"),
        "--stub-root",
        str(forms_dir),
    ])
    assert r_forms.returncode == 1
    forms_err = r_forms.stdout + r_forms.stderr
    for diag in ("takes `str` beside Spec", "is named `*_json`", "dict of unnamed shape", "hand-written TypedDict"):
        assert diag in forms_err, f"F8 zero-weakening violation: missed `{diag}` in:\n{forms_err}"

    # 4. Concurrent error propagation across all 5 python-lint checks
    for failing_token in (
        "ruff format",
        "ruff check",
        "check_python_api_input_docs.py",
        "check_pyo3_no_inline_docs.py",
        "check_python_input_forms.py",
    ):
        rc, _events, _out, _err = run_mise_task_stubbed(
            tmp_path / f"fail_{abs(hash(failing_token))}",
            "python-lint",
            fail_match=failing_token,
        )
        assert rc != 0, f"F8 violation: python-lint swallowed failure in `{failing_token}`"


def test_f9_wasm_lint_warm_cache_invalidation_corrupt_cache_and_failure_propagation(tmp_path: Path) -> None:
    """Verify warm ESLint/Prettier caches invalidate on edits, handle corrupt caches, and wasm-lint propagates errors."""
    wasm_pkg = stage_wasm_package_copy(tmp_path / "iso", copy_lint_configs=True)
    sample = wasm_pkg / "exports" / "sample.js"
    sample.parent.mkdir(parents=True, exist_ok=True)
    clean_js = "export const sample = { value: 1 };\n"
    sample.write_text(clean_js, encoding="utf-8")

    # Warm caches
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode == 0
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode == 0

    # ESLint violation invalidates warm cache
    sample.write_text("var bad = 1;\ndebugger;\nexport const sample = { bad };\n", encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode != 0

    # check-exports-boundary.mjs arithmetic violation fails lint even when ESLint passes
    sample.write_text("export const bad = (a, b) => a * b;\n", encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode != 0

    # Prettier formatting violation invalidates warm cache
    sample.write_text("export   const   sample={value:1}\n", encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode != 0

    # Restore clean JS and corrupt any cache files found inside tmp_path/iso
    sample.write_text(clean_js, encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode == 0
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg).returncode == 0

    cache_files = [
        p
        for p in wasm_pkg.rglob("*")
        if p.is_file() and (".cache" in p.parts or "eslintcache" in p.name or "prettiercache" in p.name)
    ]
    eslint_caches = [p for p in cache_files if "eslint" in p.as_posix().lower()]
    prettier_caches = [p for p in cache_files if "prettier" in p.as_posix().lower()]
    assert eslint_caches, f"F9 violation: expected ESLint cache file inside {wasm_pkg}, found {cache_files}"
    assert prettier_caches, f"F9 violation: expected Prettier cache file inside {wasm_pkg}, found {cache_files}"

    tested_eslint = False
    for cache_file in eslint_caches:
        cache_file.write_bytes(b"\x00NOT_JSON{{")
        rec_lint = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg)
        if rec_lint.returncode != 0:
            cache_file.unlink()
            rec_lint = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "lint"], cwd=wasm_pkg)
        assert rec_lint.returncode == 0, rec_lint.stdout + rec_lint.stderr
        tested_eslint = True
    assert tested_eslint

    tested_prettier = False
    for cache_file in prettier_caches:
        cache_file.write_bytes(b"\x00NOT_JSON{{")
        bad_fmt = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg)
        if bad_fmt.returncode != 0:
            cache_file.unlink()
            rec_fmt = run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg)
            assert rec_fmt.returncode == 0, rec_fmt.stdout + rec_fmt.stderr
        tested_prettier = True
    assert tested_prettier

    # Injected formatting violation MUST still fail after corrupt-cache recovery.
    sample.write_text("export   const   sample={value:1}\n", encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode != 0, (
        "F9 violation: Prettier missed formatting error after corrupt-cache recovery"
    )
    sample.write_text(clean_js, encoding="utf-8")
    assert run_cmd(["npm", "--prefix", str(wasm_pkg), "run", "format"], cwd=wasm_pkg).returncode == 0

    # Concurrent failure propagation in mise.toml wasm-lint
    for failing_token in ("run format", "run lint", "check_wasm_boundary.py"):
        rc, _events, _out, _err = run_mise_task_stubbed(
            tmp_path / f"wfail_{abs(hash(failing_token))}",
            "wasm-lint",
            fail_match=failing_token,
        )
        assert rc != 0, f"F9 violation: wasm-lint swallowed failure in `{failing_token}`"


def test_f10_gen_check_digest_schema_generation_negatives_and_standalone_cargo(tmp_path: Path) -> None:
    """Verify generation_digest, check_schema_generation negative cases, and standalone Cargo safety."""
    dig_script = str(REPO_ROOT / "scripts" / "generation_digest.py")
    dig_root = tmp_path / "dig"
    (dig_root / "gen").mkdir(parents=True)
    (dig_root / "gen" / "a.json").write_text("{}\n", encoding="utf-8")
    manifest = dig_root / "manifest.txt"
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--check-manifest",
            "gen",
        ]).returncode
        == 2
    )
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--write-manifest",
            "gen",
        ]).returncode
        == 0
    )
    orig_manifest = manifest.read_bytes()
    (dig_root / "gen" / "extra.json").write_text("{}\n", encoding="utf-8")
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--check-manifest",
            "gen",
        ]).returncode
        == 2
    )
    assert manifest.read_bytes() == orig_manifest
    (dig_root / "gen" / "extra.json").unlink()
    (dig_root / "gen" / "a.json").unlink()
    assert (
        run_cmd([
            sys.executable,
            dig_script,
            "--root",
            str(dig_root),
            "--manifest",
            str(manifest),
            "--check-manifest",
            "gen",
        ]).returncode
        == 2
    )
    assert manifest.read_bytes() == orig_manifest

    # check_schema_generation.py negative cases using fake generators
    r_nd, bin_nd = stage_fake_schema_generators(tmp_path / "nd", nondeterministic=True)
    res_nd = run_cmd(
        [sys.executable, str(r_nd / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_nd)], cwd=r_nd
    )
    assert res_nd.returncode != 0
    assert "independent schema generation trees differ" in (res_nd.stdout + res_nd.stderr)

    r_drift, bin_drift = stage_fake_schema_generators(tmp_path / "drift")
    (r_drift / "finstack-quant" / "core" / "schemas" / "core" / "1" / "item.schema.json").write_text(
        json.dumps({"$id": "https://finstack_quant.dev/schemas/core/1/item.schema.json", "drifted": True}) + "\n",
        encoding="utf-8",
    )
    res_drift = run_cmd(
        [sys.executable, str(r_drift / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_drift)],
        cwd=r_drift,
    )
    assert res_drift.returncode != 0
    assert "checked-in" in (res_drift.stdout + res_drift.stderr)

    r_orphan, bin_orphan = stage_fake_schema_generators(tmp_path / "orphan")
    (r_orphan / "finstack-quant" / "core" / "schemas" / "core" / "1" / "extra.schema.json").write_text(
        "{}\n", encoding="utf-8"
    )
    res_orphan = run_cmd(
        [sys.executable, str(r_orphan / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_orphan)],
        cwd=r_orphan,
    )
    assert res_orphan.returncode != 0
    assert "registry mismatch" in (res_orphan.stdout + res_orphan.stderr)

    r_ref, bin_ref = stage_fake_schema_generators(tmp_path / "ref", broken_ref=True)
    res_ref = run_cmd(
        [sys.executable, str(r_ref / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_ref)],
        cwd=r_ref,
    )
    assert res_ref.returncode != 0
    assert "unresolved schema reference" in (res_ref.stdout + res_ref.stderr)

    r_dup, bin_dup = stage_fake_schema_generators(tmp_path / "dup", duplicate_id=True)
    res_dup = run_cmd(
        [sys.executable, str(r_dup / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_dup)],
        cwd=r_dup,
    )
    assert res_dup.returncode != 0
    assert "duplicate schema $id" in (res_dup.stdout + res_dup.stderr)

    r_unsort, bin_unsort = stage_fake_schema_generators(tmp_path / "unsort", unsorted_list=True)
    res_unsort = run_cmd(
        [sys.executable, str(r_unsort / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_unsort)],
        cwd=r_unsort,
    )
    assert res_unsort.returncode != 0
    assert "registry paths are not sorted" in (res_unsort.stdout + res_unsort.stderr)

    r_miss, bin_miss = stage_fake_schema_generators(tmp_path / "miss", omit_binary="gen_core_schemas")
    res_miss = run_cmd(
        [sys.executable, str(r_miss / "scripts" / "check_schema_generation.py"), "--bin-dir", str(bin_miss)], cwd=r_miss
    )
    assert res_miss.returncode != 0
    assert "gen-check" in (res_miss.stdout + res_miss.stderr)

    # Standalone tasks with clean env MUST still invoke cargo.
    for task_name in ("gen-check-contracts", "rust-check-schema-registry"):
        rc, events, _out, err = run_mise_task_stubbed(tmp_path / f"standalone_{task_name}", task_name)
        assert rc == 0, err
        assert any(e["kind"] == "tool" and e["name"] == "cargo" for e in events), (
            f"F10 safety violation: standalone `{task_name}` skipped Cargo build with clean env"
        )


def test_f11_check_text_format_negatives_binary_safety_and_per_check_exclusions(tmp_path: Path) -> None:
    """Verify check_text_format.py fails non-mutating, is binary-safe, and preserves per-check exclusions in combined mode."""
    script = str(REPO_ROOT / "scripts" / "check_text_format.py")
    for mode, bad_bytes in (
        ("trailing-whitespace", b"abc \n"),
        ("trailing-whitespace", b"abc\t\n"),
        ("end-of-file", b"abc"),
        ("end-of-file", b"abc\n\n"),
        ("lf", b"abc\r\n"),
        ("lf", b"abc\r"),
    ):
        probe = tmp_path / f"bad_{mode}_{len(bad_bytes)}.txt"
        probe.write_bytes(bad_bytes)
        res = run_cmd([sys.executable, script, mode, str(probe)])
        assert res.returncode == 1
        assert probe.read_bytes() == bad_bytes

    # Binary safety: never crash with UnicodeDecodeError
    binary = tmp_path / "sample.bin"
    binary.write_bytes(b"\x89PNG\x00\xff\n")
    for mode in ("trailing-whitespace", "end-of-file", "lf"):
        res_bin = run_cmd([sys.executable, script, mode, str(binary)])
        assert "UnicodeDecodeError" not in res_bin.stderr

    # Extract single combined hook from .pre-commit-config.yaml
    pre_commit = load_yaml(".pre-commit-config.yaml")
    text_hooks = [
        hook
        for repo in pre_commit.get("repos", [])
        for hook in repo.get("hooks", [])
        if "check_text_format.py" in str(hook.get("entry", ""))
    ]
    assert len(text_hooks) == 1, f"F11 violation: expected 1 combined check_text_format hook, found {len(text_hooks)}"
    hook = text_hooks[0]
    entry_tokens = shlex.split(hook["entry"])
    idx = next(i for i, tok in enumerate(entry_tokens) if tok.endswith("check_text_format.py"))
    hook_args = [str(a) for a in hook.get("args", [])]
    base_cmd = [sys.executable, str(REPO_ROOT / entry_tokens[idx]), *entry_tokens[idx + 1 :], *hook_args]

    # 3 dirty files + 1 clean file -> all 3 reported, clean file omitted, zero mutations
    clean = tmp_path / "clean.txt"
    clean.write_bytes(b"ok\n")
    d_ws = tmp_path / "dirty_ws.txt"
    d_ws.write_bytes(b"ok \n")
    d_eof = tmp_path / "dirty_eof.txt"
    d_eof.write_bytes(b"ok")
    d_lf = tmp_path / "dirty_lf.txt"
    d_lf.write_bytes(b"ok\r\n")

    comb = run_cmd([*base_cmd, str(clean), str(d_ws), str(d_eof), str(d_lf)])
    assert comb.returncode == 1
    out = comb.stdout + comb.stderr
    assert str(d_ws) in out
    assert str(d_eof) in out
    assert str(d_lf) in out
    assert str(clean) not in out
    assert d_ws.read_bytes() == b"ok \n"
    assert d_eof.read_bytes() == b"ok"
    assert d_lf.read_bytes() == b"ok\r\n"

    # Per-check exclusion parity inside combined mode (staged relative paths inside tmp_path)
    rel_canonical = tmp_path / "finstack-quant/core/tests/data/canonical/sample.json"
    rel_canonical.parent.mkdir(parents=True)
    rel_canonical.write_bytes(b'{"a":1}')
    c_eof = run_cmd([*base_cmd, "finstack-quant/core/tests/data/canonical/sample.json"], cwd=tmp_path)
    assert c_eof.returncode == 0, (
        f"F11 violation: canonical eof_exclude broke in combined mode: {c_eof.stdout}{c_eof.stderr}"
    )
    rel_canonical.write_bytes(b'{"a":1}\r\n')
    c_lf = run_cmd([*base_cmd, "finstack-quant/core/tests/data/canonical/sample.json"], cwd=tmp_path)
    assert c_lf.returncode == 1, "F11 violation: CRLF must STILL fail on canonical fixture paths"

    rel_pyi = tmp_path / "finstack-quant-py/finstack_quant/demo.pyi"
    rel_pyi.parent.mkdir(parents=True)
    rel_pyi.write_bytes(b"x: int  \n")
    p_ws = run_cmd([*base_cmd, "finstack-quant-py/finstack_quant/demo.pyi"], cwd=tmp_path)
    assert p_ws.returncode == 0, (
        f"F11 violation: .pyi trailing_exclude broke in combined mode: {p_ws.stdout}{p_ws.stderr}"
    )
    rel_pyi.write_bytes(b"x: int\r\n")
    p_lf = run_cmd([*base_cmd, "finstack-quant-py/finstack_quant/demo.pyi"], cwd=tmp_path)
    assert p_lf.returncode == 1, "F11 violation: CRLF must STILL fail on .pyi paths"


# ---------------------------------------------------------------------------
# F12-F17: Cargo publishability, no-default-features, profiles, pydoc, rustdoc JSON, nextest
# ---------------------------------------------------------------------------


def test_f12_publishable_crates_no_unpublished_normal_deps() -> None:
    """Verify zero publishable crates depend normally on publish=false workspace members and publish_order is acyclic."""
    root_cargo = load_toml("Cargo.toml")
    members = root_cargo["workspace"]["members"]
    unpublished: set[str] = set()
    publishable_manifests: dict[str, dict[str, Any]] = {}
    for member in members:
        manifest = tomllib.loads((REPO_ROOT / member / "Cargo.toml").read_text(encoding="utf-8"))
        pkg = manifest.get("package", {})
        name = pkg.get("name")
        if not name:
            continue
        if pkg.get("publish") is False:
            unpublished.add(name)
        elif member == "finstack-quant" or member.startswith("finstack-quant/"):
            publishable_manifests[name] = manifest

    assert len(publishable_manifests) >= 15, (
        f"Expected at least 15 publishable workspace crates, found {len(publishable_manifests)}"
    )
    for name, manifest in publishable_manifests.items():
        for section in ("dependencies", "build-dependencies"):
            deps = manifest.get(section, {})
            bad = sorted(set(deps) & unpublished)
            assert not bad, f"F12 publishability violation: {name} [{section}] depends on unpublished {bad}"

    # Verify normal + build dependency graph among publishable crates is strictly acyclic.
    known = set(publishable_manifests)
    edges: dict[str, set[str]] = {}
    for name, manifest in publishable_manifests.items():
        deps: set[str] = set()
        for section in ("dependencies", "build-dependencies"):
            for alias, spec in manifest.get(section, {}).items():
                dep_name = spec.get("package", alias) if isinstance(spec, dict) else alias
                if dep_name in known and dep_name != name:
                    deps.add(dep_name)
        edges[name] = deps

    visiting: set[str] = set()
    visited: set[str] = set()

    def dfs(crate: str) -> None:
        assert crate not in visiting, f"F12 publishability violation: normal/build dependency cycle at `{crate}`"
        if crate in visited:
            return
        visiting.add(crate)
        for dep in sorted(edges[crate]):
            dfs(dep)
        visiting.remove(crate)
        visited.add(crate)

    for crate in sorted(known):
        dfs(crate)
    assert len(visited) == len(known)


def test_f12_no_default_features_excludes_schema_deps() -> None:
    """Verify --no-default-features still excludes schemars and jsonschema from core and valuations."""
    for crate in ("finstack-quant-core", "finstack-quant-valuations"):
        feats = cargo_tree_features("-p", crate, "--no-default-features", "-e", "normal")
        assert not any(pkg.startswith("schemars ") for pkg in feats), (
            f"{crate} --no-default-features pulled in schemars"
        )
        assert not any(pkg.startswith("jsonschema ") for pkg in feats), (
            f"{crate} --no-default-features pulled in jsonschema"
        )


def test_f13_release_profiles_and_apple_unwind_unchanged() -> None:
    """Verify release profiles and Apple dev compact-unwind linker flag remain intact."""
    cargo = load_toml("Cargo.toml")
    rel = cargo["profile"]["release"]
    assert rel["opt-level"] == 3
    assert rel["lto"] == "fat"
    assert rel["codegen-units"] == 1
    assert rel["strip"] == "none"

    rel_size = cargo["profile"]["release-size"]
    assert rel_size["inherits"] == "release"
    assert rel_size["opt-level"] == "z"
    assert rel_size["strip"] is True

    build_rs = (REPO_ROOT / "finstack-quant-py" / "build.rs").read_text(encoding="utf-8")
    assert "-Wl,-no_compact_unwind" in build_rs


def test_f14_generate_contracts_negative_drift_and_invalid_args(tmp_path: Path) -> None:
    """Verify finstack-quant-wasm no longer owns generate_contracts and the binary fails cleanly on drift/bad args."""
    metadata = cargo_metadata_no_deps()
    by_name = {pkg["name"]: pkg for pkg in metadata["packages"]}
    assert not any(t["name"] == "generate_contracts" for t in by_name["finstack-quant-wasm"]["targets"]), (
        "F14 violation: finstack-quant-wasm still declares target `generate_contracts`"
    )
    assert not (REPO_ROOT / "finstack-quant-wasm" / "examples" / "generate_contracts.rs").exists(), (
        "F14 violation: finstack-quant-wasm/examples/generate_contracts.rs still exists"
    )
    assert any(t["name"] == "generate_contracts" for t in by_name["finstack-quant-valuations"]["targets"]), (
        "F14 violation: finstack-quant-valuations must own target `generate_contracts`"
    )

    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", str(REPO_ROOT / "target")))
    candidates = [
        target_dir / "debug" / "generate_contracts",
        target_dir / "debug" / "examples" / "generate_contracts",
    ]
    built_bin = next((p for p in candidates if p.is_file() and os.access(p, os.X_OK)), None)
    assert built_bin is not None, (
        "M2/M6 build prerequisite missing: compiled generate_contracts binary not found under target/debug; "
        "run `mise run rust-build-tests` first"
    )

    # 1. --check against drifted schema exits non-zero and MUST NOT mutate the drifted file.
    drifted_root = tmp_path / "drifted"
    drifted_schema = drifted_root / "schemas" / "host" / "1" / "valuation_result.schema.json"
    drifted_schema.parent.mkdir(parents=True)
    drifted_text = '{"drifted": true}\n'
    drifted_schema.write_text(drifted_text, encoding="utf-8")
    r_drift = run_cmd([str(built_bin), "--check", "--output-root", str(drifted_root)], cwd=REPO_ROOT)
    assert r_drift.returncode != 0, "F14 violation: generate_contracts --check missed drifted schema"
    assert "valuation_result.schema.json" in (r_drift.stdout + r_drift.stderr)
    assert drifted_schema.read_text(encoding="utf-8") == drifted_text, (
        "F14 violation: generate_contracts --check mutated drifted file"
    )

    # 2. --check against missing schema exits non-zero without creating files.
    empty_root = tmp_path / "empty"
    empty_root.mkdir()
    r_missing = run_cmd([str(built_bin), "--check", "--output-root", str(empty_root)], cwd=REPO_ROOT)
    assert r_missing.returncode != 0
    assert not (empty_root / "schemas" / "host" / "1" / "valuation_result.schema.json").exists()

    # 3. --check detects extra orphan schema file without deleting it.
    extra_root = tmp_path / "extra"
    r_write = run_cmd([str(built_bin), "--write", "--output-root", str(extra_root)], cwd=REPO_ROOT)
    assert r_write.returncode == 0, r_write.stdout + r_write.stderr
    orphan = extra_root / "schemas" / "host" / "1" / "orphan.schema.json"
    orphan.write_text("{}\n", encoding="utf-8")
    r_extra = run_cmd([str(built_bin), "--check", "--output-root", str(extra_root)], cwd=REPO_ROOT)
    assert r_extra.returncode != 0
    assert "orphan.schema.json" in (r_extra.stdout + r_extra.stderr)
    assert orphan.is_file(), "F14 violation: generate_contracts --check deleted orphan file"

    # 4. Invalid/missing/conflicting CLI flags exit non-zero cleanly.
    for bad_args in (["--bogus-flag"], [], ["--check", "--write", "--output-root", str(tmp_path / "conflict")]):
        r_bad = run_cmd([str(built_bin), *bad_args], cwd=REPO_ROOT)
        assert r_bad.returncode != 0, f"F14 violation: generate_contracts accepted invalid args {bad_args}"


def test_f15_pydoc_stale_deletion_corrupt_manifest_and_rejection(tmp_path: Path) -> None:
    """Verify pydoc build script deletes stale .txt, recovers from corrupt state, and rejects invalid stubs."""
    build_script = find_pydoc_build_script()
    assert build_script is not None, (
        "M2/M6 build prerequisite missing: compiled finstack-quant-py build-script-build not found; "
        "run `mise run python-build` first"
    )
    manifest_dir = tmp_path / "pkg"
    pkg_dir = manifest_dir / "finstack_quant"
    pkg_dir.mkdir(parents=True)
    alpha = pkg_dir / "alpha.pyi"
    beta = pkg_dir / "beta.pyi"
    alpha.write_text(
        '"""Alpha."""\nclass A:\n    """A."""\n    def m1(self) -> None:\n        """M1."""\n    def m2(self) -> None:\n        """M2."""\n',
        encoding="utf-8",
    )
    beta.write_text('"""Beta."""\ndef b_fn() -> None:\n    """B."""\n', encoding="utf-8")
    out_dir = tmp_path / "out"
    out_dir.mkdir()
    env = {**os.environ, "CARGO_MANIFEST_DIR": str(manifest_dir), "OUT_DIR": str(out_dir), "PROFILE": "debug"}

    assert run_cmd([str(build_script)], cwd=manifest_dir, env=env).returncode == 0
    assert any("beta" in p.as_posix() for p in (out_dir / "pydoc").rglob("*.txt"))

    # (a) Delete beta.pyi and remove m2 from alpha.pyi -> stale .txt files removed
    beta.unlink()
    alpha.write_text(
        '"""Alpha."""\nclass A:\n    """A."""\n    def m1(self) -> None:\n        """M1."""\n',
        encoding="utf-8",
    )
    assert run_cmd([str(build_script)], cwd=manifest_dir, env=env).returncode == 0
    pydoc_root = out_dir / "pydoc"
    remaining = [p.as_posix() for p in pydoc_root.rglob("*.txt")]
    assert not any("beta" in p for p in remaining), f"stale beta .txt not removed: {remaining}"
    assert not any("m2" in p for p in remaining), f"stale m2 .txt not removed: {remaining}"

    # (b) Corrupt any incremental state/cache file inside out_dir -> recovers cleanly
    state_files = [
        p
        for p in out_dir.rglob("*")
        if p.is_file()
        and (not p.is_relative_to(pydoc_root) or p.suffix != ".txt" or len(p.relative_to(pydoc_root).parts) < 2)
    ]
    assert state_files, "F15 violation: no incremental state/cache file found in OUT_DIR"
    for sf in state_files:
        sf.write_bytes(b"\x00{broken_state")
    assert run_cmd([str(build_script)], cwd=manifest_dir, env=env).returncode == 0
    assert any("m1" in p.as_posix() for p in pydoc_root.rglob("*.txt"))

    # (c) Invalid non-raw backslash escape in docstring -> fails non-zero
    alpha.write_text('"""Alpha."""\ndef bad() -> None:\n    """Bad \\x escape."""\n', encoding="utf-8")
    assert run_cmd([str(build_script)], cwd=manifest_dir, env=env).returncode != 0


def test_f16_input_docs_catches_all_violations_and_filters_hidden(tmp_path: Path) -> None:
    """Verify check_public_api_input_docs.py catches all violations and filters hidden/private reachability."""
    script = str(REPO_ROOT / "scripts" / "check_public_api_input_docs.py")
    help_text = run_cmd([sys.executable, script, "--help"]).stdout
    has_doc_dir = "--doc-dir" in help_text
    has_skip_build = "--skip-build" in help_text
    assert has_skip_build or has_doc_dir, "check_public_api_input_docs.py must accept --skip-build or --doc-dir"

    def run_case(
        name: str,
        functions: list[dict[str, Any]] | None = None,
        *,
        extra_index: dict[str, dict[str, Any]] | None = None,
        extra_paths: dict[str, dict[str, Any]] | None = None,
        root_children: list[int] | None = None,
    ) -> tuple[int, str]:
        case_dir = tmp_path / name
        doc_dir = case_dir / "doc"
        doc_dir.mkdir(parents=True)
        doc_json = make_rustdoc_json(
            "finstack_quant_core",
            functions=functions,
            extra_index=extra_index,
            extra_paths=extra_paths,
            root_children=root_children,
        )
        (doc_dir / "finstack_quant_core.json").write_text(json.dumps(doc_json), encoding="utf-8")
        argv = [sys.executable, script, "-p", "finstack-quant-core"]
        if has_skip_build:
            argv.append("--skip-build")
        if has_doc_dir:
            argv.extend(["--doc-dir", str(doc_dir)])
        env = {**os.environ, "CARGO_TARGET_DIR": str(case_dir)}
        res = run_cmd(argv, env=env)
        return res.returncode, res.stdout + res.stderr

    # 1. Valid documented public fn
    rc1, out1 = run_case(
        "valid",
        [
            {
                "name": "good_fn",
                "params": ["rate"],
                "docs": "Compute discount factor.\n\n# Arguments\n\n- `rate` - Continuously compounded annual decimal rate.\n",
            }
        ],
    )
    assert rc1 == 0, out1

    # 2. Missing # Arguments section
    rc2, out2 = run_case("no_args", [{"name": "missing_sec", "params": ["rate"], "docs": "Summary only."}])
    assert rc2 == 1
    assert "missing # Arguments section" in out2

    # 3. Missing 1 of 2 params
    rc3, out3 = run_case(
        "missing_param",
        [
            {
                "name": "partial_fn",
                "params": ["a", "b"],
                "docs": "Summary.\n\n# Arguments\n\n- `a` - Continuously compounded annual decimal rate.\n",
            }
        ],
    )
    assert rc3 == 1
    assert "missing documentation for `b`" in out3

    # 4. Tautological & short descriptions
    rc4, out4 = run_case(
        "tautology",
        [
            {
                "name": "taut_fn",
                "params": ["a", "b"],
                "docs": "Summary.\n\n# Arguments\n\n- `a` - the input value\n- `b` - rate\n",
            }
        ],
    )
    assert rc4 == 1
    assert "not substantive" in out4

    # 5. Hidden-doc undocumented public fn (both string and object attr formats) must be filtered.
    rc5, out5 = run_case(
        "hidden_only",
        [
            {"id": 10, "name": "hidden_str", "params": ["x"], "docs": "", "attrs": ["#[doc(hidden)]"]},
            {"id": 11, "name": "hidden_obj", "params": ["y"], "docs": "", "attrs": [{"other": "#[doc(hidden)]"}]},
        ],
    )
    assert rc5 == 0, f"F16 violation: #[doc(hidden)] items were not filtered out:\n{out5}"

    # 6. Mixed 1 hidden + 1 visible public bug: MUST fail on visible and NOT report hidden
    rc6, out6 = run_case(
        "mixed",
        [
            {"id": 10, "name": "secret_hidden_fn", "params": ["x"], "docs": "", "attrs": ["#[doc(hidden)]"]},
            {"id": 11, "name": "visible_undoc_fn", "params": ["y"], "docs": "Summary without args."},
        ],
    )
    assert rc6 == 1
    assert "visible_undoc_fn" in out6
    assert "secret_hidden_fn" not in out6

    # 7. pub fn inside #[doc(hidden)] pub mod must be filtered out via module reachability
    rc7, out7 = run_case(
        "hidden_mod_only",
        functions=[
            {
                "id": 20,
                "name": "inside_hidden_mod",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "hidden_mod", "inside_hidden_mod"],
                "in_root": False,
            }
        ],
        extra_index={
            "10": {
                "id": 10,
                "crate_id": 0,
                "name": "hidden_mod",
                "visibility": "public",
                "docs": "",
                "attrs": [{"other": "#[doc(hidden)]"}],
                "inner": {"module": {"is_crate": False, "items": [20], "is_stripped": False}},
            }
        },
        extra_paths={
            "10": {"crate_id": 0, "path": ["finstack_quant_core", "hidden_mod"], "kind": "module"},
        },
        root_children=[10],
    )
    assert rc7 == 0, f"F16 violation: pub fn inside #[doc(hidden)] pub mod was not filtered out:\n{out7}"

    # 8. Unexported pub fn inside private mod (visibility="crate") must be filtered out
    rc8, out8 = run_case(
        "private_mod_unexported_only",
        functions=[
            {
                "id": 30,
                "name": "unexported_in_private",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "private_mod", "unexported_in_private"],
                "in_root": False,
            }
        ],
        extra_index={
            "12": {
                "id": 12,
                "crate_id": 0,
                "name": "private_mod",
                "visibility": "crate",
                "docs": "",
                "attrs": [],
                "inner": {"module": {"is_crate": False, "items": [30], "is_stripped": False}},
            }
        },
        extra_paths={
            "12": {"crate_id": 0, "path": ["finstack_quant_core", "private_mod"], "kind": "module"},
        },
        root_children=[12],
    )
    assert rc8 == 0, f"F16 violation: unexported pub fn inside private mod was not filtered out:\n{out8}"

    # 9. Re-exported pub fn from private mod MUST be checked while hidden_mod & unexported sibling stay filtered
    rc9, out9 = run_case(
        "private_mod_reexported",
        functions=[
            {
                "id": 20,
                "name": "inside_hidden_mod",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "hidden_mod", "inside_hidden_mod"],
                "in_root": False,
            },
            {
                "id": 30,
                "name": "unexported_in_private",
                "params": ["x"],
                "docs": "",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "private_mod", "unexported_in_private"],
                "in_root": False,
            },
            {
                "id": 31,
                "name": "exported_from_private",
                "params": ["x"],
                "docs": "Summary without args.",
                "visibility": "public",
                "attrs": [],
                "path": ["finstack_quant_core", "private_mod", "exported_from_private"],
                "in_root": False,
            },
        ],
        extra_index={
            "10": {
                "id": 10,
                "crate_id": 0,
                "name": "hidden_mod",
                "visibility": "public",
                "docs": "",
                "attrs": [{"other": "#[doc(hidden)]"}],
                "inner": {"module": {"is_crate": False, "items": [20], "is_stripped": False}},
            },
            "12": {
                "id": 12,
                "crate_id": 0,
                "name": "private_mod",
                "visibility": "crate",
                "docs": "",
                "attrs": [],
                "inner": {"module": {"is_crate": False, "items": [30, 31], "is_stripped": False}},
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
                        "source": "private_mod::exported_from_private",
                        "name": "exported_from_private",
                        "id": 31,
                        "is_glob": False,
                    }
                },
            },
        },
        extra_paths={
            "10": {"crate_id": 0, "path": ["finstack_quant_core", "hidden_mod"], "kind": "module"},
            "12": {"crate_id": 0, "path": ["finstack_quant_core", "private_mod"], "kind": "module"},
        },
        root_children=[10, 12, 40],
    )
    assert rc9 == 1, f"F16 violation: undocumented pub use from private mod was not caught:\n{out9}"
    assert "exported_from_private" in out9
    assert "missing # Arguments section" in out9
    assert "unexported_in_private" not in out9
    assert "inside_hidden_mod" not in out9


def test_f16_single_path_catches_duplicates_and_renames(tmp_path: Path) -> None:
    """Verify check_single_path.py passes on clean single-path JSON and catches duplicate paths and renames."""
    script = str(REPO_ROOT / "scripts" / "check_single_path.py")

    def run_sp(name: str, doc: dict[str, Any]) -> tuple[int, str, Path]:
        doc_dir = tmp_path / name / "doc"
        doc_dir.mkdir(parents=True)
        (doc_dir / "finstack_quant_core.json").write_text(json.dumps(doc), encoding="utf-8")
        report = tmp_path / name / "report.md"
        res = run_cmd([sys.executable, script, str(doc_dir), str(report)])
        return res.returncode, res.stdout + res.stderr, report

    # 1. Clean single-path
    rc1, out1, rep1 = run_sp(
        "clean",
        make_rustdoc_json("finstack_quant_core", functions=[{"id": 10, "name": "foo", "params": []}]),
    )
    assert rc1 == 0, out1
    assert rep1.is_file()

    # 2. Duplicate path: item 20 defined in `sub::Foo` and also re-exported at crate root `Foo`
    dup_extra_index = {
        "10": {
            "id": 10,
            "crate_id": 0,
            "name": "sub",
            "visibility": "public",
            "attrs": [],
            "inner": {"module": {"is_crate": False, "items": [20], "is_stripped": False}},
        },
        "20": {
            "id": 20,
            "crate_id": 0,
            "name": "Foo",
            "visibility": "public",
            "attrs": [],
            "inner": {"struct": {}},
        },
        "21": {
            "id": 21,
            "crate_id": 0,
            "name": None,
            "visibility": "public",
            "attrs": [],
            "inner": {"use": {"source": "sub::Foo", "name": "Foo", "id": 20, "is_glob": False}},
        },
    }
    dup_extra_paths = {
        "10": {"crate_id": 0, "path": ["finstack_quant_core", "sub"], "kind": "module"},
        "20": {"crate_id": 0, "path": ["finstack_quant_core", "sub", "Foo"], "kind": "struct"},
    }
    rc2, out2, _ = run_sp(
        "dup",
        make_rustdoc_json(
            "finstack_quant_core",
            extra_index=dup_extra_index,
            extra_paths=dup_extra_paths,
            root_children=[10, 21],
        ),
    )
    assert rc2 == 1
    assert "reachable at 2 paths" in out2

    # 3. Renamed re-export: `pub use sub::Foo as Bar` (sub is private so only 1 public path, but renamed)
    ren_extra_index = {
        "10": {
            "id": 10,
            "crate_id": 0,
            "name": "sub",
            "visibility": "default",
            "attrs": [],
            "inner": {"module": {"is_crate": False, "items": [20], "is_stripped": False}},
        },
        "20": {
            "id": 20,
            "crate_id": 0,
            "name": "Foo",
            "visibility": "public",
            "attrs": [],
            "inner": {"struct": {}},
        },
        "21": {
            "id": 21,
            "crate_id": 0,
            "name": None,
            "visibility": "public",
            "attrs": [],
            "inner": {"use": {"source": "sub::Foo", "name": "Bar", "id": 20, "is_glob": False}},
        },
    }
    rc3, out3, _ = run_sp(
        "rename",
        make_rustdoc_json(
            "finstack_quant_core",
            extra_index=ren_extra_index,
            extra_paths=dup_extra_paths,
            root_children=[21],
        ),
    )
    assert rc3 == 1
    assert "renamed re-export" in out3


def test_f17_no_silent_bare_ignore_or_disabled_mc_tests() -> None:
    """Verify no Rust tests are silently disabled via #[cfg(any())]/#[cfg(never)] or bare #[ignore] without reason."""
    bad_cfg = re.compile(r"^\s*#\[cfg\((?:any\(\)|never)\)\]")
    bare_ignore = re.compile(r"^\s*#\[ignore\]\s*$")
    violations: list[str] = []

    for rs_file in sorted((REPO_ROOT / "finstack-quant").rglob("*.rs")):
        if "target" in rs_file.parts:
            continue
        text = rs_file.read_text(encoding="utf-8", errors="ignore")
        if "#[cfg(any())]" not in text and "#[cfg(never)]" not in text and "#[ignore]" not in text:
            continue
        rel = rs_file.relative_to(REPO_ROOT).as_posix()
        for lineno, line in enumerate(text.splitlines(), 1):
            stripped = line.lstrip()
            if stripped.startswith("//"):
                continue
            if bad_cfg.match(line) or bare_ignore.match(line):
                violations.append(f"{rel}:{lineno}: {stripped}")

    assert not violations, "F17 zero-weakening violation: disabled or bare-ignored Rust tests:\n" + "\n".join(
        violations
    )


# ---------------------------------------------------------------------------
# F18-F23: WASM dual bindgen, facade shards, parallel tsc, UI workers, fixtures, coverage
# ---------------------------------------------------------------------------


def test_f18_dual_wasm_bindgen_failure_propagation_and_release_contract(tmp_path: Path) -> None:
    """Verify dual wasm-bindgen propagates failure on either target and preserves standalone & release contracts."""
    rc_ok, ev_ok, _o_ok, err_ok = run_mise_task_stubbed(tmp_path / "clean", "wasm-test")
    assert rc_ok == 0, err_ok
    tools_ok = [e for e in ev_ok if e["kind"] == "tool"]
    wb_web = [e for e in tools_ok if e["name"] == "wasm-bindgen" and re.search(r"--target(?:=|\s+)web\b", e["joined"])]
    wb_node = [
        e for e in tools_ok if e["name"] == "wasm-bindgen" and re.search(r"--target(?:=|\s+)nodejs\b", e["joined"])
    ]
    assert len(wb_web) == 1, f"F18 violation: expected 1 wasm-bindgen --target web call in wasm-test, got {wb_web}"
    assert len(wb_node) == 1, f"F18 violation: expected 1 wasm-bindgen --target nodejs call in wasm-test, got {wb_node}"

    # Failure in --target web ONLY must fail wasm-test and prevent test:facade from running.
    rc_web, ev_web, _ow, _ew = run_mise_task_stubbed(
        tmp_path / "fail_web",
        "wasm-test",
        delay_tools={"wasm-bindgen": 0.15},
        fail_regex=r"wasm-bindgen\b.*--target(?:=|\s+)web\b",
    )
    assert rc_web != 0, "F18 violation: wasm-test swallowed wasm-bindgen --target web failure"
    assert not any("test:facade" in e["joined"] for e in ev_web if e["kind"] == "tool"), (
        "F18 violation: wasm-test continued into test:facade after --target web failed"
    )

    # Failure in --target nodejs ONLY must fail wasm-test and prevent test:facade from running.
    rc_node, ev_node, _on, _en = run_mise_task_stubbed(
        tmp_path / "fail_node",
        "wasm-test",
        delay_tools={"wasm-bindgen": 0.15},
        fail_regex=r"wasm-bindgen\b.*--target(?:=|\s+)nodejs\b",
    )
    assert rc_node != 0, "F18 violation: wasm-test swallowed wasm-bindgen --target nodejs failure"
    assert not any("test:facade" in e["joined"] for e in ev_node if e["kind"] == "tool"), (
        "F18 violation: wasm-test continued into test:facade after --target nodejs failed"
    )

    # Standalone tasks & release wasm-pkg contract preserved.
    for standalone in ("wasm-build", "wasm-build-node"):
        rc_s, _ev_s, _os, err_s = run_mise_task_stubbed(tmp_path / standalone, standalone)
        assert rc_s == 0, f"standalone `{standalone}` failed: {err_s}"

    tasks = load_mise_tasks()
    pkg_run = tasks["wasm-pkg"]["run"]
    pkg_text = pkg_run if isinstance(pkg_run, str) else "\n".join(str(x) for x in pkg_run or [])
    assert "build-web.mjs" in pkg_text
    assert "--target nodejs" in pkg_text
    assert "--release" in pkg_text
    assert "--dev" not in pkg_text

    build_web_src = (REPO_ROOT / "finstack-quant-wasm" / "scripts" / "build-web.mjs").read_text(encoding="utf-8")
    for token in ("--profile", "release-size", "wasm-opt", "-Oz"):
        assert token in build_web_src, f"F18 zero-weakening violation: build-web.mjs lost `{token}`"

    cargo = load_toml("Cargo.toml")
    rel_size = cargo["profile"]["release-size"]
    assert rel_size["inherits"] == "release"
    assert rel_size["opt-level"] == "z"
    assert rel_size["strip"] is True

    wasm_cfg = load_toml("finstack-quant-wasm/.cargo/config.toml")
    wasm_target = wasm_cfg["target"]["wasm32-unknown-unknown"]
    assert wasm_target.get("linker") == "rust-lld"
    rustflags = " ".join(wasm_target.get("rustflags", []))
    assert "getrandom_backend" in rustflags
    assert "debuginfo=0" in rustflags


def test_f19_sharded_facade_runner_fails_on_injected_error(tmp_path: Path) -> None:
    """Verify the real sharded test:facade runner discovers nested/new tests and fails on assertion or load errors."""
    wasm_src = REPO_ROOT / "finstack-quant-wasm"
    pkg_json = json.loads((wasm_src / "package.json").read_text(encoding="utf-8"))
    facade_cmd = pkg_json["scripts"]["test:facade"]
    script_match = re.search(r"(?:^|\s)node\s+[^\n]*?(scripts/[^\s'\"&|;]+\.m?js)", facade_cmd)
    assert script_match is not None, (
        f"F19 violation: test:facade does not yet delegate to a sharded runner script: {facade_cmd!r}"
    )
    runner_path = wasm_src / script_match.group(1)
    assert runner_path.is_file(), f"referenced facade runner missing: {runner_path}"
    assert "--test-isolation=none" in collect_local_js_imports(runner_path, wasm_src / "scripts"), (
        "F19 violation: test:facade runner script does not use --test-isolation=none"
    )

    staged = stage_wasm_package_copy(tmp_path)
    facade_dir = staged / "tests" / "facade"
    marker_file = tmp_path / "executed_facade.log"
    expected_names = ("a.test.mjs", "b.test.mjs", "sub/nested_ok.test.mjs", "zz_added.test.mjs")
    for rel in expected_names:
        dest = facade_dir / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(
            "import { appendFileSync } from 'node:fs';\n"
            "import test from 'node:test';\n"
            "import assert from 'node:assert/strict';\n"
            f"test({json.dumps(rel)}, () => {{\n"
            f"  appendFileSync({json.dumps(str(marker_file))}, {json.dumps(rel + chr(10))});\n"
            "  assert.equal(1 + 1, 2);\n"
            "});\n",
            encoding="utf-8",
        )

    # Scenario 1: clean dynamic discovery (top-level + nested + newly added) independent of test reporter format.
    ok = run_cmd(["npm", "--prefix", str(staged), "run", "test:facade"], cwd=tmp_path, timeout=60)
    assert ok.returncode == 0, ok.stdout + ok.stderr
    assert marker_file.is_file(), "F19 violation: sharded test:facade executed zero synthetic facade tests"
    executed = set(marker_file.read_text(encoding="utf-8").splitlines())
    assert executed == set(expected_names), (
        f"F19 violation: sharded test:facade missed synthetic tests; expected {sorted(expected_names)}, got {sorted(executed)}"
    )

    # Scenario 2: injected failing assertion test -> MUST exit non-zero.
    fail_test = facade_dir / "c_fail.test.mjs"
    fail_test.write_text(
        "import test from 'node:test';\nimport assert from 'node:assert/strict';\n"
        "test('fail', () => { assert.equal(1, 2); });\n",
        encoding="utf-8",
    )
    bad1 = run_cmd(["npm", "--prefix", str(staged), "run", "test:facade"], cwd=tmp_path, timeout=60)
    assert bad1.returncode != 0, "F19 violation: sharded test:facade swallowed a failing assertion test"
    fail_test.unlink()

    # Scenario 3: injected load-time top-level throw -> MUST exit non-zero.
    load_err = facade_dir / "d_load_err.test.mjs"
    load_err.write_text("throw new Error('synthetic load failure');\n", encoding="utf-8")
    bad2 = run_cmd(["npm", "--prefix", str(staged), "run", "test:facade"], cwd=tmp_path, timeout=60)
    assert bad2.returncode != 0, "F19 violation: sharded test:facade swallowed a load-time throw"


def test_f20_parallel_dts_runner_fails_on_type_error(tmp_path: Path) -> None:
    """Verify the real parallel test:dts runner passes clean files and reports TS2322 across all 3 tsconfigs."""
    wasm_src = REPO_ROOT / "finstack-quant-wasm"
    pkg_json = json.loads((wasm_src / "package.json").read_text(encoding="utf-8"))
    dts_cmd = pkg_json["scripts"]["test:dts"]
    script_match = re.search(r"(?:^|\s)node\s+[^\n]*?(scripts/[^\s'\"&|;]+\.m?js)", dts_cmd)
    if script_match is not None:
        runner_path = wasm_src / script_match.group(1)
        assert runner_path.is_file()
        dts_text = strip_js_comments(collect_local_js_imports(runner_path, wasm_src / "scripts"))
    else:
        dts_text = dts_cmd

    assert "tsconfig.es2020.json" not in dts_text, (
        "F20 violation: test:dts still invokes redundant tsconfig.es2020.json"
    )
    if script_match is not None:
        assert not re.search(r"\b(?:execFileSync|spawnSync|execSync)\b", dts_text), (
            "F20 violation: test:dts runner script uses synchronous execution"
        )
    else:
        assert "&&" not in dts_cmd, "F20 violation: test:dts still chains tsc serially with &&"

    staged = stage_wasm_package_copy(tmp_path)
    ts_dst = staged / "tests" / "typescript"
    ts_dst.mkdir(parents=True, exist_ok=True)
    for cfg in ("tsconfig.libcheck.json", "tsconfig.esnext-disposable.json", "tsconfig.nodenext.json"):
        shutil.copy2(wasm_src / "tests" / "typescript" / cfg, ts_dst / cfg)

    (staged / "index.d.ts").write_text("export type SmokeVal = number;\n", encoding="utf-8")
    gen_types = staged / "types" / "generated"
    gen_types.mkdir(parents=True, exist_ok=True)
    (gen_types / "index.ts").write_text("export type GenSmoke = string;\n", encoding="utf-8")

    clean_sources = {
        "es2020.ts": "import type { SmokeVal } from '../../index.js';\nexport const okEs2020: SmokeVal = 1;\n",
        "esnext-disposable.ts": "import type { SmokeVal } from '../../index.js';\nexport const okDisp: SmokeVal = 2;\n",
        "nodenext.ts": (
            "import type { SmokeVal } from 'finstack-quant-wasm';\n"
            "import type { GenSmoke } from 'finstack-quant-wasm/types';\n"
            "export const okNode: SmokeVal = 3;\n"
            "export const okGen: GenSmoke = 'ok';\n"
        ),
    }
    for fname, body in clean_sources.items():
        (ts_dst / fname).write_text(body, encoding="utf-8")

    ok = run_cmd(["npm", "--prefix", str(staged), "run", "test:dts"], cwd=tmp_path, timeout=60)
    assert ok.returncode == 0, f"clean staged test:dts baseline failed:\n{ok.stdout}{ok.stderr}"

    for target_name, clean_body in clean_sources.items():
        target_file = ts_dst / target_name
        target_file.write_text(clean_body + 'export const badType: number = "wrong";\n', encoding="utf-8")
        try:
            bad = run_cmd(["npm", "--prefix", str(staged), "run", "test:dts"], cwd=tmp_path, timeout=60)
            combined = bad.stdout + bad.stderr
            assert bad.returncode != 0, f"F20 violation: test:dts swallowed TS2322 error in {target_name}"
            assert "TS2322" in combined, f"F20 violation: expected TS2322 diagnostic for {target_name}:\n{combined}"
            assert target_name in combined, f"F20 violation: diagnostic omitted filename {target_name}:\n{combined}"
        finally:
            target_file.write_text(clean_body, encoding="utf-8")


def test_f21_ui_worker_harness_error_paths_and_shared_module_isolation(tmp_path: Path) -> None:
    """Verify real UI Vitest worker harness handles fail/serialization errors and sibling isolation under shared module."""
    ui_root = REPO_ROOT / "finstack-quant-ui"
    worker_dir = ui_root / "tests" / "shared" / "worker"
    node_src = strip_js_comments((worker_dir / "node.mjs").read_text(encoding="utf-8"))
    harness_and_helpers = "\n".join(
        strip_js_comments(p.read_text(encoding="utf-8"))
        for p in sorted(worker_dir.iterdir())
        if p.is_file() and p.suffix in {".mjs", ".js", ".ts", ".mts"} and p.name != "node.mjs"
    )
    assert "WebAssembly.Module" in harness_and_helpers or "WebAssembly.compile(" in harness_and_helpers, (
        "F21 violation: tests/shared/worker harness does not yet precompile a shared WebAssembly.Module"
    )
    assert "readFileSync(workerData.wasmPath)" not in node_src, (
        "F21 violation: node.mjs still reads wasmPath synchronously per worker"
    )

    wasm_dir = REPO_ROOT / "finstack-quant-wasm"
    for rel in ("pkg/finstack_quant_wasm_bg.wasm", "pkg/finstack_quant_wasm.js"):
        assert (wasm_dir / rel).is_file(), (
            f"M3/M6 build prerequisite missing: finstack-quant-wasm/{rel}; run `mise run wasm-build` or `wasm-test` first"
        )

    # Real non-.cache node_modules inside tmp_path so the Vite bundle resolves comlink without touching REPO_ROOT.
    dst_nm = tmp_path / "node_modules"
    dst_nm.mkdir()
    src_nm = ui_root / "node_modules"
    for entry in src_nm.iterdir():
        if entry.name == ".cache":
            continue
        (dst_nm / entry.name).symlink_to(entry)

    vite_url = (src_nm / "vite" / "dist" / "node" / "index.js").as_uri()
    harness_url = (worker_dir / "harness.mjs").as_uri()
    cases_url = (ui_root / "tests" / "browser" / "cases.mjs").as_uri()
    probe = f"""
import assert from 'node:assert/strict';
import path from 'node:path';
import {{ registerHooks }} from 'node:module';
import {{ build }} from {json.dumps(vite_url)};

const root = {json.dumps(str(ui_root))};
const outDir = {json.dumps(str(tmp_path))};
await build({{
  root,
  configFile: false,
  logLevel: 'error',
  resolve: {{
    alias: {{
      '@/lib/finstack': path.join(root, 'src'),
      '@/workers': path.join(root, 'registry/shared/file'),
    }},
  }},
  build: {{
    ssr: true,
    target: 'node24',
    outDir,
    emptyOutDir: false,
    rolldownOptions: {{ output: {{ entryFileNames: 'node.mjs' }} }},
    lib: {{
      entry: path.join(root, 'tests/shared/worker/node.mjs'),
      formats: ['es'],
      fileName: () => 'node.mjs',
    }},
  }},
}});

const bundlePath = path.join(outDir, 'node.mjs');
globalThis.__FQ_WORKER_BUNDLE__ = bundlePath;
registerHooks({{
  resolve(specifier, context, nextResolve) {{
    if (specifier === 'vitest') return {{ url: 'mock:vitest', shortCircuit: true }};
    return nextResolve(specifier, context);
  }},
  load(url, context, nextLoad) {{
    if (url === 'mock:vitest') {{
      return {{
        format: 'module',
        source: 'export const inject = (k) => {{ if (k === "workerBundle") return globalThis.__FQ_WORKER_BUNDLE__; throw new Error("unexpected inject: " + k); }};',
        shortCircuit: true,
      }};
    }}
    return nextLoad(url, context);
  }},
}});

const {{ startWorker }} = await import({json.dumps(harness_url)});
const {{ pricingCases }} = await import({json.dumps(cases_url)});
const {{ bond }} = await pricingCases();
const marketJson = bond.marketJson;

// 1. fail: true error path
const wFail = await startWorker({{ fail: true }});
try {{
  const init = await wFail.proxy.initialize();
  assert.equal(init.ok, false);
  assert.equal(init.error.name, 'TypeError');
  assert.equal(init.error.message, 'Native initialization failed');
  assert.equal(init.error.kind, 'init');
  assert.equal(init.error.report?.wasm, 'missing');
  assert.equal(init.error.cause?.message, 'fixture cause');
  const valFail = await wFail.proxy.validateMarket('{{}}');
  assert.equal(valFail.ok, false);
}} finally {{
  await wFail.close();
}}

// 2. failMarketSerialization: true error path + handle lifecycle accounting
const wSer = await startWorker({{ failMarketSerialization: true }});
try {{
  for (let i = 1; i <= 2; i += 1) {{
    const r = await wSer.proxy.validateMarket(marketJson);
    assert.equal(r.ok, false);
    assert.equal(r.error.name, 'TypeError');
    assert.equal(r.error.message, 'Market serialization failed');
    const res = await wSer.proxy.resources();
    assert.equal(res.constructed, i);
    assert.equal(res.freed, i);
  }}
}} finally {{
  await wSer.close();
}}

// 3. Concurrent shared-module workers survive sibling termination with independent resources()
const [w1, w2] = await Promise.all([startWorker(), startWorker()]);
try {{
  const v1 = await w1.proxy.validateMarket(marketJson);
  assert.equal(v1.ok, true);
  assert.equal((await w1.proxy.resources()).constructed, 1);
  assert.equal((await w2.proxy.resources()).constructed, 0);
  await w1.close();
  const v2 = await w2.proxy.validateMarket(marketJson);
  assert.equal(v2.ok, true);
  assert.equal((await w2.proxy.resources()).constructed, 1);
}} finally {{
  await w2.close();
}}
console.log('F21_WORKER_ISOLATION_OK');
"""
    res = run_cmd(["node", "--input-type=module", "-e", probe], cwd=tmp_path, timeout=60)
    assert res.returncode == 0, res.stdout + res.stderr
    assert "F21_WORKER_ISOLATION_OK" in res.stdout


def test_f22_ui_fixture_check_catches_drift_without_mutating(tmp_path: Path) -> None:
    """Verify fixture-output.mjs emit(--check) catches value drift and sha256 source drift without mutating disk."""
    fixture_output_url = (REPO_ROOT / "finstack-quant-ui" / "scripts" / "fixture-output.mjs").as_uri()
    cargo_sha = hashlib.sha256((REPO_ROOT / "Cargo.toml").read_bytes()).hexdigest()

    # Case A: value drift
    case_a = tmp_path / "case_a.json"
    committed_a = json.dumps({"source": {"path": "Cargo.toml", "sha256": cargo_sha}, "value": 99.0}, indent=2) + "\n"
    fresh_a = json.dumps({"source": {"path": "Cargo.toml", "sha256": cargo_sha}, "value": 42.0})
    case_a.write_text(committed_a, encoding="utf-8")

    probe_a = (
        f"import {{ emit }} from {json.dumps(fixture_output_url)};\n"
        f"await emit({json.dumps(str(case_a))}, {json.dumps(fresh_a)});\n"
    )
    res_a = run_cmd(["node", "--input-type=module", "-e", probe_a, "--", "--check"], cwd=REPO_ROOT)
    assert res_a.returncode != 0
    assert "$.value" in (res_a.stdout + res_a.stderr)
    assert case_a.read_text(encoding="utf-8") == committed_a

    # Case B: source sha256 drift
    case_b = tmp_path / "case_b.json"
    committed_b = json.dumps({"source": {"path": "Cargo.toml", "sha256": "0" * 64}, "value": 42.0}, indent=2) + "\n"
    case_b.write_text(committed_b, encoding="utf-8")
    probe_b = (
        f"import {{ emit }} from {json.dumps(fixture_output_url)};\n"
        f"await emit({json.dumps(str(case_b))}, {json.dumps(fresh_a)});\n"
    )
    res_b = run_cmd(["node", "--input-type=module", "-e", probe_b, "--", "--check"], cwd=REPO_ROOT)
    assert res_b.returncode != 0
    assert "Cargo.toml" in (res_b.stdout + res_b.stderr)
    assert case_b.read_text(encoding="utf-8") == committed_b


def test_f23_worker_compose_and_gen_catch_synthetic_drift(tmp_path: Path) -> None:
    """Verify check-worker-compose.mjs scanSource() and gen.mjs writeGenerated(..., true) catch all synthetic violations."""
    compose_url = (REPO_ROOT / "finstack-quant-ui" / "scripts" / "check-worker-compose.mjs").as_uri()
    gen_url = (REPO_ROOT / "finstack-quant-ui" / "scripts" / "gen.mjs").as_uri()

    compose_probe = f"""
import {{ scanSource }} from {json.dumps(compose_url)};
const badSrc = `
export function makeService(native) {{
  const res = native.price();
  if (res.ok) {{ return 1; }}
  // finstack-compose:
  const x = res.items.map((v) => v);
  // finstack-compose: bogus unused
  const y = 1;
  return x + y;
}}
`;
const goodSrc = `
export function makeService(native) {{
  const res = native.price();
  // finstack-compose: pure fan-out across native handles
  return res.items.map((v) => native.format(v));
}}
`;
console.log(JSON.stringify({{
  bad: scanSource(badSrc, "bad.ts"),
  good: scanSource(goodSrc, "good.ts"),
}}));
"""
    r_comp = run_cmd(["node", "--input-type=module", "-e", compose_probe], cwd=REPO_ROOT)
    assert r_comp.returncode == 0, r_comp.stderr
    parsed = json.loads(r_comp.stdout)
    assert len(parsed["bad"]["errors"]) >= 3, f"expected >= 3 worker-compose errors, got: {parsed['bad']}"
    assert parsed["good"]["errors"] == [], f"expected 0 errors on justified compose, got: {parsed['good']}"

    # gen.mjs writeGenerated(..., check=True) catches drifted + stray files without mutating disk
    gen_out = tmp_path / "ui_gen"
    gen_out.mkdir()
    (gen_out / "schema.json").write_text('{"old": true}\n', encoding="utf-8")
    (gen_out / "stray.json").write_text('{"stray": true}\n', encoding="utf-8")
    gen_probe = f"""
import {{ writeGenerated }} from {json.dumps(gen_url)};
const files = new Map([["schema.json", '{{"new": true}}\\n']]);
await writeGenerated(files, {json.dumps(str(gen_out))}, true);
"""
    r_gen = run_cmd(["node", "--input-type=module", "-e", gen_probe], cwd=REPO_ROOT)
    assert r_gen.returncode != 0
    gen_err = r_gen.stdout + r_gen.stderr
    assert "Generated UI drift:" in gen_err
    assert "schema.json" in gen_err
    assert "stray.json" in gen_err
    assert (gen_out / "schema.json").read_text(encoding="utf-8") == '{"old": true}\n'
    assert (gen_out / "stray.json").is_file()


def test_f23_coverage_check_catches_synthetic_drift_without_mutating(tmp_path: Path) -> None:
    """Verify UI coverage.mjs --check catches ledger drift, unreferenced Pick leaves, and illegal WASM value imports."""
    ui_src = REPO_ROOT / "finstack-quant-ui"
    tmp_ui = tmp_path / "finstack-quant-ui"
    tmp_wasm = tmp_path / "finstack-quant-wasm"
    shutil.copytree(ui_src / "scripts", tmp_ui / "scripts")

    dst_nm = tmp_ui / "node_modules"
    dst_nm.mkdir(parents=True)
    for entry in (ui_src / "node_modules").iterdir():
        if entry.name in {".cache", "finstack-quant-wasm"}:
            continue
        (dst_nm / entry.name).symlink_to(entry)
    (dst_nm / "finstack-quant-wasm").symlink_to(tmp_wasm)

    (tmp_wasm / "pkg").mkdir(parents=True)
    (tmp_wasm / "package.json").write_text(
        json.dumps({
            "name": "finstack-quant-wasm",
            "type": "module",
            "types": "./index.d.ts",
            "exports": {".": {"types": "./index.d.ts", "default": "./index.js"}},
        }),
        encoding="utf-8",
    )
    (tmp_wasm / "facade-surface.json").write_text(
        json.dumps({
            "core": {"kind": "namespace"},
            "core.demoFn": {"kind": "function"},
            "core.extraFn": {"kind": "function"},
        }),
        encoding="utf-8",
    )
    (tmp_wasm / "pkg" / "finstack_quant_wasm.d.ts").write_text(
        "export function demoFn(): number;\nexport function extraFn(): number;\n",
        encoding="utf-8",
    )
    (tmp_wasm / "index.d.ts").write_text(
        'import * as wasm from "./pkg/finstack_quant_wasm.js";\n'
        "export interface CoreNamespace {\n"
        "  readonly demoFn: typeof wasm.demoFn;\n"
        "  readonly extraFn: typeof wasm.extraFn;\n"
        "}\n"
        "export declare const core: CoreNamespace;\n",
        encoding="utf-8",
    )

    (tmp_ui / "tsconfig.json").write_text(
        json.dumps({
            "compilerOptions": {
                "target": "ES2022",
                "module": "ESNext",
                "moduleResolution": "Bundler",
                "strict": True,
                "noEmit": True,
                "skipLibCheck": True,
            }
        }),
        encoding="utf-8",
    )
    worker_base = tmp_ui / "registry" / "shared" / "file"
    (worker_base / "services").mkdir(parents=True)
    (worker_base / "finstack.worker.ts").write_text(
        'import { core } from "finstack-quant-wasm";\n'
        'import { runDemo } from "./services/demo";\n'
        "export function boot() { return runDemo({ core }); }\n",
        encoding="utf-8",
    )
    demo_ts = worker_base / "services" / "demo.ts"
    clean_demo = (
        'import type { core } from "finstack-quant-wasm";\n'
        'export type DemoNative = { core: Pick<typeof core, "demoFn"> };\n'
        "export function runDemo(native: DemoNative) { return native.core.demoFn(); }\n"
    )
    demo_ts.write_text(clean_demo, encoding="utf-8")

    ledger_path = tmp_ui / "facade-coverage.json"
    clean_ledger = json.dumps({"covered": ["core.demoFn"], "planned": {"core.extraFn": "s1"}, "excluded": {}}) + "\n"
    ledger_path.write_text(clean_ledger, encoding="utf-8")

    cov_script = str(tmp_ui / "scripts" / "coverage.mjs")

    # Case 1: clean baseline
    r_ok = run_cmd(["node", cov_script, "--check"], cwd=tmp_ui, timeout=60)
    assert r_ok.returncode == 0, r_ok.stdout + r_ok.stderr
    assert "Facade coverage: 1/2" in r_ok.stdout

    # Case 2: drifted ledger (uncovered picked unit) -> fails without mutating facade-coverage.json
    drifted_ledger = json.dumps({"covered": [], "planned": {"core.extraFn": "s1"}, "excluded": {}}) + "\n"
    ledger_path.write_text(drifted_ledger, encoding="utf-8")
    r_drift = run_cmd(["node", cov_script, "--check"], cwd=tmp_ui, timeout=60)
    assert r_drift.returncode != 0
    assert "Picked `core.demoFn` is not in `covered`" in (r_drift.stdout + r_drift.stderr)
    assert ledger_path.read_text(encoding="utf-8") == drifted_ledger

    # Case 3: unreferenced Pick leaf
    ledger_path.write_text(
        json.dumps({"covered": ["core.demoFn", "core.extraFn"], "planned": {}, "excluded": {}}) + "\n",
        encoding="utf-8",
    )
    demo_ts.write_text(
        'import type { core } from "finstack-quant-wasm";\n'
        'export type DemoNative = { core: Pick<typeof core, "demoFn" | "extraFn"> };\n'
        "export function runDemo(native: DemoNative) { return native.core.demoFn(); }\n",
        encoding="utf-8",
    )
    r_unref = run_cmd(["node", cov_script, "--check"], cwd=tmp_ui, timeout=60)
    assert r_unref.returncode != 0
    assert "never references it" in (r_unref.stdout + r_unref.stderr)

    # Case 4: illegal value import of finstack-quant-wasm inside sibling service file
    ledger_path.write_text(clean_ledger, encoding="utf-8")
    demo_ts.write_text(
        'import { core } from "finstack-quant-wasm";\n'
        'export type DemoNative = { core: Pick<typeof core, "demoFn"> };\n'
        "export function runDemo(native: DemoNative) { return native.core.demoFn() + core.demoFn(); }\n",
        encoding="utf-8",
    )
    r_val = run_cmd(["node", cov_script, "--check"], cwd=tmp_ui, timeout=60)
    assert r_val.returncode != 0
    assert "value-imports" in (r_val.stdout + r_val.stderr)


# ---------------------------------------------------------------------------
# F24-F27: Python stub tests, batched ty, wire host proof, rust_names/zero_trace, notebooks, docs-site
# ---------------------------------------------------------------------------


def _parametrize_argnames(fn: ast.FunctionDef | ast.AsyncFunctionDef) -> list[tuple[str, ...]]:
    """Extract parameter name tuples from `@pytest.mark.parametrize(...)` decorators on `fn`."""
    found: list[tuple[str, ...]] = []
    for dec in fn.decorator_list:
        if not (
            isinstance(dec, ast.Call)
            and isinstance(dec.func, ast.Attribute)
            and dec.func.attr == "parametrize"
            and dec.args
        ):
            continue
        arg0 = dec.args[0]
        if isinstance(arg0, ast.Constant) and isinstance(arg0.value, str):
            found.append(tuple(part.strip() for part in arg0.value.split(",") if part.strip()))
        elif isinstance(arg0, (ast.Tuple, ast.List)):
            names = [e.value for e in arg0.elts if isinstance(e, ast.Constant) and isinstance(e.value, str)]
            found.append(tuple(names))
    return found


def _is_pytest_fail_stmt(stmt: ast.stmt) -> bool:
    """Return True if `stmt` is an expression statement calling `pytest.fail(...)` or `fail(...)`."""
    if not isinstance(stmt, ast.Expr) or not isinstance(stmt.value, ast.Call):
        return False
    func = stmt.value.func
    if isinstance(func, ast.Attribute) and func.attr == "fail":
        return isinstance(func.value, ast.Name) and func.value.id == "pytest"
    return isinstance(func, ast.Name) and func.id == "fail"


def _has_outer_assert_after_loop(fn: ast.FunctionDef | ast.AsyncFunctionDef) -> bool:
    """Return True if `fn` iterates (loop or comprehension) and has an `assert` or `pytest.fail` outside loops."""
    has_iter = any(
        isinstance(n, (ast.For, ast.AsyncFor, ast.ListComp, ast.SetComp, ast.GeneratorExp)) for n in ast.walk(fn)
    )
    if not has_iter:
        return False

    def _has_assert_outside_loops(stmts: list[ast.stmt]) -> bool:
        for stmt in stmts:
            if isinstance(stmt, ast.Assert) or _is_pytest_fail_stmt(stmt):
                return True
            if isinstance(stmt, ast.If) and (
                _has_assert_outside_loops(stmt.body) or _has_assert_outside_loops(stmt.orelse)
            ):
                return True
            if isinstance(stmt, (ast.With, ast.AsyncWith, ast.Try)) and _has_assert_outside_loops(stmt.body):
                return True
        return False

    return _has_assert_outside_loops(fn.body)


def test_f24_per_module_docs_and_keywords_report_all_mismatches() -> None:
    """Verify collapsed per-module runtime-docs and keyword-calls tests collect and report ALL mismatches in one module."""
    rt_path = REPO_ROOT / "finstack-quant-py" / "tests" / "test_runtime_docs.py"
    kw_path = REPO_ROOT / "finstack-quant-py" / "tests" / "parity" / "test_keyword_calls.py"

    for path, banned_params in (
        (rt_path, ("module", "qualname")),
        (kw_path, ("module", "func", "cls", "param")),
    ):
        tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
        per_module_tests: list[ast.FunctionDef | ast.AsyncFunctionDef] = []
        for node in tree.body:
            if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) or not node.name.startswith("test_"):
                continue
            param_sets = _parametrize_argnames(node)
            assert banned_params not in param_sets, (
                f"F24 violation: {path.name}:{node.name} still parametrizes per-symbol/param {banned_params}"
            )
            if any(
                len(pset) == 1 and any(tok in pset[0] for tok in ("module", "stub", "namespace")) for pset in param_sets
            ):
                per_module_tests.append(node)
        assert per_module_tests, f"F24 violation: {path.name} has no per-module parametrized test"
        assert all(_has_outer_assert_after_loop(fn) for fn in per_module_tests), (
            f"F24 violation: {path.name} per-module test does not aggregate all mismatches before asserting"
        )

    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )
    # Clean execution on features module.
    res = run_cmd([
        sys.executable,
        "-m",
        "pytest",
        "-q",
        "finstack-quant-py/tests/test_runtime_docs.py",
        "-k",
        "features",
    ])
    assert res.returncode == 0, res.stdout + res.stderr

    # In-memory 2-mismatch injection probes on features/_transforms.pyi (ZERO tracked-file mutation on disk!).
    target_stub = str((REPO_ROOT / "finstack-quant-py" / "finstack_quant" / "features" / "_transforms.pyi").resolve())

    def _run_injected_pytest(test_rel: str, transform_code: str) -> tuple[int, str]:
        driver = (
            "import builtins, io, os, sys\n"
            "from pathlib import Path\n"
            "import pytest\n"
            f"TARGET = {json.dumps(target_stub)}\n"
            "orig_read_text = Path.read_text\n"
            "orig_read_bytes = Path.read_bytes\n"
            "orig_open = builtins.open\n"
            "def _mutate(text: str) -> str:\n" + "\n".join(f"    {line}" for line in transform_code.splitlines()) + "\n"
            "def patched_read_text(self, *args, **kwargs):\n"
            "    text = orig_read_text(self, *args, **kwargs)\n"
            "    if str(self.resolve()) == TARGET:\n"
            "        return _mutate(text)\n"
            "    return text\n"
            "def patched_read_bytes(self):\n"
            "    data = orig_read_bytes(self)\n"
            "    if str(self.resolve()) == TARGET:\n"
            "        return _mutate(data.decode('utf-8')).encode('utf-8')\n"
            "    return data\n"
            "def patched_open(file, mode='r', *args, **kwargs):\n"
            "    if isinstance(file, (str, os.PathLike)) and 'r' in str(mode):\n"
            "        try:\n"
            "            resolved = Path(file).resolve()\n"
            "            if str(resolved) == TARGET:\n"
            "                mutated = _mutate(orig_read_text(resolved, encoding='utf-8'))\n"
            "                if 'b' in str(mode):\n"
            "                    return io.BytesIO(mutated.encode('utf-8'))\n"
            "                return io.StringIO(mutated)\n"
            "        except (OSError, TypeError):\n"
            "            pass\n"
            "    return orig_open(file, mode, *args, **kwargs)\n"
            "Path.read_text = patched_read_text\n"
            "Path.read_bytes = patched_read_bytes\n"
            "builtins.open = patched_open\n"
            f"raise SystemExit(pytest.main(['-q', '--tb=short', {json.dumps(test_rel)}, '-k', 'features']))\n"
        )
        proc = run_cmd([sys.executable, "-c", driver], cwd=REPO_ROOT, timeout=90)
        return proc.returncode, proc.stdout + proc.stderr

    # Probe A: corrupt docstrings of BOTH `neutralize` and `rank_to_weights` -> 1 failed test reporting BOTH.
    rc_doc, out_doc = _run_injected_pytest(
        "finstack-quant-py/tests/test_runtime_docs.py",
        'text = text.replace("Return cross-sectional OLS residuals", "SYNTHETIC_DOC_MISMATCH_ALPHA", 1)\n'
        'text = text.replace("Convert cross-sectional ranks into", "SYNTHETIC_DOC_MISMATCH_BETA", 1)\n'
        "return text",
    )
    assert rc_doc != 0, f"F24 violation: test_runtime_docs.py missed injected doc mismatches:\n{out_doc}"
    assert "1 failed" in out_doc, f"F24 violation: expected 1 per-module failure for features:\n{out_doc}"
    assert "neutralize" in out_doc, f"F24 violation: per-module runtime docs omitted `neutralize`:\n{out_doc}"
    assert "rank_to_weights" in out_doc, f"F24 violation: per-module runtime docs omitted `rank_to_weights`:\n{out_doc}"

    # Probe B: inject bogus keyword params on BOTH `neutralize` and `rank_to_weights` -> 1 failed test reporting BOTH.
    rc_kw, out_kw = _run_injected_pytest(
        "finstack-quant-py/tests/parity/test_keyword_calls.py",
        'text = text.replace("def neutralize(\\n", "def neutralize(\\n    bogus_kw_alpha_e2e: int,\\n", 1)\n'
        'text = text.replace("def rank_to_weights(\\n", "def rank_to_weights(\\n    bogus_kw_beta_e2e: int,\\n", 1)\n'
        "return text",
    )
    assert rc_kw != 0, f"F24 violation: test_keyword_calls.py missed injected keyword mismatches:\n{out_kw}"
    assert "1 failed" in out_kw, f"F24 violation: expected 1 per-module failure for features:\n{out_kw}"
    assert "bogus_kw_alpha_e2e" in out_kw, f"F24 violation: per-module keyword test omitted alpha mismatch:\n{out_kw}"
    assert "bogus_kw_beta_e2e" in out_kw, f"F24 violation: per-module keyword test omitted beta mismatch:\n{out_kw}"


def test_f24_stub_doctests_catches_failing_example(tmp_path: Path) -> None:
    """Verify run_python_stub_doctests.py exits 1 and reports a failing doctest example."""
    bad_stub = tmp_path / "bad_stub.pyi"
    bad_stub.write_text(
        '"""Synthetic stub.\n\nExamples:\n    >>> 1 + 1\n    3\n"""\n',
        encoding="utf-8",
    )
    res = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "run_python_stub_doctests.py"), str(bad_stub)])
    assert res.returncode == 1
    assert "bad_stub.pyi" in (res.stdout + res.stderr) or "Expected" in (res.stdout + res.stderr)


def test_f25_batched_ty_attributes_errors_to_exact_files(tmp_path: Path) -> None:
    """Verify real test_wire_types.py runs `ty check` once across all 5 targets and attributes PASS/FAIL exactly."""
    wire_path = REPO_ROOT / "finstack-quant-py" / "tests" / "test_wire_types.py"
    wire_tree = ast.parse(wire_path.read_text(encoding="utf-8"), filename=str(wire_path))

    def _is_subproc_run(call: ast.Call) -> bool:
        return (
            isinstance(call.func, ast.Attribute)
            and call.func.attr == "run"
            and isinstance(call.func.value, ast.Name)
            and call.func.value.id == "subprocess"
        )

    subproc_helpers: set[str] = set()
    cached_helpers: set[str] = set()
    multi_target = False
    for node in wire_tree.body:
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        calls = [c for c in ast.walk(node) if isinstance(c, ast.Call) and _is_subproc_run(c)]
        if calls:
            subproc_helpers.add(node.name)
            dec_names = {
                sub.id if isinstance(sub, ast.Name) else sub.attr
                for dec in node.decorator_list
                for sub in ast.walk(dec)
                if isinstance(sub, (ast.Name, ast.Attribute))
            }
            if dec_names & {"cache", "lru_cache", "fixture"}:
                cached_helpers.add(node.name)
            for call in calls:
                if call.args:
                    cmd_arg = call.args[0]
                    if (
                        isinstance(cmd_arg, ast.List)
                        and (any(isinstance(e, ast.Starred) for e in cmd_arg.elts) or len(cmd_arg.elts) >= 6)
                    ) or isinstance(cmd_arg, (ast.BinOp, ast.Name, ast.Call)):
                        multi_target = True
    uncached = subproc_helpers - cached_helpers
    direct_calls = sum(
        1
        for node in wire_tree.body
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name.startswith("test_")
        for child in ast.walk(node)
        if isinstance(child, ast.Call) and isinstance(child.func, ast.Name) and child.func.id in uncached
    )
    assert multi_target, (
        "F25 violation: test_wire_types.py does not yet batch `ty check` into a single multi-target invocation"
    )
    assert direct_calls <= 1, (
        f"F25 violation: test_wire_types.py still calls uncached ty subprocess helper {direct_calls} times"
    )

    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )

    # Stage real test_wire_types.py + non-test helper modules in tmp_path with 4 controlled wire_types/ fixtures.
    staged_repo = tmp_path / "repo"
    staged_py = staged_repo / "finstack-quant-py"
    staged_tests = staged_py / "tests"
    staged_cases = staged_tests / "wire_types"
    staged_cases.mkdir(parents=True)
    (staged_repo / "pyproject.toml").symlink_to(REPO_ROOT / "pyproject.toml")
    (staged_py / "finstack_quant").symlink_to(REPO_ROOT / "finstack-quant-py" / "finstack_quant")

    src_tests = REPO_ROOT / "finstack-quant-py" / "tests"
    shutil.copy2(wire_path, staged_tests / "test_wire_types.py")
    for helper in src_tests.glob("*.py"):
        if not helper.name.startswith("test_"):
            shutil.copy2(helper, staged_tests / helper.name)

    (staged_cases / "accepted_inputs.py").write_text('BAD_ACCEPTED: int = "wrong"\n', encoding="utf-8")
    (staged_cases / "rejected_inputs.py").write_text('EXPECTED_REJ: int = "wrong"\n', encoding="utf-8")
    (staged_cases / "accepted_calls.py").write_text(
        "def call_ok() -> None:\n    x: int = 1\n    _ = x\n", encoding="utf-8"
    )
    (staged_cases / "rejected_calls.py").write_text(
        "def call_not_rejected() -> None:\n    x: int = 1\n    _ = x\n", encoding="utf-8"
    )

    count_file = tmp_path / "ty_count.txt"
    staged_test_file = staged_tests / "test_wire_types.py"
    driver = (
        "import json, subprocess\n"
        "from pathlib import Path\n"
        "import pytest\n"
        "orig_run = subprocess.run\n"
        "ty_calls = [0]\n"
        "def wrapped_run(cmd, *args, **kwargs):\n"
        "    head = str(cmd[0]) if isinstance(cmd, (list, tuple)) and cmd else str(cmd)\n"
        "    if Path(head).name == 'ty' or (isinstance(cmd, (list, tuple)) and 'ty' in [Path(str(x)).name for x in cmd[:3]]):\n"
        "        ty_calls[0] += 1\n"
        "    return orig_run(cmd, *args, **kwargs)\n"
        "subprocess.run = wrapped_run\n"
        f"rc = pytest.main(['-v', '--tb=short', {json.dumps(str(staged_test_file))}, '-k', 'type_checker'])\n"
        f"Path({json.dumps(str(count_file))}).write_text(str(ty_calls[0]), encoding='utf-8')\n"
        "raise SystemExit(rc)\n"
    )
    proc = run_cmd([sys.executable, "-c", driver], cwd=staged_repo, timeout=90)
    out = proc.stdout + proc.stderr
    assert count_file.is_file(), f"batched ty driver did not record ty count:\n{out}"
    ty_count = int(count_file.read_text(encoding="utf-8").strip())
    assert ty_count == 1, f"F25 violation: expected exactly 1 batched `ty` subprocess call, observed {ty_count}:\n{out}"

    expected_outcomes = {
        "test_the_type_checker_accepts_every_accepted_input": "FAILED",
        "test_the_type_checker_flags_every_rejected_input": "PASSED",
        "test_the_type_checker_accepts_every_example_field_under_its_setter": "PASSED",
        "test_the_type_checker_accepts_every_accepted_call": "PASSED",
        "test_the_type_checker_flags_every_rejected_call": "FAILED",
    }
    for test_name, outcome in expected_outcomes.items():
        assert re.search(rf"{re.escape(test_name)}\s+{outcome}\b", out), (
            f"F25 violation: expected `{test_name} {outcome}` in batched test_wire_types output:\n{out}"
        )


def test_f25_prove_wire_host_types_never_skips_documented_instances(monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify prove_python_wire_host_types.py still validates documented_instances() and rejects failing classes."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import importlib

    import prove_python_wire_host_types as prover
    from referencing import Registry
    from referencing.jsonschema import DRAFT202012

    schema_uri = "https://finstack_quant.dev/schemas/demo/1/fake_host.schema.json"
    schema = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": schema_uri,
        "type": "object",
        "properties": {"count": {"type": "integer", "minimum": 0}},
        "required": ["count"],
        "additionalProperties": False,
    }
    registry = Registry().with_resource(schema_uri, DRAFT202012.create_resource(schema))

    fake_mod = SimpleNamespace(_E2eFakeHost=_E2eFakeHost)
    orig_import = importlib.import_module

    def fake_import(name: str, package: str | None = None) -> object:
        if name == "finstack_quant.demo":
            return fake_mod
        return orig_import(name, package)

    monkeypatch.setattr(prover.importlib, "import_module", fake_import)
    monkeypatch.setattr(prover, "public_exports", lambda: {"_E2eFakeHost": ["finstack_quant.demo"]})
    monkeypatch.setattr(
        prover, "load_definitions", lambda: (registry, {"_E2eFakeHost": [("demo", schema_uri)]}, {}, [])
    )
    monkeypatch.setattr(prover, "hook_encode", lambda obj: json.loads(obj.to_json()))
    if hasattr(prover, "ProcessPoolExecutor"):
        monkeypatch.setattr(prover, "ProcessPoolExecutor", concurrent.futures.ThreadPoolExecutor)

    orig_doc_inst = prover.documented_instances

    def patched_doc_inst(cls: type) -> list[object]:
        if cls is _E2eFakeHost:
            return [_E2eFakeHost.invalid()]
        return orig_doc_inst(cls)

    monkeypatch.setattr(prover, "documented_instances", patched_doc_inst)

    found = prover.instances(_E2eFakeHost, [])
    assert any(isinstance(item, _E2eFakeHost) and item.count == -5 for item in found), (
        "F25 zero-weakening violation: instances() skipped documented_instances()"
    )
    prove_sig = inspect.signature(prover.prove)
    prove_kwargs: dict[str, Any] = {}
    if "workers" in prove_sig.parameters:
        prove_kwargs["workers"] = 1
    elif "jobs" in prove_sig.parameters:
        prove_kwargs["jobs"] = 1
    proven, unproven = prover.prove(**prove_kwargs)
    assert "_E2eFakeHost" not in proven, (
        "F25 zero-weakening violation: prove() accepted class with failing documented instance"
    )
    assert "_E2eFakeHost" in unproven


def test_f25_rust_names_and_zero_trace_catch_injected_violations(monkeypatch: pytest.MonkeyPatch) -> None:
    """Verify test_rust_names and test_zero_trace_invariants catch injected violations without prefilter misses."""
    # 1. Load test_zero_trace_invariants cleanly (no top-level finstack_quant import).
    zt_path = REPO_ROOT / "finstack-quant-py" / "tests" / "parity" / "test_zero_trace_invariants.py"
    zt_spec = importlib.util.spec_from_file_location("_e2e_zero_trace", zt_path)
    assert zt_spec is not None
    assert zt_spec.loader is not None
    zt = importlib.util.module_from_spec(zt_spec)
    sys.modules["_e2e_zero_trace"] = zt
    try:
        zt_spec.loader.exec_module(zt)
    finally:
        sys.modules.pop("_e2e_zero_trace", None)

    ts_src = 'const a = wasm["validateSurface"];\nconst b = wasm?.[\'prettyInstrumentJson\'];\n// wasm["prettyInstrumentJson"];\n'
    assert zt._RETIRED_WORD.findall(zt._code(ts_src, ".ts")) == ["validateSurface", "prettyInstrumentJson"]
    rs_src = "impl CovenantEngine {\n    pub fn from_specs() {}\n}\n"
    assert [name for _, name in zt._retired_impl_members(zt._code(rs_src, ".rs"))] == ["CovenantEngine::from_specs"]
    assert zt._RETIRED_SCOPED_REFERENCE.findall(zt._code("CFKind::parse(x)", ".rs")) == ["CFKind::parse"]

    # 2. Verify test_rust_names scanner helpers when finstack_quant extension is built.
    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    from rust_source import mask_non_code

    rn_path = REPO_ROOT / "finstack-quant-py" / "tests" / "parity" / "test_rust_names.py"
    rn_spec = importlib.util.spec_from_file_location("_e2e_rust_names", rn_path)
    assert rn_spec is not None
    assert rn_spec.loader is not None
    rn = importlib.util.module_from_spec(rn_spec)
    sys.modules["_e2e_rust_names"] = rn
    try:
        rn_spec.loader.exec_module(rn)
    finally:
        sys.modules.pop("_e2e_rust_names", None)

    sample_rs = (
        "#[cfg(test)]\nmod t { pub fn hidden() {} }\n"
        'const S: &str = r#"pub fn fake() {}"#;\n'
        "/* pub struct Fake {} */\n"
        "pub fn real_fn() {}\n"
    )
    strip_non_code = getattr(rn, "_code_only", None) or getattr(rn, "mask_non_code", None) or mask_non_code
    cleaned = rn._without_test_items(strip_non_code(sample_rs))
    assert "real_fn" in cleaned
    assert "hidden" not in cleaned
    assert "fake" not in cleaned
    assert "Fake" not in cleaned


def test_f26_notebook_runner_invalid_jobs_and_guard_enforcement(tmp_path: Path) -> None:
    """Verify run_all_notebooks.py rejects invalid --jobs/env/paths and enforces fail/stderr/extension-hash guards."""
    runner = str(REPO_ROOT / "finstack-quant-py" / "examples" / "notebooks" / "run_all_notebooks.py")

    # (a) Invalid --jobs and FQ_NOTEBOOK_JOBS against a NON-EMPTY notebook root (cannot pass on "No notebooks found").
    jobs_dir = tmp_path / "jobs_nonempty"
    jobs_dir.mkdir()
    (jobs_dir / "one.ipynb").write_text(
        json.dumps(make_synthetic_notebook(["x = 1\nassert x == 1\n"])),
        encoding="utf-8",
    )
    for bad_jobs in ("0", "-1"):
        res = run_cmd([sys.executable, runner, "--notebook-root", str(jobs_dir), "--jobs", bad_jobs])
        assert res.returncode == 2, f"F26 violation: --jobs {bad_jobs} exited {res.returncode}"
        assert "No notebooks found" not in (res.stdout + res.stderr)
    for bad_env in ("0", "bogus"):
        env = {**os.environ, "FQ_NOTEBOOK_JOBS": bad_env}
        res = run_cmd([sys.executable, runner, "--notebook-root", str(jobs_dir)], env=env)
        assert res.returncode == 2, (
            f"F26 violation: invalid FQ_NOTEBOOK_JOBS={bad_env!r} exited {res.returncode} (expected 2): "
            f"{res.stdout}{res.stderr}"
        )
        assert "No notebooks found" not in (res.stdout + res.stderr)

    # (b) Empty notebook root -> exit 1
    empty = tmp_path / "empty_nbs"
    empty.mkdir()
    r_empty = run_cmd([sys.executable, runner, "--notebook-root", str(empty)])
    assert r_empty.returncode == 1
    assert "No notebooks found" in (r_empty.stdout + r_empty.stderr)

    # (c) Traversal --directory ../escape with an outside notebook -> exit 2
    escape_dir = tmp_path / "escape"
    escape_dir.mkdir()
    (escape_dir / "outside.ipynb").write_text(json.dumps(make_synthetic_notebook(["x = 1"])), encoding="utf-8")
    r_esc = run_cmd([sys.executable, runner, "--notebook-root", str(empty), "--directory", "../escape"])
    assert r_esc.returncode == 2

    # (d) Guard enforcement on real kernel execution (requires built finstack_quant extension)
    assert has_built_finstack_extension(), (
        "M4/M6 build prerequisite missing: finstack_quant extension not built; run `mise run python-build` first"
    )

    fail_dir = tmp_path / "nb_fail"
    fail_dir.mkdir()
    (fail_dir / "fail.ipynb").write_text(
        json.dumps(make_synthetic_notebook(["assert False, 'boom'"])), encoding="utf-8"
    )
    r_fail = run_cmd([sys.executable, runner, "--notebook-root", str(fail_dir), "--timeout", "30", "--jobs", "1"])
    assert r_fail.returncode == 1
    assert "AssertionError" in (r_fail.stdout + r_fail.stderr)

    stderr_dir = tmp_path / "nb_stderr"
    stderr_dir.mkdir()
    (stderr_dir / "err.ipynb").write_text(
        json.dumps(make_synthetic_notebook(["import sys\nsys.stderr.write('noisy\\n')"])),
        encoding="utf-8",
    )
    r_stderr = run_cmd([sys.executable, runner, "--notebook-root", str(stderr_dir), "--timeout", "30", "--jobs", "1"])
    assert r_stderr.returncode == 1
    assert "stderr" in (r_stderr.stdout + r_stderr.stderr).lower()

    # (e) Live extension-hash mismatch guard: shadow finstack_quant inside notebook_root (child PYTHONPATH precedes parent).
    hash_dir = tmp_path / "nb_hash"
    shadow_pkg = hash_dir / "finstack_quant"
    shadow_pkg.mkdir(parents=True)
    (shadow_pkg / "__init__.py").write_text("from . import finstack_quant\n", encoding="utf-8")
    (shadow_pkg / "finstack_quant.py").write_text('__version__ = "shadow-tampered"\n', encoding="utf-8")
    (hash_dir / "ok.ipynb").write_text(
        json.dumps(make_synthetic_notebook(["x = 1 + 1\nassert x == 2\n"])),
        encoding="utf-8",
    )
    r_hash = run_cmd([sys.executable, runner, "--notebook-root", str(hash_dir), "--timeout", "30", "--jobs", "1"])
    assert r_hash.returncode == 1, (
        f"F26 violation: shadowed extension did not trip hash guard:\n{r_hash.stdout}{r_hash.stderr}"
    )
    assert "Notebook kernel loaded a different finstack extension" in (r_hash.stdout + r_hash.stderr), (
        f"F26 violation: missing extension mismatch diagnostic:\n{r_hash.stdout}{r_hash.stderr}"
    )


def test_f27_docs_site_invalid_jobs_and_incremental_invalidation(tmp_path: Path) -> None:
    """Verify docs-site --jobs validation and incremental cache invalidation across all 5 fingerprint dimensions."""
    for script_rel in ("docs-site/gen/run_lesson_snippets.py", "docs-site/gen/build_labs.py"):
        help_res = run_cmd([sys.executable, str(REPO_ROOT / script_rel), "--help"])
        assert help_res.returncode == 0, help_res.stderr
        assert "--jobs" in help_res.stdout, f"F27 violation: {script_rel} does not yet accept --jobs"
        assert "--force" in help_res.stdout, f"F27 violation: {script_rel} does not yet accept --force"
        for bad_jobs in ("0", "-1"):
            res = run_cmd([sys.executable, str(REPO_ROOT / script_rel), "--jobs", bad_jobs])
            assert res.returncode == 2, f"F27 violation: {script_rel} --jobs {bad_jobs} did not exit 2"
            assert "unrecognized arguments" not in res.stderr, (
                f"F27 violation: {script_rel} rejected --jobs as unrecognized instead of validating range"
            )

    l1, nb1 = make_docs_site_lesson(
        "1.1",
        "step1",
        "l1.ipynb",
        displayed_code="x = 1 + 1\nprint(x)\n",
        canonical_code="x = 1 + 1\nassert x == 2\nprint(x)\n",
        title="Lesson One",
    )
    l2, nb2 = make_docs_site_lesson(
        "1.2",
        "step2",
        "l2.ipynb",
        displayed_code="b = 3 + 3\nprint(b)\n",
        canonical_code="b = 3 + 3\nassert b == 6\nprint(b)\n",
        title="Lesson Two",
    )
    staged = stage_synthetic_docs_site(tmp_path, lessons=[l1, l2], notebooks={"l1.ipynb": nb1, "l2.ipynb": nb2})
    rls_script = str(staged["site"] / "gen" / "run_lesson_snippets.py")
    ev1 = staged["build"] / "snippets" / "1.1.json"
    ev2 = staged["build"] / "snippets" / "1.2.json"

    def run_rls(*extra: str) -> None:
        proc = run_cmd([sys.executable, rls_script, *extra], cwd=staged["site"], env=staged["env"], timeout=90)
        assert proc.returncode == 0, proc.stdout + proc.stderr

    # Cold run
    run_rls("--jobs", "1")
    assert json.loads(ev1.read_text(encoding="utf-8"))["status"] == "passed"
    assert json.loads(ev2.read_text(encoding="utf-8"))["status"] == "passed"

    # Warm run: both backdated mtimes preserved (0 re-executions)
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    run_rls("--jobs", "1")
    assert ev1.stat().st_mtime_ns == BACKDATED_MTIME_NS, "F27 violation: warm run re-executed unchanged lesson 1.1"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS, "F27 violation: warm run re-executed unchanged lesson 1.2"

    # --force: both rebuild
    run_rls("--jobs", "1", "--force")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS, "F27 violation: --force did not rebuild lesson 1.1"
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS, "F27 violation: --force did not rebuild lesson 1.2"

    # Dimension 1: mutate lesson 1.1 .mdx prose -> ONLY 1.1 rebuilds
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    (staged["content"] / "1/1.1.mdx").write_text(l1["mdx"] + "\nUpdated prose.\n", encoding="utf-8")
    run_rls("--jobs", "1")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 1: edited 1.1.mdx did not trigger rebuild"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS, "Dim 1: untouched 1.2 unexpectedly rebuilt"

    # Dimension 2: mutate notebook l2.ipynb (adding observational assert, preserving published display) -> ONLY 1.2 rebuilds
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    _, nb2_updated = make_docs_site_lesson(
        "1.2",
        "step2",
        "l2.ipynb",
        displayed_code="b = 3 + 3\nprint(b)\n",
        canonical_code="b = 3 + 3\nassert b == 6\nassert b > 0\nprint(b)\n",
        title="Lesson Two",
    )
    (staged["notebooks"] / "l2.ipynb").write_text(json.dumps(nb2_updated, indent=2) + "\n", encoding="utf-8")
    run_rls("--jobs", "1")
    assert ev1.stat().st_mtime_ns == BACKDATED_MTIME_NS, "Dim 2: untouched 1.1 unexpectedly rebuilt"
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 2: edited l2.ipynb did not trigger 1.2 rebuild"

    # Dimension 3: mutate shared fixture -> BOTH rebuild
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    staged["fixture"].write_text('{"seed": 2}\n', encoding="utf-8")
    run_rls("--jobs", "1")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 3: shared fixture change missed lesson 1.1"
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 3: shared fixture change missed lesson 1.2"

    # Dimension 4: mutate synthetic extension (__version__) -> BOTH rebuild
    backdate_mtime(ev1)
    backdate_mtime(ev2)
    staged["fake_ext"].write_text('__version__ = "0.2.0-synthetic"\n', encoding="utf-8")
    run_rls("--jobs", "1")
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 4: runtime identity change missed lesson 1.1"
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS, "Dim 4: runtime identity change missed lesson 1.2"

    # Dimension 5: delete 1.1.json -> 1.1 recreated, 1.2 untouched
    backdate_mtime(ev2)
    ev1.unlink()
    run_rls("--jobs", "1")
    assert ev1.is_file()
    assert json.loads(ev1.read_text(encoding="utf-8"))["status"] == "passed"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS, "Dim 5: deleting 1.1.json unexpectedly rebuilt 1.2"


def test_f27_docs_site_corrupt_cache_recovery_and_parallel_failure(tmp_path: Path) -> None:
    """Verify docs-site recovers from corrupt cache JSON and propagates parallel --jobs 2 failure cleanly."""
    help_out = run_cmd([sys.executable, str(REPO_ROOT / "docs-site/gen/run_lesson_snippets.py"), "--help"]).stdout
    assert "--jobs" in help_out, "F27 violation: docs-site/gen/run_lesson_snippets.py does not yet accept --jobs"

    l1, nb1 = make_docs_site_lesson(
        "1.1",
        "ok",
        "l1.ipynb",
        displayed_code="x = 1 + 1\nprint(x)\n",
        canonical_code="x = 1 + 1\nassert x == 2\nprint(x)\n",
        title="Good",
    )
    l2, nb2 = make_docs_site_lesson(
        "1.2",
        "fail",
        "l2.ipynb",
        displayed_code="y = 1\nprint(y)\n",
        canonical_code='y = 1\nassert False, "boom"\nprint(y)\n',
        title="Bad",
    )
    staged = stage_synthetic_docs_site(tmp_path, lessons=[l1, l2], notebooks={"l1.ipynb": nb1, "l2.ipynb": nb2})
    rls_script = str(staged["site"] / "gen" / "run_lesson_snippets.py")
    snip_dir = staged["build"] / "snippets"
    snip_dir.mkdir(parents=True, exist_ok=True)

    # Corrupt cache JSON for lesson 1.1 -> recovers cleanly via subprocess
    (snip_dir / "1.1.json").write_text("{truncated", encoding="utf-8")
    r_rec = run_cmd(
        [sys.executable, rls_script, "--lesson", "1.1", "--jobs", "1"],
        cwd=staged["site"],
        env=staged["env"],
        timeout=90,
    )
    assert r_rec.returncode == 0, r_rec.stdout + r_rec.stderr
    recovered = json.loads((snip_dir / "1.1.json").read_text(encoding="utf-8"))
    assert recovered["status"] == "passed"

    # Parallel --jobs 2 with 1 passing + 1 failing lesson -> exits 1, no passing evidence for failing 1.2
    r_par = run_cmd(
        [sys.executable, rls_script, "--jobs", "2"],
        cwd=staged["site"],
        env=staged["env"],
        timeout=90,
    )
    assert r_par.returncode == 1, f"F27 violation: parallel failure was swallowed:\n{r_par.stdout}{r_par.stderr}"
    bad_ev = snip_dir / "1.2.json"
    assert not bad_ev.exists() or json.loads(bad_ev.read_text(encoding="utf-8")).get("status") != "passed"
    assert json.loads((snip_dir / "1.1.json").read_text(encoding="utf-8"))["status"] == "passed"


# ---------------------------------------------------------------------------
# F28-F30: slice_gate corner cases, standalone builds, workflow non-dropping gates
# ---------------------------------------------------------------------------


def test_f28_slice_gate_corner_cases_empty_unknown_multidomain_and_from(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Verify slice_gate handles empty diffs, unknown/config fallbacks, multi-domain unions, --from, and failure halt."""
    monkeypatch.syspath_prepend(str(REPO_ROOT / "scripts"))
    import slice_gate as sg

    all_stage_names = set(sg.STAGES)

    # Empty diff -> 0 stages selected, 0 commands invoked
    rc_empty, sel_empty, _o, _e = parse_slice_gate_dry_run([])
    assert rc_empty == 0
    assert sel_empty == []
    repo_e, log_e, env_e = stage_synthetic_slice_gate_repo(tmp_path / "empty")
    r_run_e = run_cmd([sys.executable, str(repo_e / "scripts" / "slice_gate.py"), "--paths"], cwd=repo_e, env=env_e)
    assert r_run_e.returncode == 0
    assert read_jsonl(log_e) == []

    # Unknown paths and global config/lockfiles conservatively select ALL stages
    for conservative_path in (
        "brand-new-dir/foo.txt",
        "unknown.cfg",
        "mise.toml",
        "Cargo.lock",
        "uv.lock",
        "pyproject.toml",
        ".github/workflows/checks.yml",
        "finstack-quant-ui/package-lock.json",
    ):
        rc_c, sel_c, _o, _e = parse_slice_gate_dry_run([conservative_path])
        assert rc_c == 0
        assert set(sel_c) == all_stage_names, f"conservative fallback weakened for {conservative_path}: {sel_c}"

    # Multi-domain union: docs + UI + Python unit test -> excludes gen-check, python-examples, rust-test, wasm-test
    rc_m, sel_m, _o, _e = parse_slice_gate_dry_run([
        "docs/index.md",
        "finstack-quant-ui/src/a.tsx",
        "finstack-quant-py/tests/test_a.py",
    ])
    assert rc_m == 0
    assert set(sel_m) == {"lint", "python-test", "ui-check"}, (
        f"F28 violation: multi-domain diff over-triggered: {sel_m}"
    )

    # Invalid --from -> exit 2
    rc_bad, _sel_b, _o, err_b = parse_slice_gate_dry_run(["docs/index.md"], extra_args=["--from", "nonexistent-stage"])
    assert rc_bad == 2
    assert err_b.strip()

    # Failure halt & resume hint + --from resume
    repo_f, log_f, env_f = stage_synthetic_slice_gate_repo(tmp_path / "fail", failing_stage="rust-test")
    r_fail = run_cmd(
        [sys.executable, str(repo_f / "scripts" / "slice_gate.py"), "--paths", "finstack-quant/core/src/lib.rs"],
        cwd=repo_f,
        env=env_f,
    )
    assert r_fail.returncode == 1
    assert "Resume with: mise run slice-gate --from rust-test" in (r_fail.stdout + r_fail.stderr)
    invoked_f = [c["stage"] for c in read_jsonl(log_f)]
    assert "python-test" not in invoked_f
    assert "gen-write" not in invoked_f

    repo_r, log_r, env_r = stage_synthetic_slice_gate_repo(tmp_path / "resume")
    r_res = run_cmd(
        [
            sys.executable,
            str(repo_r / "scripts" / "slice_gate.py"),
            "--from",
            "python-test",
            "--paths",
            "finstack-quant/core/src/lib.rs",
        ],
        cwd=repo_r,
        env=env_r,
    )
    assert r_res.returncode == 0, r_res.stdout + r_res.stderr
    invoked_r = [c["stage"] for c in read_jsonl(log_r)]
    assert "rust-test" not in invoked_r
    assert "python-test" in invoked_r
    assert "gen-write" not in invoked_r


@pytest.mark.parametrize("state", ["missing", "stale"])
def test_f28_slice_gate_ui_only_rebuilds_when_wasm_missing_or_stale(tmp_path: Path, state: str) -> None:
    """Verify UI-only slice-gate still rebuilds WASM before ui-check when pkg/pkg-node are missing or stale."""
    repo, calls_log, env = stage_synthetic_slice_gate_repo(tmp_path, wasm_pkg_state=state)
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
    stages = [c["stage"] for c in read_jsonl(calls_log)]
    assert "ui-check" in stages
    wasm_build_indices = [i for i, st in enumerate(stages) if st.startswith("wasm-build")]
    assert wasm_build_indices, f"F28 zero-weakening violation: {state} WASM skipped rebuild before ui-check ({stages})"
    assert max(wasm_build_indices) < stages.index("ui-check")


def test_f28_slice_gate_generated_artifact_and_rust_json_fixture_still_trigger_gen_check() -> None:
    """Verify editing a generated artifact or Rust JSON fixture still selects gen-check."""
    rc1, sel1, _o1, _e1 = parse_slice_gate_dry_run(["finstack-quant-ui/registry.json"])
    assert rc1 == 0
    assert {"lint", "gen-check", "ui-check"} <= set(sel1)

    rc2, sel2, _o2, _e2 = parse_slice_gate_dry_run([
        "finstack-quant/valuations/tests/instruments/json_examples/bond.json"
    ])
    assert rc2 == 0
    assert {"lint", "rust-test", "gen-check"} <= set(sel2)


def test_f29_standalone_tasks_default_to_self_contained_builds(tmp_path: Path) -> None:
    """Verify standalone python-test, wasm-test --doctest, wasm-doc, and gen-check remain self-contained with clean env."""
    cases = [
        ("python-test", [], "maturin"),
        ("python-test", ["--doctest"], "maturin"),
        ("wasm-test", ["--doctest"], "wasm"),
        ("wasm-doc", [], "wasm"),
        ("gen-check", [], "cargo"),
    ]
    for idx, (task_name, args, expected_tool_substr) in enumerate(cases):
        rc, events, _out, err = run_mise_task_stubbed(tmp_path / f"case_{idx}", task_name, args)
        assert rc == 0, f"standalone `{task_name} {args}` failed: {err}"
        tool_names = [e["name"] for e in events if e["kind"] == "tool"]
        assert any(expected_tool_substr in name for name in tool_names), (
            f"F29 safety violation: standalone `{task_name} {args}` skipped its build ({expected_tool_substr}); "
            f"tools invoked: {tool_names}"
        )


def test_f29_all_unknown_from_stage_and_stop_on_failure(tmp_path: Path) -> None:
    """Verify `all --from typo` exits 2 with clear message and early stage failure stops later stages."""
    rc_bad, events_bad, _out_bad, err_bad = run_mise_task_stubbed(tmp_path / "typo", "all", ["--from", "typo"])
    assert rc_bad == 2
    assert "Unknown PR gate stage: typo" in err_bad
    child_tasks = [e["name"] for e in events_bad if e["kind"] == "task" and e["name"] != "all"]
    assert child_tasks == []

    rc_fail, events_fail, _out_f, _err_f = run_mise_task_stubbed(tmp_path / "fail", "all", fail_match="wasm-test")
    assert rc_fail != 0
    ran_tasks = [e["name"] for e in events_fail if e["kind"] == "task"]
    assert "python-test" not in ran_tasks
    assert "python-examples" not in ran_tasks


def test_f30_workflow_checks_never_drop_required_pr_or_nightly_gates() -> None:
    """Verify checks.yml, full-checks.yml, and all-audit preserve every required PR, nightly, and audit gate."""
    checks_text = (REPO_ROOT / ".github" / "workflows" / "checks.yml").read_text(encoding="utf-8")
    for required in (
        "mise run all-audit",
        "mise run pre-commit-run",
        "mise run gen-check",
        "mise run rust-test",
        "mise run python-test",
        "mise run python-examples",
        "mise run wasm-test",
        "mise run ui-check",
    ):
        assert required in checks_text, f"checks.yml dropped required PR gate: {required}"

    full_text = (REPO_ROOT / ".github" / "workflows" / "full-checks.yml").read_text(encoding="utf-8")
    for required in (
        "mise run rust-test --coverage",
        "mise run python-test --coverage",
        "mise run all-doc",
        "mise run rust-test --doctest",
        "mise run python-test --doctest",
        "mise run wasm-test --doctest",
        "mise run rust-test --slow",
        "mise run python-test --slow",
    ):
        assert required in full_text, f"full-checks.yml dropped required nightly gate: {required}"

    tasks = load_mise_tasks()
    audit_text = json.dumps(tasks["all-audit"]) + "\n" + json.dumps(tasks.get("rust-audit", {}))
    assert "cargo deny check" in audit_text
    for lockfile in (
        "Cargo.lock",
        "uv.lock",
        "docs-site/package-lock.json",
        "finstack-quant-ui/package-lock.json",
        "finstack-quant-ui/site/package-lock.json",
        "finstack-quant-wasm/package-lock.json",
    ):
        assert lockfile in audit_text, f"all-audit dropped lockfile: {lockfile}"
