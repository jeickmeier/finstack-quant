"""Execute displayed Python lesson blocks with isolated exercise baselines."""

from __future__ import annotations

import argparse
import ast
from collections import Counter
from collections.abc import Iterator
from concurrent.futures import ProcessPoolExecutor, as_completed
from contextlib import contextmanager
from dataclasses import asdict, dataclass
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

import common
from common import (
    BUILD,
    CONTENT,
    NOTEBOOKS,
    REPO,
    SITE,
    SNIPPET_EXECUTION_POLICY,
    cell_source,
    contained,
    curriculum,
    default_jobs,
    digest,
    execution_environment,
    extension_stat,
    fixture_digest,
    frontmatter,
    lesson_notebook_names,
    lesson_notebooks,
    notebook_closure,
    runtime_identity,
    write_json,
)
from mdx_utils import iter_markdown_fences, reject_json_constant, visible_mdx
import publication_source
from publication_source import (
    assertion_count,
    learner_assertion_count,
    remove_notebook_assertions,
    without_assertions,
)
import yaml


@dataclass(frozen=True)
class Block:
    """One displayed, executable code block and its source location."""

    id: str
    role: str
    code: str
    line: int


@dataclass(frozen=True)
class _LessonContext:
    """Shared precomputed inputs for a batch of lesson snippet runs."""

    fixtures_sha256: str
    runtime: dict[str, object]
    provenance: dict
    env: dict[str, str]


_LESSON_RUN_ERRORS = (
    ValueError,
    RuntimeError,
    OSError,
    SyntaxError,
    TypeError,
    KeyError,
    yaml.YAMLError,
    subprocess.TimeoutExpired,
)


def snippet_provenance() -> dict:
    """Bind captured outputs to the strict runner, worker and policy."""
    return {
        "execution_policy": SNIPPET_EXECUTION_POLICY,
        "runner_sha256": digest(Path(__file__).resolve()),
        "worker_sha256": digest(SITE / "gen" / "snippet_worker.py"),
        "publication_filter_sha256": digest(Path(publication_source.__file__).resolve()),
        "common_sha256": digest(Path(common.__file__).resolve()),
    }


def extract_blocks(text: str, source: str = "<lesson>") -> list[Block]:
    """Extract top-level Markdown fences and validate executable block metadata."""
    blocks: list[Block] = []
    seen: set[str] = set()
    fence = None
    info = ""
    lines: list[str] = []
    start = 0
    for number, raw_line, in_fence, fence_info in iter_markdown_fences(text):
        line = raw_line.rstrip("\r\n")
        if fence is None:
            if in_fence:
                fence, info, start = line.lstrip()[:3], fence_info, number + 1
                lines = []
                # Track exact opening fence delimiter for closing detection.
                match = re.match(r"^ {0,3}(`{3,}+|~{3,}+)", line)
                if match:
                    fence = match[1]
            continue
        if not in_fence:
            continue
        match = re.match(r"^ {0,3}(`{3,}+|~{3,}+)(.*)$", line)
        if match and match[1][0] == fence[0] and len(match[1]) >= len(fence) and not match[2].strip():
            words = shlex.split(info)
            if words and words[0].lower() in {"python", "python3", "py"} and words[:2] != ["python", "exec"]:
                raise ValueError(f"{source}:{start}: displayed Python must use a 'python exec id=...' fence")
            if words[:2] == ["python", "exec"]:
                fields = dict(item.split("=", 1) for item in words[2:] if "=" in item)
                identifier = fields.get("id", "")
                role = fields.get("role", "build")
                if not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", identifier) or identifier in seen:
                    raise ValueError(f"{source}:{start}: missing, invalid or duplicate executable block id")
                if role not in {"build", "exercise"}:
                    raise ValueError(f"{source}:{start}: unsupported block role {role!r}")
                code = "\n".join(lines) + "\n"
                if learner_assertion_count(code, source):
                    raise ValueError(
                        f"{source}:{start}: learner-facing Python cannot contain assertions "
                        "or explicit raise AssertionError"
                    )
                blocks.append(Block(identifier, role, code, start))
                seen.add(identifier)
            fence = None
        else:
            lines.append(line)
    if fence is not None:
        raise ValueError(f"{source}:{start}: unclosed Markdown fence")
    return blocks


