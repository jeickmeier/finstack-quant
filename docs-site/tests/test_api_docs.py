"""Tests for unified API documentation extraction, references rewriting, and link checks."""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess

import build_api_docs as api_docs
import build_references
import check_curriculum
import check_links
import pytest

SITE_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = SITE_ROOT.parent


def test_python_stub_and_reporting_extraction() -> None:
    """Python extractor follows private fragments and captures pure-Python reporting."""
    py_domains = api_docs.extract_python_api(REPO_ROOT / "finstack-quant-py" / "finstack_quant")
    assert "core" in py_domains
    assert "reporting" in py_domains
    assert "valuations" in py_domains

    money_mod = py_domains["core"]["modules"]["money"]
    names = {item["name"] for item in money_mod["items"]}
    assert "Money" in names
    money = next(item for item in money_mod["items"] if item["name"] == "Money")
    assert money["kind"] == "class"
    assert money["summary"]
    assert money["members"]

    instruments = py_domains["valuations"]["modules"]["instruments"]
    assert any(item["name"] == "price_instrument" for item in instruments["items"])

    plots = py_domains["reporting"]["modules"]["plots"]
    assert any(item["name"] == "yield_curve" for item in plots["items"])


def test_wasm_extractor_handles_facade_and_pkg_dts(tmp_path: Path) -> None:
    """WASM extractor parses namespace/augmentation index.d.ts and optional pkg .d.ts."""
    wasm_dir = tmp_path / "wasm"
    (wasm_dir / "pkg").mkdir(parents=True)
    (wasm_dir / "facade-surface.json").write_text(
        json.dumps({
            "core": {"kind": "namespace", "keys": ["Money", "invertFxRate"]},
            "core.Money": {
                "kind": "class",
                "constructor": True,
                "statics": ["zero"],
                "methods": ["checkedAdd", "customAug"],
                "getters": ["amount"],
            },
            "core.invertFxRate": {"kind": "function"},
        }),
        encoding="utf-8",
    )
    (wasm_dir / "index.d.ts").write_text(
        """
declare module './pkg/finstack_quant_wasm.js' {
  interface Money {
    /**
     * Augmented method summary.
     * @param x - Input scale.
     * @returns Scaled result.
     */
    customAug(x: number): number;
  }
}

/**
 * Core namespace summary.
 */
export interface CoreNamespace {
  readonly Money: typeof wasm.Money;
  /**
   * Invert an FX spot quote.
   * @param rate - Spot quote to invert.
   * @returns Reciprocal rate.
   */
  readonly invertFxRate: typeof wasm.invertFxRate;
}

export declare const core: CoreNamespace;
""",
        encoding="utf-8",
    )
    (wasm_dir / "pkg" / "finstack_quant_wasm.d.ts").write_text(
        """
/**
 * Currency-tagged monetary amount.
 */
export class Money {
  /**
   * Create a monetary amount.
   * @param amount - Major-unit amount.
   */
  constructor(amount: number);
  /**
   * Return zero money.
   */
  static zero(currency: string): Money;
  /**
   * Numeric amount.
   */
  get amount(): number;
  /**
   * Add another amount.
   * @param other - Operand.
   * @returns Sum.
   */
  checkedAdd(other: Money): Money;
}

export function invertFxRate(rate: number): number;
""",
        encoding="utf-8",
    )

    payload = api_docs.extract_wasm_api(wasm_dir)
    assert payload["wasm_complete"] is True
    core_items = {item["name"]: item for item in payload["namespaces"]["core"]["items"]}
    assert "Money" in core_items
    assert "invertFxRate" in core_items

    money = core_items["Money"]
    assert money["summary"] == "Currency-tagged monetary amount."
    members = {m["name"]: m for m in money["members"]}
    assert members["constructor"]["signature"] == "constructor(amount: number)"
    assert members["zero"]["kind"] == "staticmethod"
    assert members["amount"]["kind"] == "getter"
    assert members["checkedAdd"]["returns"] == "Sum."
    assert members["customAug"]["summary"] == "Augmented method summary."

    inv = core_items["invertFxRate"]
    assert inv["signature"] == "function invertFxRate(rate: number): number"
    assert inv["summary"] == "Invert an FX spot quote."


