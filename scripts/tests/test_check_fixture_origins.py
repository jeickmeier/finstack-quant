"""Tests for the ledger that records where each test data file comes from."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "checks" / "check_fixture_origins.py"
_SPEC = importlib.util.spec_from_file_location("check_fixture_origins", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)


def _write(root: Path, relative: str, content: str = "{}\n") -> str:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    return relative


def test_a_complete_ledger_with_subdirectories_has_no_findings(tmp_path: Path) -> None:
    """Valid inputs, vendor, regression_pin, cited_formula, and external_generator origins pass cleanly."""
    inp = _write(tmp_path, "crate/tests/data/input.json")
    vend = _write(tmp_path, "crate/tests/data/nested/vendor.CSV")
    pin = _write(tmp_path, "crate/tests/data/pin.json")
    cited = _write(tmp_path, "crate/tests/data/cited.json")
    ext_backed = _write(tmp_path, "crate/tests/data/ext.json")
    _write(tmp_path, "crate/tests/data/support.rs")
    _write(tmp_path, "goldens/generators/academic/formula.py", '"""Formula from Smith (1999)."""\nx = 1 + 2\n')
    _write(tmp_path, "goldens/generators/quantlib/ext.py", "print('ok')\n")
    ledger = {
        "inputs": {"files": [inp]},
        "vendor": {"files": [vend]},
        "regression_pin": {"files": [pin]},
        "cited_formula": {"formula": {"script": "goldens/generators/academic/formula.py", "files": [cited]}},
        "external_generator": {"ext": {"script": "goldens/generators/quantlib/ext.py", "files": [ext_backed]}},
    }

    pairs, scripts = _MODULE.parse_ledger(ledger)

    assert len(pairs) == 5
    assert _MODULE.findings(tmp_path, pairs, external_scripts=scripts) == []


def test_recursive_scan_catches_unlisted_subdirectory_and_case_variants(tmp_path: Path) -> None:
    """Nested subdirectory data files and uppercase suffixes cannot evade covered-dir checks."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/sub/hidden.JSON")
    pairs, scripts = _MODULE.parse_ledger({"inputs": {"files": [listed]}})

    assert _MODULE.findings(tmp_path, pairs, external_scripts=scripts) == [
        "crate/tests/data/sub/hidden.JSON: data file in a ledgered directory has no origin in goldens/fixtures.toml"
    ]


