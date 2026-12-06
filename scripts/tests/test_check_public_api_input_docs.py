"""Unit and negative tests for scripts/check_public_api_input_docs.py (F16)."""

from __future__ import annotations

from collections.abc import Sequence
import json
from pathlib import Path
from typing import Any

import pytest

from scripts import check_public_api_input_docs as checker


def _fn_item(
    name: str,
    inputs: list[tuple[str, str]],
    *,
    docs: str = "",
    visibility: str | dict[str, Any] = "public",
    crate_id: int = 0,
    line: int = 10,
    attrs: tuple[Any, ...] | list[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": crate_id,
        "visibility": visibility,
        "docs": docs,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "span": {"filename": "src/lib.rs", "begin": [line, 1]},
        "inner": {
            "function": {
                "sig": {
                    "inputs": [[param, {"primitive": ty}] for param, ty in inputs],
                }
            }
        },
    }


def _mod_item(
    name: str,
    items: list[str],
    *,
    visibility: str | dict[str, Any] = "public",
    attrs: tuple[Any, ...] | list[Any] = (),
    links: dict[str, str] | None = None,
    is_stripped: bool = False,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "module": {
                "is_crate": name == "demo",
                "items": list(items),
                "is_stripped": is_stripped,
            }
        },
    }


def _use_item(
    target_id: str | None,
    *,
    is_glob: bool = False,
    visibility: str | dict[str, Any] = "public",
    attrs: tuple[Any, ...] | list[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": None,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "use": {
                "source": "reexport",
                "name": "reexport",
                "id": target_id,
                "is_glob": is_glob,
            }
        },
    }


def _field_item(
    name: str,
    *,
    visibility: str | dict[str, Any] = "public",
    attrs: tuple[Any, ...] | list[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {"struct_field": {"primitive": "f64"}},
    }


def _struct_item(
    name: str,
    impls: Sequence[str],
    *,
    visibility: str | dict[str, Any] = "public",
    attrs: Sequence[Any] = (),
    fields: Sequence[str] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "struct": {
                "kind": {"plain": {"fields": list(fields), "has_stripped_fields": False}},
                "impls": list(impls),
            }
        },
    }


def _enum_item(
    name: str,
    variants: Sequence[str],
    impls: Sequence[str] = (),
    *,
    visibility: str | dict[str, Any] = "public",
    attrs: Sequence[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "enum": {
                "variants": list(variants),
                "impls": list(impls),
            }
        },
    }


def _variant_item(
    name: str,
    *,
    fields: Sequence[str] = (),
    attrs: Sequence[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": "default",
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "variant": {
                "kind": {"struct": {"fields": list(fields), "has_stripped_fields": False}},
            }
        },
    }


def _trait_item(
    name: str,
    items: list[str],
    implementations: list[str],
    *,
    visibility: str | dict[str, Any] = "public",
    attrs: tuple[Any, ...] | list[Any] = (),
) -> dict[str, Any]:
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "attrs": list(attrs),
        "links": {},
        "inner": {
            "trait": {
                "items": list(items),
                "implementations": list(implementations),
            }
        },
    }


def _impl_item(
    items: list[str],
    *,
    for_id: str | None = None,
    trait_id: str | None = None,
    attrs: tuple[Any, ...] | list[Any] = (),
    links: dict[str, str] | None = None,
) -> dict[str, Any]:
    return {
        "name": None,
        "crate_id": 0,
        "visibility": "default",
        "attrs": list(attrs),
        "links": dict(links or {}),
        "inner": {
            "impl": {
                "trait": {"id": trait_id, "path": "Trait"} if trait_id is not None else None,
                "for": {"resolved_path": {"id": for_id, "path": "Type"}}
                if for_id is not None
                else {"primitive": "f64"},
                "items": list(items),
            }
        },
    }


def _write_doc(
    tmp_path: Path,
    index: dict[str, Any],
    paths: dict[str, list[str]],
    *,
    includes_private: bool = False,
    root: str | None = "0",
    auto_root: bool = True,
) -> Path:
    full_index = dict(index)
    if auto_root and root is not None and root not in full_index:
        full_index[root] = _mod_item("demo", list(index.keys()))
    doc = {
        "root": root,
        "includes_private": includes_private,
        "index": full_index,
        "paths": {item_id: {"crate_id": 0, "path": segs, "kind": "function"} for item_id, segs in paths.items()},
    }
    path = tmp_path / "demo_crate.json"
    path.write_text(json.dumps(doc))
    return path


