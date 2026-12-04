"""Enforce how example notebook cells are written.

The notebooks are teaching material and their cells are copied into the
curriculum lessons, so a code cell is held to four rules, a markdown cell to
one and the notebook folders to one:

* **Idioms.** A cell does not use a long form the library has a short form
  for (``IDIOMS``). The helper package ``_shared`` is held to this rule too,
  one site per file: its loaders build typed objects, they do not parse or
  edit wire dicts.
* **Layout.** A paragraph, a run of lines with no blank line in it, holds at
  most ``MAX_PARAGRAPH_STATEMENTS`` of the cell's top-level statements. A loop
  or a function with its body is one statement; imports are not counted.
* **Loads.** A lesson cell builds what it teaches. It does not call a
  ``_shared`` helper for a finished object; helpers that return plain data
  (``PLAIN_DATA``) are not loads.
* **Reference cells.** A cell outside a lesson uses nothing from ``_shared``,
  plain data included, so it runs from the installed library alone. Two kinds
  of cell are not held to it: every cell of ``LOADS_ANYWHERE``, and a check
  cell, whose id ends in ``-parity`` or ``-check`` and which asserts that what
  a lesson builds equals what a helper returns.
* **Inputs.** A notebook's inputs are on the page. A file in a ``data`` folder
  beside the notebooks is a site.
* **Names in prose.** A call a markdown cell writes in backticks
  (``Performance.get_returns()``) names a function, method or class of the
  library or of ``_shared``, or a name the notebook's own code uses. Maths
  notation and names from other languages are listed in ``PROSE_NAMES``.

``notebook_style_sites.toml`` names every place that does not meet a rule
yet. The test fails for a site that is not listed and for a listed site that
has changed, so the list only shrinks: fix the cell and delete its entry.
"""

from __future__ import annotations

import ast
from collections import Counter
from collections.abc import Iterator, Mapping, Set
from functools import cache
import json
from pathlib import Path
import re
import tomllib
from typing import Any, Final

import pytest

PACKAGE_DIR: Final = Path(__file__).resolve().parents[1] / "finstack_quant"
NOTEBOOKS_DIR: Final = Path(__file__).resolve().parents[1] / "examples" / "notebooks"
SITES_FILE: Final = Path(__file__).with_name("notebook_style_sites.toml")
MAX_PARAGRAPH_STATEMENTS: Final = 8

LAYOUT: Final = "layout"
LOAD: Final = "load"
REFERENCE_LOAD: Final = "reference-load"
INPUT_FILE: Final = "input-file"
MARKDOWN_NAME: Final = "markdown-name"

# The one notebook outside every lesson that loads `_shared` in any cell: it reads the
# instrument factories for its 3,000 positions.
LOADS_ANYWHERE: Final = frozenset({"05_portfolio/multi_asset_portfolio_at_scale.ipynb"})

# The id of a cell that checks a lesson's build against a helper ends in one of these.
CHECK_CELL_SUFFIXES: Final = ("-parity", "-check")

# A call written in backticks in prose: `name(` or `Owner.name(`.
CALL_IN_PROSE: Final = re.compile(r"`([A-Za-z_][\w.]*)\(")

# Calls prose may name that neither the library nor a notebook's code defines:
# maths notation, the statement expression language and the standard library.
PROSE_NAMES: Final = frozenset({
    "DF_OIS",
    "P",
    "ceil",
    "coalesce",
    "ln",
    "loads",
    "prod",
    "sum",
    "timedelta",
})

# Long forms that are never right in a notebook, with the short form to use.
IDIOMS: Final[dict[str, tuple[re.Pattern[str], str]]] = {
    "json-round-trip": (
        re.compile(r"from_json\(\s*json\.dumps\("),
        "build the object with its typed constructor or builder",
    ),
    "first-of-list": (
        re.compile(r"\.to_list\(\)\[0\]"),
        "look the value up by its label, or take the row from `to_pandas()`",
    ),
    "quote-bump": (
        re.compile(r"""\[["'](?:spread_bp|rate)["']\]\s*\+="""),
        "bump the quotes with `CalibrationEnvelope.bump_quotes_bp`",
    ),
    "override-write": (
        re.compile(r"""instrument_pricing_overrides["']\]\s*=(?!=)"""),
        "pass the override through `price_instrument(..., extras=...)`",
    ),
    "knot-exp": (
        re.compile(r"\(\s*\d+(?:\.\d+)?\s*,\s*math\.exp\(-"),
        "build the curve with `DiscountCurve.from_zero_rates`",
    ),
    "exec": (
        re.compile(r"(?<![\w.])exec\("),
        "call the library, or load what an earlier lesson built",
    ),
}

