"""Unit tests for parallel and cryptographically incremental docs-site generators."""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

import build_labs
import common
import pytest
import run_lesson_snippets as runner
import yaml

SITE_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = SITE_ROOT.parent
GEN_DIR = SITE_ROOT / "gen"
RUNNER_SRC = REPO_ROOT / "finstack-quant-py" / "examples" / "notebooks" / "run_all_notebooks.py"
BACKDATED_MTIME_NS = 1_700_000_000_000_000_000


def _backdate(path: Path) -> None:
    os.utime(path, ns=(BACKDATED_MTIME_NS, BACKDATED_MTIME_NS))


def _make_notebook(cells: list[tuple[str, dict | None]], dependencies: list[str] | None = None) -> dict:
    nb_cells = []
    for index, (source, metadata) in enumerate(cells, start=1):
        nb_cells.append({
            "cell_type": "code",
            "execution_count": None,
            "id": f"cell-{index}",
            "metadata": {} if metadata is None else metadata,
            "outputs": [],
            "source": [source],
        })
    nb_meta: dict[str, object] = {
        "kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
        "language_info": {"name": "python"},
    }
    if dependencies is not None:
        nb_meta["analyst_dependencies"] = dependencies
    return {"cells": nb_cells, "metadata": nb_meta, "nbformat": 4, "nbformat_minor": 5}


def _make_lesson(
    lesson_id: str,
    block_id: str,
    notebook_rel: str,
    *,
    displayed: str,
    canonical: str,
    dependencies: list[str] | None = None,
) -> tuple[dict, dict]:
    mdx = (
        f"---\nid: {lesson_id}\ntitle: Lesson {lesson_id}\ndescription: Synthetic\n"
        f"desk_question: Synthetic?\nreferences: []\napi: []\nstatus: published\n---\n\n"
        f'<!-- notebook-block notebook="{notebook_rel}" cell="{block_id}" role="build" -->\n'
        f"```python exec id={block_id} role=build\n{displayed}```\n"
        f"<!-- /notebook-block -->\n\n"
        f'<ExecutedOutput lesson="{lesson_id}" block="{block_id}" />\n'
    )
    record = {"id": lesson_id, "path": f"1/{lesson_id}.mdx", "labs": [notebook_rel], "mdx": mdx}
    notebook = _make_notebook(
        [(canonical, {"analyst_program": {"lesson": lesson_id, "id": block_id, "role": "build"}})],
        dependencies=dependencies,
    )
    return record, notebook


def _stage_site(tmp_path: Path, lessons: list[dict], notebooks: dict[str, dict]) -> dict[str, object]:
    repo = tmp_path / "repo"
    site = repo / "docs-site"
    gen = site / "gen"
    content = site / "content" / "learn"
    nb_root = repo / "finstack-quant-py" / "examples" / "notebooks"
    pkg_dir = repo / "finstack-quant-py" / "finstack_quant"
    gen.mkdir(parents=True)
    content.mkdir(parents=True)
    (nb_root / "_shared").mkdir(parents=True)
    pkg_dir.mkdir(parents=True)
    (repo / "finstack-quant" / "calibration" / "examples").mkdir(parents=True)
    (repo / "finstack-quant" / "models" / "data" / "defaults").mkdir(parents=True)
    (repo / "finstack-quant" / "models" / "data" / "defaults" / "pricer_defaults.v1.json").write_text(
        "{}\n", encoding="utf-8"
    )
    (repo / "uv.lock").write_text("version = 1\n", encoding="utf-8")
    (pkg_dir / "__init__.py").write_text("from . import finstack_quant\n", encoding="utf-8")
    fake_ext = pkg_dir / "finstack_quant.py"
    fake_ext.write_text('__version__ = "0.1.0-test"\n', encoding="utf-8")
    fixture = nb_root / "_shared" / "fixture.json"
    fixture.write_text('{"seed": 1}\n', encoding="utf-8")
    for py_file in GEN_DIR.glob("*.py"):
        shutil.copy2(py_file, gen / py_file.name)
    shutil.copy2(RUNNER_SRC, nb_root / "run_all_notebooks.py")

    toml_lines = []
    for lesson in lessons:
        mdx_path = content / lesson["path"]
        mdx_path.parent.mkdir(parents=True, exist_ok=True)
        mdx_path.write_text(lesson["mdx"], encoding="utf-8")
        labs_toml = ", ".join(json.dumps(lab) for lab in lesson["labs"])
        toml_lines.append(
            f"[[lesson]]\nid = {json.dumps(lesson['id'])}\npath = {json.dumps(lesson['path'])}\nlabs = [{labs_toml}]\n"
        )
    (site / "curriculum.toml").write_text("\n".join(toml_lines), encoding="utf-8")
    for rel, nb in notebooks.items():
        nb_path = nb_root / rel
        nb_path.parent.mkdir(parents=True, exist_ok=True)
        nb_path.write_text(json.dumps(nb, indent=2) + "\n", encoding="utf-8")

    env = os.environ.copy()
    env["PYTHONPATH"] = str(repo / "finstack-quant-py")
    return {
        "site": site,
        "build": site / ".build",
        "content": content,
        "notebooks": nb_root,
        "fixture": fixture,
        "fake_ext": fake_ext,
        "env": env,
    }


