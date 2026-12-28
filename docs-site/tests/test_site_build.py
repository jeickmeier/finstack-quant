"""Publication entry point, rendered links, references and build fingerprints."""

import json
from pathlib import Path
import tomllib
from types import SimpleNamespace

import build_references
from check_links import check as check_links
import common
import pytest


def test_publication_entrypoint_rebuilds_current_python_extension() -> None:
    """A publication build cannot reuse a native extension from an older checkout."""
    commands = tomllib.loads((common.REPO / "mise-tasks.toml").read_text(encoding="utf-8"))["docs-site-build"]["run"]
    assert "--release" in commands
    assert commands.index("mise run python-build") < commands.index("docs-site/gen/build_site.py")


def test_rendered_links_catch_missing_guides_and_fragments(tmp_path: Path) -> None:
    (tmp_path / "index.html").write_text('<a href="/guide/">Guide</a><a href="/docs/#missing">Docs</a>')
    (tmp_path / "docs").mkdir()
    (tmp_path / "docs/index.html").write_text('<h1 id="ready">Ready</h1>')
    errors = check_links(tmp_path)
    assert any("missing destination /guide/" in item for item in errors)
    assert any("missing fragment /docs/#missing" in item for item in errors)


def test_rendered_links_accept_literal_and_decoded_fragments(tmp_path: Path) -> None:
    (tmp_path / "index.html").write_text(
        '<h2 id="Rates-%E2%80%94">Rates</h2><a href="#Rates-%E2%80%94">Link</a>'
        '<h2 id="Credit—">Credit</h2><a href="#Credit%E2%80%94">Link</a>'
    )
    assert check_links(tmp_path) == []


def test_bibliography_keeps_heading_and_explicit_anchors(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "docs").mkdir()
    (tmp_path / "docs/REFERENCES.md").write_text('### Sharpe 1966\n\nReference.\n<a id="explicit"></a>\n')
    monkeypatch.setattr(build_references, "REPO", tmp_path)
    monkeypatch.setattr(build_references, "SITE", tmp_path)
    assert build_references.main() == 0
    rendered = (tmp_path / "public/references.html").read_text()
    assert 'id="sharpe-1966"' in rendered
    assert 'id="explicit"' in rendered


def test_runtime_identity_changes_when_uv_lock_changes(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    package = tmp_path / "finstack-quant-py" / "finstack_quant"
    package.mkdir(parents=True)
    extension = tmp_path / "finstack_quant.so"
    extension.write_bytes(b"extension")
    lock = tmp_path / "uv.lock"
    lock.write_text("version = 1\n")
    monkeypatch.setattr(common, "REPO", tmp_path)
    monkeypatch.setattr(
        common.importlib, "import_module", lambda _: SimpleNamespace(__file__=str(extension), __version__="test")
    )
    before = common.runtime_identity()
    lock.write_text("version = 2\n")
    assert common.runtime_identity() != before


def test_write_json_cleans_up_after_a_failed_replace(tmp_path: Path) -> None:
    target = tmp_path / "existing_dir"
    target.mkdir()
    with pytest.raises(IsADirectoryError):
        common.write_json(target, {"ok": True})
    assert not list(tmp_path.glob(".*.tmp"))
    common.write_json(tmp_path / "value.json", {"ok": True})
    assert json.loads((tmp_path / "value.json").read_text()) == {"ok": True}
