"""The notebook index lists every example notebook once, and the README follows it."""

from pathlib import Path
import re
import tomllib

NOTEBOOKS = Path(__file__).resolve().parents[1] / "examples" / "notebooks"

# A row of the README's notebook tables: `| [`<path>`](<path>.ipynb) | ...`.
README_ROW = re.compile(r"^\| \[`[^`]+`\]\(([^)]+)\.ipynb\) \|")


def _levels() -> list[dict]:
    return tomllib.loads((NOTEBOOKS / "index.toml").read_text(encoding="utf-8"))["level"]


def test_index_lists_every_notebook_once() -> None:
    listed = [name for level in _levels() for group in level["group"] for name in group["notebooks"]]
    present = {
        path.relative_to(NOTEBOOKS).with_suffix("").as_posix()
        for path in NOTEBOOKS.rglob("*.ipynb")
        if ".ipynb_checkpoints" not in path.parts
    }
    assert len(listed) == len(set(listed))
    assert set(listed) == present


def test_econometrics_folders_match_roles() -> None:
    """Jupyter's file browser and the notebook index should group the same lessons together."""
    econ = next(level for level in _levels() if level["title"] == "Econometrics")
    for group in econ["group"]:
        folder = NOTEBOOKS / "08_econometrics" / group["title"].lower().replace(" ", "_")
        assert {NOTEBOOKS / f"{name}.ipynb" for name in group["notebooks"]} == set(folder.glob("*.ipynb"))


def test_readme_lists_the_index_in_order() -> None:
    """The README's ``## Notebooks`` section has the index's levels, groups and notebooks in its order.

    A level is a ``###`` heading, a group a ``####`` heading and a notebook a
    table row linking it. Notebook links elsewhere in the README are not read.
    """
    indexed = [
        entry
        for level in _levels()
        for entry in [
            ("level", level["title"]),
            *(
                item
                for group in level["group"]
                for item in [("group", group["title"]), *(("notebook", name) for name in group["notebooks"])]
            ),
        ]
    ]

    readme = (NOTEBOOKS / "README.md").read_text(encoding="utf-8")
    section = readme.split("\n## Notebooks\n", 1)[1].split("\n## ", 1)[0]
    listed = []
    for line in section.splitlines():
        if line.startswith("#### "):
            listed.append(("group", line.removeprefix("#### ").strip()))
        elif line.startswith("### "):
            listed.append(("level", line.removeprefix("### ").strip()))
        elif row := README_ROW.match(line):
            listed.append(("notebook", row[1]))

    assert listed == indexed
