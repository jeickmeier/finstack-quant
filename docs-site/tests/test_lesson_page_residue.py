"""A lesson page shows nothing that only a removed assertion used.

The generator publishes tagged notebook cells without their ``assert`` statements. Whatever
only an assertion used is then left on the page with no reader: an empty branch (``pass``), an
import, a computed name. Fix the notebook cell, not the page: print the name beside the number
it is compared with, write a one-use value inside its assertion, or turn an assert-only branch
into one conditional assertion.
"""

from __future__ import annotations

import ast
from collections.abc import Sequence
import re

from common import CONTENT, curriculum
from publication_source import without_assertions
import pytest
from run_lesson_snippets import extract_blocks

NOTEBOOK_BLOCK = re.compile(r'notebook-block notebook="([^"]+)" cell="([^"]+)"')


def _reads(tree: ast.AST) -> set[str]:
    return {node.id for node in ast.walk(tree) if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Load)}


def _imports(tree: ast.AST) -> dict[str, int]:
    found: dict[str, int] = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.Import | ast.ImportFrom):
            for alias in node.names:
                found.setdefault((alias.asname or alias.name).split(".")[0], node.lineno)
    return found


def _bindings(tree: ast.AST) -> dict[str, int]:
    """Names a block assigns or defines, without function arguments."""
    found: dict[str, int] = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
            found.setdefault(node.id, node.lineno)
        elif isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef):
            found.setdefault(node.name, node.lineno)
    return found


def leftovers(blocks: Sequence[tuple[str, str]]) -> list[str]:
    """Describe what the published blocks of one notebook leave with no reader.

    ``blocks`` holds ``(block id, published source)`` pairs in page order. A notebook runs
    alone, so a name counts as read only when one of these blocks reads it. Names that start
    with an underscore are exempt.
    """
    trees = [(identifier, ast.parse(source)) for identifier, source in blocks]
    read = set().union(*(_reads(tree) for _, tree in trees)) if trees else set()
    found = []
    for identifier, tree in trees:
        found.extend(
            f"{identifier}:{node.lineno}: `pass` where a branch held only assertions"
            for node in ast.walk(tree)
            if isinstance(node, ast.Pass)
        )
        found.extend(
            f"{identifier}:{line}: import `{name}` that no block reads"
            for name, line in sorted(_imports(tree).items())
            if name not in read
        )
        found.extend(
            f"{identifier}:{line}: name `{name}` that no block reads"
            for name, line in sorted(_bindings(tree).items())
            if name not in read and not name.startswith("_")
        )
    return found


def page_leftovers(text: str, lesson_id: str) -> list[str]:
    """Return the leftovers of one lesson page, block by block and notebook by notebook."""
    notebook_of = {cell: notebook for notebook, cell in NOTEBOOK_BLOCK.findall(text)}
    by_notebook: dict[str, list[tuple[str, str]]] = {}
    for block in extract_blocks(text, f"lesson:{lesson_id}"):
        by_notebook.setdefault(notebook_of.get(block.id, ""), []).append((block.id, block.code))
    return [line for blocks in by_notebook.values() for line in leftovers(blocks)]


@pytest.mark.parametrize("record", curriculum(), ids=lambda record: record["id"])
def test_a_lesson_page_shows_no_leftover_of_a_removed_assertion(record: dict) -> None:
    """Every executable block of the page is free of dead branches, imports and names."""
    text = (CONTENT / record["path"]).read_text(encoding="utf-8")
    found = page_leftovers(text, record["id"])
    assert not found, f"lesson {record['id']} shows code nothing uses:\n" + "\n".join(found)


def _published(*cells: str) -> list[tuple[str, str]]:
    return [(f"cell-{index}", without_assertions(source)) for index, source in enumerate(cells, start=1)]


def test_an_assert_only_branch_leaves_a_pass() -> None:
    """Both arms of a branch that only asserts are published as `pass`."""
    branch = "print(moved)\nif fixed:\n    assert moved < 1e-6\nelse:\n    assert moved > 1e-4\n"
    one_assert = "print(moved)\nassert moved < 1e-6 if fixed else moved > 1e-4\n"

    assert leftovers(_published(branch)) == [
        "cell-1:3: `pass` where a branch held only assertions",
        "cell-1:5: `pass` where a branch held only assertions",
    ]
    assert not leftovers(_published(one_assert))


def test_an_import_only_an_assertion_used_is_a_leftover() -> None:
    """The import stays on the page after its only reader is removed."""
    source = "from statistics import NormalDist\n\npd_one_year = model.pd(1.0)\nprint(pd_one_year)\n"
    checked = source + "assert abs(pd_one_year - NormalDist().cdf(-dd)) < 1e-12\n"
    shown = checked + 'print("N(-DD):", NormalDist().cdf(-dd))\n'

    assert leftovers(_published(checked)) == ["cell-1:1: import `NormalDist` that no block reads"]
    assert not leftovers(_published(source.replace("from statistics import NormalDist\n\n", "")))
    assert not leftovers(_published(shown))


def test_a_name_only_an_assertion_read_is_a_leftover() -> None:
    """A hand calculation whose only reader was an assertion is shown or written inside it."""
    checked = "by_hand = notional * rate / 4\nassert abs(coupon - by_hand) < 0.01\nprint(coupon)\n"
    shown = "by_hand = notional * rate / 4\nassert abs(coupon - by_hand) < 0.01\nprint(coupon, by_hand)\n"
    inline = "assert abs(coupon - notional * rate / 4) < 0.01\nprint(coupon)\n"

    assert leftovers(_published(checked)) == ["cell-1:1: name `by_hand` that no block reads"]
    assert not leftovers(_published(shown))
    assert not leftovers(_published(inline))


def test_a_later_block_of_the_notebook_counts_as_a_reader() -> None:
    """A name built in one block and used in the next is not a leftover; arguments never are."""
    build = "import math\n\n\ndef scale(value, factor):\n    return value * factor\n\n\nbase = scale(2.0, 3.0)\n"
    use = "print(math.sqrt(base))\n"

    assert not leftovers(_published(build, use))
    assert leftovers(_published(build)) == [
        "cell-1:1: import `math` that no block reads",
        "cell-1:8: name `base` that no block reads",
    ]


def test_an_underscore_name_is_exempt() -> None:
    """A discarded part of an unpacking is written with an underscore."""
    assert not leftovers(_published("_, kept = pair\nprint(kept)\n"))


def test_blocks_of_two_notebooks_do_not_read_each_other() -> None:
    """A page that draws on two notebooks is checked one notebook at a time."""
    page = "\n".join([
        '{/* notebook-block notebook="a.ipynb" cell="first" role="build" */}',
        "```python exec id=first role=build",
        "level = 3",
        "```",
        "{/* /notebook-block */}",
        '{/* notebook-block notebook="b.ipynb" cell="second" role="build" */}',
        "```python exec id=second role=build",
        "print(level)",
        "```",
        "{/* /notebook-block */}",
    ])

    assert page_leftovers(page, "0.0") == ["first:1: name `level` that no block reads"]
