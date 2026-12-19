"""Tests for the schema-generation driver's inventory and binary plumbing."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "codegen" / "check_schema_generation.py"
_SPEC = importlib.util.spec_from_file_location("check_schema_generation", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)

_SCHEMA = Path("finstack-quant/example/schemas/example/1/example.schema.json")
_INDEX = Path("finstack-quant/example/schemas/index.json")
_FIXTURE = Path("finstack-quant/valuations/tests/instruments/json_examples/rates/swap.json")


def _write(root: Path, *paths: Path) -> None:
    for path in paths:
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text("{}", encoding="utf-8")


def test_ownership_accepts_a_tree_that_matches_the_registries(tmp_path: Path) -> None:
    """Listed artifacts that all exist, and nothing else owned, pass."""
    _write(tmp_path, _SCHEMA, _INDEX, _FIXTURE)
    assert _MODULE.ownership_mismatch({_SCHEMA, _INDEX, _FIXTURE}, tmp_path) is None


def test_ownership_reports_an_orphaned_instrument_fixture(tmp_path: Path) -> None:
    """A fixture no registry lists is stale, as the generator's `--check` reports."""
    orphan = _FIXTURE.with_name("retired.json")
    _write(tmp_path, _SCHEMA, _INDEX, _FIXTURE, orphan)
    mismatch = _MODULE.ownership_mismatch({_SCHEMA, _INDEX, _FIXTURE}, tmp_path)
    assert mismatch is not None
    assert "missing=none" in mismatch
    assert str(orphan) in mismatch


def test_ownership_reports_an_orphaned_schema(tmp_path: Path) -> None:
    """A `*.schema.json` no registry lists is stale."""
    orphan = _SCHEMA.with_name("retired.schema.json")
    _write(tmp_path, _SCHEMA, _INDEX, orphan)
    mismatch = _MODULE.ownership_mismatch({_SCHEMA, _INDEX}, tmp_path)
    assert mismatch is not None
    assert str(orphan) in mismatch


def test_ownership_reports_a_missing_artifact(tmp_path: Path) -> None:
    """A listed artifact absent from the tree is missing."""
    _write(tmp_path, _SCHEMA)
    mismatch = _MODULE.ownership_mismatch({_SCHEMA, _INDEX}, tmp_path)
    assert mismatch is not None
    assert f"missing=[{_INDEX!r}]" in mismatch


def test_ownership_ignores_unowned_json(tmp_path: Path) -> None:
    """JSON outside the owned roots, such as golden data, is not the generators' business."""
    _write(tmp_path, _SCHEMA, Path("finstack-quant/valuations/tests/golden/case.json"))
    assert _MODULE.ownership_mismatch({_SCHEMA}, tmp_path) is None


def test_command_executes_the_binary_from_the_bin_dir(tmp_path: Path) -> None:
    """Generators run directly from the bin dir, never through `cargo run`."""
    generator = _MODULE.GENERATORS[0]
    (tmp_path / generator.binary).write_text("", encoding="utf-8")
    assert _MODULE.command(generator, tmp_path, "--list") == [str(tmp_path / generator.binary), "--list"]


def test_command_names_the_build_task_when_a_binary_is_missing(tmp_path: Path) -> None:
    """A missing binary fails with the task that builds it."""
    with pytest.raises(FileNotFoundError, match="gen-check"):
        _MODULE.command(_MODULE.GENERATORS[0], tmp_path, "--list")


def test_generator_table_names_each_binary_once() -> None:
    """Two rows for one binary would generate a registry twice."""
    binaries = [generator.binary for generator in _MODULE.GENERATORS]
    assert len(binaries) == len(set(binaries))


