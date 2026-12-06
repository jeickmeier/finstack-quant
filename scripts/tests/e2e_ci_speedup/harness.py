"""Shared opaque-box harness, staging fixtures, and orchestration helpers for F1-F30 E2E tests."""

from __future__ import annotations

import ast
from collections.abc import Iterable
from functools import cache
import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tomllib
from typing import Any

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
BACKDATED_MTIME_SEC = 1_700_000_000
BACKDATED_MTIME_NS = 1_700_000_000_000_000_000

_SLICE_STAGE_RE = re.compile(r"^\s*([a-z-]+)\s+(run|skip)\b")
_RUST_CRATE_RE = re.compile(r" \(.*\)$")
_MISE_RUN_RE = re.compile(r"mise run ([a-z0-9-]+(?: --[a-z-]+)*)")
_MISE_RUN_LINE_RE = re.compile(r"\bmise\s+run\s+([^\n;&|)]+)")
_MISE_VALUE_FLAGS = frozenset({"-j", "--jobs", "-C", "--cd", "-E", "--env", "--output"})


def resolve_tool(name: str) -> str:
    """Resolve an executable name or path into an absolute executable string."""
    if name in {"python", "python3"}:
        return sys.executable
    candidate = Path(name)
    if candidate.is_absolute() or os.sep in name:
        return str(candidate)
    resolved = shutil.which(name)
    if resolved is None:
        raise RuntimeError(f"Required executable not found on PATH: {name}")
    return resolved


def run_cmd(
    argv: list[str],
    *,
    cwd: Path = REPO_ROOT,
    env: dict[str, str] | None = None,
    timeout: int = 60,
) -> subprocess.CompletedProcess[str]:
    """Run one subprocess with resolved argv, captured text output, and no shell."""
    cmd = [resolve_tool(argv[0]), *argv[1:]]
    return subprocess.run(  # noqa: S603 -- centralized fixed-argv subprocess helper; no shell.
        cmd,
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=timeout,
    )


def backdate_mtime(path: Path) -> None:
    """Deterministically set a file's mtime to BACKDATED_MTIME_SEC."""
    os.utime(path, (BACKDATED_MTIME_SEC, BACKDATED_MTIME_SEC))


def load_toml(rel_path: str) -> dict[str, Any]:
    """Load a repository TOML file relative to REPO_ROOT."""
    return tomllib.loads((REPO_ROOT / rel_path).read_text(encoding="utf-8"))


def load_mise_tasks() -> dict[str, Any]:
    """Load the `[tasks]` table from root `mise.toml`."""
    return load_toml("mise.toml")["tasks"]


def load_yaml(rel_path: str) -> dict[str, Any]:
    """Load a repository YAML file relative to REPO_ROOT."""
    loaded = yaml.safe_load((REPO_ROOT / rel_path).read_text(encoding="utf-8"))
    if not isinstance(loaded, dict):
        raise TypeError(f"{rel_path} did not parse to a YAML mapping")
    return loaded


def git_status_porcelain() -> str:
    """Return `git status --porcelain` output for REPO_ROOT."""
    result = run_cmd(["git", "status", "--porcelain"], cwd=REPO_ROOT)
    if result.returncode != 0:
        raise RuntimeError(f"git status failed: {result.stderr}")
    return result.stdout


def git_check_ignore(rel_path: str) -> bool:
    """Return True when git ignores `rel_path` in REPO_ROOT."""
    result = run_cmd(["git", "check-ignore", "-q", rel_path], cwd=REPO_ROOT)
    return result.returncode == 0


def cargo_tree_features(*selection: str) -> dict[str, frozenset[str]]:
    """Return package (`name version`) -> enabled features from `cargo tree --locked`."""
    result = run_cmd(
        ["cargo", "tree", "--locked", *selection, "--prefix", "none", "-f", "{p}|{f}"],
        cwd=REPO_ROOT,
        timeout=120,
    )
    if result.returncode != 0:
        raise RuntimeError(f"cargo tree failed for {selection}: {result.stderr}")
    features: dict[str, set[str]] = {}
    for line in result.stdout.splitlines():
        package, _, enabled = line.replace(" (*)", "").partition("|")
        name = _RUST_CRATE_RE.sub("", package).strip()
        if not name:
            continue
        features.setdefault(name, set()).update(feature for feature in enabled.split(",") if feature)
    return {name: frozenset(enabled) for name, enabled in features.items()}


@cache
def cargo_metadata_no_deps() -> dict[str, Any]:
    """Return cached `cargo metadata --no-deps --format-version 1` output."""
    result = run_cmd(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=REPO_ROOT, timeout=60)
    if result.returncode != 0:
        raise RuntimeError(f"cargo metadata failed: {result.stderr}")
    return json.loads(result.stdout)


def extract_workflow_mise_runs(rel_path: str) -> list[str]:
    """Return every non-comment `mise run <task> [--flags]` in a workflow file."""
    lines = (REPO_ROOT / rel_path).read_text(encoding="utf-8").splitlines()
    return _MISE_RUN_RE.findall("\n".join(line for line in lines if not line.lstrip().startswith("#")))


def doctest_cargo_selection() -> tuple[str, ...]:
    """Parse the `--workspace`/`--exclude` flags from `mise.toml` `rust-test` `--doctest` command."""
    tasks = load_mise_tasks()
    run_text = str(tasks["rust-test"]["run"])
    for line in run_text.splitlines():
        match = re.search(r"\bcargo\s+test\s+(.+)", line)
        if not match or "--workspace" not in match.group(1) or "--doc" not in match.group(1):
            continue
        tokens = shlex.split(match.group(1))
        selection: list[str] = []
        i = 0
        while i < len(tokens):
            tok = tokens[i]
            if tok == "--workspace":
                selection.append(tok)
            elif tok == "--exclude" and i + 1 < len(tokens):
                selection.extend([tok, tokens[i + 1]])
                i += 1
            i += 1
        if selection:
            return tuple(selection)
    return ("--workspace", "--exclude", "finstack-quant-py", "--exclude", "finstack-quant-wasm")


def collect_task_commands(
    tasks: dict[str, Any],
    task_name: str,
    seen: set[str] | None = None,
    *,
    skip_tasks: frozenset[str] | set[str] | None = None,
) -> list[str]:
    """Recursively collect shell command strings from a mise task, its depends, and subtasks."""
    visited = set() if seen is None else seen
    if task_name in visited or task_name not in tasks or (skip_tasks and task_name in skip_tasks):
        return []
    visited.add(task_name)
    spec = tasks[task_name]
    commands: list[str] = []
    for dep in spec.get("depends", []):
        if isinstance(dep, str):
            dep_name = dep.split()[0]
            commands.extend(collect_task_commands(tasks, dep_name, visited, skip_tasks=skip_tasks))
    run_spec = spec.get("run")
    items: list[Any]
    if isinstance(run_spec, str):
        items = [run_spec]
    elif isinstance(run_spec, list):
        items = run_spec
    else:
        items = []
    for item in items:
        if isinstance(item, str):
            commands.append(item)
            for match in _MISE_RUN_LINE_RE.finditer(item):
                segment = match.group(1)
                for group in segment.split(":::"):
                    try:
                        tokens = shlex.split(group)
                    except ValueError:
                        tokens = group.split()
                    idx = 0
                    while idx < len(tokens):
                        tok = tokens[idx]
                        if tok in _MISE_VALUE_FLAGS:
                            idx += 2
                            continue
                        if tok.startswith("-"):
                            idx += 1
                            continue
                        if re.fullmatch(r"[a-z0-9-]+", tok):
                            commands.extend(collect_task_commands(tasks, tok, visited, skip_tasks=skip_tasks))
                        break
        elif isinstance(item, dict):
            if "task" in item and isinstance(item["task"], str):
                commands.extend(collect_task_commands(tasks, item["task"].split()[0], visited, skip_tasks=skip_tasks))
            if "tasks" in item and isinstance(item["tasks"], list):
                for sub in item["tasks"]:
                    if isinstance(sub, str):
                        commands.extend(collect_task_commands(tasks, sub.split()[0], visited, skip_tasks=skip_tasks))
    return commands