@pytest.mark.parametrize("script_name", ["run_lesson_snippets.py", "build_labs.py", "build_site.py"])
@pytest.mark.parametrize("bad_jobs", ["0", "-1"])
def test_generators_reject_invalid_jobs_fail_closed(script_name: str, bad_jobs: str) -> None:
    completed = subprocess.run(  # noqa: S603 - fixed in-tree script, no shell
        [sys.executable, str(GEN_DIR / script_name), "--jobs", bad_jobs],
        capture_output=True,
        text=True,
        check=False,
    )
    assert completed.returncode == 2
    assert "unrecognized arguments" not in completed.stderr


def test_run_lesson_snippets_parallel_incremental_and_failure_propagation(tmp_path: Path) -> None:
    l1, nb1 = _make_lesson(
        "1.1",
        "step1",
        "l1.ipynb",
        displayed="x = 2 + 2\nprint(x)\n",
        canonical="x = 2 + 2\nassert x == 4\nprint(x)\n",
    )
    l2, nb2 = _make_lesson(
        "1.2",
        "step2",
        "l2.ipynb",
        displayed="y = 3 + 3\nprint(y)\n",
        canonical="y = 3 + 3\nassert y == 6\nprint(y)\n",
    )
    staged = _stage_site(tmp_path, [l1, l2], {"l1.ipynb": nb1, "l2.ipynb": nb2})
    site = staged["site"]
    build = staged["build"]
    env = staged["env"]
    assert isinstance(site, Path)
    assert isinstance(build, Path)
    assert isinstance(env, dict)
    script = str(site / "gen" / "run_lesson_snippets.py")
    ev1 = build / "snippets" / "1.1.json"
    ev2 = build / "snippets" / "1.2.json"

    def run(*args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(  # noqa: S603 - fixed staged script, no shell
            [sys.executable, script, *args],
            cwd=site,
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=90,
        )

    assert run("--jobs", "2").returncode == 0
    assert json.loads(ev1.read_text())["status"] == "passed"
    assert json.loads(ev2.read_text())["status"] == "passed"

    _backdate(ev1)
    _backdate(ev2)
    assert run("--jobs", "2").returncode == 0
    assert ev1.stat().st_mtime_ns == BACKDATED_MTIME_NS
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS

    assert run("--jobs", "2", "--force").returncode == 0
    assert ev1.stat().st_mtime_ns > BACKDATED_MTIME_NS
    assert ev2.stat().st_mtime_ns > BACKDATED_MTIME_NS

    # Corrupt cache recovers cleanly without touching unrelated cached lesson
    _backdate(ev2)
    ev1.write_text("{truncated", encoding="utf-8")
    assert run("--jobs", "2").returncode == 0
    assert json.loads(ev1.read_text())["status"] == "passed"
    assert ev2.stat().st_mtime_ns == BACKDATED_MTIME_NS

    # Failing lesson propagates non-zero exit while preserving passing lesson evidence
    nb_root = staged["notebooks"]
    assert isinstance(nb_root, Path)
    _, nb2_bad = _make_lesson(
        "1.2",
        "step2",
        "l2.ipynb",
        displayed="y = 3 + 3\nprint(y)\n",
        canonical='y = 3 + 3\nassert False, "boom"\nprint(y)\n',
    )
    (nb_root / "l2.ipynb").write_text(json.dumps(nb2_bad, indent=2) + "\n", encoding="utf-8")
    failed = run("--jobs", "2")
    assert failed.returncode == 1
    assert not ev2.exists()
    assert json.loads(ev1.read_text())["status"] == "passed"


def _stage_three_lab_site(tmp_path: Path) -> tuple[Path, Path, Path, dict[str, str], str]:
    nb_dep = _make_notebook([("HELPER = 10\nassert HELPER == 10\nprint(HELPER)\n", None)])
    l1, nb_main = _make_lesson(
        "1.1",
        "s1",
        "main.ipynb",
        displayed="x = 2 + 3\nprint(x)\n",
        canonical="x = 2 + 3\nassert x == 5\nprint(x)\n",
        dependencies=["helper.ipynb"],
    )
    l2, nb_indep = _make_lesson(
        "1.2",
        "s2",
        "indep.ipynb",
        displayed="y = 4 * 5\nprint(y)\n",
        canonical="y = 4 * 5\nassert y == 20\nprint(y)\n",
    )
    staged = _stage_site(
        tmp_path,
        [l1, l2],
        {"helper.ipynb": nb_dep, "main.ipynb": nb_main, "indep.ipynb": nb_indep},
    )
    site = staged["site"]
    build = staged["build"]
    nb_root = staged["notebooks"]
    env = staged["env"]
    assert isinstance(site, Path)
    assert isinstance(build, Path)
    assert isinstance(nb_root, Path)
    assert isinstance(env, dict)
    return site, build, nb_root, env, str(site / "gen" / "build_labs.py")


@pytest.mark.timeout(180)
def test_build_labs_parallel_incremental_and_dependency_invalidation(tmp_path: Path) -> None:
    site, build, nb_root, env, script = _stage_three_lab_site(tmp_path)

    def run(*args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(  # noqa: S603 - fixed staged script, no shell
            [sys.executable, script, *args],
            cwd=site,
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=90,
        )

    assert run("--jobs", "2", "--timeout", "45").returncode == 0
    labs_json = build / "labs.json"
    report = json.loads(labs_json.read_text())
    assert [entry["notebook"] for entry in report["labs"]] == ["helper.ipynb", "indep.ipynb", "main.ipynb"]

    # Warm skip preserves every executed copy and published HTML artifact mtime
    outputs = [
        build / "notebooks" / "helper.ipynb",
        build / "notebooks" / "main.ipynb",
        build / "notebooks" / "indep.ipynb",
        site / "public" / "lab-assets" / "main.html",
        site / "public" / "lab-assets" / "indep.html",
    ]
    for path in outputs:
        _backdate(path)
    assert run("--jobs", "2", "--timeout", "45").returncode == 0
    for path in outputs:
        assert path.stat().st_mtime_ns == BACKDATED_MTIME_NS

    # Editing helper.ipynb invalidates helper.ipynb and main.ipynb, leaving indep.ipynb cached
    nb_dep_v2 = _make_notebook([("HELPER = 11\nassert HELPER == 11\nprint(HELPER)\n", None)])
    (nb_root / "helper.ipynb").write_text(json.dumps(nb_dep_v2, indent=2) + "\n", encoding="utf-8")
    assert run("--jobs", "2", "--timeout", "45").returncode == 0
    assert (build / "notebooks" / "helper.ipynb").stat().st_mtime_ns > BACKDATED_MTIME_NS
    assert (build / "notebooks" / "main.ipynb").stat().st_mtime_ns > BACKDATED_MTIME_NS
    assert (build / "notebooks" / "indep.ipynb").stat().st_mtime_ns == BACKDATED_MTIME_NS


@pytest.mark.timeout(180)
def test_build_labs_corrupt_cache_recovery_and_parallel_failure(tmp_path: Path) -> None:
    site, build, nb_root, env, script = _stage_three_lab_site(tmp_path)

    def run(*args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(  # noqa: S603 - fixed staged script, no shell
            [sys.executable, script, *args],
            cwd=site,
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=90,
        )

    # Corrupt labs.json recovers cleanly on a fresh build
    build.mkdir(parents=True, exist_ok=True)
    labs_json = build / "labs.json"
    labs_json.write_text("{corrupt", encoding="utf-8")
    assert run("--jobs", "2", "--timeout", "45").returncode == 0
    assert json.loads(labs_json.read_text())["failed"] == []

    # Parallel failure exits 1 and records failed notebook without losing valid entries
    _, nb_bad = _make_lesson(
        "1.2",
        "s2",
        "indep.ipynb",
        displayed="y = 4 * 5\nprint(y)\n",
        canonical='y = 4 * 5\nassert False, "lab boom"\n',
    )
    (nb_root / "indep.ipynb").write_text(json.dumps(nb_bad, indent=2) + "\n", encoding="utf-8")
    failed = run("--jobs", "2", "--timeout", "45")
    assert failed.returncode == 1
    after_fail = json.loads(labs_json.read_text())
    assert after_fail["failed"] == ["indep.ipynb"]
    assert {entry["notebook"] for entry in after_fail["labs"]} == {"helper.ipynb", "main.ipynb"}


def test_atomic_helpers_clean_up_temp_files_on_replace_error(tmp_path: Path) -> None:
    target_dir = tmp_path / "existing_dir"
    target_dir.mkdir()
    source = tmp_path / "source.txt"
    source.write_text("payload\n", encoding="utf-8")

    with pytest.raises(IsADirectoryError):
        common.write_json(target_dir, {"ok": True})
    with pytest.raises(IsADirectoryError):
        common.copy_file_atomic(source, target_dir)

    orphans = [path.name for path in tmp_path.iterdir() if path.name.endswith(".tmp")]
    assert orphans == []


def test_run_lesson_snippets_unlinks_stale_evidence_on_yaml_and_key_errors(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    content_root = tmp_path / "content"
    nb_root = tmp_path / "notebooks"
    (content_root / "1").mkdir(parents=True)
    nb_root.mkdir(parents=True)
    monkeypatch.setattr(runner, "CONTENT", content_root)
    monkeypatch.setattr(runner, "NOTEBOOKS", nb_root)

    context = runner._LessonContext(
        fixtures_sha256="fix",
        runtime={"python": "3.14"},
        provenance={"execution_policy": "strict"},
        env={},
    )
    record = {"id": "1.2", "path": "1/1.2.mdx", "labs": []}
    output_path = runner.BUILD / "snippets" / "1.2.json"
    output_path.parent.mkdir(parents=True, exist_ok=True)
    mdx_path = content_root / "1" / "1.2.mdx"

    # Malformed YAML frontmatter must unlink stale evidence and report clean worker error
    output_path.write_text('{"status": "passed"}\n', encoding="utf-8")
    mdx_path.write_text("---\nid: 1.2\nbroken: [unclosed\n---\nbody\n", encoding="utf-8")
    with pytest.raises(yaml.YAMLError):
        runner._run_lesson_with_status(record, context=context)
    assert not output_path.exists()

    output_path.write_text('{"status": "passed"}\n', encoding="utf-8")
    lesson_id, blocks, status, cached, error = runner._run_lesson_worker(record, 30, False, False, context)
    assert (lesson_id, blocks, status, cached) == ("1.2", None, None, False)
    assert error is not None
    assert not output_path.exists()

    # Missing frontmatter 'status' key on 0-block lesson must unlink stale evidence and report worker error
    output_path.write_text('{"status": "passed"}\n', encoding="utf-8")
    mdx_path.write_text("---\nid: 1.2\ntitle: No Status\n---\nJust prose.\n", encoding="utf-8")
    with pytest.raises(KeyError):
        runner._run_lesson_with_status(record, context=context)
    assert not output_path.exists()

    output_path.write_text('{"status": "passed"}\n', encoding="utf-8")
    lesson_id, blocks, status, cached, error = runner._run_lesson_worker(record, 30, False, False, context)
    assert (lesson_id, blocks, status, cached) == ("1.2", None, None, False)
    assert error is not None
    assert not output_path.exists()


def test_cached_lesson_result_rejects_corrupt_block_schema(tmp_path: Path) -> None:
    block = runner.Block(id="step1", role="build", code="print(1)\n", line=1)
    context = runner._LessonContext(
        fixtures_sha256="fix-sha",
        runtime={"python": "3.14"},
        provenance={"execution_policy": "strict"},
        env={},
    )
    output_path = tmp_path / "1.1.json"
    valid_block = {
        "id": "step1",
        "role": "build",
        "stdout": "1\n",
        "assets": [],
        "asset_sha256": {},
        "duration_seconds": 0.05,
    }
    base_payload = {
        "lesson_id": "1.1",
        "status": "passed",
        "source_sha256": "src-sha",
        "fixtures_sha256": "fix-sha",
        "notebooks_sha256": {},
        "runtime": {"python": "3.14"},
        "execution_policy": "strict",
        "canonical_validation": {"status": "passed", **runner.canonical_validation_manifest([block])},
        "blocks": [valid_block],
    }
    output_path.write_text(json.dumps(base_payload), encoding="utf-8")
    assert runner._cached_lesson_result(output_path, "1.1", [block], [block], "src-sha", {}, context) is not None

    corrupt_block_lists: list[object] = [
        [{"id": "step1"}],
        [{**valid_block, "role": "exercise"}],
        [{**valid_block, "stdout": 123}],
        [{**valid_block, "assets": "not-a-list"}],
        [{**valid_block, "assets": [123]}],
        [{**valid_block, "asset_sha256": ["bad"]}],
        [{**valid_block, "asset_sha256": {"/snippet-assets/1.1/step1/a.png": 1}}],
        [{**valid_block, "duration_seconds": True}],
        [{**valid_block, "duration_seconds": "0.05"}],
        [],
    ]
    for bad_blocks in corrupt_block_lists:
        output_path.write_text(json.dumps({**base_payload, "blocks": bad_blocks}), encoding="utf-8")
        assert runner._cached_lesson_result(output_path, "1.1", [block], [block], "src-sha", {}, context) is None


def test_preserved_lab_entries_handles_corrupt_types_and_failed_focused_retry(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    evidence_path = tmp_path / "labs.json"
    all_sources = {"a.ipynb": "sha-a", "b.ipynb": "sha-b"}
    monkeypatch.setattr(build_labs, "lab_report_errors", lambda *_args, **_kwargs: [])

    # Structurally corrupt non-list fields recover cleanly instead of raising TypeError
    evidence_path.write_text(json.dumps({"labs": 123, "failed": []}), encoding="utf-8")
    assert build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources) == []

    evidence_path.write_text(json.dumps({"labs": [], "failed": 123}), encoding="utf-8")
    assert build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources) == []

    # Retrying a failed focused run succeeds
    evidence_path.write_text(json.dumps({"labs": [], "failed": ["a.ipynb"]}), encoding="utf-8")
    assert build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources) == []

    # Empty {} report still rejects focused preservation
    evidence_path.write_text("{}", encoding="utf-8")
    with pytest.raises(ValueError, match="Cannot preserve unrelated lab evidence"):
        build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources)

    # Tampered/errored unselected entry still raises ValueError
    evidence_path.write_text(json.dumps({"labs": [{"notebook": "b.ipynb"}], "failed": []}), encoding="utf-8")
    monkeypatch.setattr(
        build_labs,
        "lab_report_errors",
        lambda *_args, **_kwargs: ["b.ipynb: tampered artifact"],
    )
    with pytest.raises(ValueError, match="Cannot preserve unrelated lab evidence"):
        build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources)