def canonical_execution_blocks(record: dict, blocks: list[Block], notebook_root: Path = NOTEBOOKS) -> list[Block]:
    """Resolve assertion-bearing notebook sources for assertion-free displayed blocks."""
    expected = {block.id: block for block in blocks}
    resolved: dict[str, Block] = {}
    for relative in sorted(set(lesson_notebook_names(record))):
        notebook = json.loads(contained(notebook_root, relative).read_text())
        for cell in notebook.get("cells", []):
            tag = cell.get("metadata", {}).get("analyst_program")
            if not isinstance(tag, dict) or tag.get("lesson") != record["id"] or tag.get("id") not in expected:
                continue
            identifier = tag["id"]
            displayed = expected[identifier]
            if identifier in resolved:
                raise ValueError(f"{record['id']}: duplicate canonical source cell {identifier}")
            if cell.get("cell_type") != "code" or tag.get("role") != displayed.role:
                raise ValueError(f"{record['id']}:{identifier}: canonical source type or role differs from display")
            raw_source = cell.get("source", "")
            if not isinstance(raw_source, (str, list)) or (
                isinstance(raw_source, list) and not all(isinstance(line, str) for line in raw_source)
            ):
                raise TypeError(f"{record['id']}:{identifier}: canonical cell source must be text")
            source = cell_source(cell)
            published = without_assertions(source, f"{relative}:{identifier}")
            published = published + ("" if published.endswith("\n") else "\n")
            if published != displayed.code:
                raise ValueError(
                    f"{record['id']}:{identifier}: displayed code differs from canonical publication source"
                )
            if displayed.role == "exercise" and not assertion_count(source, f"{relative}:{identifier}"):
                raise ValueError(f"{record['id']}:{identifier}: canonical exercise lacks an assertion")
            resolved[identifier] = Block(identifier, displayed.role, source, displayed.line)
    missing = expected.keys() - resolved.keys()
    if missing:
        raise ValueError(f"{record['id']}: displayed blocks lack canonical sources: {sorted(missing)}")
    ordered = [resolved[block.id] for block in blocks]
    if ordered and not any(block.role == "build" and assertion_count(block.code) for block in ordered):
        raise ValueError(f"{record['id']}: canonical build sequence lacks an assertion")
    return ordered


def canonical_assertion_locations(blocks: list[Block]) -> dict[str, list[dict[str, str | int]]]:
    """Return stable block-local coordinates for every canonical assertion."""
    locations = {}
    for block in blocks:
        assertions = sorted(
            (node for node in ast.walk(ast.parse(block.code)) if isinstance(node, ast.Assert)),
            key=lambda node: (node.lineno, node.col_offset),
        )
        locations[block.id] = [
            {
                "id": f"{block.id}:{node.lineno}:{node.col_offset}",
                "line": node.lineno,
                "column": node.col_offset,
            }
            for node in assertions
        ]
    return locations


def canonical_validation_manifest(blocks: list[Block], executed: set[str] | None = None) -> dict:
    """Describe the exact hidden sources and per-assert execution coverage."""
    locations = canonical_assertion_locations(blocks)
    expected = {location["id"] for block_locations in locations.values() for location in block_locations}
    executed = expected if executed is None else executed
    entries = [
        {
            "id": block.id,
            "role": block.role,
            "source_sha256": hashlib.sha256(block.code.encode()).hexdigest(),
            "assertions": len(locations[block.id]),
            "assertion_ids": [location["id"] for location in locations[block.id]],
        }
        for block in blocks
    ]
    coverage = [
        {**location, "block": block_id, "executed": location["id"] in executed}
        for block_id, block_locations in locations.items()
        for location in block_locations
    ]
    return {
        "assertions": sum(entry["assertions"] for entry in entries),
        "assertion_coverage": coverage,
        "blocks": entries,
    }