def test_default_bin_dir_uses_cargo_target_dir_env_without_metadata(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`CARGO_TARGET_DIR` resolves directly without invoking `cargo metadata`."""
    monkeypatch.setenv("CARGO_TARGET_DIR", str(tmp_path / "shared-target"))
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)

    def _fail(*_args: object, **_kwargs: object) -> object:
        raise AssertionError("cargo metadata should not run when CARGO_TARGET_DIR is set")

    monkeypatch.setattr(_MODULE.subprocess, "run", _fail)
    assert _MODULE.default_bin_dir(tmp_path) == tmp_path / "shared-target" / "debug"

    monkeypatch.setenv("CARGO_TARGET_DIR", "rel-target")
    assert _MODULE.default_bin_dir(tmp_path) == tmp_path / "rel-target" / "debug"


def test_default_bin_dir_uses_workspace_target_without_config_override(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """When no Cargo config sets `build.target-dir`, skip `cargo metadata`."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))

    def _fail(*_args: object, **_kwargs: object) -> object:
        raise AssertionError("cargo metadata should not run when no Cargo config overrides target-dir")

    monkeypatch.setattr(_MODULE.subprocess, "run", _fail)
    assert _MODULE.default_bin_dir(tmp_path) == tmp_path / "target" / "debug"


def test_default_bin_dir_falls_back_to_cargo_metadata_when_config_sets_target_dir(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A `.cargo/config.toml` `build.target-dir` delegates to `cargo metadata`."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))
    shared_target = tmp_path / "worktree-target"
    cargo_dir = tmp_path / ".cargo"
    cargo_dir.mkdir()
    (cargo_dir / "config.toml").write_text(
        f'[build]\ntarget-dir = "{shared_target.as_posix()}"\n',
        encoding="utf-8",
    )

    class _Done:
        stdout = f'{{"target_directory": "{shared_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(tmp_path) == shared_target / "debug"
    assert called


def test_default_bin_dir_falls_back_to_cargo_metadata_when_config_uses_include(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A Cargo config with ``include`` delegates to ``cargo metadata``."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))
    included_target = tmp_path / "included-target"
    cargo_dir = tmp_path / ".cargo"
    cargo_dir.mkdir()
    (cargo_dir / "shared.toml").write_text(
        f'[build]\ntarget-dir = "{included_target.as_posix()}"\n',
        encoding="utf-8",
    )
    (cargo_dir / "config.toml").write_text('include = ["shared.toml"]\n', encoding="utf-8")

    class _Done:
        stdout = f'{{"target_directory": "{included_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(tmp_path) == included_target / "debug"
    assert called


def test_default_bin_dir_falls_back_to_cargo_metadata_on_non_utf8_config(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Non-UTF-8 bytes in `.cargo/config.toml` fall back cleanly to ``cargo metadata``."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))
    fallback_target = tmp_path / "fallback-target"
    cargo_dir = tmp_path / ".cargo"
    cargo_dir.mkdir()
    (cargo_dir / "config.toml").write_bytes(b"\xff\xfe[build]\n")

    class _Done:
        stdout = f'{{"target_directory": "{fallback_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(tmp_path) == fallback_target / "debug"
    assert called


def test_default_bin_dir_resolves_relative_root_for_ancestor_config(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A relative ``root`` resolves before walking ancestor `.cargo/config.toml` files."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))
    parent_target = tmp_path / "parent-target"
    cargo_dir = tmp_path / ".cargo"
    cargo_dir.mkdir()
    (cargo_dir / "config.toml").write_text(
        f'[build]\ntarget-dir = "{parent_target.as_posix()}"\n',
        encoding="utf-8",
    )
    child = tmp_path / "child"
    child.mkdir()
    monkeypatch.chdir(child)

    class _Done:
        stdout = f'{{"target_directory": "{parent_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(Path(".")) == parent_target / "debug"
    assert called


@pytest.mark.parametrize(
    ("cargo_home_env", "config_rel"),
    [
        ("rel_cargo_home", Path("project/rel_cargo_home/config.toml")),
        ("../shared_ch", Path("shared_ch/config.toml")),
    ],
)
def test_default_bin_dir_resolves_relative_cargo_home_against_root(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    cargo_home_env: str,
    config_rel: Path,
) -> None:
    """Relative ``CARGO_HOME`` resolves against ``root`` even when ``Path.cwd() != root``."""
    project = tmp_path / "project"
    caller = tmp_path / "caller"
    project.mkdir()
    caller.mkdir()
    config_file = tmp_path / config_rel
    config_file.parent.mkdir(parents=True, exist_ok=True)
    custom_target = project / "custom-from-rel-home"
    config_file.write_text(
        f'[build]\ntarget-dir = "{custom_target.as_posix()}"\n',
        encoding="utf-8",
    )

    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", cargo_home_env)
    monkeypatch.chdir(caller)

    class _Done:
        stdout = f'{{"target_directory": "{custom_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(project) == custom_target / "debug"
    assert called


def test_default_bin_dir_resolves_relative_and_empty_home_when_cargo_home_unset(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Relative or empty ``HOME`` with unset ``CARGO_HOME`` delegates cleanly to ``cargo metadata``."""
    project = tmp_path / "project"
    caller = tmp_path / "caller"
    project.mkdir()
    caller.mkdir()
    rel_home_cargo = project / "rel_home" / ".cargo"
    rel_home_cargo.mkdir(parents=True)
    custom_target = project / "custom-from-rel-home"
    (rel_home_cargo / "config.toml").write_text(
        f'[build]\ntarget-dir = "{custom_target.as_posix()}"\n',
        encoding="utf-8",
    )

    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_HOME", raising=False)
    monkeypatch.chdir(caller)

    class _Done:
        stdout = f'{{"target_directory": "{custom_target.as_posix()}"}}'

    calls = 0

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal calls
        calls += 1
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)

    monkeypatch.setenv("HOME", "rel_home")
    assert _MODULE.default_bin_dir(project) == custom_target / "debug"
    assert calls == 1

    monkeypatch.setenv("HOME", "")
    assert _MODULE.default_bin_dir(project) == custom_target / "debug"
    assert calls == 2


@pytest.mark.parametrize(
    ("setup_kind", "env_overrides"),
    [
        ("dir_config", {}),
        ("nondict_build", {}),
        ("empty_include_str", {}),
        ("none", {"CARGO_TARGET_DIR": ""}),
        ("none", {"CARGO_BUILD_TARGET_DIR": ""}),
    ],
)
def test_default_bin_dir_delegates_invalid_cargo_configs_and_empty_target_env(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    setup_kind: str,
    env_overrides: dict[str, str],
) -> None:
    """Invalid Cargo configs and empty target-dir env vars fall back to ``cargo metadata``."""
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("CARGO_BUILD_TARGET_DIR", raising=False)
    monkeypatch.setenv("CARGO_HOME", str(tmp_path / "empty-cargo-home"))
    for key, value in env_overrides.items():
        monkeypatch.setenv(key, value)

    cargo_dir = tmp_path / ".cargo"
    if setup_kind == "dir_config":
        (cargo_dir / "config.toml").mkdir(parents=True)
    elif setup_kind == "nondict_build":
        cargo_dir.mkdir()
        (cargo_dir / "config.toml").write_text('build = "not-a-table"\n', encoding="utf-8")
    elif setup_kind == "empty_include_str":
        cargo_dir.mkdir()
        (cargo_dir / "config.toml").write_text('include = ""\n', encoding="utf-8")

    fallback_target = tmp_path / "fallback-target"

    class _Done:
        stdout = f'{{"target_directory": "{fallback_target.as_posix()}"}}'

    called = False

    def _fake_run(*_args: object, **_kwargs: object) -> _Done:
        nonlocal called
        called = True
        return _Done()

    monkeypatch.setattr(_MODULE.subprocess, "run", _fake_run)
    assert _MODULE.default_bin_dir(tmp_path) == fallback_target / "debug"
    assert called