def test_rustdoc_json_extraction_and_hidden_filtering(tmp_path: Path) -> None:
    """Rustdoc JSON extractor resolves pub use re-exports and filters doc(hidden) items."""
    rustdoc_file = tmp_path / "finstack_quant_demo.json"
    rustdoc_file.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant_demo",
                    "visibility": "public",
                    "docs": "Demo crate summary.\n\nMore details.",
                    "inner": {"module": {"is_stripped": False, "items": [1, 2, 3]}},
                },
                "1": {
                    "id": 1,
                    "name": "money",
                    "visibility": "public",
                    "docs": "Money primitives.",
                    "inner": {"module": {"is_stripped": False, "items": [4, 5, 6]}},
                },
                "2": {
                    "id": 2,
                    "name": "secret",
                    "visibility": "public",
                    "attrs": ["#[doc(hidden)]"],
                    "docs": "Should be skipped.",
                    "inner": {"module": {"is_stripped": False, "items": []}},
                },
                "3": {
                    "id": 3,
                    "name": None,
                    "visibility": "public",
                    "inner": {"use": {"name": "Money", "id": 4, "is_glob": False}},
                },
                "4": {
                    "id": 4,
                    "name": "Money",
                    "visibility": "public",
                    "docs": "Currency-tagged value.\n\n# Examples\n\n```rust\nlet x = 1;\n```",
                    "inner": {"struct": {"kind": {"plain": {"fields": [7]}}, "impls": [8]}},
                },
                "5": {
                    "id": 5,
                    "name": "hidden_fn",
                    "visibility": "public",
                    "attrs": [{"other": "#[doc(hidden)]"}],
                    "docs": "Hidden.",
                    "inner": {"function": {"sig": {"inputs": [], "output": None}, "header": {}}},
                },
                "6": {
                    "id": 6,
                    "name": "add_rates",
                    "visibility": "public",
                    "docs": "Add two rates.\n\n# Arguments\n\n* `a` - First decimal rate.\n* `b` - Second decimal rate.\n\n# Errors\n\nReturns error on overflow.",
                    "inner": {
                        "function": {
                            "sig": {
                                "inputs": [["a", {"primitive": "f64"}], ["b", {"primitive": "f64"}]],
                                "output": {"primitive": "f64"},
                            },
                            "header": {},
                        }
                    },
                },
                "7": {
                    "id": 7,
                    "name": "amount",
                    "visibility": "public",
                    "docs": "Stored decimal amount.",
                    "inner": {"struct_field": {"primitive": "f64"}},
                },
                "8": {
                    "id": 8,
                    "docs": None,
                    "inner": {"impl": {"trait": None, "items": [9]}},
                },
                "9": {
                    "id": 9,
                    "name": "amount",
                    "visibility": "public",
                    "docs": "Return the amount.",
                    "inner": {
                        "function": {
                            "sig": {"inputs": [["self", {"generic": "Self"}]], "output": {"primitive": "f64"}},
                            "header": {},
                        }
                    },
                },
            },
        }),
        encoding="utf-8",
    )

    data = api_docs._extract_rustdoc_crate(rustdoc_file, "finstack_quant::demo")
    assert data is not None
    assert data["root"]["summary"] == "Demo crate summary."
    assert "secret" not in data["modules"]
    assert "money" in data["modules"]

    money_mod = data["modules"]["money"]
    names = {item["name"] for item in money_mod["items"]}
    assert names == {"Money", "add_rates"}

    fn_item = next(item for item in money_mod["items"] if item["name"] == "add_rates")
    assert fn_item["signature"] == "pub fn add_rates(a: f64, b: f64) -> f64"
    assert [p["name"] for p in fn_item["params"]] == ["a", "b"]
    assert "overflow" in fn_item["errors"]

    root_names = {item["name"] for item in data["root"]["items"]}
    assert "Money" in root_names