def validate_output_references(text: str, lesson_id: str, blocks: list[Block], source: str = "<lesson>") -> None:
    """Require one literal output reference to this lesson for every displayed block."""
    visible = visible_mdx(text)
    tags = re.findall(r"<ExecutedOutput\b([^>]*)>", visible, re.S)
    if len(tags) != len(re.findall(r"<ExecutedOutput\b", visible)):
        raise ValueError(f"{source}: malformed ExecutedOutput component")
    references = []
    attribute = re.compile(r"\b(lesson|block)\s*=\s*([\"'])(.*?)\2", re.S)
    for tag in tags:
        fields = attribute.findall(tag)
        if attribute.sub("", tag).strip() != "/" or Counter(name for name, _, _ in fields) != {"lesson": 1, "block": 1}:
            raise ValueError(
                f"{source}: ExecutedOutput requires literal lesson and block attributes and a closing '/>'"
            )
        values = {name: value for name, _, value in fields}
        if values["lesson"] != lesson_id:
            raise ValueError(f"{source}: ExecutedOutput must reference its own lesson {lesson_id}")
        references.append(values["block"])
    counts = Counter(references)
    expected = {block.id for block in blocks}
    missing, unknown = expected - counts.keys(), counts.keys() - expected
    repeated = {identifier for identifier, count in counts.items() if count != 1}
    if missing or unknown or repeated:
        raise ValueError(
            f"{source}: ExecutedOutput coverage differs from displayed blocks; "
            f"missing={sorted(missing)}, unknown={sorted(unknown)}, repeated={sorted(repeated)}"
        )


def run_process(
    lesson_id: str,
    blocks: list[Block],
    capture: list[str],
    timeout: int,
    notebook_root: Path | None = None,
    *,
    publish_assets: bool = True,
    asset_root: Path | None = None,
    track_assertions: bool = False,
    expected_runtime: dict[str, object] | None = None,
    env: dict[str, str] | None = None,
) -> list[dict]:
    """Execute one build sequence or exercise replay in a fresh interpreter."""
    notebook_root = NOTEBOOKS if notebook_root is None else notebook_root
    payload = {
        "lesson_id": lesson_id,
        "blocks": [asdict(block) for block in blocks],
        "capture": capture,
        "expected_runtime": runtime_identity() if expected_runtime is None else expected_runtime,
        "expected_extension_stat": extension_stat(),
        "publish_assets": publish_assets,
        "allowed_notebook_root": str(notebook_root.resolve()),
    }
    if asset_root is not None:
        payload["asset_root"] = str(asset_root)
    if track_assertions:
        payload["assertion_locations"] = canonical_assertion_locations(blocks)
    worker_env = execution_environment(BUILD) if env is None else env.copy()
    worker_env["PYTHONOPTIMIZE"] = "0"
    worker_env["PYTHONPATH"] = os.pathsep.join([str(notebook_root), str(REPO / "finstack-quant-py"), str(REPO)])
    with tempfile.TemporaryDirectory(prefix="analyst-snippet-") as directory:
        root = Path(directory)
        request = root / "request.json"
        result = root / "result.json"
        request.write_text(json.dumps(payload))
        completed = subprocess.run(
            [sys.executable, str(SITE / "gen" / "snippet_worker.py"), str(request), str(result)],
            cwd=root,
            env=worker_env,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        if completed.returncode or completed.stderr.strip():
            reason = "failed" if completed.returncode else "emitted stderr"
            raise RuntimeError(f"{lesson_id}: snippet process {reason}\n{completed.stderr}\n{completed.stdout}")
        return json.loads(result.read_text())


def validate_assertion_coverage(blocks: list[Block], results: list[dict], lesson_id: str) -> set[str]:
    """Require every canonical assertion to execute in at least one isolated run."""
    locations = canonical_assertion_locations(blocks)
    expected = {location["id"] for block_locations in locations.values() for location in block_locations}
    executed = {
        identifier
        for result in results
        for identifier in result.get("assertion_hits", [])
        if isinstance(identifier, str)
    }
    missing = sorted(expected - executed)
    unexpected = sorted(executed - expected)
    if missing or unexpected:
        raise RuntimeError(
            f"{lesson_id}: canonical assertion coverage is incomplete; missing={missing}, unexpected={unexpected}"
        )
    return executed


def validate_execution_equivalence(published: list[dict], canonical: list[dict], lesson_id: str) -> None:
    """Require hidden checks to leave every captured learner result unchanged."""

    def observable(result: dict) -> dict:
        return {key: result.get(key) for key in ("id", "role", "stdout", "assets", "asset_sha256")}

    published_by_id = {result["id"]: observable(result) for result in published}
    canonical_by_id = {result["id"]: observable(result) for result in canonical}
    if published_by_id != canonical_by_id:
        changed = sorted(
            identifier
            for identifier in published_by_id.keys() | canonical_by_id.keys()
            if published_by_id.get(identifier) != canonical_by_id.get(identifier)
        )
        raise RuntimeError(f"{lesson_id}: canonical checks change learner-visible results for blocks {changed}")


@contextmanager
def projected_notebook_root(
    record: dict, notebook_root: Path | None = None, *, remove_assertions: bool
) -> Iterator[Path]:
    """Yield one declared notebook closure with the requested assertion policy."""
    notebook_root = NOTEBOOKS if notebook_root is None else notebook_root
    resource_sources = [
        source
        for source in notebook_root.rglob("*")
        if source.is_file()
        and source.suffix != ".ipynb"
        and "_shared" not in source.relative_to(notebook_root).parts
        and not any(part in {"__pycache__", ".ipynb_checkpoints"} for part in source.parts)
        and source.suffix.lower() not in {".html", ".pdf"}
    ]
    # Keep the same repository-relative depth as the lab builder. Shared
    # fixtures deliberately resolve canonical calibration inputs from their
    # checked-out repository location.
    with tempfile.TemporaryDirectory(prefix=".snippet-publication-", dir=SITE) as directory:
        projected = Path(directory) / "notebooks"
        projected.mkdir()
        shared = notebook_root / "_shared"
        if shared.is_dir():
            shutil.copytree(
                shared,
                projected / "_shared",
                ignore=shutil.ignore_patterns("__pycache__", ".ipynb_checkpoints"),
            )
        for source in resource_sources:
            target = contained(projected, str(source.relative_to(notebook_root)))
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
        names = notebook_closure(lesson_notebook_names(record), notebook_root)
        for relative in names:
            source = json.loads(contained(notebook_root, relative).read_text())
            if remove_assertions:
                remove_notebook_assertions(source, relative)
            target = contained(projected, relative)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(source, indent=1, ensure_ascii=False) + "\n")
        yield projected