def stage_script_repo(tmp_path: Path, scripts: Iterable[str]) -> Path:
    """Copy selected repository scripts (plus rust_source.py when present) into tmp_path/scripts."""
    scripts_dir = tmp_path / "scripts"
    scripts_dir.mkdir(parents=True, exist_ok=True)
    needed = set(scripts)
    rust_source = REPO_ROOT / "scripts" / "rust_source.py"
    if rust_source.is_file():
        needed.add("rust_source.py")
    for name in sorted(needed):
        src = REPO_ROOT / "scripts" / name
        dst = scripts_dir / name
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
    return tmp_path


def stage_wasm_package_copy(
    tmp_path: Path,
    *,
    symlink_types: bool = False,
    symlink_src: bool = False,
    symlink_schemas: bool = False,
    symlink_pkg: bool = False,
    copy_lint_configs: bool = False,
) -> Path:
    """Stage an isolated finstack-quant-wasm copy with a real non-.cache node_modules directory."""
    src_pkg = REPO_ROOT / "finstack-quant-wasm"
    dst_pkg = tmp_path / "finstack-quant-wasm"
    dst_pkg.mkdir(parents=True, exist_ok=True)

    if copy_lint_configs:
        (dst_pkg / "scripts").mkdir(parents=True, exist_ok=True)
        shutil.copy2(
            src_pkg / "scripts" / "check-exports-boundary.mjs",
            dst_pkg / "scripts" / "check-exports-boundary.mjs",
        )
        for cfg in ("eslint.config.js", ".prettierignore"):
            if (src_pkg / cfg).is_file():
                shutil.copy2(src_pkg / cfg, dst_pkg / cfg)
    else:
        shutil.copytree(src_pkg / "scripts", dst_pkg / "scripts", dirs_exist_ok=True)
    shutil.copy2(src_pkg / "package.json", dst_pkg / "package.json")
    if (src_pkg / ".prettierrc.json").is_file():
        shutil.copy2(src_pkg / ".prettierrc.json", dst_pkg / ".prettierrc.json")

    # Real node_modules directory symlinking every child EXCEPT `.cache` so ESLint/Prettier
    # caches stay strictly inside tmp_path and never pollute the real repository.
    src_nm = src_pkg / "node_modules"
    dst_nm = dst_pkg / "node_modules"
    dst_nm.mkdir(exist_ok=True)
    if src_nm.is_dir():
        for entry in src_nm.iterdir():
            if entry.name == ".cache":
                continue
            target = dst_nm / entry.name
            if not target.exists():
                target.symlink_to(entry)

    optional_links = [
        (symlink_types, "types"),
        (symlink_src, "src"),
        (symlink_schemas, "schemas"),
        (symlink_pkg, "pkg"),
    ]
    for enabled, name in optional_links:
        if enabled and (src_pkg / name).exists():
            link = dst_pkg / name
            if not link.exists():
                link.symlink_to(src_pkg / name)

    return dst_pkg


def stage_synthetic_schema_workspace(
    tmp_path: Path,
    *,
    conflict_def: bool = False,
    broken_ref: bool = False,
    rust_doc_fence: bool = False,
) -> Path:
    """Create a tiny 2-crate schema workspace under tmp_path for fast TS/Python codegen tests."""
    alpha_dir = tmp_path / "finstack-quant" / "alpha" / "schemas" / "alpha" / "1"
    beta_dir = tmp_path / "finstack-quant" / "beta" / "schemas" / "beta" / "1"
    alpha_dir.mkdir(parents=True, exist_ok=True)
    beta_dir.mkdir(parents=True, exist_ok=True)

    desc = "Alpha input specification."
    if rust_doc_fence:
        desc = "Alpha input specification.\n\n# Examples\n\n```rust\nlet x = 1;\n```\n"

    alpha_schema: dict[str, Any] = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://finstack_quant.dev/schemas/alpha/1/alpha_spec.schema.json",
        "title": "AlphaSpec",
        "description": desc,
        "type": "object",
        "properties": {
            "id": {"type": "string"},
            "tag": {"$ref": "#/$defs/SharedTag"},
        },
        "required": ["id"],
        "additionalProperties": False,
        "$defs": {
            "SharedTag": {
                "type": "string",
                "enum": ["low", "high"],
            }
        },
    }
    alpha_bytes = (json.dumps(alpha_schema, indent=2) + "\n").encode("utf-8")
    (alpha_dir / "alpha_spec.schema.json").write_bytes(alpha_bytes)

    alpha_index: dict[str, Any] = {
        "artifacts": [
            {
                "$id": alpha_schema["$id"],
                "bytes": len(alpha_bytes),
                "kind": "input",
                "path": "schemas/alpha/1/alpha_spec.schema.json",
                "summary": "Alpha input specification.",
                "title": "AlphaSpec",
                "type_name": "AlphaSpec",
            }
        ]
    }
    if conflict_def:
        alpha_extra = {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://finstack_quant.dev/schemas/alpha/1/alpha_other.schema.json",
            "title": "AlphaOther",
            "type": "object",
            "properties": {"tag": {"$ref": "#/$defs/SharedTag"}},
            "additionalProperties": False,
            "$defs": {
                "SharedTag": {
                    "type": "integer",
                    "minimum": 0,
                }
            },
        }
        extra_bytes = (json.dumps(alpha_extra, indent=2) + "\n").encode("utf-8")
        (alpha_dir / "alpha_other.schema.json").write_bytes(extra_bytes)
        alpha_index["artifacts"].append({
            "$id": alpha_extra["$id"],
            "bytes": len(extra_bytes),
            "kind": "input",
            "path": "schemas/alpha/1/alpha_other.schema.json",
            "summary": "Conflicting alpha artifact.",
            "title": "AlphaOther",
            "type_name": "AlphaOther",
        })

    (tmp_path / "finstack-quant" / "alpha" / "schemas" / "index.json").write_text(
        json.dumps(alpha_index, indent=2) + "\n",
        encoding="utf-8",
    )

    ref_target = (
        "https://finstack_quant.dev/schemas/missing/1/does_not_exist.schema.json"
        if broken_ref
        else "https://finstack_quant.dev/schemas/alpha/1/alpha_spec.schema.json"
    )
    beta_schema = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://finstack_quant.dev/schemas/beta/1/beta_spec.schema.json",
        "title": "BetaSpec",
        "type": "object",
        "properties": {
            "alpha": {"$ref": ref_target},
            "count": {"type": "integer"},
        },
        "required": ["alpha"],
        "additionalProperties": False,
    }
    beta_bytes = (json.dumps(beta_schema, indent=2) + "\n").encode("utf-8")
    (beta_dir / "beta_spec.schema.json").write_bytes(beta_bytes)
    beta_index = {
        "artifacts": [
            {
                "$id": beta_schema["$id"],
                "bytes": len(beta_bytes),
                "kind": "input",
                "path": "schemas/beta/1/beta_spec.schema.json",
                "summary": "Beta input specification.",
                "title": "BetaSpec",
                "type_name": "BetaSpec",
            }
        ]
    }
    (tmp_path / "finstack-quant" / "beta" / "schemas" / "index.json").write_text(
        json.dumps(beta_index, indent=2) + "\n",
        encoding="utf-8",
    )

    host_dir = tmp_path / "finstack-quant-wasm" / "schemas" / "host" / "1"
    host_dir.mkdir(parents=True, exist_ok=True)
    host_schema = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://finstack_quant.dev/schemas/host/1/valuation_result.schema.json",
        "title": "ValuationResult",
        "type": "object",
        "properties": {
            "instrument_id": {"type": "string"},
            "value": {"type": "number"},
        },
        "required": ["instrument_id", "value"],
        "additionalProperties": False,
    }
    (host_dir / "valuation_result.schema.json").write_text(json.dumps(host_schema, indent=2) + "\n", encoding="utf-8")

    py_dir = tmp_path / "finstack-quant-py"
    py_dir.mkdir(parents=True, exist_ok=True)
    (py_dir / "wire_host_types.toml").write_text("[host_types]\n", encoding="utf-8")
    return tmp_path