def test_build_references_rewrites_repo_relative_links(tmp_path: Path) -> None:
    """Relative repo links become inline text so static export link checks pass."""
    source = (
        "# Refs\n\n"
        "## Usage\n\n"
        "See [decision](decisions/financial/README.md) and "
        "[external](https://example.com/paper) and "
        "[anchor](#usage).\n\n"
        "```\n[keep](relative/in/fence.md)\n```\n"
    )
    html = build_references.render_references_html(source, base_path="/fq")
    out = tmp_path / "references.html"
    out.write_text(html, encoding="utf-8")
    (tmp_path / "index.html").write_text("<html><body>ok</body></html>", encoding="utf-8")
    (tmp_path / "reference").mkdir()
    (tmp_path / "reference" / "index.html").write_text("<html><body>api</body></html>", encoding="utf-8")

    assert "decisions/financial/README.md" in html
    assert 'href="decisions/financial/README.md"' not in html
    assert 'href="https://example.com/paper"' in html
    assert 'href="/fq/"' in html
    assert "[keep](relative/in/fence.md)" in html
    assert check_links.check(tmp_path, base_path="/fq") == []


def test_check_links_enforces_base_path(tmp_path: Path) -> None:
    """When base_path is configured, missing prefixes are reported."""
    (tmp_path / "index.html").write_text(
        '<html><head><link rel="preconnect" href="/" crossorigin=""></head>'
        '<body><a href="/missing-prefix/">bad</a><a href="/docs/ok/">good</a></body></html>',
        encoding="utf-8",
    )
    (tmp_path / "ok").mkdir()
    (tmp_path / "ok" / "index.html").write_text("<html><body>ok</body></html>", encoding="utf-8")

    errors = check_links.check(tmp_path, base_path="/docs")
    assert any("missing base path /docs" in err and "/missing-prefix/" in err for err in errors)
    assert not any("/docs/ok/" in err for err in errors)


def test_check_curriculum_is_read_only_and_uses_visible_mdx(monkeypatch: pytest.MonkeyPatch) -> None:
    """check_curriculum passes check_only=True when not skipping evidence and ignores commented/fenced tags."""
    calls: list[bool] = []

    def spy_materialize(*_args: object, check_only: bool = False, **_kwargs: object) -> bool:
        calls.append(check_only)
        return False

    monkeypatch.setattr(check_curriculum, "materialize_lesson", spy_materialize)
    monkeypatch.setattr(check_curriculum, "runtime_identity", lambda: {"python": "test"})
    monkeypatch.setattr(check_curriculum, "check_evidence", lambda *_args, **_kwargs: [])
    errors, _records = check_curriculum.check(skip_evidence=False)
    assert errors == []
    assert calls
    assert all(calls)

    # Verify validate_fixture_builds ignores prose mention of "notebook-block".
    body = (
        "This prose explains notebook-block syntax.\n\n"
        '<FixtureBuild fixture="foundations" sources="a.py">\n\nDetails.\n\n</FixtureBuild>\n\n'
        '{/* notebook-block notebook="x.ipynb" cell="c1" role="build" */}\n'
    )
    assert (
        check_curriculum.validate_fixture_builds(
            {"id": "1.1", "introduces": ["foundations"]},
            body,
            {"foundations": ["a.py"]},
        )
        == []
    )


def test_extract_wasm_api_runs_against_real_repo() -> None:
    """Real repository facade-surface.json and index.d.ts parse cleanly without npm deps."""
    node = shutil.which("node")
    assert node is not None
    result = subprocess.run(  # noqa: S603 -- resolved node executable with fixed local script
        [node, str(SITE_ROOT / "gen" / "extract_wasm_api.mjs")],
        capture_output=True,
        text=True,
        check=True,
    )
    payload = json.loads(result.stdout)
    assert len(payload["namespaces"]) >= 45
    assert "core" in payload["namespaces"]
    assert any(item["name"] == "Money" for item in payload["namespaces"]["core"]["items"])