@contextmanager
def publication_notebook_root(record: dict, notebook_root: Path | None = None) -> Iterator[Path]:
    """Yield the assertion-free declared notebook closure visible to learners."""
    with projected_notebook_root(record, notebook_root, remove_assertions=True) as projected:
        yield projected


@contextmanager
def canonical_notebook_root(record: dict, notebook_root: Path | None = None) -> Iterator[Path]:
    """Yield the assertion-retaining declared notebook closure used for validation."""
    with projected_notebook_root(record, notebook_root, remove_assertions=False) as projected:
        yield projected


@contextmanager
def staged_snippet_assets(identifier: str) -> Iterator[Path]:
    """Yield an empty asset root that can replace one lesson only after validation."""
    public_root = SITE / "public" / "snippet-assets"
    public_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f".{identifier}-", dir=public_root) as directory:
        root = Path(directory)
        (root / identifier).mkdir()
        yield root


def publish_lesson_assets(identifier: str, staged_root: Path) -> None:
    """Replace one lesson's asset tree while retaining the prior tree for rollback."""
    public_root = SITE / "public" / "snippet-assets"
    public_root.mkdir(parents=True, exist_ok=True)
    staged = staged_root / identifier
    published = public_root / identifier
    backup_root = None
    backup = None
    if published.exists() or published.is_symlink():
        backup_root = Path(tempfile.mkdtemp(prefix=f".{identifier}-previous-", dir=public_root))
        backup = backup_root / identifier
        published.rename(backup)
    try:
        staged.rename(published)
    except OSError:
        if backup is not None:
            backup.rename(published)
        raise
    if backup_root is not None:
        shutil.rmtree(backup_root, ignore_errors=True)


