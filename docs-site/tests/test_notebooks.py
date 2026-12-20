"""Notebook execution, caching and page rendering."""

import json
from pathlib import Path
import shutil

import build_notebooks
import common
import nbformat
import notebook_page
import pytest


def notebook(*cells: nbformat.NotebookNode, title: str = "# Price a bond") -> nbformat.NotebookNode:
    return nbformat.v4.new_notebook(cells=[nbformat.v4.new_markdown_cell(title, id="title"), *cells])


def code(source: str, identifier: str, **metadata: object) -> nbformat.NotebookNode:
    return nbformat.v4.new_code_cell(source, id=identifier, metadata=metadata)


@pytest.fixture
def site(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """Point the builder at two small notebooks and an empty site."""
    tree = tmp_path / "notebooks"
    (tree / "level").mkdir(parents=True)
    shutil.copy2(build_notebooks.RUNNER, tree)
    (tree / "index.toml").write_text(
        '[[level]]\ntitle = "Level"\nsummary = "Two."\n'
        '[[level.group]]\ntitle = "Group"\nnotebooks = ["level/first", "level/second"]\n'
    )
    nbformat.write(notebook(code("print(6 * 7)", "answer")), tree / "level/first.ipynb")
    nbformat.write(notebook(code("print(6 * 9)", "other"), title="# Second"), tree / "level/second.ipynb")
    build = tmp_path / "site/.build"
    for name, value in {
        "NOTEBOOKS": tree,
        "INDEX": tree / "index.toml",
        "RUNNER": tree / "run_all_notebooks.py",
        "SITE": tmp_path / "site",
        "EXECUTED": build / "notebooks",
        "RESULTS": build / "notebook-results.json",
        "SITE_INDEX": build / "notebook-index.json",
        "PAGES": tmp_path / "site/content/notebooks",
        "ASSETS": tmp_path / "site/public/notebook-assets",
    }.items():
        monkeypatch.setattr(build_notebooks, name, value)
    monkeypatch.setattr(common, "NOTEBOOKS", tree)
    (tmp_path / "site").mkdir()
    return tmp_path


def build(monkeypatch: pytest.MonkeyPatch, *arguments: str) -> int:
    monkeypatch.setattr("sys.argv", ["build_notebooks.py", "--jobs", "2", *arguments])
    return build_notebooks.main()


@pytest.mark.timeout(60)
def test_build_publishes_results_and_reruns_only_what_changed(
    site: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    assert build(monkeypatch) == 0
    outputs = json.loads((site / "site/public/notebook-assets/level/first/outputs.json").read_text())
    assert outputs == {"answer": [{"type": "text", "text": "42\n"}]}
    index = json.loads((site / "site/.build/notebook-index.json").read_text())
    assert index[0]["groups"][0]["notebooks"][0] == {"slug": "level/first", "title": "Price a bond"}

    source = site / "notebooks/level/second.ipynb"
    nbformat.write(notebook(code("raise ValueError('broken')", "other"), title="# Second"), source)
    capsys.readouterr()
    assert build(monkeypatch) == 1
    captured = capsys.readouterr()
    assert "1 current, 1 to run" in captured.out
    assert "broken" in captured.err


def test_saved_outputs_are_refused(site: Path) -> None:
    path = site / "notebooks/level/first.ipynb"
    saved = nbformat.read(path, as_version=4)
    saved.cells[1].outputs = [nbformat.v4.new_output("stream", text="42\n")]
    nbformat.write(saved, path)
    with pytest.raises(ValueError, match="clear outputs"):
        build_notebooks.read_source("level/first.ipynb")


def test_page_keeps_maths_and_code_and_escapes_prose(tmp_path: Path) -> None:
    body = "Rate $r_{t}$ and `{x}` with {braces} in level/next.ipynb: `level/next.ipynb`.\n\n$$a=b$$"
    page = notebook(
        nbformat.v4.new_markdown_cell(body, id="body"),
        code("# Setup: one curve.\nx = 1", "setup-curve", tags=["setup"]),
        title='# Price a bond\n\n**Desk question:** "What is it worth?"\n\nIntro.',
    )
    titles = {"level/this.ipynb": "Price a bond", "level/next.ipynb": "Next step"}
    mdx = notebook_page.render_page(page, "level/this.ipynb", titles, tmp_path)
    assert 'description: "What is it worth?"' in mdx
    assert "Desk question" not in mdx
    assert "Rate $r_{t}$ and `{x}` with \\{braces\\}" in mdx
    assert "[Next step](/notebooks/level/next)" in mdx
    assert "$$\na=b\n$$" in mdx
    assert '<NotebookSetup title={"Setup: one curve"}>' in mdx


def test_page_refuses_a_missing_title_and_an_unpublished_link(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="level-one heading"):
        notebook_page.title(notebook(title="## Not a title"), "a.ipynb")
    linked = notebook(nbformat.v4.new_markdown_cell("[gone](gone.ipynb)", id="link"))
    with pytest.raises(ValueError, match="unpublished notebook"):
        notebook_page.render_page(linked, "a.ipynb", {"a.ipynb": "A"}, tmp_path)