GOOD_DOCS = """Compute a discount factor.

# Arguments

* `rate` - Continuously compounded annual zero rate as a decimal fraction.
"""


@pytest.mark.parametrize("includes_private", [False, True])
def test_clean_public_callable_passes(tmp_path: Path, includes_private: bool) -> None:
    """A public callable with substantive # Arguments passes cleanly in both JSON modes."""
    doc_path = _write_doc(
        tmp_path,
        {"1": _fn_item("discount", [("rate", "f64")], docs=GOOD_DOCS)},
        {"1": ["demo", "discount"]},
        includes_private=includes_private,
    )
    assert checker.public_callable_errors("demo", doc_path) == []


@pytest.mark.parametrize("includes_private", [False, True])
def test_missing_arguments_section_reports_exact_diagnostic(tmp_path: Path, includes_private: bool) -> None:
    """Missing # Arguments reports the exact compiler-style diagnostic in both JSON modes."""
    doc_path = _write_doc(
        tmp_path,
        {"1": _fn_item("discount", [("rate", "f64")], docs="Compute discount.", line=42)},
        {"1": ["demo", "discount"]},
        includes_private=includes_private,
    )
    errors = checker.public_callable_errors("demo", doc_path)
    assert [e.format() for e in errors] == ["src/lib.rs:42: demo::demo::discount: missing # Arguments section"]


@pytest.mark.parametrize("includes_private", [False, True])
def test_missing_and_non_substantive_parameter_descriptions(tmp_path: Path, includes_private: bool) -> None:
    """Short, tautological, and omitted parameter entries are each flagged."""
    docs = """Run calculation.

# Arguments

* `short` - Too brief.
* `tautology` - The input value.
"""
    doc_path = _write_doc(
        tmp_path,
        {"1": _fn_item("calc", [("short", "f64"), ("tautology", "f64"), ("missing", "f64")], docs=docs)},
        {"1": ["demo", "calc"]},
        includes_private=includes_private,
    )
    messages = [e.message for e in checker.public_callable_errors("demo", doc_path)]
    assert messages == [
        "documentation for `short` is not substantive",
        "documentation for `tautology` is not substantive",
        "missing documentation for `missing`",
    ]


@pytest.mark.parametrize("includes_private", [False, True])
def test_zero_arg_self_only_private_external_and_unpathed_skipped(tmp_path: Path, includes_private: bool) -> None:
    """Zero-arg, self-only, non-public, external, and non-paths items are skipped."""
    doc_path = _write_doc(
        tmp_path,
        {
            "1": _fn_item("zero_arg", [], docs="No inputs."),
            "2": _fn_item("self_only", [("self", "Self")], docs="Self only."),
            "3": _fn_item("priv_fn", [("x", "f64")], docs="Private.", visibility="default"),
            "4": _fn_item("crate_fn", [("x", "f64")], docs="Crate.", visibility="crate"),
            "5": _fn_item("ext_fn", [("x", "f64")], docs="External.", crate_id=7),
            "6": _fn_item("unpathed_fn", [("x", "f64")], docs="Absent from paths."),
        },
        {
            "1": ["demo", "zero_arg"],
            "2": ["demo", "self_only"],
            "3": ["demo", "priv_fn"],
            "4": ["demo", "crate_fn"],
            "5": ["ext", "ext_fn"],
        },
        includes_private=includes_private,
    )
    assert checker.public_callable_errors("demo", doc_path) == []


def test_missing_root_and_invalid_json_fail_closed(tmp_path: Path) -> None:
    """includes_private=True without root in index and malformed documents fail closed with ValueError."""
    missing_root = _write_doc(
        tmp_path,
        {"1": _fn_item("discount", [("rate", "f64")], docs=GOOD_DOCS)},
        {"1": ["demo", "discount"]},
        includes_private=True,
        auto_root=False,
    )
    with pytest.raises(ValueError, match="missing root module"):
        checker.public_callable_errors("demo", missing_root)

    # Without includes_private, missing root still falls back gracefully for legacy minimal fixtures.
    minimal_public = _write_doc(
        tmp_path,
        {"1": _fn_item("discount", [("rate", "f64")], docs="No args.")},
        {"1": ["demo", "discount"]},
        includes_private=False,
        auto_root=False,
    )
    assert len(checker.public_callable_errors("demo", minimal_public)) == 1

    bad_doc = tmp_path / "bad.json"
    bad_doc.write_text(json.dumps({"not": "rustdoc"}))
    with pytest.raises(ValueError, match="not a valid rustdoc JSON document"):
        checker.public_callable_errors("demo", bad_doc)