# `_shared` functions that hand back plain data or only print. Every other
# `_shared` function called from a lesson cell is a load.
PLAIN_DATA: Final = frozenset({
    "banner",
    "borrower_data",
    "expected_metrics",
    "history_events",
    "history_quotes",
    "instrument_description",
    "liquidity_panel",
    "ohlc_observations",
    "performance_history",
    "position_factor_panel",
    "print_metrics",
    "random_walk_panel",
    "risk_panel",
    "series",
})

Site = tuple[str, str, str]
"""Notebook path below the notebook root, cell id, rule."""

# The cell id of a site in a `_shared` helper module, which has no cells.
HELPER_MODULE: Final = "module"

# The cell id of a data file's site; its path stands where a notebook's would.
DATA_FILE: Final = "file"


def idiom_counts(source: str) -> Counter[str]:
    """Count each listed long form in one cell."""
    return Counter({rule: len(pattern.findall(source)) for rule, (pattern, _) in IDIOMS.items()})


def long_paragraphs(source: str) -> int:
    """Count the paragraphs of a cell that hold more top-level statements than allowed."""
    starts = Counter(node.lineno for node in ast.parse(source).body if not _is_import(node))
    found = 0
    statements = 0
    for number, line in enumerate([*source.splitlines(), ""], start=1):
        if line.strip():
            statements += starts[number]
            continue
        found += statements > MAX_PARAGRAPH_STATEMENTS
        statements = 0
    return found


def _is_import(node: ast.stmt) -> bool:
    return isinstance(node, ast.Import | ast.ImportFrom)


def shared_names(trees: list[ast.Module]) -> dict[str, str | None]:
    """Map each name a notebook binds from ``_shared`` to the function it names.

    ``None`` marks a name bound to a helper module, whose functions are reached
    as attributes.
    """
    names: dict[str, str | None] = {}
    for tree in trees:
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                for alias in node.names:
                    if alias.name.startswith("_shared.") and alias.asname:
                        names[alias.asname] = None
            elif isinstance(node, ast.ImportFrom) and node.module == "_shared":
                for alias in node.names:
                    is_module = (NOTEBOOKS_DIR / "_shared" / f"{alias.name}.py").is_file()
                    names[alias.asname or alias.name] = None if is_module else alias.name
            elif isinstance(node, ast.ImportFrom) and (node.module or "").startswith("_shared."):
                for alias in node.names:
                    names[alias.asname or alias.name] = alias.name
    return names


def loader_calls(tree: ast.Module, names: Mapping[str, str | None]) -> int:
    """Count calls in one cell to ``_shared`` functions that are not plain data."""
    found = 0
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        target = node.func
        function = None
        if isinstance(target, ast.Name):
            function = names.get(target.id)
        elif isinstance(target, ast.Attribute) and isinstance(target.value, ast.Name):
            module = target.value.id
            if module in names and names[module] is None:
                function = target.attr
        if function is not None and function not in PLAIN_DATA:
            found += 1
    return found


def shared_reads(tree: ast.Module, names: Mapping[str, str | None]) -> int:
    """Count the reads in one cell of names the notebook binds from ``_shared``.

    The import line is not a read: a cell that only imports a helper for the
    lesson cells below it uses nothing.
    """
    return sum(
        isinstance(node, ast.Name) and isinstance(node.ctx, ast.Load) and node.id in names for node in ast.walk(tree)
    )


def is_check_cell(cell: Mapping[str, Any], tree: ast.Module) -> bool:
    """Whether a cell outside a lesson compares a build with its helper: its id says so and it asserts."""
    return cell["id"].endswith(CHECK_CELL_SUFFIXES) and any(isinstance(node, ast.Assert) for node in ast.walk(tree))


@cache
def library_names() -> frozenset[str]:
    """Every function, method and class name of the library and of ``_shared``."""
    paths = [*PACKAGE_DIR.rglob("*.pyi"), *PACKAGE_DIR.rglob("*.py"), *(NOTEBOOKS_DIR / "_shared").glob("*.py")]
    return frozenset(
        node.name
        for path in paths
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8")))
        if isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef)
    )