def test_build_labs_deduplicates_repeated_notebook_arguments(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    nb_root = tmp_path / "notebooks"
    nb_root.mkdir()
    for name in ("a.ipynb", "b.ipynb"):
        (nb_root / name).write_text("{}\n", encoding="utf-8")

    captured: dict[str, list[str]] = {}
    monkeypatch.setattr(build_labs, "NOTEBOOKS", nb_root)
    monkeypatch.setattr(build_labs, "BUILD", tmp_path / ".build")
    monkeypatch.setattr(build_labs, "source_notebooks", lambda: {"a.ipynb": "sha-a", "b.ipynb": "sha-b"})
    monkeypatch.setattr(build_labs, "require_clean_source", lambda _relative: None)
    monkeypatch.setattr(build_labs, "current_lab_artifact_tree", dict)
    monkeypatch.setattr(build_labs, "fixture_digest", lambda: "fix")
    monkeypatch.setattr(build_labs, "runtime_identity", lambda: {"python": "3.14"})
    monkeypatch.setattr(build_labs, "notebook_dependencies", lambda *_args: {})
    monkeypatch.setattr(build_labs, "lab_provenance", lambda: {"policy": "strict"})
    monkeypatch.setattr(build_labs, "published_notebooks", set)
    monkeypatch.setattr(build_labs, "execution_environment", lambda _build_root: {})

    def fake_batch(to_build: list[str], *_args: object) -> None:
        captured["to_build"] = list(to_build)

    def fake_finish(_snapshot: dict, selected: list[str], *_args: object, **_kwargs: object) -> None:
        captured["selected"] = list(selected)

    monkeypatch.setattr(build_labs, "_run_lab_batch", fake_batch)
    monkeypatch.setattr(build_labs, "_finish_lab_build", fake_finish)
    monkeypatch.setattr(
        sys,
        "argv",
        ["build_labs.py", "--notebook", "b.ipynb", "--notebook", "a.ipynb", "--notebook", "b.ipynb", "--jobs", "2"],
    )

    assert build_labs.main() == 0
    assert captured["to_build"] == ["b.ipynb", "a.ipynb"]
    assert captured["selected"] == ["b.ipynb", "a.ipynb"]


def test_cached_lesson_json_rejects_non_finite_and_negative_durations(tmp_path: Path) -> None:
    block = runner.Block(id="step1", role="build", code="print(1)\n", line=1)
    context = runner._LessonContext(
        fixtures_sha256="fix-sha",
        runtime={"python": "3.14"},
        provenance={"execution_policy": "strict"},
        env={},
    )
    valid_block = {
        "id": "step1",
        "role": "build",
        "stdout": "1\n",
        "assets": [],
        "asset_sha256": {},
        "duration_seconds": 0.05,
    }
    base_payload = {
        "lesson_id": "1.1",
        "status": "passed",
        "source_sha256": "src-sha",
        "fixtures_sha256": "fix-sha",
        "notebooks_sha256": {},
        "runtime": {"python": "3.14"},
        "execution_policy": "strict",
        "canonical_validation": {"status": "passed", **runner.canonical_validation_manifest([block])},
        "duration_seconds": 0.25,
        "blocks": [valid_block],
    }

    # Direct in-memory block validation rejects NaN, Infinity, -Infinity, and negative durations
    assert runner._valid_cached_block({**valid_block, "duration_seconds": 0}, block)
    assert runner._valid_cached_block({**valid_block, "duration_seconds": 0.0}, block)
    for bad_duration in (float("nan"), float("inf"), float("-inf"), -1.0, True, "0.05", None):
        assert not runner._valid_cached_block({**valid_block, "duration_seconds": bad_duration}, block)

    # RFC-8259 loader rejects NaN, Infinity, and -Infinity anywhere in cached JSON
    output_path = tmp_path / "1.1.json"
    for constant in ("NaN", "Infinity", "-Infinity"):
        output_path.write_text(f'{{"duration_seconds": {constant}, "blocks": []}}\n', encoding="utf-8")
        assert runner._load_cached_lesson_json(output_path) is None
        raw_block = json.dumps({**base_payload, "blocks": [{**valid_block, "duration_seconds": 0.0}]}).replace(
            '"duration_seconds": 0.0', f'"duration_seconds": {constant}'
        )
        output_path.write_text(raw_block, encoding="utf-8")
        assert runner._load_cached_lesson_json(output_path) is None
        assert runner._cached_lesson_result(output_path, "1.1", [block], [block], "src-sha", {}, context) is None

    # Valid finite top-level duration hits cache; negative or non-numeric top-level durations miss
    output_path.write_text(json.dumps(base_payload), encoding="utf-8")
    assert runner._cached_lesson_result(output_path, "1.1", [block], [block], "src-sha", {}, context) is not None
    for bad_top in (-0.5, True, "0.25", None):
        output_path.write_text(json.dumps({**base_payload, "duration_seconds": bad_top}), encoding="utf-8")
        assert runner._cached_lesson_result(output_path, "1.1", [block], [block], "src-sha", {}, context) is None


def test_lab_cache_rejects_non_rfc8259_json_and_non_dict_execution_fields(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    evidence_path = tmp_path / "labs.json"
    for constant in ("NaN", "Infinity", "-Infinity"):
        evidence_path.write_text(
            f'{{"labs": [{{"notebook": "a.ipynb", "execution_and_export_seconds": {constant}}}], "failed": []}}\n',
            encoding="utf-8",
        )
        assert build_labs._load_existing_lab_report(evidence_path) is None

    build_root = tmp_path / ".build"
    (build_root / "canonical-notebooks").mkdir(parents=True)
    (build_root / "notebooks").mkdir(parents=True)
    (build_root / "canonical-notebooks" / "a.ipynb").write_text("{}\n", encoding="utf-8")
    (build_root / "notebooks" / "a.ipynb").write_text("{}\n", encoding="utf-8")
    monkeypatch.setattr(build_labs, "BUILD", build_root)
    monkeypatch.setattr(build_labs, "SITE", tmp_path)

    base_entry = {
        "notebook": "a.ipynb",
        "source_sha256": "src-a",
        "fixtures_sha256": "fix",
        "runtime": {"python": "3.14"},
        "dependencies_sha256": {},
        "policy": "strict",
        "published": False,
        "artifacts_sha256": {},
        "canonical_execution": {
            "status": "passed",
            "sha256": build_labs.digest(build_root / "canonical-notebooks" / "a.ipynb"),
            "assertions": 0,
            "assertions_executed": 0,
        },
        "publication_execution": {
            "status": "passed",
            "sha256": build_labs.digest(build_root / "notebooks" / "a.ipynb"),
            "assertions": 0,
            "assertions_executed": 0,
        },
    }
    snapshot = {
        "selected_sources": {"a.ipynb": "src-a"},
        "fixtures": "fix",
        "runtime": {"python": "3.14"},
        "dependencies": {"a.ipynb": {}},
        "provenance": {"policy": "strict"},
        "published_notebooks": set(),
    }

    for field in ("canonical_execution", "publication_execution"):
        for corrupt_value in (None, "bad", 123, []):
            corrupt_entry = {**base_entry, field: corrupt_value}
            assert build_labs._executed_lab_errors(corrupt_entry, "a.ipynb", should_publish=False)
            assert build_labs._executed_lab_errors(corrupt_entry, "a.ipynb", should_publish=True)
            report = {"policy": "strict", "labs": [corrupt_entry], "failed": []}
            cached, to_build = build_labs._partition_cached_labs(report, ["a.ipynb"], snapshot, force=False)
            assert (cached, to_build) == ({}, ["a.ipynb"])

    # Boolean assertion counts must not match integer 0
    bool_pub = {
        **base_entry,
        "publication_execution": {
            **base_entry["publication_execution"],
            "assertions": False,
            "assertions_executed": False,
        },
    }
    assert build_labs._executed_lab_errors(bool_pub, "a.ipynb", should_publish=False)

    # Direct _lab_artifact_errors call tolerates non-dict publication_execution without AttributeError
    assert build_labs._lab_artifact_errors(base_entry, "a.ipynb", None)  # type: ignore[arg-type]

    # Defense-in-depth: _partition_cached_labs treats unexpected AttributeError as a cache miss
    def raise_attr(*_args: object, **_kwargs: object) -> list[str]:
        raise AttributeError("synthetic corrupt nested object")

    monkeypatch.setattr(build_labs, "_lab_entry_errors", raise_attr)
    cached, to_build = build_labs._partition_cached_labs(
        {"policy": "strict", "labs": [base_entry], "failed": []},
        ["a.ipynb"],
        snapshot,
        force=False,
    )
    assert (cached, to_build) == ({}, ["a.ipynb"])


def test_preserved_lab_entries_recovers_from_malformed_list_elements(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    evidence_path = tmp_path / "labs.json"
    all_sources = {"a.ipynb": "sha-a", "b.ipynb": "sha-b"}
    monkeypatch.setattr(build_labs, "lab_report_errors", lambda *_args, **_kwargs: [])

    corrupt_payloads: list[object] = [
        {"labs": ["not-a-dict"], "failed": []},
        {"labs": [{"notebook": 123}], "failed": []},
        {"labs": [{"missing_notebook": "a.ipynb"}], "failed": []},
        {"labs": [], "failed": [123]},
    ]
    for payload in corrupt_payloads:
        evidence_path.write_text(json.dumps(payload), encoding="utf-8")
        assert build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources) == []

    # Non-RFC-8259 labs.json also recovers cleanly on focused rebuild
    evidence_path.write_text('{"labs": [{"notebook": "b.ipynb", "duration": NaN}], "failed": []}\n', encoding="utf-8")
    assert build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources) == []

    # Empty {} report and tampered unselected entries STILL reject focused preservation
    evidence_path.write_text("{}", encoding="utf-8")
    with pytest.raises(ValueError, match="Cannot preserve unrelated lab evidence"):
        build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources)

    evidence_path.write_text(json.dumps({"labs": [{"notebook": "b.ipynb"}], "failed": []}), encoding="utf-8")
    monkeypatch.setattr(
        build_labs,
        "lab_report_errors",
        lambda *_args, **_kwargs: ["b.ipynb: tampered artifact"],
    )
    with pytest.raises(ValueError, match="Cannot preserve unrelated lab evidence"):
        build_labs.preserved_lab_entries(evidence_path, ["a.ipynb"], all_sources)