def test_private_module_and_reexport_reachability(tmp_path: Path) -> None:
    """Unexported pub fns in private modules are skipped; named, glob, chained, and module re-exports are checked."""
    index = {
        "0": _mod_item("demo", ["10", "20", "30", "40", "50", "60", "70", "80"]),
        # Private/crate/restricted modules containing unexported pub fns.
        "10": _mod_item("priv_mod", ["11"], visibility="default"),
        "11": _fn_item("priv_unexported", [("x", "f64")], docs="Unexported.", line=11),
        "20": _mod_item("crate_mod", ["21"], visibility="crate"),
        "21": _fn_item("crate_unexported", [("x", "f64")], docs="Unexported.", line=21),
        "30": _mod_item("super_mod", ["31"], visibility={"restricted": {"parent": "0", "path": "super"}}),
        "31": _fn_item("super_unexported", [("x", "f64")], docs="Unexported.", line=31),
        # Named pub use from private module.
        "40": _mod_item("named_priv", ["41"], visibility="default"),
        "41": _fn_item("named_reexported", [("x", "f64")], docs="Missing args.", line=41),
        "50": _use_item("41"),
        # Glob pub use from private module.
        "60": _mod_item("glob_priv", ["61"], visibility="default"),
        "61": _fn_item("glob_reexported", [("x", "f64")], docs="Missing args.", line=61),
        "70": _use_item("60", is_glob=True),
        # Multi-hop chained pub use + re-exported submodule from private parent.
        "80": _mod_item("chain_holder", ["81", "85"], visibility="public"),
        "81": _use_item("82"),
        "82": _use_item("83"),
        "83": _fn_item("chained_fn", [("x", "f64")], docs="Missing args.", line=83),
        "85": _use_item("86"),
        "86": _mod_item("sub_mod", ["87"], visibility="public"),
        "87": _fn_item("sub_fn", [("x", "f64")], docs="Missing args.", line=87),
    }
    paths = {
        "11": ["demo", "priv_mod", "priv_unexported"],
        "21": ["demo", "crate_mod", "crate_unexported"],
        "31": ["demo", "super_mod", "super_unexported"],
        "41": ["demo", "named_reexported"],
        "61": ["demo", "glob_reexported"],
        "83": ["demo", "chain_holder", "chained_fn"],
        "87": ["demo", "chain_holder", "sub_mod", "sub_fn"],
    }
    doc_path = _write_doc(tmp_path, index, paths, includes_private=True, auto_root=False)
    symbols = sorted(e.symbol for e in checker.public_callable_errors("demo", doc_path))
    assert symbols == [
        "demo::chain_holder::chained_fn",
        "demo::chain_holder::sub_mod::sub_fn",
        "demo::glob_reexported",
        "demo::named_reexported",
    ]


def test_cyclic_uses_and_stripped_modules_terminate_cleanly(tmp_path: Path) -> None:
    """Cyclic glob/chained pub uses and stripped modules never cause RecursionError."""
    index = {
        "0": _mod_item("demo", ["1", "2", "3", "4"]),
        "1": _mod_item("mod_a", ["10"], visibility="public"),
        "10": _use_item("2", is_glob=True),
        "2": _mod_item("mod_b", ["20", "21"], visibility="public"),
        "20": _use_item("1", is_glob=True),
        "21": _fn_item("reachable_in_cycle", [("x", "f64")], docs="Missing args.", line=21),
        "3": _use_item("30"),
        "30": _use_item("3"),
        "4": _mod_item("stripped", ["40"], visibility="public", is_stripped=True),
        "40": _fn_item("inside_stripped", [("x", "f64")], docs="Missing args.", line=40),
    }
    paths = {
        "21": ["demo", "mod_b", "reachable_in_cycle"],
        "40": ["demo", "stripped", "inside_stripped"],
    }
    doc_path = _write_doc(tmp_path, index, paths, includes_private=True, auto_root=False)
    symbols = [e.symbol for e in checker.public_callable_errors("demo", doc_path)]
    assert symbols == ["demo::mod_b::reachable_in_cycle"]


