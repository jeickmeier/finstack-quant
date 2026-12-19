"""Tests for the generated-schema residue lints.

These lints exist to stop three defects that shipped undetected once already, so
each one is tested both ways: it must fire on the shape it targets and stay
silent on the legitimate shapes that resemble it.
"""

from __future__ import annotations

from collections.abc import Callable
import importlib.util
import json
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "codegen" / "check_schema_residue.py"
_SPEC = importlib.util.spec_from_file_location("check_schema_residue", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)

_ARTIFACT = _MODULE.ROOT / "finstack-quant/example/schemas/example/1/example.schema.json"


def test_positional_name_fires_on_schemars_collision_suffix() -> None:
    """A `Foo`/`Foo2` pair in one artifact is a schemars collision."""
    findings = _MODULE.positional_schema_name_findings([(_ARTIFACT, {"$defs": {"AssetType": {}, "AssetType2": {}}})])
    assert len(findings) == 1
    assert "'AssetType2'" in findings[0]


def test_positional_name_allows_names_that_genuinely_end_in_digits() -> None:
    """Names whose stem is not a sibling definition are legitimate."""
    # `Iso4217`/`Sha256`/`Target2` are real names, not collision suffixes: their
    # stems are not themselves definitions.
    findings = _MODULE.positional_schema_name_findings([
        (_ARTIFACT, {"$defs": {"Iso4217": {}, "Sha256": {}, "Target2": {}}})
    ])
    assert findings == []


def test_enum_spelling_fires_on_separator_typo_in_a_description() -> None:
    """Prose promising `act/360` where only `act_360` is accepted is a defect."""
    document = {
        "description": "Supported values include `act/360` and `30/360`.",
        "$defs": {"DayCount": {"oneOf": [{"const": "act_360"}, {"const": "30_360"}]}},
    }
    findings = _MODULE.undeclared_enum_spelling_findings([(_ARTIFACT, document)])
    assert len(findings) == 2
    assert any("'act/360'" in finding and "'act_360'" in finding for finding in findings)


def test_enum_spelling_allows_prose_citing_a_rust_variant_name() -> None:
    """Case differences name the Rust variant and stay legal."""
    # Doc comments legitimately name the Rust variant (`ZSpread`) alongside the
    # wire spelling (`z_spread`); case is what distinguishes the two.
    document = {
        "description": "The `ZSpread` variant serializes as `z_spread`.",
        "$defs": {"Measure": {"enum": ["z_spread"]}},
    }
    assert _MODULE.undeclared_enum_spelling_findings([(_ARTIFACT, document)]) == []