def stage_fake_schema_generators(
    tmp_path: Path,
    *,
    nondeterministic: bool = False,
    broken_ref: bool = False,
    duplicate_id: bool = False,
    unsorted_list: bool = False,
    omit_binary: str | None = None,
) -> tuple[Path, Path]:
    """Stage check_schema_generation.py plus 14 fake executable gen_* scripts in tmp_path."""
    stage_script_repo(tmp_path, ["check_schema_generation.py"])
    csg_path = REPO_ROOT / "scripts" / "check_schema_generation.py"
    csg_spec = importlib.util.spec_from_file_location("_e2e_csg", csg_path)
    if csg_spec is None or csg_spec.loader is None:
        raise RuntimeError(f"Could not load {csg_path}")
    csg = importlib.util.module_from_spec(csg_spec)
    sys.modules["_e2e_csg"] = csg
    try:
        csg_spec.loader.exec_module(csg)
    finally:
        sys.modules.pop("_e2e_csg", None)

    bin_dir = tmp_path / "bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    counter_file = tmp_path / "nondet_marker.lock"

    for idx, gen in enumerate(csg.GENERATORS):
        if omit_binary == gen.binary:
            continue
        crate_slug = gen.crate.name.replace("-", "_")
        rel_schema = f"schemas/{crate_slug}/1/item.schema.json"
        rel_second = f"schemas/{crate_slug}/1/alt.schema.json"
        schema_id = f"https://finstack_quant.dev/schemas/{crate_slug}/1/item.schema.json"
        if duplicate_id and idx == 1:
            schema_id = "https://finstack_quant.dev/schemas/core/1/item.schema.json"

        schema_obj: dict[str, Any] = {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": schema_id,
            "title": f"{crate_slug.title().replace('_', '')}Item",
            "type": "object",
            "properties": {"name": {"type": "string"}},
            "additionalProperties": False,
        }
        if broken_ref and idx == 0:
            schema_obj["properties"]["broken"] = {
                "$ref": "https://finstack_quant.dev/schemas/core/1/missing.schema.json"
            }

        list_items = [rel_schema, rel_second] if (unsorted_list and idx == 0) else [rel_schema]
        script_path = bin_dir / gen.binary
        script_body = f"""#!{sys.executable}
import json
import os
import sys
from pathlib import Path

args = sys.argv[1:]
crate_slug = {crate_slug!r}
list_items = {list_items!r}
schema_obj = {schema_obj!r}
nondet = {bool(nondeterministic and idx == 0)!r}
counter_path = Path({str(counter_file)!r})

if "--list" in args:
    for item in list_items:
        print(item)
    raise SystemExit(0)

out_root = Path(args[args.index("--output-root") + 1])
payload = dict(schema_obj)
if nondet:
    try:
        fd = os.open(str(counter_path), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        os.close(fd)
    except FileExistsError:
        payload["description"] = "nondeterministic-second-pass"

for rel in list_items:
    target = out_root / rel
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(payload, indent=2) + "\\n", encoding="utf-8")

index = {{
    "artifacts": [
        {{
            "$id": payload["$id"],
            "bytes": len((json.dumps(payload, indent=2) + "\\n").encode("utf-8")),
            "kind": "input",
            "path": list_items[0],
            "summary": "Synthetic item.",
            "title": payload["title"],
            "type_name": payload["title"],
        }}
    ]
}}
index_path = out_root / "schemas" / "index.json"
index_path.parent.mkdir(parents=True, exist_ok=True)
index_path.write_text(json.dumps(index, indent=2) + "\\n", encoding="utf-8")
"""
        script_path.write_text(script_body, encoding="utf-8")
        script_path.chmod(0o755)

        # Seed checked-in files in tmp_path/<crate> unless nondeterministic counter shouldn't advance.
        out_root = tmp_path / gen.crate
        for rel in list_items:
            target = out_root / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(schema_obj, indent=2) + "\n", encoding="utf-8")
        idx_path = out_root / "schemas" / "index.json"
        idx_path.parent.mkdir(parents=True, exist_ok=True)
        idx_path.write_text(
            json.dumps(
                {
                    "artifacts": [
                        {
                            "$id": schema_obj["$id"],
                            "bytes": len((json.dumps(schema_obj, indent=2) + "\n").encode("utf-8")),
                            "kind": "input",
                            "path": list_items[0],
                            "summary": "Synthetic item.",
                            "title": schema_obj["title"],
                            "type_name": schema_obj["title"],
                        }
                    ]
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )

    return tmp_path, bin_dir


def parse_slice_gate_dry_run(
    paths: list[str],
    *,
    root: Path = REPO_ROOT,
    extra_args: list[str] | None = None,
) -> tuple[int, list[str], str, str]:
    """Run `scripts/slice_gate.py --dry-run` and return `(returncode, selected_stages, stdout, stderr)`."""
    argv = [sys.executable, str(root / "scripts" / "slice_gate.py"), "--dry-run"]
    if extra_args:
        argv.extend(extra_args)
    argv.extend(["--paths", *paths])
    result = run_cmd(argv, cwd=root)
    selected: list[str] = []
    for line in result.stdout.splitlines():
        match = _SLICE_STAGE_RE.match(line)
        if match and match.group(2) == "run":
            selected.append(match.group(1))
    return result.returncode, selected, result.stdout, result.stderr


def stage_synthetic_slice_gate_repo(
    tmp_path: Path,
    *,
    wasm_pkg_state: str = "fresh",
    delay_map: dict[str, float] | None = None,
    failing_stage: str = "",
) -> tuple[Path, Path, dict[str, str]]:
    """Stage a minimal synthetic repo with recording mise/uv stubs to execute real slice_gate.py."""
    repo = tmp_path / "repo"
    scripts_dir = repo / "scripts"
    scripts_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(REPO_ROOT / "scripts" / "slice_gate.py", scripts_dir / "slice_gate.py")
    shutil.copy2(REPO_ROOT / "scripts" / "generated-artifacts.txt", scripts_dir / "generated-artifacts.txt")

    base_time = 1_700_000_000
    sources = [
        "Cargo.toml",
        "Cargo.lock",
        "finstack-quant/core/src/lib.rs",
        "finstack-quant-wasm/Cargo.toml",
        "finstack-quant-wasm/src/lib.rs",
        "finstack-quant-wasm/index.js",
        "finstack-quant-ui/src/components/Bond.tsx",
        "finstack-quant-py/tests/test_sample.py",
        "docs/index.md",
    ]
    for rel in sources:
        path = repo / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("// synthetic\n", encoding="utf-8")
        os.utime(path, (base_time, base_time))

    if wasm_pkg_state in {"fresh", "stale"}:
        pkg_time = base_time + 200 if wasm_pkg_state == "fresh" else base_time - 200
        for pkg_dir in ("pkg", "pkg-node"):
            for filename in (
                "finstack_quant_wasm.js",
                "finstack_quant_wasm_bg.wasm",
                "finstack_quant_wasm.d.ts",
                "package.json",
            ):
                art = repo / "finstack-quant-wasm" / pkg_dir / filename
                art.parent.mkdir(parents=True, exist_ok=True)
                art.write_bytes(b"synthetic")
                os.utime(art, (pkg_time, pkg_time))

    stub_bin = tmp_path / "stub_bin"
    stub_bin.mkdir(parents=True, exist_ok=True)
    calls_log = tmp_path / "calls.jsonl"
    delays_json = json.dumps(delay_map or {})

    stub_script = f"""#!{sys.executable}
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys
import threading
import time

tool = Path(sys.argv[0]).name
argv = sys.argv[1:]
delays = json.loads(os.environ.get("FQ_STUB_DELAYS", "{{}}"))
failing = os.environ.get("FQ_STUB_FAIL", "")
log_path = Path(os.environ["FQ_STUB_LOG"])
_LOCK = threading.Lock()
_MISE_VALUE_FLAGS = {{"-j", "--jobs", "-C", "--cd", "-E", "--env", "--output"}}


def _run_one(stage_key: str, rec_argv: list[str], match_tokens: list[str]) -> int:
    delay = float(delays.get(stage_key, 0.0))
    start = time.monotonic()
    if delay > 0:
        time.sleep(delay)
    end = time.monotonic()
    record = {{
        "tool": tool,
        "argv": rec_argv,
        "stage": stage_key,
        "start": start,
        "end": end,
        "fq_env": {{k: v for k, v in os.environ.items() if k.startswith("FQ_")}},
    }}
    with _LOCK, log_path.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(record) + "\\n")
    if failing and (stage_key == failing or failing in match_tokens):
        sys.stderr.write(f"stub failure for {{stage_key}}\\n")
        return 1
    return 0


if tool == "mise" and argv[:1] == ["run"]:
    rest = argv[1:]
    idx = 0
    while idx < len(rest):
        tok = rest[idx]
        if tok in _MISE_VALUE_FLAGS:
            idx += 2
            continue
        if tok.startswith("-"):
            idx += 1
            continue
        break
    groups: list[list[str]] = [[]]
    for tok in rest[idx:]:
        if tok == ":::":
            groups.append([])
        else:
            groups[-1].append(tok)
    groups = [g for g in groups if g]
    if len(groups) > 1:
        with ThreadPoolExecutor(max_workers=len(groups)) as pool:
            rcs = list(pool.map(lambda g: _run_one(g[0], ["run", *g], g), groups))
        raise SystemExit(1 if any(rc != 0 for rc in rcs) else 0)
    if groups:
        raise SystemExit(_run_one(groups[0][0], ["run", *groups[0]], groups[0]))
    raise SystemExit(0)

raise SystemExit(_run_one(tool, argv, argv))
"""
    for tool in ("mise", "uv"):
        stub_path = stub_bin / tool
        stub_path.write_text(stub_script, encoding="utf-8")
        stub_path.chmod(0o755)

    stripped_vars = {"CI", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "NEXTEST_PROFILE", "BASH_ENV", "ENV"}
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("FQ_") and not k.startswith("usage_") and k not in stripped_vars
    }
    env.update({
        "PATH": f"{stub_bin}{os.pathsep}{env.get('PATH', '')}",
        "FQ_STUB_LOG": str(calls_log),
        "FQ_STUB_DELAYS": delays_json,
        "FQ_STUB_FAIL": failing_stage,
    })
    return repo, calls_log, env


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    """Read a JSON-lines log file into a list of dicts (empty if missing)."""
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def _write_fake_mise_runner(stub_bin: Path, work_dir: Path) -> None:
    """Install a Python-based fake `mise` and recording leaf-tool stubs in `stub_bin`."""
    fake_mise = f"""#!{sys.executable}
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import threading
import time
import tomllib

MISE_TOML = Path(os.environ["FQ_MISE_TOML"])
TRACE_LOG = Path(os.environ["FQ_TRACE_LOG"])
WORK_DIR = Path(os.environ["FQ_WORK_DIR"]).resolve()
DELAYS = json.loads(os.environ.get("FQ_STUB_DELAYS", "{{}}"))
FAIL_MATCH = os.environ.get("FQ_STUB_FAIL_MATCH", "")
DEFAULT_SHELL = shutil.which("bash") or shutil.which("sh") or "/bin/sh"
TASKS = tomllib.loads(MISE_TOML.read_text(encoding="utf-8"))["tasks"]
_LOG_LOCK = threading.Lock()
_MISE_VALUE_FLAGS = {{"-j", "--jobs", "-C", "--cd", "-E", "--env", "--output"}}


def log_event(kind: str, name: str, argv: list[str], start: float, end: float, env_map: dict[str, str]) -> None:
    rec = {{
        "kind": kind,
        "name": name,
        "argv": argv,
        "start": start,
        "end": end,
        "fq_env": {{k: v for k, v in env_map.items() if k.startswith("FQ_")}},
    }}
    with _LOG_LOCK, TRACE_LOG.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(rec) + "\\n")


def parse_usage_spec(usage_text: str) -> tuple[set[str], set[str], list[str], dict[str, str]]:
    bool_flags: set[str] = set()
    value_flags: set[str] = set()
    pos_args: list[str] = []
    defaults: dict[str, str] = {{}}
    for raw in usage_text.splitlines():
        line = raw.strip()
        if not line:
            continue
        def_m = re.search(r'default="([^"]*)"', line)
        if line.startswith("flag "):
            spec_m = re.search(r'"([^"]+)"', line)
            if not spec_m:
                continue
            spec_str = spec_m.group(1)
            long_m = re.search(r"--([a-zA-Z0-9_-]+)", spec_str)
            if not long_m:
                continue
            key = long_m.group(1).replace("-", "_")
            if "<" in spec_str and ">" in spec_str:
                value_flags.add(key)
            else:
                bool_flags.add(key)
            if def_m:
                defaults[f"usage_{{key}}"] = def_m.group(1)
        elif line.startswith("arg "):
            spec_m = re.search(r'"([^"]+)"', line)
            if not spec_m:
                continue
            arg_m = re.search(r"[<\\[](\\w[a-zA-Z0-9_-]*)[>\\]]", spec_m.group(1))
            if not arg_m:
                continue
            key = arg_m.group(1).replace("-", "_")
            pos_args.append(key)
            if def_m:
                defaults[f"usage_{{key}}"] = def_m.group(1)
    return bool_flags, value_flags, pos_args, defaults


def parse_task_tokens(tokens: list[str]) -> tuple[str, dict[str, str]]:
    task_name = tokens[0]
    spec = TASKS.get(task_name, {{}})
    bool_flags, value_flags, pos_args, defaults = parse_usage_spec(str(spec.get("usage", "")))
    usage_env: dict[str, str] = dict(defaults)
    pos_idx = 0
    i = 1
    while i < len(tokens):
        tok = tokens[i]
        if tok == "--":
            i += 1
            continue
        if tok.startswith("--"):
            key = tok[2:].replace("-", "_")
            if "=" in key:
                k, v = key.split("=", 1)
                usage_env[f"usage_{{k}}"] = v
            elif key in bool_flags:
                usage_env[f"usage_{{key}}"] = "true"
            elif key in value_flags:
                if i + 1 < len(tokens):
                    usage_env[f"usage_{{key}}"] = tokens[i + 1]
                    i += 1
                else:
                    usage_env[f"usage_{{key}}"] = "true"
            elif i + 1 < len(tokens) and not tokens[i + 1].startswith("-"):
                usage_env[f"usage_{{key}}"] = tokens[i + 1]
                i += 1
            else:
                usage_env[f"usage_{{key}}"] = "true"
        elif not tok.startswith("-") and pos_idx < len(pos_args):
            usage_env[f"usage_{{pos_args[pos_idx]}}"] = tok
            pos_idx += 1
        i += 1
    return task_name, usage_env


def render_tera(cmd: str, env: dict[str, str]) -> str:
    def _truthy(name: str) -> bool:
        val = env.get(f"usage_{{name.replace('-', '_')}}", "")
        return val not in ("", "false", "0")

    if_else_re = re.compile(
        r"\\{{\\%-?\\s*if\\s+(not\\s+)?usage\\.([a-zA-Z0-9_-]+)\\s*-?\\%\\}}"
        r"(.*?)"
        r"(?:\\{{\\%-?\\s*else\\s*-?\\%\\}}(.*?))?"
        r"\\{{\\%-?\\s*endif\\s*-?\\%\\}}",
        re.DOTALL,
    )

    def _sub_if(match: re.Match[str]) -> str:
        negated = bool(match.group(1))
        cond = _truthy(match.group(2))
        if negated:
            cond = not cond
        return match.group(3) if cond else (match.group(4) or "")

    rendered = if_else_re.sub(_sub_if, cmd)
    rendered = re.sub(
        r"\\{{\\{{\\s*usage\\.([a-zA-Z0-9_-]+)\\s*\\}}\\}}",
        lambda m: env.get(f"usage_{{m.group(1).replace('-', '_')}}", ""),
        rendered,
    )
    rendered = re.sub(
        r"\\{{\\{{\\s*config_root\\s*\\}}\\}}",
        lambda _m: str(WORK_DIR),
        rendered,
    )
    return rendered


def split_parallel_groups(args: list[str]) -> list[list[str]]:
    groups: list[list[str]] = [[]]
    for tok in args:
        if tok == ":::":
            groups.append([])
        else:
            groups[-1].append(tok)
    return [g for g in groups if g]


def run_shell(cmd: str, env: dict[str, str], shell_spec: str | None = None, cwd: Path | None = None) -> int:
    rendered = render_tera(cmd, env)
    if shell_spec:
        parts = shlex.split(shell_spec)
        if parts:
            parts[0] = shutil.which(parts[0]) or parts[0]
            if Path(parts[0]).name == "bash":
                parts = [parts[0], "--norc", "--noprofile", *parts[1:]]
            if "-c" not in parts:
                parts.append("-c")
            argv = [*parts, rendered]
        else:
            argv = (
                [DEFAULT_SHELL, "--norc", "--noprofile", "-c", rendered]
                if Path(DEFAULT_SHELL).name == "bash"
                else [DEFAULT_SHELL, "-c", rendered]
            )
    else:
        argv = (
            [DEFAULT_SHELL, "--norc", "--noprofile", "-c", rendered]
            if Path(DEFAULT_SHELL).name == "bash"
            else [DEFAULT_SHELL, "-c", rendered]
        )
    proc = subprocess.run(argv, cwd=cwd or WORK_DIR, env=env, check=False)
    return proc.returncode


def execute_task(tokens: list[str], parent_env: dict[str, str]) -> int:
    task_name, usage_env = parse_task_tokens(tokens)
    env = {{k: v for k, v in parent_env.items() if not k.startswith("usage_")}}
    env.update(usage_env)

    delay = float(DELAYS.get(task_name, 0.0))
    start = time.monotonic()
    if delay > 0:
        time.sleep(delay)

    if FAIL_MATCH and (FAIL_MATCH == task_name or FAIL_MATCH in " ".join(tokens)):
        end = time.monotonic()
        log_event("task", task_name, tokens, start, end, env)
        return 1

    spec = TASKS.get(task_name)
    if spec is None:
        sys.stderr.write(f"Unknown mise task: {{task_name}}\\n")
        return 2

    task_env = spec.get("env")
    if isinstance(task_env, dict):
        for k, v in task_env.items():
            if isinstance(v, (str, int, float, bool)):
                env[str(k)] = render_tera(str(v), env)

    dep_lists = [shlex.split(dep) for dep in spec.get("depends", []) if isinstance(dep, str) and shlex.split(dep)]
    if len(dep_lists) > 1:
        with ThreadPoolExecutor(max_workers=len(dep_lists)) as pool:
            dep_rcs = list(pool.map(lambda d: execute_task(d, env), dep_lists))
        dep_rc = next((c for c in dep_rcs if c != 0), 0)
        if dep_rc != 0:
            log_event("task", task_name, tokens, start, time.monotonic(), env)
            return dep_rc
    elif dep_lists:
        dep_rc = execute_task(dep_lists[0], env)
        if dep_rc != 0:
            log_event("task", task_name, tokens, start, time.monotonic(), env)
            return dep_rc

    run_spec = spec.get("run")
    shell_spec = spec.get("shell") if isinstance(spec.get("shell"), str) else None
    task_dir_raw = spec.get("dir")
    if isinstance(task_dir_raw, str) and task_dir_raw.strip():
        rendered_dir = render_tera(task_dir_raw, env).strip()
        task_cwd = (WORK_DIR / rendered_dir).resolve()
        if task_cwd.is_relative_to(WORK_DIR):
            task_cwd.mkdir(parents=True, exist_ok=True)
    else:
        task_cwd = WORK_DIR
    items = [run_spec] if isinstance(run_spec, str) else list(run_spec or [])
    rc = 0
    for item in items:
        if isinstance(item, str):
            rc = run_shell(item, env, shell_spec=shell_spec, cwd=task_cwd)
        elif isinstance(item, dict):
            if "task" in item:
                rc = execute_task(shlex.split(item["task"]), env)
            elif "tasks" in item:
                sub_lists = [shlex.split(t) for t in item["tasks"]]
                with ThreadPoolExecutor(max_workers=max(1, len(sub_lists))) as pool:
                    rcs = list(pool.map(lambda t: execute_task(t, env), sub_lists))
                rc = next((c for c in rcs if c != 0), 0)
        if rc != 0:
            break

    log_event("task", task_name, tokens, start, time.monotonic(), env)
    return rc


def main() -> int:
    argv = sys.argv[1:]
    if not argv or argv[0] != "run":
        return 0
    rest = argv[1:]
    idx = 0
    while idx < len(rest):
        tok = rest[idx]
        if tok in _MISE_VALUE_FLAGS:
            idx += 2
            continue
        if tok.startswith("-"):
            idx += 1
            continue
        break
    groups = split_parallel_groups(rest[idx:])
    if len(groups) <= 1:
        return execute_task(groups[0], dict(os.environ)) if groups else 0
    with ThreadPoolExecutor(max_workers=len(groups)) as pool:
        rcs = list(pool.map(lambda g: execute_task(g, dict(os.environ)), groups))
    return next((c for c in rcs if c != 0), 0)


if __name__ == "__main__":
    raise SystemExit(main())
"""
    mise_path = stub_bin / "mise"
    mise_path.write_text(fake_mise, encoding="utf-8")
    mise_path.chmod(0o755)

    leaf_stub = f"""#!{sys.executable}
import json
import os
from pathlib import Path
import re
import sys
import time

tool = Path(sys.argv[0]).name
argv = sys.argv[1:]
trace_log = Path(os.environ["FQ_TRACE_LOG"])
delays = json.loads(os.environ.get("FQ_STUB_DELAYS", "{{}}"))
fail_match = os.environ.get("FQ_STUB_FAIL_MATCH", "")
fail_regex = os.environ.get("FQ_STUB_FAIL_REGEX", "")
_UV_RUN_VALUE_FLAGS = {{
    "--with",
    "-w",
    "--with-editable",
    "--with-requirements",
    "--python",
    "-p",
    "--directory",
    "--project",
    "--package",
    "--extra",
    "--group",
    "--only-group",
    "--no-group",
    "--index",
    "--default-index",
    "--env-file",
    "-C",
}}

effective_tool = tool
effective_argv = list(argv)
if tool == "uv" and argv and argv[0] == "run":
    rest = argv[1:]
    idx = 0
    while idx < len(rest):
        tok = rest[idx]
        if tok == "--":
            idx += 1
            break
        if tok in _UV_RUN_VALUE_FLAGS:
            idx += 2
            continue
        if tok.startswith("-"):
            idx += 1
            continue
        break
    if idx < len(rest):
        effective_tool = rest[idx]
        effective_argv = rest[idx + 1 :]

joined = f"{{effective_tool}} {{' '.join(effective_argv)}}".strip()
delay = float(delays.get(effective_tool, delays.get(tool, 0.0)))
for key, val in delays.items():
    if key in joined:
        delay = max(delay, float(val))

start = time.monotonic()
if delay > 0:
    time.sleep(delay)
end = time.monotonic()

rec = {{
    "kind": "tool",
    "name": effective_tool,
    "raw_tool": tool,
    "argv": argv,
    "joined": joined,
    "cwd": os.getcwd(),
    "start": start,
    "end": end,
    "fq_env": {{k: v for k, v in os.environ.items() if k.startswith("FQ_")}},
}}
with trace_log.open("a", encoding="utf-8") as fh:
    fh.write(json.dumps(rec) + "\\n")

if "generation_digest.py" in joined:
    print("0" * 64)

should_fail = bool(
    (fail_match and (fail_match == effective_tool or fail_match in joined))
    or (fail_regex and re.search(fail_regex, joined))
)
if should_fail:
    sys.stderr.write(f"stub failure on {{joined}}\\n")
    raise SystemExit(1)

if effective_tool == "wasm-bindgen":
    for idx, tok in enumerate(effective_argv):
        out_arg = None
        if tok == "--out-dir" and idx + 1 < len(effective_argv):
            out_arg = effective_argv[idx + 1]
        elif tok.startswith("--out-dir="):
            out_arg = tok.split("=", 1)[1]
        if out_arg:
            Path(out_arg).mkdir(parents=True, exist_ok=True)

raise SystemExit(0)
"""
    leaf_tools = (
        "cargo",
        "maturin",
        "wasm-pack",
        "wasm-bindgen",
        "pytest",
        "npm",
        "node",
        "uv",
        "pre-commit",
        "osv-scanner",
        "ruff",
        "ty",
        "python",
        "python3",
    )
    for tool in leaf_tools:
        path = stub_bin / tool
        path.write_text(leaf_stub, encoding="utf-8")
        path.chmod(0o755)

    # Create stub files inside isolated work_dir so relative shell paths never touch REPO_ROOT.
    (work_dir / "finstack-quant-py" / "examples" / "notebooks").mkdir(parents=True, exist_ok=True)
    (work_dir / "finstack-quant-wasm").mkdir(parents=True, exist_ok=True)
    for rel_exec in (
        "scripts/materialization_bench.sh",
        "target/debug/examples/generate_contracts",
        "target/debug/generate_contracts",
        "target/debug/gen_registry_snapshot",
    ):
        exec_path = work_dir / rel_exec
        exec_path.parent.mkdir(parents=True, exist_ok=True)
        exec_path.write_text(leaf_stub, encoding="utf-8")
        exec_path.chmod(0o755)


def run_mise_task_stubbed(
    tmp_path: Path,
    task: str,
    args: list[str] | None = None,
    *,
    env_overrides: dict[str, str] | None = None,
    delay_tools: dict[str, float] | None = None,
    fail_match: str = "",
    fail_regex: str = "",
) -> tuple[int, list[dict[str, Any]], str, str]:
    """Execute a real `mise.toml` task in an isolated `tmp_path` with recording stubs."""
    stub_bin = tmp_path / "stub_bin"
    work_dir = tmp_path / "work"
    stub_bin.mkdir(parents=True, exist_ok=True)
    work_dir.mkdir(parents=True, exist_ok=True)
    trace_log = tmp_path / "trace.jsonl"
    if trace_log.exists():
        trace_log.unlink()

    _write_fake_mise_runner(stub_bin, work_dir)
    stripped_vars = {"CI", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "NEXTEST_PROFILE", "BASH_ENV", "ENV"}
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("FQ_") and not k.startswith("usage_") and k not in stripped_vars
    }
    env.update({
        "PATH": f"{stub_bin}{os.pathsep}{env.get('PATH', '')}",
        "FQ_MISE_TOML": str(REPO_ROOT / "mise.toml"),
        "FQ_TRACE_LOG": str(trace_log),
        "FQ_WORK_DIR": str(work_dir),
        "FQ_STUB_DELAYS": json.dumps(delay_tools or {}),
        "FQ_STUB_FAIL_MATCH": fail_match,
        "FQ_STUB_FAIL_REGEX": fail_regex,
    })
    if env_overrides:
        env.update(env_overrides)

    result = run_cmd([str(stub_bin / "mise"), "run", task, *(args or [])], cwd=work_dir, env=env, timeout=60)
    return result.returncode, read_jsonl(trace_log), result.stdout, result.stderr