@pytest.mark.parametrize("includes_private", [False, True])
@pytest.mark.parametrize(
    "hidden_attr",
    [
        "#[doc(hidden)]",
        "doc_hidden",
        "#![doc(hidden)]",
        {"other": "#[doc(hidden)]"},
        {"other": '#[doc(cfg(feature = "x"), hidden)]'},
        {"other": "#[attr = Doc(Hidden)]"},
        {"other": "#[attr = DocHidden]"},
        {"doc": "hidden"},
        {"doc": ["hidden"]},
        {"doc": {"hidden": True}},
    ],
)
def test_doc_hidden_encodings_are_excluded(tmp_path: Path, includes_private: bool, hidden_attr: Any) -> None:
    """All legacy, v61, HIR, and structured #[doc(hidden)] representations are filtered out."""
    doc_path = _write_doc(
        tmp_path,
        {"1": _fn_item("secret", [("x", "f64")], docs="Missing args.", attrs=[hidden_attr])},
        {"1": ["demo", "secret"]},
        includes_private=includes_private,
    )
    assert checker.public_callable_errors("demo", doc_path) == []


def test_doc_hidden_module_and_use_semantics(tmp_path: Path) -> None:
    """Hidden module contents are skipped unless re-exported via non-hidden pub use; hidden pub use is skipped."""
    index = {
        "0": _mod_item("demo", ["10", "20", "30", "40", "50", "60"]),
        # Hidden module whose items are not re-exported.
        "10": _mod_item("hidden_mod", ["11"], attrs=[{"other": "#[doc(hidden)]"}]),
        "11": _fn_item("inside_hidden", [("x", "f64")], docs="Missing args.", line=11),
        # Hidden module whose non-hidden items are re-exported publicly (named and glob).
        "20": _mod_item("hidden_src", ["21", "22", "23"], attrs=[{"other": "#[doc(hidden)]"}]),
        "21": _fn_item("reexported_named", [("x", "f64")], docs="Missing args.", line=21),
        "22": _fn_item("reexported_glob", [("x", "f64")], docs="Missing args.", line=22),
        "23": _fn_item("still_hidden_fn", [("x", "f64")], docs="Missing args.", attrs=[{"other": "#[doc(hidden)]"}]),
        "30": _use_item("21"),
        "40": _use_item("20", is_glob=True),
        # Hidden re-export from a private module.
        "50": _mod_item("priv_m", ["51"], visibility="default"),
        "51": _fn_item("hidden_reexport_target", [("x", "f64")], docs="Missing args.", line=51),
        "60": _use_item("51", attrs=[{"other": "#[doc(hidden)]"}]),
    }
    paths = {
        "11": ["demo", "hidden_mod", "inside_hidden"],
        "21": ["demo", "reexported_named"],
        "22": ["demo", "reexported_glob"],
        "23": ["demo", "still_hidden_fn"],
        "51": ["demo", "hidden_reexport_target"],
    }
    doc_path = _write_doc(tmp_path, index, paths, includes_private=True, auto_root=False)
    symbols = sorted(e.symbol for e in checker.public_callable_errors("demo", doc_path))
    assert symbols == ["demo::reexported_glob", "demo::reexported_named"]


@pytest.mark.parametrize(
    "non_hidden_attr",
    [
        '#[must_use = "hidden"]',
        {"must_use": "hidden"},
        {"other": '#[doc(alias = "hidden")]'},
        {"other": '#[doc(cfg(feature = "hidden"))]'},
        {"other": "#[doc(cfg(hidden))]"},
        {"other": '#[doc = "hidden"]'},
        {"other": '#[export_name = "hidden"]'},
        {"other": "#[doc(not_hidden)]"},
    ],
)
def test_doc_hidden_false_positive_guards(tmp_path: Path, non_hidden_attr: Any) -> None:
    """Attributes merely containing the word 'hidden' in strings or nested meta items are NOT treated as doc(hidden)."""
    doc_path = _write_doc(
        tmp_path,
        {"1": _fn_item("visible", [("x", "f64")], docs="Missing args.", attrs=[non_hidden_attr])},
        {"1": ["demo", "visible"]},
        includes_private=True,
    )
    errors = checker.public_callable_errors("demo", doc_path)
    assert len(errors) == 1
    assert errors[0].symbol == "demo::visible"