def code_names(trees: list[ast.Module]) -> set[str]:
    """Every name a notebook's code defines, imports, reads or reaches as an attribute."""
    names: set[str] = set()
    for tree in trees:
        for node in ast.walk(tree):
            if isinstance(node, ast.Name):
                names.add(node.id)
            elif isinstance(node, ast.Attribute):
                names.add(node.attr)
            elif isinstance(node, ast.FunctionDef | ast.ClassDef):
                names.add(node.name)
            elif isinstance(node, ast.alias):
                names.add((node.asname or node.name).rsplit(".", 1)[-1])
    return names


def unknown_calls(markdown: str, known: Set[str]) -> int:
    """Count the backticked calls in one markdown cell whose last dotted part names nothing known."""
    return sum(match[1].rsplit(".", 1)[-1] not in known for match in CALL_IN_PROSE.finditer(markdown))


def scan_notebook(notebook: Mapping[str, Any], name: str) -> Counter[Site]:
    """Return the sites of one notebook, keyed by cell and rule."""
    cells = [
        (cell, "".join(cell["source"]))
        for cell in notebook["cells"]
        if cell["cell_type"] == "code" and "".join(cell["source"]).strip()
    ]
    trees = [ast.parse(source) for _, source in cells]
    names = shared_names(trees)
    sites: Counter[Site] = Counter()
    for (cell, source), tree in zip(cells, trees, strict=True):
        found = idiom_counts(source)
        found[LAYOUT] = long_paragraphs(source)
        if "analyst_program" in cell.get("metadata", {}):
            found[LOAD] = loader_calls(tree, names)
        elif name not in LOADS_ANYWHERE and not is_check_cell(cell, tree):
            found[REFERENCE_LOAD] = shared_reads(tree, names)
        for rule, count in found.items():
            if count:
                sites[name, cell["id"], rule] = count

    known = library_names() | PROSE_NAMES | code_names(trees)
    for cell in notebook["cells"]:
        if cell["cell_type"] == "markdown":
            count = unknown_calls("".join(cell["source"]), known)
            if count:
                sites[name, cell["id"], MARKDOWN_NAME] = count
    return sites


def scan_notebooks(root: Path = NOTEBOOKS_DIR) -> Counter[Site]:
    """Return every site in the notebook tree."""
    sites: Counter[Site] = Counter()
    for path in _notebook_paths(root):
        sites.update(scan_notebook(json.loads(path.read_text(encoding="utf-8")), path.relative_to(root).as_posix()))
    return sites


def _notebook_paths(root: Path) -> Iterator[Path]:
    return (path for path in sorted(root.rglob("*.ipynb")) if ".ipynb_checkpoints" not in path.parts)


def scan_helpers(root: Path = NOTEBOOKS_DIR) -> Counter[Site]:
    """Return the idiom sites of the ``_shared`` helper modules, one per file and rule."""
    sites: Counter[Site] = Counter()
    for path in sorted((root / "_shared").glob("*.py")):
        for rule, count in idiom_counts(path.read_text(encoding="utf-8")).items():
            if count:
                sites[path.relative_to(root).as_posix(), HELPER_MODULE, rule] = count
    return sites


def scan_data_files(root: Path = NOTEBOOKS_DIR) -> Counter[Site]:
    """Return one site for each file in a ``data`` folder beside the notebooks."""
    return Counter({
        (path.relative_to(root).as_posix(), DATA_FILE, INPUT_FILE): 1
        for path in sorted(root.rglob("data/*"))
        if path.is_file()
    })


def listed_sites(path: Path = SITES_FILE) -> dict[Site, int]:
    """Read the site list; a repeated or reasonless entry is an error."""
    sites: dict[Site, int] = {}
    for entry in tomllib.loads(path.read_text(encoding="utf-8"))["site"]:
        site = (entry["notebook"], entry["cell"], entry["rule"])
        if site in sites:
            raise ValueError(f"{path.name} lists {site} twice")
        if not entry["reason"].strip():
            raise ValueError(f"{path.name} gives no reason for {site}")
        sites[site] = entry["count"]
    return sites


def problems(found: Mapping[Site, int], listed: Mapping[Site, int]) -> list[str]:
    """Describe every difference between the tree and the site list."""
    lines = []
    for site in sorted(set(found) | set(listed)):
        notebook, cell, rule = site
        here, allowed = found.get(site, 0), listed.get(site, 0)
        if here == allowed:
            continue
        where = f"{notebook} [{cell}] {rule}"
        if here > allowed:
            lines.append(f"{where}: {here} found, {allowed} listed. {_advice(rule)}")
        elif here:
            lines.append(f"{where}: {here} found, {allowed} listed. Lower `count` in {SITES_FILE.name}.")
        else:
            lines.append(f"{where}: listed but no longer found. Delete the entry from {SITES_FILE.name}.")
    return lines