def published_snippet_assets(identifier: str, block_ids: set[str], site: Path) -> tuple[set[str], list[str]]:
    """Inventory published files and reject lesson roots that escape or outlive evidence."""
    lesson_directory = site / "public" / "snippet-assets" / identifier
    if lesson_directory.is_symlink():
        raise ValueError(f"{identifier}: snippet lesson asset directory must not be a symlink")
    if not lesson_directory.is_dir():
        return set(), []
    actual_assets = {
        f"/snippet-assets/{identifier}/{path.relative_to(lesson_directory).as_posix()}"
        for path in lesson_directory.rglob("*")
        if path.is_file() or path.is_symlink()
    }
    unexpected_directories = sorted(
        path.name
        for path in lesson_directory.iterdir()
        if path.name not in block_ids and (path.is_dir() or path.is_symlink())
    )
    return actual_assets, unexpected_directories


def _validate_block_assets(
    identifier: str,
    block: dict,
    site: Path,
    recorded_hashes: dict[str, str],
) -> tuple[str | None, list[str]]:
    """Validate asset paths and digests for one captured snippet block."""
    errors: list[str] = []
    block_id = block.get("id")
    label = f"{identifier}:{block_id}"
    if not isinstance(block_id, str) or not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", block_id):
        return None, [f"{label}: invalid snippet block ID"]
    assets = block.get("assets", [])
    hashes = block.get("asset_sha256", {})
    if not isinstance(assets, list) or not all(isinstance(asset, str) for asset in assets):
        return block_id, [f"{label}: snippet asset paths must be a list of strings"]
    if not isinstance(hashes, dict) or not all(
        isinstance(asset, str) and isinstance(fingerprint, str) for asset, fingerprint in hashes.items()
    ):
        return block_id, [f"{label}: asset_sha256 must map asset paths to hashes"]
    if len(assets) != len(set(assets)) or set(assets) != set(hashes):
        errors.append(f"{label}: snippet asset paths and asset_sha256 keys differ")
    recorded_hashes.update(hashes)

    prefix = f"/snippet-assets/{identifier}/{block_id}/"
    directory = contained(site / "public" / "snippet-assets" / identifier, block_id)
    for asset in sorted(set(assets) | set(hashes)):
        relative = asset.removeprefix(prefix) if asset.startswith(prefix) else ""
        if not relative or "\\" in relative or any(part in {"", ".", ".."} for part in relative.split("/")):
            errors.append(f"{label}: snippet asset path must remain inside its block directory: {asset}")
            continue
        try:
            path = contained(directory, relative)
        except (TypeError, ValueError):
            errors.append(f"{label}: snippet asset path must remain inside its block directory: {asset}")
            continue
        if not path.is_file():
            errors.append(f"{label}: missing snippet asset: {asset}")
            continue
        expected = hashes.get(asset)
        if expected is not None and digest(path) != expected:
            errors.append(f"{label}: snippet asset hash mismatch: {asset}")
    return block_id, errors


def validate_snippet_assets(identifier: str, captured_blocks: list[dict], site: Path) -> list[str]:
    """Require captured assets to remain in their block directory and match their digest."""
    errors: list[str] = []
    recorded_hashes: dict[str, str] = {}
    block_ids: set[str] = set()
    for block in captured_blocks:
        block_id, block_errors = _validate_block_assets(identifier, block, site, recorded_hashes)
        if block_id is not None:
            block_ids.add(block_id)
        errors.extend(block_errors)

    try:
        actual_assets, unexpected_directories = published_snippet_assets(identifier, block_ids, site)
    except ValueError as error:
        errors.append(str(error))
        actual_assets, unexpected_directories = set(), []
    missing = sorted(set(recorded_hashes) - actual_assets)
    unexpected = sorted(actual_assets - set(recorded_hashes))
    if missing or unexpected:
        errors.append(
            f"{identifier}: snippet asset evidence differs from published lesson files; "
            f"missing={missing}, unexpected={unexpected}"
        )
    if unexpected_directories:
        errors.append(f"{identifier}: obsolete snippet block asset directories: {unexpected_directories}")
    return errors


_reject_json_constant = reject_json_constant


def _is_valid_duration(value: object) -> bool:
    """Return True only for finite, non-negative non-boolean numeric durations."""
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value) and value >= 0