def test_each_ledger_defect_and_ast_violation_is_reported(tmp_path: Path) -> None:
    """Missing files, duplicates, missing scripts, and impure generators fail cleanly."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/new.json")
    _write(
        tmp_path,
        "goldens/generators/quantlib/impure_ext.py",
        "from finstack_quant.core import money\nprint(money)\n",
    )
    _write(
        tmp_path,
        "goldens/generators/academic/bad_formula.py",
        '"""No citation year here."""\nimport finstack_quant\ndef philox_stream():\n    return 0\n',
    )
    impure_ext = _write(tmp_path, "other/fixtures/ext_impure.json")
    bad_formula = _write(tmp_path, "other/fixtures/formula.json")
    pairs = [
        ("inputs", listed),
        ("earlier", listed),
        ("inputs", "crate/tests/data/gone.json"),
        ("external_generator.missing", _write(tmp_path, "other/fixtures/ext.json")),
        ("external_generator.impure", impure_ext),
        ("cited_formula.bad", bad_formula),
    ]

    found = _MODULE.findings(
        tmp_path,
        pairs,
        external_scripts={
            "external_generator.missing": "goldens/generators/nope.py",
            "external_generator.impure": "goldens/generators/quantlib/impure_ext.py",
            "cited_formula.bad": "goldens/generators/academic/bad_formula.py",
        },
    )
    assert found == [
        "crate/tests/data/gone.json: listed under `inputs` but the file does not exist",
        "crate/tests/data/listed.json: listed under both `inputs` and `earlier`",
        "crate/tests/data/new.json: data file in a ledgered directory has no origin in goldens/fixtures.toml",
        "goldens/generators/academic/bad_formula.py: cited_formula docstring must include a bibliographic citation year",
        "goldens/generators/academic/bad_formula.py: cited_formula must not mirror RNG stream `philox_stream`",
        "goldens/generators/academic/bad_formula.py: generator must not import `finstack_quant`",
        "goldens/generators/quantlib/impure_ext.py: generator must not import from `finstack_quant.core`",
        "other/fixtures/ext.json: external generator script `goldens/generators/nope.py` for "
        "`external_generator.missing` does not exist",
    ]


def test_ledger_bans_unverified_retired_generator_unknown_keys_empty_tables_and_bad_paths() -> None:
    """Schema hardening rejects unverified/retired tables, typos, empty lists, and non-canonical paths."""
    with pytest.raises(ValueError, match="`unverified` origin is banned"):
        _MODULE.parse_ledger({"unverified": {"files": ["crate/tests/data/a.json"]}})

    with pytest.raises(ValueError, match="`generator` origin is retired"):
        _MODULE.parse_ledger({"generator": {"calc": {"files": ["crate/tests/data/a.json"]}}})

    with pytest.raises(ValueError, match="Unknown top-level ledger section"):
        _MODULE.parse_ledger({"generators": {"calc": {"files": ["a.json"]}}})

    with pytest.raises(ValueError, match="unknown key"):
        _MODULE.parse_ledger({"inputs": {"file": ["a.json"], "files": ["a.json"]}})

    with pytest.raises(TypeError, match="non-empty list"):
        _MODULE.parse_ledger({"regression_pin": {"files": []}})

    with pytest.raises(ValueError, match="Invalid external_generator name"):
        _MODULE.parse_ledger({
            "external_generator": {"../bad": {"script": "goldens/generators/ext.py", "files": ["a.json"]}}
        })

    with pytest.raises(ValueError, match="not canonical"):
        _MODULE.parse_ledger({"inputs": {"files": ["./crate/tests/data/a.json"]}})


def test_external_files_live_under_the_harness_and_other_files_do_not() -> None:
    """Each origin category is on its own side of ``goldens/data/``."""
    pairs = [
        ("vendor", "goldens/data/core/table.csv"),
        ("external_generator.ql", "goldens/data/core/ql.json"),
        ("cited_formula.paper", "crate/tests/data/paper.json"),
        ("regression_pin", "goldens/data/core/pin.json"),
        ("inputs", "crate/tests/data/market.json"),
    ]
    assert _MODULE.location_findings(pairs, exceptions=frozenset()) == [
        "crate/tests/data/paper.json: external-source file must live under `goldens/data/`",
        "goldens/data/core/pin.json: `regression_pin` file must live outside `goldens/data/`",
    ]


def test_a_location_exception_ends_when_its_file_moves() -> None:
    """An exception excuses one file, and is an error once unused."""
    pairs = [("vendor", "crate/tests/data/table.csv")]
    exceptions = frozenset({"crate/tests/data/table.csv"})
    assert _MODULE.location_findings(pairs, exceptions=exceptions) == []
    assert _MODULE.location_findings([], exceptions=exceptions) == [
        "crate/tests/data/table.csv: exception no longer applies; remove it from SOBOL_TABLES",
    ]


def test_unlisted_data_in_the_harness_is_reported(tmp_path: Path) -> None:
    """A fixture under ``goldens/data`` needs a ledger entry even when its folder has none."""
    _write(tmp_path, "goldens/data/new/unlisted.json")
    assert _MODULE.findings(tmp_path, []) == [
        "goldens/data/new/unlisted.json: data file in a ledgered directory has no origin in goldens/fixtures.toml"
    ]


@pytest.mark.parametrize(
    "source",
    [
        'include_str!("../../../goldens/data/core/a.json")',
        'ROOT / "goldens" / "data"',
        "path.join(root, 'goldens', 'data')",
    ],
)
def test_only_the_harness_reads_golden_data(tmp_path: Path, source: str) -> None:
    """Engine, binding and script code cannot name ``goldens/data``; the harness can."""
    _write(tmp_path, "finstack-quant/core/tests/reader.rs", source)
    _write(tmp_path, "finstack-quant-wasm/node_modules/dep/index.js", source)
    _write(tmp_path, "finstack-quant/core/README.md", source)
    _write(tmp_path, "goldens/rust/tests/core.rs", source)
    _write(tmp_path, "scripts/tool.py", 'LEDGER = "goldens/fixtures.toml"')
    assert _MODULE.reader_findings(tmp_path) == [
        "finstack-quant/core/tests/reader.rs: only code under `goldens/` may read `goldens/data/`"
    ]


@pytest.mark.parametrize(
    ("name", "content", "message"),
    [
        ("data/curve.json", "{}", "a bench directory holds only .rs and .md files"),
        ("support/seed.hex", "ff", "a bench directory holds only .rs and .md files"),
        ("support/SHA256SUMS", "ff", "a bench directory holds only .rs and .md files"),
        (
            "price.rs",
            'include_str!("../tests/data/a.json")',
            "a bench builds its input in code, but this one uses `include_str!`",
        ),
        ("price.rs", "std::fs::read(path)", "a bench builds its input in code, but this one uses `fs::read`"),
        (
            "price.rs",
            '#[path = "../tests/controls.rs"]\nmod controls;',
            "a bench builds its input in code, but this one includes `../tests/controls.rs`, which uses `include_str!`",
        ),
    ],
)
def test_a_converted_bench_has_no_data_file(tmp_path: Path, name: str, content: str, message: str) -> None:
    """A bench directory is clean, or listed as unconverted, and leaves the list once clean."""
    bench = "finstack-quant/valuations/credit/benches"
    _write(tmp_path, f"{bench}/README.md", 'Notes on include_str!("a.json")')
    _write(tmp_path, f"{bench}/evidence.rs", "std::fs::write(path, report)")
    _write(tmp_path, "finstack-quant/core/tests/data/market.json")
    _write(tmp_path, "finstack-quant/valuations/credit/tests/controls.rs", 'include_str!("a.json")')
    listed = frozenset({bench})
    assert _MODULE.bench_findings(tmp_path, unconverted=frozenset()) == []
    assert _MODULE.bench_findings(tmp_path, unconverted=listed) == [
        f"{bench}: bench is converted; remove it from UNCONVERTED_BENCHES"
    ]
    _write(tmp_path, f"{bench}/{name}", content)
    assert _MODULE.bench_findings(tmp_path, unconverted=frozenset()) == [f"{bench}/{name}: {message}"]
    assert _MODULE.bench_findings(tmp_path, unconverted=listed) == []


def test_the_repository_ledger_is_consistent() -> None:
    """The checked-in ledger passes against the checked-in tree."""
    assert _MODULE.main() == 0