def _advice(rule: str) -> str:
    if rule == LAYOUT:
        return f"Put a blank line between the steps: at most {MAX_PARAGRAPH_STATEMENTS} statements in a paragraph."
    if rule == LOAD:
        return "Build the object in the cell; `_shared` hands lesson cells plain data only."
    if rule == REFERENCE_LOAD:
        return "A cell outside a lesson builds what it needs from the library; it uses nothing from `_shared`."
    if rule == INPUT_FILE:
        return "Type the inputs into the cell that reads them and delete the file."
    if rule == MARKDOWN_NAME:
        return "Name a call the library or the notebook's code has; maths notation goes in `PROSE_NAMES`."
    return f"Instead, {IDIOMS[rule][1]}."


def test_notebooks_match_the_site_list() -> None:
    """The tree holds exactly the listed sites: no new one, no stale entry."""
    found = problems(scan_notebooks() + scan_helpers() + scan_data_files(), listed_sites())
    assert not found, "Notebook style:\n" + "\n".join(found)


def _notebook(source: str, *, lesson: bool = False, setup: str = "") -> dict[str, Any]:
    metadata = {"analyst_program": {"id": "planted", "lesson": "0.0", "role": "main"}} if lesson else {}
    cells = [{"cell_type": "code", "id": "setup", "metadata": {}, "source": setup}] if setup else []
    return {"cells": [*cells, {"cell_type": "code", "id": "planted", "metadata": metadata, "source": source}]}


@pytest.mark.parametrize(
    ("rule", "source"),
    [
        ("json-round-trip", "book = Portfolio.from_json(json.dumps(spec))"),
        ("json-round-trip", "book = Portfolio.from_json(\n    json.dumps(spec)\n)"),
        ("first-of-list", "pv = table['pv'].to_list()[0]"),
        ("quote-bump", "quote['spread_bp'] += 25.0"),
        ("quote-bump", 'quote["rate"] += 0.0001'),
        ("override-write", 'spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.2}}'),
        ("knot-exp", "knots = [(0.0, 1.0), (5.0, math.exp(-0.04 * 5.0))]"),
        ("exec", 'exec(compile(source, name, "exec"), namespace)'),
    ],
)
def test_a_planted_long_form_is_a_site(rule: str, source: str) -> None:
    """Each listed long form is found, wherever the formatter breaks the line."""
    assert scan_notebook(_notebook(source), "planted.ipynb") == {("planted.ipynb", "planted", rule): 1}


def test_a_planted_long_form_in_a_helper_module_is_a_site(tmp_path: Path) -> None:
    """A helper that parses a wire dict is found; one that builds typed objects is not."""
    helpers = tmp_path / "_shared"
    helpers.mkdir()
    (helpers / "wire.py").write_text("book = Portfolio.from_json(json.dumps(spec))\n", encoding="utf-8")
    (helpers / "typed.py").write_text("book = Portfolio.builder('B', 'USD', AS_OF).build()\n", encoding="utf-8")

    assert scan_helpers(tmp_path) == {("_shared/wire.py", HELPER_MODULE, "json-round-trip"): 1}


def test_a_comparison_is_not_an_override_write() -> None:
    """Reading or comparing the override entry is not a write."""
    source = 'assert spec["instrument_pricing_overrides"] == {}'
    assert not scan_notebook(_notebook(source), "planted.ipynb")


def test_a_paragraph_over_the_limit_is_a_site() -> None:
    """Nine statements in a row are one site; a blank line between steps clears it."""
    statements = [f"value_{index} = {index}" for index in range(MAX_PARAGRAPH_STATEMENTS + 1)]
    dense = "\n".join(statements)
    spaced = "\n".join([*statements[:4], "", *statements[4:]])

    assert scan_notebook(_notebook(dense), "planted.ipynb") == {("planted.ipynb", "planted", LAYOUT): 1}
    assert not scan_notebook(_notebook(spaced), "planted.ipynb")