def _load_cached_lesson_json(output_path: Path) -> dict | None:
    """Load an existing lesson JSON artifact when readable and RFC-8259 valid, otherwise None."""
    if not output_path.is_file() or output_path.is_symlink():
        return None
    try:
        captured = json.loads(output_path.read_text(encoding="utf-8"), parse_constant=_reject_json_constant)
    except (OSError, UnicodeDecodeError, ValueError):
        return None
    return captured if isinstance(captured, dict) else None


def _valid_cached_block(block: object, expected: Block) -> bool:
    """Return True only when a cached block record carries the complete required output schema."""
    if not isinstance(block, dict):
        return False
    assets = block.get("assets")
    asset_sha256 = block.get("asset_sha256")
    return (
        block.get("id") == expected.id
        and block.get("role") == expected.role
        and isinstance(block.get("stdout"), str)
        and isinstance(assets, list)
        and all(isinstance(asset, str) for asset in assets)
        and isinstance(asset_sha256, dict)
        and all(isinstance(k, str) and isinstance(v, str) for k, v in asset_sha256.items())
        and _is_valid_duration(block.get("duration_seconds"))
    )


def _cached_lesson_result(
    output_path: Path,
    lesson_id: str,
    blocks: list[Block],
    execution_blocks: list[Block],
    source_sha256: str,
    notebooks_sha256: dict[str, str],
    context: _LessonContext,
) -> dict | None:
    """Return existing lesson evidence only when every input and output digest matches."""
    captured = _load_cached_lesson_json(output_path)
    if captured is None:
        return None
    expected_status = "passed" if blocks else "draft"
    captured_blocks = captured.get("blocks")
    expected_validation = {"status": "passed", **canonical_validation_manifest(execution_blocks)}
    matches = (
        captured.get("lesson_id") == lesson_id
        and captured.get("status") == expected_status
        and captured.get("source_sha256") == source_sha256
        and captured.get("fixtures_sha256") == context.fixtures_sha256
        and captured.get("notebooks_sha256") == notebooks_sha256
        and captured.get("runtime") == context.runtime
        and all(captured.get(key) == value for key, value in context.provenance.items())
        and ("duration_seconds" not in captured or _is_valid_duration(captured["duration_seconds"]))
        and isinstance(captured_blocks, list)
        and len(captured_blocks) == len(blocks)
        and all(_valid_cached_block(block, expected) for block, expected in zip(captured_blocks, blocks, strict=True))
        and captured.get("canonical_validation") == expected_validation
        and not validate_snippet_assets(lesson_id, captured_blocks, SITE)
    )
    return captured if matches else None


def _execute_lesson_blocks(
    record: dict,
    blocks: list[Block],
    execution_blocks: list[Block],
    timeout: int,
    asset_root: Path,
    context: _LessonContext,
) -> tuple[list[dict], list[dict]]:
    """Run published and canonical snippet processes for one lesson."""
    displayed_builds = [block for block in blocks if block.role == "build"]
    with publication_notebook_root(record, NOTEBOOKS) as published_notebooks:
        output = (
            run_process(
                record["id"],
                displayed_builds,
                [block.id for block in displayed_builds],
                timeout,
                published_notebooks,
                asset_root=asset_root,
                expected_runtime=context.runtime,
                env=context.env,
            )
            if displayed_builds
            else []
        )
        for exercise in (block for block in blocks if block.role == "exercise"):
            output.extend(
                run_process(
                    record["id"],
                    [*displayed_builds, exercise],
                    [exercise.id],
                    timeout,
                    published_notebooks,
                    asset_root=asset_root,
                    expected_runtime=context.runtime,
                    env=context.env,
                )
            )

    canonical_output: list[dict] = []
    canonical_builds = [block for block in execution_blocks if block.role == "build"]
    with canonical_notebook_root(record, NOTEBOOKS) as canonical_notebooks:
        if canonical_builds:
            canonical_output.extend(
                run_process(
                    record["id"],
                    canonical_builds,
                    [block.id for block in canonical_builds],
                    timeout,
                    canonical_notebooks,
                    publish_assets=False,
                    track_assertions=True,
                    expected_runtime=context.runtime,
                    env=context.env,
                )
            )
        for exercise in (block for block in execution_blocks if block.role == "exercise"):
            canonical_output.extend(
                run_process(
                    record["id"],
                    [*canonical_builds, exercise],
                    [exercise.id],
                    timeout,
                    canonical_notebooks,
                    publish_assets=False,
                    track_assertions=True,
                    expected_runtime=context.runtime,
                    env=context.env,
                )
            )
    return output, canonical_output