def intervals_overlap(events: list[dict[str, Any]]) -> bool:
    """Return True if any two `(start, end)` event intervals overlap in wall-clock time."""
    for i, first in enumerate(events):
        for second in events[i + 1 :]:
            if max(first["start"], second["start"]) < min(first["end"], second["end"]):
                return True
    return False


def make_rustdoc_json(
    crate_name: str,
    *,
    functions: list[dict[str, Any]] | None = None,
    extra_index: dict[str, dict[str, Any]] | None = None,
    extra_paths: dict[str, dict[str, Any]] | None = None,
    root_children: list[int] | None = None,
    external_crates: dict[str, dict[str, Any]] | None = None,
) -> dict[str, Any]:
    """Build a minimal valid rustdoc JSON document consumable by both input-docs and single-path checkers."""
    index: dict[str, dict[str, Any]] = {}
    paths: dict[str, dict[str, Any]] = {
        "0": {"crate_id": 0, "path": [crate_name], "kind": "module"},
    }
    child_ids: list[int] = list(root_children or [])

    next_id = 10
    for fn_spec in functions or []:
        item_id = int(fn_spec.get("id", next_id))
        next_id = max(next_id, item_id + 1)
        fn_name = fn_spec["name"]
        visibility = fn_spec.get("visibility", "public")
        attrs = list(fn_spec.get("attrs", []))
        inputs = [[param, {"primitive": "f64"}] for param in fn_spec.get("params", [])]
        index[str(item_id)] = {
            "id": item_id,
            "crate_id": 0,
            "name": fn_name,
            "visibility": visibility,
            "docs": fn_spec.get("docs", ""),
            "attrs": attrs,
            "span": {
                "filename": fn_spec.get("filename", f"finstack-quant/{crate_name}/src/lib.rs"),
                "begin": [fn_spec.get("line", 10), 1],
                "end": [fn_spec.get("line", 10) + 2, 1],
            },
            "inner": {
                "function": {
                    "sig": {"inputs": inputs, "output": None, "is_c_variadic": False},
                }
            },
        }
        paths[str(item_id)] = {
            "crate_id": 0,
            "path": list(fn_spec.get("path", [crate_name, fn_name])),
            "kind": "function",
        }
        if fn_spec.get("in_root", True):
            child_ids.append(item_id)

    if extra_index:
        index.update(extra_index)
    if extra_paths:
        paths.update(extra_paths)

    index["0"] = {
        "id": 0,
        "crate_id": 0,
        "name": crate_name,
        "visibility": "public",
        "docs": "Synthetic crate root.",
        "attrs": [],
        "inner": {"module": {"is_crate": True, "items": child_ids, "is_stripped": False}},
    }

    return {
        "root": 0,
        "crate_version": "0.1.0",
        "includes_private": True,
        "index": index,
        "paths": paths,
        "external_crates": external_crates or {},
        "format_version": 61,
    }