def test_rustdoc_cross_crate_reexport_resolution(tmp_path: Path) -> None:
    """Cross-crate single-item and glob-module pub use re-exports resolve against sibling JSON."""
    sub_crate = tmp_path / "finstack_quant_sub.json"
    sub_crate.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant_sub",
                    "visibility": "public",
                    "docs": "Sub crate.",
                    "inner": {"module": {"is_stripped": False, "items": [1, 2]}},
                },
                "1": {
                    "id": 1,
                    "name": "Bond",
                    "visibility": "public",
                    "docs": "Fixed-rate bond.",
                    "inner": {"struct": {"kind": {"plain": {"fields": []}}, "impls": []}},
                },
                "2": {
                    "id": 2,
                    "name": "helpers",
                    "visibility": "public",
                    "docs": "Helper module.",
                    "inner": {"module": {"is_stripped": False, "items": [3]}},
                },
                "3": {
                    "id": 3,
                    "name": "accrued_interest",
                    "visibility": "public",
                    "docs": "Compute accrued interest.",
                    "inner": {"function": {"sig": {"inputs": [], "output": {"primitive": "f64"}}, "header": {}}},
                },
            },
            "paths": {
                "0": {"crate_id": 0, "path": ["finstack_quant_sub"], "kind": "module"},
                "1": {"crate_id": 0, "path": ["finstack_quant_sub", "Bond"], "kind": "struct"},
                "2": {"crate_id": 0, "path": ["finstack_quant_sub", "helpers"], "kind": "module"},
                "3": {"crate_id": 0, "path": ["finstack_quant_sub", "helpers", "accrued_interest"], "kind": "function"},
            },
        }),
        encoding="utf-8",
    )
    facade = tmp_path / "finstack_quant_facade.json"
    facade.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant_facade",
                    "visibility": "public",
                    "docs": "Facade crate.",
                    "inner": {"module": {"is_stripped": False, "items": [1, 2]}},
                },
                "1": {
                    "id": 1,
                    "name": None,
                    "visibility": "public",
                    "inner": {"use": {"name": "Bond", "id": 900, "is_glob": False}},
                },
                "2": {
                    "id": 2,
                    "name": "instruments",
                    "visibility": "public",
                    "docs": "Instruments facade.",
                    "inner": {"module": {"is_stripped": False, "items": [3]}},
                },
                "3": {
                    "id": 3,
                    "name": None,
                    "visibility": "public",
                    "inner": {"use": {"name": "helpers", "id": 901, "is_glob": True}},
                },
            },
            "paths": {
                "900": {"crate_id": 2, "path": ["finstack_quant_sub", "Bond"], "kind": "struct"},
                "901": {"crate_id": 2, "path": ["finstack_quant_sub", "helpers"], "kind": "module"},
            },
        }),
        encoding="utf-8",
    )

    data = api_docs._extract_rustdoc_crate(facade, "finstack_quant::facade")
    assert data is not None
    assert [item["name"] for item in data["root"]["items"]] == ["Bond"]
    assert "instruments" in data["modules"]
    assert [item["name"] for item in data["modules"]["instruments"]["items"]] == ["accrued_interest"]


def test_strip_inline_markup_cleans_rustdoc_and_sphinx() -> None:
    """Rustdoc intra-doc links and Sphinx cross-reference roles are normalized to readable text."""
    assert api_docs._strip_inline_markup("See [`Money::format_with`] and [helper][crate::helper].") == (
        "See `Money::format_with` and helper."
    )
    assert api_docs._strip_inline_markup("Uses [curve](crate::curves::DiscountCurve) directly.") == (
        "Uses curve directly."
    )
    assert api_docs._strip_inline_markup("Calls :meth:`~finstack_quant.core.Money.checked_add`.") == (
        "Calls `checked_add`."
    )
    assert api_docs._strip_inline_markup("See :class:`Currency` and [docs](https://example.com/docs).") == (
        "See `Currency` and [docs](https://example.com/docs)."
    )