def _run_lesson_with_status(
    record: dict,
    timeout: int = 600,
    require_blocks: bool = False,
    *,
    force: bool = False,
    context: _LessonContext | None = None,
) -> tuple[dict, bool]:
    """Run one lesson or reuse verified cached evidence; return ``(result, cached)``."""
    from materialize_notebook_blocks import materialize_lesson

    started = time.monotonic()
    output_path = BUILD / "snippets" / f"{record['id']}.json"
    succeeded = False
    try:
        materialize_lesson(record, content_root=CONTENT, notebook_root=NOTEBOOKS)
        path = CONTENT / record["path"]
        metadata, _ = frontmatter(path)
        text = path.read_text()
        blocks = extract_blocks(text, str(path))
        validate_output_references(text, record["id"], blocks, str(path))
        execution_blocks = canonical_execution_blocks(record, blocks, NOTEBOOKS)
        if not blocks and (metadata["status"] == "published" or require_blocks):
            raise ValueError(f"{record['id']}: no executable proof blocks")

        source_before = digest(path)
        notebooks_before = lesson_notebooks(record, NOTEBOOKS)
        active = (
            _LessonContext(
                fixtures_sha256=fixture_digest(),
                runtime=runtime_identity(),
                provenance=snippet_provenance(),
                env=execution_environment(BUILD),
            )
            if context is None
            else context
        )
        if not force:
            cached = _cached_lesson_result(
                output_path,
                record["id"],
                blocks,
                execution_blocks,
                source_before,
                notebooks_before,
                active,
            )
            if cached is not None:
                succeeded = True
                return cached, True

        output_path.unlink(missing_ok=True)
        with staged_snippet_assets(record["id"]) as asset_root:
            output, canonical_output = _execute_lesson_blocks(
                record,
                blocks,
                execution_blocks,
                timeout,
                asset_root,
                active,
            )
            validate_execution_equivalence(output, canonical_output, record["id"])
            executed = validate_assertion_coverage(execution_blocks, canonical_output, record["id"])
            canonical_validation = {
                "status": "passed",
                **canonical_validation_manifest(execution_blocks, executed),
            }
            sources_changed = digest(path) != source_before or lesson_notebooks(record, NOTEBOOKS) != notebooks_before
            if context is None:
                sources_changed = (
                    sources_changed
                    or fixture_digest() != active.fixtures_sha256
                    or runtime_identity() != active.runtime
                    or snippet_provenance() != active.provenance
                )
            if sources_changed:
                raise RuntimeError(
                    f"{record['id']}: lesson or fixture sources changed during execution; repeat the run"
                )
            result = {
                "lesson_id": record["id"],
                "source_sha256": source_before,
                "fixtures_sha256": active.fixtures_sha256,
                "notebooks_sha256": notebooks_before,
                "runtime": active.runtime,
                **active.provenance,
                "status": "passed" if blocks else "draft",
                "canonical_validation": canonical_validation,
                "duration_seconds": time.monotonic() - started,
                "blocks": output,
            }
            publish_lesson_assets(record["id"], asset_root)
        write_json(output_path, result)
        succeeded = True
        return result, False
    finally:
        if not succeeded:
            output_path.unlink(missing_ok=True)


def run_lesson(
    record: dict,
    timeout: int = 600,
    require_blocks: bool = False,
    *,
    force: bool = False,
    context: _LessonContext | None = None,
) -> dict:
    """Run a lesson and write outputs only after every requested block succeeds."""
    result, _ = _run_lesson_with_status(record, timeout, require_blocks, force=force, context=context)
    return result


