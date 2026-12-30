"""Keep the Jupyter guide aligned with the installed Econ API and its worked examples."""

import ast
import inspect
import json
from pathlib import Path
import re

from finstack_quant import econ

_ROOT = Path(__file__).resolve().parents[1] / "examples/notebooks"
_GUIDE = _ROOT / "08_econometrics/README.md"


def _calls(path: Path) -> set[str]:
    """Collect direct calls from Python cells, excluding prose, comments and saved results."""
    notebook = json.loads(path.read_bytes())
    calls = set()
    for cell in notebook["cells"]:
        if cell["cell_type"] != "code":
            continue
        for node in ast.walk(ast.parse("".join(cell["source"]))):
            if (
                isinstance(node, ast.Call)
                and isinstance(node.func, ast.Attribute)
                and ast.unparse(node.func.value) in {"econ", "econ.schema"}
            ):
                calls.add(ast.unparse(node.func).removeprefix("econ."))
    return calls


def test_econ_notebook_coverage() -> None:
    """Every public function needs a linked example that directly calls it."""
    expected = {name for name in econ.__all__ if inspect.isroutine(getattr(econ, name))}
    expected.update(f"schema.{name}" for name in econ.schema.__all__)
    covered = set()
    for line in _GUIDE.read_text(encoding="utf-8").splitlines():
        link = re.match(r"\| \[.+?\]\((.+?\.ipynb)\)", line)
        if not link:
            continue
        path = (_GUIDE.parent / link[1]).resolve()
        assert path.is_relative_to(_ROOT), link[1]
        assert path.is_file(), link[1]
        listed = set(re.findall(r"`([\w.]+)`", line))
        calls = _calls(path)
        assert calls == listed, f"Refresh {_GUIDE.name} for {path.name}: {calls ^ listed}"
        covered.update(calls)
    assert covered == expected