def test_flattened_wasm_submodule_projection_does_not_double_count() -> None:
    """Projected WASM items appear on submodules and are counted once at the domain level."""
    domain_doc, routes = api_docs._build_domain_record(
        "core",
        {"rust_crate": "finstack-quant-core", "python_package": "finstack_quant.core"},
        {
            "root": {"import_path": "finstack_quant.core", "summary": "Core.", "description": "", "items": []},
            "modules": {
                "money": {
                    "import_path": "finstack_quant.core.money",
                    "summary": "Money types.",
                    "description": "",
                    "items": [
                        {
                            "id": "python-Money",
                            "name": "Money",
                            "kind": "class",
                            "signature": "class Money",
                            "summary": "Money.",
                        }
                    ],
                }
            },
        },
        {
            "root": {"import_path": "finstack_quant::core", "summary": "Core.", "description": "", "items": []},
            "modules": {
                "money": {
                    "import_path": "finstack_quant::core::money",
                    "summary": "Money types.",
                    "description": "",
                    "items": [
                        {
                            "id": "rust-Money",
                            "name": "Money",
                            "kind": "struct",
                            "signature": "pub struct Money",
                            "summary": "Money.",
                        }
                    ],
                }
            },
        },
        {
            "core": {
                "summary": "Core WASM.",
                "description": "",
                "items": [
                    {
                        "id": "wasm-Money",
                        "name": "Money",
                        "kind": "class",
                        "signature": "class Money",
                        "summary": "Money.",
                    },
                    {
                        "id": "wasm-Currency",
                        "name": "Currency",
                        "kind": "class",
                        "signature": "class Currency",
                        "summary": "Currency.",
                    },
                ],
            }
        },
        {"finstack_quant.core.money": {"js": "core"}},
    )

    money_mod = next(m for m in domain_doc["modules"] if m["path"] == "money")
    assert money_mod["wasm"] is not None
    assert money_mod["wasm"]["projected"] is True
    assert [item["name"] for item in money_mod["wasm"]["items"]] == ["Money"]
    assert "wasm" in money_mod["languages"]
    assert routes["core.Money"] == "/reference/core#wasm-Money"

    summary = api_docs._domain_summary(domain_doc)
    assert summary["counts"]["wasm"] == 2


def test_rustdoc_static_and_umbrella_auto_discovery(tmp_path: Path) -> None:
    """Umbrella rustdoc JSON auto-discovers domains, nested subcrates, and pub static items."""
    sub_file = tmp_path / "finstack_quant_newdomain.json"
    sub_file.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant_newdomain",
                    "visibility": "public",
                    "docs": "New domain crate.",
                    "inner": {"module": {"is_stripped": False, "items": [1]}},
                },
                "1": {
                    "id": 1,
                    "name": "GLOBAL_FLAG",
                    "visibility": "public",
                    "docs": "Global static flag.",
                    "inner": {"static": {"type": {"primitive": "bool"}}},
                },
            },
            "paths": {
                "0": {"crate_id": 0, "path": ["finstack_quant_newdomain"], "kind": "module"},
                "1": {"crate_id": 0, "path": ["finstack_quant_newdomain", "GLOBAL_FLAG"], "kind": "static"},
            },
        }),
        encoding="utf-8",
    )
    factor_file = tmp_path / "finstack_quant_factor.json"
    factor_file.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant_factor",
                    "visibility": "public",
                    "docs": "Factor crate.",
                    "inner": {"module": {"is_stripped": False, "items": [1]}},
                },
                "1": {
                    "id": 1,
                    "name": "FactorModel",
                    "visibility": "public",
                    "docs": "Factor model.",
                    "inner": {"struct": {"kind": {"plain": {"fields": []}}, "impls": []}},
                },
            },
            "paths": {
                "0": {"crate_id": 0, "path": ["finstack_quant_factor"], "kind": "module"},
                "1": {"crate_id": 0, "path": ["finstack_quant_factor", "FactorModel"], "kind": "struct"},
            },
        }),
        encoding="utf-8",
    )
    umbrella_file = tmp_path / "finstack_quant.json"
    umbrella_file.write_text(
        json.dumps({
            "root": 0,
            "index": {
                "0": {
                    "id": 0,
                    "name": "finstack_quant",
                    "visibility": "public",
                    "docs": "Umbrella.",
                    "inner": {"module": {"is_stripped": False, "items": [1, 2]}},
                },
                "1": {
                    "id": 1,
                    "name": None,
                    "visibility": "public",
                    "inner": {"use": {"name": "newdomain", "id": 900, "is_glob": False}},
                },
                "2": {
                    "id": 2,
                    "name": "models",
                    "visibility": "public",
                    "docs": "Models container.",
                    "inner": {"module": {"is_stripped": False, "items": [3]}},
                },
                "3": {
                    "id": 3,
                    "name": None,
                    "visibility": "public",
                    "inner": {"use": {"name": "factor", "id": 901, "is_glob": False}},
                },
            },
            "paths": {
                "900": {"crate_id": 1, "path": ["finstack_quant_newdomain"], "kind": "module"},
                "901": {"crate_id": 2, "path": ["finstack_quant_factor"], "kind": "module"},
            },
        }),
        encoding="utf-8",
    )

    ws = api_docs._RustdocWorkspace(tmp_path)
    domains = api_docs._extract_rust_umbrella_domains(tmp_path, ws)
    assert domains is not None
    assert set(domains) == {"newdomain", "models"}
    assert domains["newdomain"]["root"]["items"][0]["signature"] == "pub static GLOBAL_FLAG: bool"
    assert "factor" in domains["models"]["modules"]
    assert domains["models"]["modules"]["factor"]["items"][0]["name"] == "FactorModel"