def test_imports_and_wrapped_calls_do_not_fill_a_paragraph() -> None:
    """Imports are not counted, and a call spread over many lines is one statement."""
    imports = "\n".join(f"import module_{index}" for index in range(MAX_PARAGRAPH_STATEMENTS + 4))
    wrapped = "result = build(\n" + "\n".join(f"    field_{index}={index}," for index in range(20)) + "\n)"

    assert not scan_notebook(_notebook(imports), "planted.ipynb")
    assert not scan_notebook(_notebook(wrapped), "planted.ipynb")


def test_a_block_is_one_statement() -> None:
    """A loop with its body is one step of the cell, however long the body is."""
    body = "\n".join(f"    total += row[{index}]" for index in range(MAX_PARAGRAPH_STATEMENTS + 4))
    source = f"for row in rows:\n{body}"

    assert not scan_notebook(_notebook(source), "planted.ipynb")


@pytest.mark.parametrize(
    ("setup", "source"),
    [
        ("from _shared.analyst_book import build_market", "market = build_market('base')"),
        ("from _shared import analyst_tracks as tracks", "deal = tracks.clo_deal()"),
        ("import _shared.analyst_tracks as tracks", "deal = tracks.clo_deal()"),
        ("from _shared.analyst_book import instruments as load", "cds = load('base')['ACME-CDS']"),
    ],
)
def test_a_helper_load_in_a_lesson_cell_is_a_site(setup: str, source: str) -> None:
    """A lesson cell that calls a `_shared` loader is a site, however the helper was imported."""
    found = scan_notebook(_notebook(source, lesson=True, setup=setup), "planted.ipynb")

    assert found == {("planted.ipynb", "planted", LOAD): 1}


def test_plain_data_in_a_lesson_cell_is_not_a_load() -> None:
    """A lesson cell may load plain data; an import alone, in any cell, uses nothing."""
    data = _notebook(
        "quotes = history_quotes()", lesson=True, setup="from _shared.analyst_history import history_quotes"
    )

    assert not scan_notebook(data, "planted.ipynb")


@pytest.mark.parametrize(
    ("setup", "source", "reads"),
    [
        ("from _shared.analyst_book import build_market", "market = build_market('base')", 1),
        ("from _shared import banner", "banner('Recovery')\nbanner('Exchange')", 2),
        ("from _shared import analyst_tracks as tracks", "deal = tracks.clo_deal()", 1),
        ("from _shared import REPOSITORY_ROOT", "path = REPOSITORY_ROOT / 'examples'", 1),
    ],
)
def test_a_helper_read_outside_a_lesson_is_a_site(setup: str, source: str, reads: int) -> None:
    """A cell outside a lesson that reads any `_shared` name is a site, plain data included."""
    found = scan_notebook(_notebook(source, setup=setup), "planted.ipynb")

    assert found == {("planted.ipynb", "planted", REFERENCE_LOAD): reads}


def test_check_cells_and_the_listed_notebook_are_not_reference_loads() -> None:
    """A check cell asserts a build equals its helper; one notebook loads helpers in every cell."""
    setup = {
        "cell_type": "code",
        "id": "setup",
        "metadata": {},
        "source": "from _shared.analyst_book import instruments",
    }
    compare = "assert bond.to_json() == instruments('base')['USD-CORP'].to_json()"
    load = "bond = instruments('base')['USD-CORP']"

    def notebook(cell_id: str, source: str) -> dict[str, Any]:
        return {"cells": [setup, {"cell_type": "code", "id": cell_id, "metadata": {}, "source": source}]}

    assert not scan_notebook(notebook("usd-corp-parity", compare), "planted.ipynb")
    assert not scan_notebook(notebook("dated-window-check", compare), "planted.ipynb")
    assert not scan_notebook(notebook("planted", load), next(iter(LOADS_ANYWHERE)))

    # The id alone does not make a check cell, and neither does an assert alone.
    assert scan_notebook(notebook("usd-corp-parity", load), "planted.ipynb") == {
        ("planted.ipynb", "usd-corp-parity", REFERENCE_LOAD): 1
    }
    assert scan_notebook(notebook("planted", compare), "planted.ipynb") == {
        ("planted.ipynb", "planted", REFERENCE_LOAD): 1
    }