def test_inherent_methods_and_intradoc_links_precision(tmp_path: Path) -> None:
    """Inherent impl methods are checked iff publicly linked (or unlinked in synthetic docs), never private-only linked."""
    index = {
        "0": _mod_item("demo", ["1", "2", "3", "4", "5", "6", "7", "8", "9"]),
        # 1: Public struct with 4 inherent methods:
        #    - 101: linked by public module 2 -> MUST BE REPORTED
        #    - 102: linked by enum struct-variant field (visibility="default") -> MUST BE REPORTED
        #    - 103: linked ONLY by private module 3 -> MUST BE SKIPPED
        #    - 104: linked ONLY by private inherent method 105 -> MUST BE SKIPPED
        #    - 106: linked ONLY by #[doc(hidden)] module 4 -> MUST BE SKIPPED
        #    - 107: linked ONLY by impl PrivateTrait for Engine -> MUST BE SKIPPED
        #    - 108: linked ONLY by impl PublicTrait for PrivStruct -> MUST BE SKIPPED
        #    - 109: #[doc(hidden)] inherent method linked by public module 2 -> MUST BE SKIPPED
        #    - 110: in #[doc(hidden)] impl block linked by public module 2 -> MUST BE SKIPPED
        "1": _struct_item("Engine", ["10", "11", "12"]),
        "10": _impl_item(["101", "102", "103", "104", "105", "106", "107", "108", "109"], for_id="1"),
        "101": _fn_item("pub_linked", [("self", "Self"), ("as_of", "Date")], docs="No args.", line=101),
        "102": _fn_item("variant_field_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=102),
        "103": _fn_item("priv_mod_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=103),
        "104": _fn_item("priv_fn_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=104),
        "105": _fn_item("priv_helper", [], visibility="default", links={"Self::priv_fn_linked": "104"}),
        "106": _fn_item("hidden_mod_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=106),
        "107": _fn_item("priv_trait_impl_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=107),
        "108": _fn_item("priv_for_type_linked", [("self", "Self"), ("x", "f64")], docs="No args.", line=108),
        "109": _fn_item(
            "hidden_method",
            [("self", "Self"), ("x", "f64")],
            docs="No args.",
            attrs=[{"other": "#[doc(hidden)]"}],
        ),
        "11": _impl_item(["110"], for_id="1", attrs=[{"other": "#[doc(hidden)]"}]),
        "110": _fn_item("in_hidden_impl", [("self", "Self"), ("x", "f64")], docs="No args.", line=110),
        # 2: Public module linking 101, 109, 110
        "2": _mod_item("guide", [], links={"Engine::pub_linked": "101", "h1": "109", "h2": "110"}),
        # 3: Private module linking 103
        "3": _mod_item("internal", [], visibility="default", links={"Engine::priv_mod_linked": "103"}),
        # 4: #[doc(hidden)] module linking 106
        "4": _mod_item("hidden_guide", [], attrs=[{"other": "#[doc(hidden)]"}], links={"h": "106"}),
        # 5: Public enum with struct variant whose field (visibility="default") links 102
        "5": _enum_item("Quote", ["51"]),
        "51": _variant_item("Futures", fields=["52"]),
        "52": _field_item("convexity", visibility="default", links={"Engine::variant_field_linked": "102"}),
        # 6: Private trait implemented for public Engine; impl links 107
        "6": _trait_item("PrivTrait", [], ["12"], visibility="default"),
        "12": _impl_item([], for_id="1", trait_id="6", links={"Engine::priv_trait_impl_linked": "107"}),
        # 7 & 8: Public trait implemented for PrivateStruct; impl links 108; PrivateStruct also has own pub inherent 81
        "7": _trait_item("PubTrait", [], ["71"], visibility="public"),
        "8": _struct_item("PrivStruct", ["80"], visibility="default"),
        "71": _impl_item([], for_id="8", trait_id="7", links={"Engine::priv_for_type_linked": "108"}),
        "80": _impl_item(["81"], for_id="8"),
        "81": _fn_item("priv_struct_method", [("self", "Self"), ("x", "f64")], docs="No args.", line=81),
        # 9: #[doc(hidden)] struct with inherent method 91
        "9": _struct_item("HiddenStruct", ["90"], attrs=[{"other": "#[doc(hidden)]"}]),
        "90": _impl_item(["91"], for_id="9"),
        "91": _fn_item("hidden_struct_method", [("self", "Self"), ("x", "f64")], docs="No args.", line=91),
    }
    paths = {
        "101": ["demo", "Engine", "pub_linked"],
        "102": ["demo", "Engine", "variant_field_linked"],
        "103": ["demo", "Engine", "priv_mod_linked"],
        "104": ["demo", "Engine", "priv_fn_linked"],
        "106": ["demo", "Engine", "hidden_mod_linked"],
        "107": ["demo", "Engine", "priv_trait_impl_linked"],
        "108": ["demo", "Engine", "priv_for_type_linked"],
        "109": ["demo", "Engine", "hidden_method"],
        "110": ["demo", "Engine", "in_hidden_impl"],
        "81": ["demo", "PrivStruct", "priv_struct_method"],
        "91": ["demo", "HiddenStruct", "hidden_struct_method"],
    }
    doc_path = _write_doc(tmp_path, index, paths, includes_private=True, auto_root=False)
    symbols = sorted(e.symbol for e in checker.public_callable_errors("demo", doc_path))
    assert symbols == [
        "demo::Engine::pub_linked",
        "demo::Engine::variant_field_linked",
    ]


def test_inherent_method_in_minimal_synthetic_fixture_without_links(tmp_path: Path) -> None:
    """Inherent pub method in paths with no links anywhere in the fixture is still checked."""
    index = {
        "0": _mod_item("demo", ["1"]),
        "1": _struct_item("Engine", ["10"]),
        "10": _impl_item(["11"], for_id="1"),
        "11": _fn_item("evaluate", [("self", "Self"), ("as_of", "Date")], docs="Evaluate.", line=88),
    }
    doc_path = _write_doc(
        tmp_path,
        index,
        {"11": ["demo", "Engine", "evaluate"]},
        includes_private=True,
        auto_root=False,
    )
    errors = checker.public_callable_errors("demo", doc_path)
    assert [e.format() for e in errors] == ["src/lib.rs:88: demo::demo::Engine::evaluate: missing # Arguments section"]


def test_build_rustdoc_json_single_pass_workspace_and_package_modes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """build_rustdoc_json invokes cargo +nightly doc once with shared private+hidden flags and clean env."""
    calls: list[tuple[list[str], dict[str, str]]] = []

    def fake_run(cmd: list[str], *, cwd: Path, check: bool, env: dict[str, str]) -> None:
        assert cwd == checker.REPO_ROOT
        assert check is True
        calls.append((cmd, env))

    monkeypatch.setattr(checker, "cargo_executable", lambda: "/usr/bin/cargo")
    monkeypatch.setattr(checker.subprocess, "run", fake_run)
    monkeypatch.setenv("RUSTUP_TOOLCHAIN", "1.97.1")
    monkeypatch.setenv("CARGO_ENCODED_RUSTDOCFLAGS", "-D\x1fwarnings")

    fake_meta = {
        "workspace_members": ["lib-a", "lib-b", "cdylib-py", "proc-macro-m"],
        "packages": [
            {"id": "lib-a", "name": "crate-a", "targets": [{"kind": ["lib"], "name": "crate_a"}]},
            {"id": "lib-b", "name": "crate-b", "targets": [{"kind": ["lib"], "name": "crate_b"}]},
            {"id": "cdylib-py", "name": "crate-py", "targets": [{"kind": ["cdylib"], "name": "crate_py"}]},
            {
                "id": "proc-macro-m",
                "name": "crate-macros",
                "targets": [{"kind": ["proc-macro"], "name": "crate_macros"}],
            },
        ],
    }
    libs = [("crate-a", "crate_a"), ("crate-b", "crate_b")]
    target_dir = tmp_path / "rustdoc-json"

    checker.build_rustdoc_json(fake_meta, libs, None, target_dir)
    assert len(calls) == 1
    cmd_ws, env_ws = calls[0]
    assert cmd_ws == [
        "/usr/bin/cargo",
        "+nightly",
        "doc",
        "--no-deps",
        "--lib",
        "--workspace",
        "--exclude",
        "crate-macros",
        "--exclude",
        "crate-py",
    ]
    assert "RUSTUP_TOOLCHAIN" not in env_ws
    assert "CARGO_ENCODED_RUSTDOCFLAGS" not in env_ws
    assert env_ws["CARGO_TARGET_DIR"] == str(target_dir)
    assert env_ws["RUSTDOCFLAGS"] == (
        "-Z unstable-options --output-format json --document-private-items --document-hidden-items"
    )

    checker.build_rustdoc_json(fake_meta, [("crate-a", "crate_a")], ["crate-a"], target_dir)
    assert len(calls) == 2
    assert calls[1][0] == ["/usr/bin/cargo", "+nightly", "doc", "--no-deps", "--lib", "-p", "crate-a"]


def test_cli_skip_build_doc_dir_and_resolve_target_dir(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """--skip-build + --doc-dir handles shared includes_private=True JSON and resolve_target_dir honors CARGO_TARGET_DIR."""
    doc_dir = tmp_path / "doc"
    doc_dir.mkdir()
    sample = {
        "root": "0",
        "includes_private": True,
        "index": {
            "0": _mod_item("demo", ["1", "2"]),
            "1": _fn_item("ok", [("rate", "f64")], docs=GOOD_DOCS),
            "2": _mod_item("priv_mod", ["3"], visibility="default"),
            "3": _fn_item("unexported", [("x", "f64")], docs="Missing args."),
        },
        "paths": {
            "1": {"crate_id": 0, "path": ["finstack_quant_features", "ok"], "kind": "function"},
            "3": {"crate_id": 0, "path": ["finstack_quant_features", "priv_mod", "unexported"], "kind": "function"},
        },
    }
    json_file = doc_dir / "finstack_quant_features.json"
    json_file.write_text(json.dumps(sample))

    fake_meta = {
        "target_directory": str(tmp_path / "target"),
        "workspace_members": ["pkg-id"],
        "packages": [
            {
                "id": "pkg-id",
                "name": "finstack-quant-features",
                "targets": [{"kind": ["lib"], "name": "finstack_quant_features"}],
            }
        ],
    }
    monkeypatch.setattr(checker, "cargo_metadata", lambda: fake_meta)
    monkeypatch.setattr(
        checker, "ensure_nightly_toolchain", lambda: pytest.fail("must not probe nightly on --skip-build")
    )
    monkeypatch.setattr(
        checker, "build_rustdoc_json", lambda *_args, **_kwargs: pytest.fail("must not build on --skip-build")
    )

    rc = checker.main(["--skip-build", "--doc-dir", str(doc_dir), "-p", "finstack-quant-features"])
    assert rc == 0
    assert "clean (1 packages)" in capsys.readouterr().out

    # Undocumented reachable callable exits 1
    sample["index"]["1"]["docs"] = "No arguments section."
    json_file.write_text(json.dumps(sample))
    rc_bad_doc = checker.main(["--skip-build", "--doc-dir", str(doc_dir), "-p", "finstack-quant-features"])
    assert rc_bad_doc == 1
    assert "missing # Arguments section" in capsys.readouterr().err

    # Missing root under includes_private=True exits 2 (fail closed)
    del sample["index"]["0"]
    json_file.write_text(json.dumps(sample))
    rc_missing_root = checker.main(["--skip-build", "--doc-dir", str(doc_dir), "-p", "finstack-quant-features"])
    assert rc_missing_root == 2
    assert "missing root module" in capsys.readouterr().err

    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    assert checker.resolve_target_dir({"target_directory": "/repo/target"}) == Path("/repo/target/rustdoc-json")
    monkeypatch.setenv("CARGO_TARGET_DIR", "/repo/target/rustdoc-json")
    assert checker.resolve_target_dir({"target_directory": "/repo/target/rustdoc-json"}) == Path(
        "/repo/target/rustdoc-json"
    )


def test_checker_does_not_invoke_cargo_public_api() -> None:
    """The single-pass checker must never invoke cargo-public-api."""
    source = Path(checker.__file__).read_text()
    assert "public-api" not in source
    assert "cargo_public_api" not in source