def test_extract_python_api_accepts_relative_path(monkeypatch: pytest.MonkeyPatch) -> None:
    """extract_python_api resolves relative package roots cleanly."""
    monkeypatch.chdir(REPO_ROOT)
    py_domains = api_docs.extract_python_api(Path("finstack-quant-py/finstack_quant"))
    assert "analytics" in py_domains
    assert "models" in py_domains


def test_remove_notebook_assertions_suppresses_exposed_trailing_expr() -> None:
    """Stripping trailing asserts appends ';' only when it newly exposes a trailing expression."""
    import publication_source

    nb = {
        "cells": [
            {"cell_type": "code", "source": "ax.set_xticks([0, 1])\nassert ax.has_data()\n"},
            {"cell_type": "code", "source": "x = 1\nassert x == 1\n"},
            {"cell_type": "code", "source": "assert True\nax.set_title('ok')\n"},
        ]
    }
    removed = publication_source.remove_notebook_assertions(nb, "demo.ipynb")
    assert removed == 3
    assert nb["cells"][0]["source"].strip() == "ax.set_xticks([0, 1]);"
    assert nb["cells"][1]["source"].strip() == "x = 1"
    assert nb["cells"][2]["source"].strip() == "ax.set_title('ok')"


def test_rewrite_lab_html_links() -> None:
    """Exported lab HTML prefixes root-relative site links and handles .ipynb links safely."""
    import build_labs

    html = (
        '<p><a href="/learn/3.6">Lesson 3.6</a> '
        '<a href="/finstack-quant/learn/1.1">Already prefixed</a> '
        '<a href="other.ipynb">Published</a> '
        '<a href="../03_analytics/unpub.ipynb">Unpublished</a> '
        '<a href="https://example.com/paper">External</a></p>'
    )
    out = build_labs._rewrite_lab_html_links(
        html,
        "08_capstone/main.ipynb",
        {"08_capstone/other.ipynb"},
        "/finstack-quant",
    )
    assert '<a href="/finstack-quant/learn/3.6" target="_top">Lesson 3.6</a>' in out
    assert '<a href="/finstack-quant/learn/1.1" target="_top">Already prefixed</a>' in out
    assert '<a href="/finstack-quant/labs/08_capstone/other/" target="_top">Published</a>' in out
    assert "Unpublished (<code>../03_analytics/unpub.ipynb</code>)" in out
    assert '<a href="https://example.com/paper">External</a>' in out