def _run_lesson_worker(
    record: dict,
    timeout: int,
    require_blocks: bool,
    force: bool,
    context: _LessonContext,
) -> tuple[str, int | None, str | None, bool, str | None]:
    """Execute one lesson in a worker process and return a picklable outcome tuple."""
    try:
        result, cached = _run_lesson_with_status(
            record,
            timeout,
            require_blocks,
            force=force,
            context=context,
        )
        return record["id"], len(result["blocks"]), result["status"], cached, None
    except _LESSON_RUN_ERRORS as error:
        return record["id"], None, None, False, str(error)


def _format_outcome(
    lesson_id: str,
    block_count: int | None,
    status: str | None,
    cached: bool,
    error: str | None,
) -> bool:
    """Print one lesson outcome and return True when the lesson failed."""
    if error is not None:
        print(error, file=sys.stderr, flush=True)
        return True
    suffix = " [cached]" if cached else ""
    print(f"{lesson_id}: {status} ({block_count} blocks){suffix}", flush=True)
    return False


def main() -> int:
    """Run all lessons, or the selected stable lesson ID."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lesson", action="append", help="Stable lesson ID; repeat to select several")
    parser.add_argument("--timeout", type=int, default=600, help="Seconds per isolated lesson or exercise process")
    parser.add_argument("--require-all", action="store_true", help="Require proof blocks even in drafts")
    parser.add_argument("--jobs", type=int, default=None, help="Parallel lesson worker processes (default: CPU count)")
    parser.add_argument(
        "--force",
        action="store_true",
        help="Re-execute selected lessons even when verified outputs are current",
    )
    args = parser.parse_args()
    if args.jobs is not None and args.jobs < 1:
        parser.error("--jobs must be at least 1")
    jobs = default_jobs() if args.jobs is None else args.jobs

    records = curriculum()
    if args.lesson:
        unknown = set(args.lesson) - {record["id"] for record in records}
        if unknown:
            parser.error(f"Unknown lesson IDs: {sorted(unknown)}")
        records = [record for record in records if record["id"] in args.lesson]
    if not records:
        return 0

    context = _LessonContext(
        fixtures_sha256=fixture_digest(),
        runtime=runtime_identity(),
        provenance=snippet_provenance(),
        env=execution_environment(BUILD),
    )

    def _estimated_weight(record: dict) -> float:
        cached = _load_cached_lesson_json(BUILD / "snippets" / f"{record['id']}.json")
        if cached is not None and _is_valid_duration(cached.get("duration_seconds")):
            return float(cached["duration_seconds"])
        path = CONTENT / record["path"]
        return float(path.stat().st_size) if path.is_file() else 0.0

    # Schedule heaviest lessons first to avoid tail stragglers in parallel pools.
    ordered_records = sorted(records, key=_estimated_weight, reverse=True)
    outcomes: dict[str, tuple[str, int | None, str | None, bool, str | None]] = {}
    effective_jobs = min(jobs, len(ordered_records))
    if effective_jobs <= 1:
        for record in ordered_records:
            outcome = _run_lesson_worker(record, args.timeout, args.require_all, args.force, context)
            outcomes[record["id"]] = outcome
            _format_outcome(*outcome)
    else:
        with ProcessPoolExecutor(max_workers=effective_jobs) as pool:
            futures = [
                pool.submit(_run_lesson_worker, record, args.timeout, args.require_all, args.force, context)
                for record in ordered_records
            ]
            for future in as_completed(futures):
                outcome = future.result()
                outcomes[outcome[0]] = outcome
                _format_outcome(*outcome)

    failures = [record["id"] for record in records if outcomes[record["id"]][4] is not None]
    executed_ids = [
        record["id"] for record in records if outcomes[record["id"]][4] is None and not outcomes[record["id"]][3]
    ]
    if executed_ids and (
        fixture_digest() != context.fixtures_sha256
        or runtime_identity() != context.runtime
        or snippet_provenance() != context.provenance
    ):
        for lesson_id in executed_ids:
            (BUILD / "snippets" / f"{lesson_id}.json").unlink(missing_ok=True)
        print("Shared fixtures, runtime or snippet runner changed during execution; repeat the run", file=sys.stderr)
        return 1
    if failures:
        print(f"Failed lessons: {', '.join(failures)}", file=sys.stderr)
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