def test_a_data_file_beside_a_notebook_is_a_site(tmp_path: Path) -> None:
    """A file in a `data` folder is a site wherever the folder sits; other files are not."""
    for folder in ("02_pricing/data", "02_pricing/instruments/data", "02_pricing/exports"):
        (tmp_path / folder).mkdir(parents=True)
    (tmp_path / "02_pricing/data/trades.json").write_text("{}", encoding="utf-8")
    (tmp_path / "02_pricing/instruments/data/bonds.csv").write_text("id\n", encoding="utf-8")
    (tmp_path / "02_pricing/exports/report.json").write_text("{}", encoding="utf-8")

    assert scan_data_files(tmp_path) == {
        ("02_pricing/data/trades.json", DATA_FILE, INPUT_FILE): 1,
        ("02_pricing/instruments/data/bonds.csv", DATA_FILE, INPUT_FILE): 1,
    }


def _prose(markdown: str, code: str = "") -> dict[str, Any]:
    cells = [{"cell_type": "code", "id": "code", "metadata": {}, "source": code}] if code else []
    return {"cells": [{"cell_type": "markdown", "id": "planted", "metadata": {}, "source": markdown}, *cells]}


@pytest.mark.parametrize(
    "markdown",
    [
        "Read the curve with `perf.drawdown_curve_of()`.",
        "`Performance.returns_of_ticker(i)` gives one column.",
    ],
)
def test_a_call_in_prose_that_names_nothing_is_a_site(markdown: str) -> None:
    """A backticked call no stub, helper or cell of the notebook has is a site."""
    assert scan_notebook(_prose(markdown), "planted.ipynb") == {("planted.ipynb", "planted", MARKDOWN_NAME): 1}


def test_a_call_in_prose_resolves_to_the_library_the_notebook_or_the_listed_names() -> None:
    """Library names, the notebook's own names and listed notation are not sites."""
    library = "`Performance.get_returns()` and `price_instrument(...)` are library calls."
    own = "The helper `show_ladder()` prints `book.rows()`."
    notation = "The discount factor is `P(t)` and the log return `ln(S1 / S0)`."
    not_a_call = "The `drawdown_curve_of` attribute and `Performance.returns_of_ticker` are not calls."

    assert not scan_notebook(_prose(library), "planted.ipynb")
    assert not scan_notebook(_prose(own, code="def show_ladder():\n    return book.rows()"), "planted.ipynb")
    assert not scan_notebook(_prose(notation), "planted.ipynb")
    assert not scan_notebook(_prose(not_a_call), "planted.ipynb")


def test_the_list_fails_for_a_new_site_and_for_a_stale_entry() -> None:
    """An unlisted site, a fixed site still listed, and a changed count each fail."""
    site = ("planted.ipynb", "planted", LAYOUT)

    assert problems({site: 1}, {}) == [
        f"planted.ipynb [planted] layout: 1 found, 0 listed. Put a blank line between the steps: "
        f"at most {MAX_PARAGRAPH_STATEMENTS} statements in a paragraph."
    ]
    assert problems({}, {site: 1}) == [
        f"planted.ipynb [planted] layout: listed but no longer found. Delete the entry from {SITES_FILE.name}."
    ]
    assert problems({site: 1}, {site: 2}) == [
        f"planted.ipynb [planted] layout: 1 found, 2 listed. Lower `count` in {SITES_FILE.name}."
    ]
    assert not problems({site: 2}, {site: 2})


@pytest.mark.parametrize("rule", [*IDIOMS, LAYOUT, LOAD, REFERENCE_LOAD, INPUT_FILE, MARKDOWN_NAME])
def test_every_rule_says_what_to_do_instead(rule: str) -> None:
    """A new site of any rule fails with advice, not with a lookup error."""
    (line,) = problems({("planted.ipynb", "planted", rule): 1}, {})

    assert line.startswith(f"planted.ipynb [planted] {rule}: 1 found, 0 listed. ")
    assert len(line.split("0 listed. ")[1]) > 20


def test_the_list_rejects_a_repeated_or_reasonless_entry(tmp_path: Path) -> None:
    """Two entries for one site would hide a count; an entry without a reason explains nothing."""
    entry = '{ notebook = "a.ipynb", cell = "c", rule = "layout", count = 1, reason = "%s" }'
    repeated = tmp_path / "repeated.toml"
    repeated.write_text(f"site = [\n  {entry % 'kept'},\n  {entry % 'kept'},\n]\n", encoding="utf-8")
    reasonless = tmp_path / "reasonless.toml"
    reasonless.write_text(f"site = [\n  {entry % ' '},\n]\n", encoding="utf-8")

    with pytest.raises(ValueError, match="twice"):
        listed_sites(repeated)
    with pytest.raises(ValueError, match="no reason"):
        listed_sites(reasonless)