@pytest.fixture
def schema_batch(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Callable:
    """Run each batch in an isolated schema tree and return the worker's definition map."""
    monkeypatch.setattr(_MODULE, "ROOT", tmp_path)

    def scan(files: dict[str, dict]) -> dict[str, dict[bytes, str]]:
        jobs = []
        for index, (filename, definitions) in enumerate(files.items()):
            path = tmp_path / filename
            path.write_text(json.dumps({"$defs": definitions}), encoding="utf-8")
            jobs.append((index, path, False, False, True))
        return _MODULE._scan_batch_worker(jobs)[-1]

    return scan


def test_conflicting_definitions_fire_when_one_name_means_two_things(schema_batch: Callable) -> None:
    """Both the worker and the parent keep the earliest owner of each distinct definition."""
    full = {"Severity": {"enum": ["info", "warning", "error"]}}
    limited = {"Severity": {"enum": ["error", "warning"]}}
    files = {"z.schema.json": full, "b.schema.json": limited, "a.schema.json": full}
    expected = [
        "`$defs` name 'Severity' describes 2 different types "
        "(a.schema.json; b.schema.json): rename all but one with #[schemars(rename = ...)]"
    ]
    assert _MODULE._conflicting_definitions([schema_batch(files)]) == expected
    batches = [schema_batch({name: body}) for name, body in files.items()]
    assert _MODULE._conflicting_definitions(batches) == expected
    assert _MODULE._conflicting_definitions(batches[::-1]) == expected


def test_conflicting_definitions_tolerate_externalized_versus_inlined_refs(schema_batch: Callable) -> None:
    """A shared definition may use local and published reference targets."""
    local = {"properties": {"id": {"$ref": "#/$defs/Id"}}, "required": ["id"]}
    published = {
        "required": ["id"],
        "properties": {"id": {"$ref": "https://finstack_quant.dev/schemas/common/1/id.schema.json"}},
    }
    assert (
        _MODULE._conflicting_definitions([
            schema_batch({"local.schema.json": {"Deposit": local}}),
            schema_batch({"published.schema.json": {"Deposit": published}}),
        ])
        == []
    )


def test_checked_in_artifacts_are_clean() -> None:
    """The shipped corpus must satisfy every lint above."""
    artifacts = _MODULE.schema_artifacts()
    assert artifacts, "expected checked-in schema artifacts to lint against"
    jobs = [(index, path, False, False, True) for index, path in enumerate(artifacts)]
    *_, positions, spellings, definitions = _MODULE._scan_batch_worker(jobs)
    assert positions == []
    assert spellings == []
    assert _MODULE._conflicting_definitions([definitions]) == []


# One text per prefiltered pattern that the full expression must flag, kept in
# a fixture so the residue check does not flag this test. Each prefilter must
# match inside every such match, or it would skip a file that holds real residue.
_PREFILTER_POSITIVES = json.loads(
    (Path(__file__).parent / "fixtures/residue_prefilter_positives.json").read_text(encoding="utf-8")
)


def test_every_prefilter_is_contained_in_every_match() -> None:
    """A prefilter that misses a real match would silently disable its check."""
    prefiltered = [
        forbidden
        for group in (_MODULE.FORBIDDEN, _MODULE.DIRECT_CONSUMER_FORBIDDEN, _MODULE.BINDING_FORBIDDEN)
        for forbidden in group
        if forbidden.prefilter is not None
    ]
    assert {forbidden.label for forbidden in prefiltered} == set(_PREFILTER_POSITIVES)
    for forbidden in prefiltered:
        text = _PREFILTER_POSITIVES[forbidden.label]
        matches = list(forbidden.expression.finditer(text))
        assert matches, f"{forbidden.label}: positive example does not match"
        for match in matches:
            assert forbidden.prefilter.search(match.group(0)), f"{forbidden.label}: prefilter misses {match.group(0)!r}"
        assert [match.span() for match in forbidden.finditer(text)] == [match.span() for match in matches]


def test_prefilter_skips_files_it_rules_out() -> None:
    """A file without the prefilter's piece is not scanned at all."""
    forbidden = next(item for item in _MODULE.FORBIDDEN if item.label == "retired skipped-path field")
    assert list(forbidden.finditer("fn unrelated() {}")) == []


def test_unified_quoted_scanner_matches_exact_direct_consumer_patterns() -> None:
    """Escaped and adjacent quoted strings must match the exact direct-consumer regexes."""
    dummy = _MODULE.ROOT / "docs/dummy.md"
    type_key = "ty" + "pe"
    freq_key = "fr" + "eq"
    act360 = "Act" + "360"
    btype = "behavior" + "_type"
    mkey = "model" + "_key"
    ccy_key = "notional" + "_ccy"
    bps_key = "spread" + "_bps"
    samples = (
        f'{{"x": "prefix\\"{freq_key}\\": 1"}}',
        f'{{"x": "foo\\"{act360}\\""}}',
        f'"{act360}""{act360}"',
        f'"{act360}"{act360}"',
        f'{{"{type_key}":"EquityOption","{btype}":1,"{mkey}":"Black76","{ccy_key}":"USD","{bps_key}":50}}',
    )
    for sample in samples:
        assert _MODULE._contract_contents_findings(dummy, sample) == _MODULE._pattern_findings(
            dummy, sample, _MODULE.DIRECT_CONSUMER_FORBIDDEN, skip_rejection_tests=True
        )


def test_conflicting_definitions_distinguish_containers_and_scalar_types(schema_batch: Callable) -> None:
    """Canonical JSON distinguishes containers, integer, Boolean, float and both signs of zero."""
    batches = [
        schema_batch({
            "x.schema.json": {"Container": {"const": {}}, "Number": {"const": 1}, "Zero": {"const": -0.0}},
            "y.schema.json": {"Container": {"const": []}, "Number": {"const": True}, "Zero": {"const": 0.0}},
        }),
        schema_batch({"z.schema.json": {"Number": {"const": 1.0}}}),
    ]
    assert _MODULE._conflicting_definitions(batches) == [
        f"`$defs` name '{name}' describes {count} different types ({owners}): "
        "rename all but one with #[schemars(rename = ...)]"
        for name, count, owners in (
            ("Container", 2, "x.schema.json; y.schema.json"),
            ("Number", 3, "x.schema.json; y.schema.json; z.schema.json"),
            ("Zero", 2, "x.schema.json; y.schema.json"),
        )
    ]


def test_asymmetric_bounded_adapter_fires_for_all_six_pairs() -> None:
    """Every bounded adapter catches deserialize_with without matching serialize_with."""
    relative = "finstack-quant/demo/src/lib.rs"
    for deserialize_name, serialize_name in _MODULE._BOUNDED_ADAPTER_PAIRS.items():
        for qualifier in ("", "finstack_quant_core::wire::"):
            source = (
                "pub struct Sample {\n"
                f'    #[serde(deserialize_with = "{qualifier}{deserialize_name}")]\n'
                "    pub value: f64,\n"
                "}\n"
            )
            findings = _MODULE._asymmetric_bounded_adapter_in_contents(relative, source)
            assert len(findings) == 1, f"{qualifier}{deserialize_name}: {findings}"
            assert f"uses {deserialize_name} without {serialize_name}" in findings[0]


def test_symmetric_bounded_adapter_multiline_and_stacked_attributes_stay_silent() -> None:
    """Paired serialize_with and deserialize_with stay silent across multiline and stacked attributes."""
    relative = "finstack-quant/demo/src/lib.rs"
    multiline = (
        "pub struct Sample {\n"
        "    #[serde(\n"
        '        serialize_with = "crate::wire::serialize_positive_f64",\n'
        '        deserialize_with = "crate::wire::deserialize_positive_f64"\n'
        "    )]\n"
        '    #[schemars(with = "f64")]\n'
        "    pub strike: f64,\n"
        "}\n"
    )
    stacked = (
        "pub struct Sample {\n"
        '    #[serde(deserialize_with = "finstack_quant_core::wire::deserialize_correlation")]\n'
        '    #[serde(serialize_with = "finstack_quant_core::wire::serialize_correlation")]\n'
        "    pub rho: f64,\n"
        "}\n"
    )
    assert _MODULE._asymmetric_bounded_adapter_in_contents(relative, multiline) == []
    assert _MODULE._asymmetric_bounded_adapter_in_contents(relative, stacked) == []


def test_bounded_adapter_word_boundaries_do_not_collide_with_suffixed_helpers() -> None:
    """Custom helpers sharing a prefix (e.g. deserialize_correlation_matrix) do not false-positive."""
    relative = "finstack-quant/demo/src/lib.rs"
    source = (
        "pub struct MatrixSample {\n"
        "    #[serde(\n"
        '        deserialize_with = "deserialize_correlation_matrix",\n'
        '        serialize_with = "serialize_correlation_matrix"\n'
        "    )]\n"
        "    pub matrix: Vec<Vec<f64>>,\n"
        "}\n"
    )
    assert _MODULE._asymmetric_bounded_adapter_in_contents(relative, source) == []
