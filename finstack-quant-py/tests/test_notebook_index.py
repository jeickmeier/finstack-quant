"""The notebook index lists every example notebook once."""

from pathlib import Path
import tomllib

NOTEBOOKS = Path(__file__).resolve().parents[1] / "examples" / "notebooks"


def test_index_lists_every_notebook_once() -> None:
    levels = tomllib.loads((NOTEBOOKS / "index.toml").read_text(encoding="utf-8"))["level"]
    listed = [name for level in levels for group in level["group"] for name in group["notebooks"]]
    present = {
        path.relative_to(NOTEBOOKS).with_suffix("").as_posix()
        for path in NOTEBOOKS.rglob("*.ipynb")
        if ".ipynb_checkpoints" not in path.parts
    }
    assert len(listed) == len(set(listed))
    assert set(listed) == present