def make_synthetic_notebook(
    code_cells: list[str],
    *,
    dependencies: list[str] | None = None,
    cell_metadata: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    """Build a minimal nbformat-v4.5 JSON notebook dictionary with unique cell IDs."""
    if cell_metadata is not None and len(cell_metadata) != len(code_cells):
        raise ValueError("cell_metadata length must match code_cells length")
    return {
        "nbformat": 4,
        "nbformat_minor": 5,
        "metadata": {
            "kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
            "language_info": {"name": "python"},
            "analyst_dependencies": list(dependencies or []),
        },
        "cells": [
            {
                "id": f"cell-{idx}",
                "cell_type": "code",
                "execution_count": None,
                "metadata": dict(cell_metadata[idx]) if cell_metadata is not None else {},
                "outputs": [],
                "source": source,
            }
            for idx, source in enumerate(code_cells)
        ],
    }


def make_docs_site_lesson(
    lesson_id: str,
    block_id: str,
    nb_rel: str,
    displayed_code: str,
    canonical_code: str,
    *,
    title: str = "Synthetic Lesson",
    dependencies: list[str] | None = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Build a matched docs-site MDX lesson dict and canonical v4.5 notebook dict."""
    mdx = (
        f"---\n"
        f"id: '{lesson_id}'\n"
        f"title: {title}\n"
        f"status: published\n"
        f"---\n\n"
        f'{{/* notebook-block notebook="{nb_rel}" cell="{block_id}" role="build" */}}\n'
        f"```python exec id={block_id} role=build\n"
        f"{displayed_code.rstrip()}\n"
        f"```\n"
        f"{{/* /notebook-block */}}\n\n"
        f'<ExecutedOutput lesson="{lesson_id}" block="{block_id}" />\n'
    )
    lesson = {
        "id": lesson_id,
        "path": f"1/{lesson_id}.mdx",
        "title": title,
        "labs": [nb_rel],
        "mdx": mdx,
    }
    notebook = make_synthetic_notebook(
        [canonical_code],
        dependencies=dependencies,
        cell_metadata=[{"analyst_program": {"lesson": lesson_id, "id": block_id, "role": "build"}}],
    )
    return lesson, notebook


def stage_synthetic_docs_site(
    tmp_path: Path,
    *,
    lessons: list[dict[str, Any]],
    notebooks: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    """Stage a complete isolated docs-site tree for real subprocess execution inside tmp_path."""
    repo = tmp_path / "repo"
    site = repo / "docs-site"
    content = site / "content" / "learn"
    nb_root = repo / "finstack-quant-py" / "examples" / "notebooks"
    pkg_dir = repo / "finstack-quant-py" / "finstack_quant"
    defaults = repo / "finstack-quant" / "models" / "data" / "defaults" / "pricer_defaults.v1.json"
    cal_dir = repo / "finstack-quant" / "calibration" / "examples"

    for directory in (site / "gen", content, nb_root, pkg_dir, defaults.parent, cal_dir):
        directory.mkdir(parents=True, exist_ok=True)

    for py_src in sorted((REPO_ROOT / "docs-site" / "gen").glob("*.py")):
        shutil.copy2(py_src, site / "gen" / py_src.name)
    shutil.copy2(
        REPO_ROOT / "finstack-quant-py" / "examples" / "notebooks" / "run_all_notebooks.py",
        nb_root / "run_all_notebooks.py",
    )

    (repo / "uv.lock").write_text("version = 1\n", encoding="utf-8")
    fake_ext = pkg_dir / "finstack_quant.py"
    fake_ext.write_text('__version__ = "0.1.0-synthetic"\n', encoding="utf-8")
    (pkg_dir / "__init__.py").write_text(
        "from . import finstack_quant\n__version__ = finstack_quant.__version__\n",
        encoding="utf-8",
    )
    defaults.write_text('{"version": 1}\n', encoding="utf-8")
    (cal_dir / "curve.json").write_text('{"rate": 0.04}\n', encoding="utf-8")
    (nb_root / "fixture.json").write_text('{"seed": 1}\n', encoding="utf-8")

    toml_lines = ['fixtures = ["base"]', "", "[fixture_sources]", 'base = ["fixture.json"]', ""]
    for lesson in lessons:
        rel_path = lesson["path"]
        lesson_file = content / rel_path
        lesson_file.parent.mkdir(parents=True, exist_ok=True)
        lesson_file.write_text(lesson["mdx"], encoding="utf-8")
        labs_list = ", ".join(json.dumps(lab) for lab in lesson.get("labs", []))
        toml_lines.extend([
            "[[lesson]]",
            f"id = {json.dumps(lesson['id'])}",
            'part = "1"',
            f"title = {json.dumps(lesson.get('title', 'Synthetic Lesson'))}",
            f"path = {json.dumps(rel_path)}",
            "requires = []",
            'fixtures = ["base"]',
            f"labs = [{labs_list}]",
            "examples = []",
            'introduces = ["base"]',
            "",
        ])
    (site / "curriculum.toml").write_text("\n".join(toml_lines), encoding="utf-8")

    for rel_nb, nb_obj in notebooks.items():
        nb_file = nb_root / rel_nb
        nb_file.parent.mkdir(parents=True, exist_ok=True)
        nb_file.write_text(json.dumps(nb_obj, indent=2) + "\n", encoding="utf-8")

    sub_env = {**os.environ, "PYTHONPATH": str(repo / "finstack-quant-py")}
    return {
        "repo": repo,
        "site": site,
        "content": content,
        "build": site / ".build",
        "notebooks": nb_root,
        "fake_ext": fake_ext,
        "fixture": nb_root / "fixture.json",
        "env": sub_env,
    }


def strip_js_comments(src: str) -> str:
    """Remove JavaScript `//` and `/* ... */` comments while preserving string/template literals."""
    out: list[str] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        if ch in {"'", '"', "`"}:
            quote = ch
            out.append(ch)
            i += 1
            while i < n:
                c = src[i]
                out.append(c)
                if c == "\\" and i + 1 < n:
                    out.append(src[i + 1])
                    i += 2
                    continue
                i += 1
                if c == quote:
                    break
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            i += 2
            while i + 1 < n and not (src[i] == "*" and src[i + 1] == "/"):
                if src[i] == "\n":
                    out.append("\n")
                i += 1
            i = min(n, i + 2)
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def collect_local_js_imports(entry: Path, stop_dir: Path) -> str:
    """Return concatenated source text of `entry` plus transitively referenced local `./*.{mjs,js,cjs}` files."""
    stop = stop_dir.resolve()
    queue: list[Path] = [entry.resolve()]
    visited: set[Path] = set()
    chunks: list[str] = []
    local_ref_re = re.compile(r"""['"](\./[^'"]+\.(?:m?js|cjs))['"]""")
    while queue:
        cur = queue.pop(0)
        if cur in visited or not cur.is_file():
            continue
        visited.add(cur)
        text = cur.read_text(encoding="utf-8")
        chunks.append(text)
        for rel in local_ref_re.findall(text):
            target = (cur.parent / rel).resolve()
            if target.is_relative_to(stop) and target.is_file() and target not in visited:
                queue.append(target)
    return "\n".join(chunks)


def local_helper_imports(path: Path, tests_root: Path) -> set[Path]:
    """Return resolved local `.py` helper modules imported by `path` under `tests_root` or `scripts/`."""
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    tests_root_resolved = tests_root.resolve()
    roots = [tests_root_resolved, (REPO_ROOT / "scripts").resolve()]
    found: set[Path] = set()

    def _resolve_module(base: Path, parts: list[str]) -> Path | None:
        if not parts:
            return None
        cand_file = base.joinpath(*parts).with_suffix(".py")
        if cand_file.is_file():
            return cand_file.resolve()
        cand_pkg = base.joinpath(*parts, "__init__.py")
        if cand_pkg.is_file():
            return cand_pkg.resolve()
        return None

    def _record_if_local(target: Path | None) -> None:
        if target is None:
            return
        if any(target.is_relative_to(root) for root in roots) and target != path.resolve():
            found.add(target)

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                parts = alias.name.split(".")
                for root in roots:
                    _record_if_local(_resolve_module(root, parts))
                if parts[0] == "scripts" and len(parts) > 1:
                    _record_if_local(_resolve_module(REPO_ROOT, parts))
                if parts[0] == tests_root_resolved.name and len(parts) > 1:
                    _record_if_local(_resolve_module(tests_root_resolved.parent, parts))
        elif isinstance(node, ast.ImportFrom):
            mod_parts = node.module.split(".") if node.module else []
            if node.level > 0:
                base = path.resolve().parent
                for _ in range(node.level - 1):
                    base = base.parent
                _record_if_local(_resolve_module(base, mod_parts))
                for alias in node.names:
                    _record_if_local(_resolve_module(base, [*mod_parts, alias.name]))
            elif mod_parts:
                for root in roots:
                    _record_if_local(_resolve_module(root, mod_parts))
                    for alias in node.names:
                        _record_if_local(_resolve_module(root, [*mod_parts, alias.name]))
                if mod_parts[0] == "scripts":
                    if len(mod_parts) > 1:
                        _record_if_local(_resolve_module(REPO_ROOT, mod_parts))
                    for alias in node.names:
                        _record_if_local(_resolve_module(REPO_ROOT, [*mod_parts, alias.name]))
                if mod_parts[0] == tests_root_resolved.name:
                    if len(mod_parts) > 1:
                        _record_if_local(_resolve_module(tests_root_resolved.parent, mod_parts))
                    for alias in node.names:
                        _record_if_local(_resolve_module(tests_root_resolved.parent, [*mod_parts, alias.name]))
    return found


def function_calls_attr_in_code(source: str, func_name: str, attr_name: str) -> bool:
    """Return True if function `func_name` in `source` has an AST call to `.<attr_name>(...)`."""
    tree = ast.parse(source)
    for node in ast.walk(tree):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == func_name:
            for child in ast.walk(node):
                if (
                    isinstance(child, ast.Call)
                    and isinstance(child.func, ast.Attribute)
                    and child.func.attr == attr_name
                ):
                    return True
    return False


def find_tier3_roadmap_docs() -> list[Path]:
    """Discover Markdown docs under docs/ (excluding docs/decisions/financial/) or benchmarks/ for Tier-3 roadmap."""
    topic_probes = (
        re.compile(r"jsonschema|schemars", re.IGNORECASE),
        re.compile(r"\bmold\b", re.IGNORECASE),
        re.compile(r"abi3", re.IGNORECASE),
        re.compile(r"\$defs", re.IGNORECASE),
        re.compile(r"\bsyn\b", re.IGNORECASE),
        re.compile(r"core/build\.rs|generate_calendars", re.IGNORECASE),
    )
    matches: list[Path] = []
    for base in (REPO_ROOT / "docs", REPO_ROOT / "benchmarks"):
        if not base.is_dir():
            continue
        for md in sorted(base.rglob("*.md")):
            rel = md.relative_to(REPO_ROOT).as_posix()
            if rel.startswith("docs/decisions/financial/"):
                continue
            text = md.read_text(encoding="utf-8", errors="ignore")
            hits = sum(1 for probe in topic_probes if probe.search(text))
            if hits >= 4:
                matches.append(md)
    return matches


def find_pydoc_build_script() -> Path | None:
    """Locate a compiled finstack-quant-py `build-script-build` executable under Cargo target dir."""
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", str(REPO_ROOT / "target")))
    candidates = sorted(
        target_dir.glob("debug/build/finstack-quant-py-*/build-script-build"),
        key=lambda p: p.stat().st_mtime_ns,
        reverse=True,
    )
    return next((p for p in candidates if p.is_file() and os.access(p, os.X_OK)), None)


def has_built_finstack_extension() -> bool:
    """Return True if `finstack_quant.finstack_quant` is importable in the current virtualenv."""
    probe = run_cmd([sys.executable, "-c", "import finstack_quant.finstack_quant"], cwd=REPO_ROOT)
    return probe.returncode == 0
