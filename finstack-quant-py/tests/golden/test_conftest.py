"""Smoke tests for golden pytest helpers."""

from __future__ import annotations

from collections.abc import Iterator
from copy import deepcopy
import csv
import json
from pathlib import Path

import pytest

from . import conftest as golden_conftest
from .conftest import (
    DATA_ROOTS,
    discover_fixtures,
    fixture_path,
    validate_fixture,
)
from .schema import GoldenFixture, ToleranceEntry
from .tolerance import compare


def test_fixture_path_pricing() -> None:
    path = fixture_path("pricing/quantlib/irs/foo.json")
    assert path.parts[-4:] == ("pricing", "quantlib", "irs", "foo.json")
    assert "valuations" in str(path)


def test_fixture_path_unknown_domain_raises() -> None:
    with pytest.raises(ValueError, match="known top-level domain"):
        fixture_path("bogus/foo.json")


def test_discover_fixtures_empty_dir() -> None:
    assert discover_fixtures("pricing/nonexistent") == []


def test_discover_pricing_product_across_golden_types() -> None:
    fixtures = discover_fixtures("pricing/fra")

    assert "pricing/bloomberg/fra/usd_fra_3x6.json" in fixtures
    assert "pricing/quantlib/fra/usd_fra_3x6_quantlib.json" in fixtures


def test_abs_or_rel_tolerances_allow_either_by_default() -> None:
    result = compare("npv", 1_000_000.5, 1_000_000.0, ToleranceEntry(abs=0.01, rel=1e-6))

    assert result.passed


def test_abs_or_rel_tolerance_does_not_require_explicit_reason() -> None:
    result = compare(
        "npv",
        1_000_000.5,
        1_000_000.0,
        ToleranceEntry(
            abs=0.01,
            rel=1e-6,
            tolerance_reason="abs-or-rel tolerance reflects vendor screen rounding",
        ),
    )

    assert result.passed


def test_zero_risk_metric_requires_tolerance_reason() -> None:
    path, fixture = _deposit_fixture()
    fixture.expected["dv01"] = 0.0
    fixture.tolerances["dv01"] = ToleranceEntry(abs=1e-9)

    with pytest.raises(AssertionError, match="dv01"):
        validate_fixture(path, fixture)


@pytest.mark.parametrize(
    "selectors",
    [{"npv": "discounting"}, {"typo": "discounting"}, {"dv01": "typo"}],
)
def test_pricing_validation_rejects_invalid_metric_models(selectors: dict[str, str]) -> None:
    path, fixture = _deposit_fixture()
    fixture.body["metric_models"] = selectors

    with pytest.raises(AssertionError, match="metric_models"):
        validate_fixture(path, fixture)


def test_pricing_validation_rejects_invalid_instrument(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    source, fixture = _deposit_fixture()
    validate_fixture(source, fixture)
    raw = json.loads(source.read_text())
    raw["instrument"]["instrument"]["spec"].clear()
    relative = source.relative_to(DATA_ROOTS["pricing"])
    path = tmp_path / relative
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(raw))
    monkeypatch.setitem(DATA_ROOTS, "pricing", tmp_path)
    with pytest.raises(AssertionError, match=r"instrument_json failed instrument\.schema\.json validation"):
        golden_conftest.run_golden(relative.as_posix())


def test_pricing_validation_rejects_unknown_metric_name() -> None:
    path, fixture = _deposit_fixture()
    fixture.expected = {"npv": 1.0, "dv01x": 1.0}
    fixture.tolerances = {metric: ToleranceEntry(abs=1e-9) for metric in fixture.expected}

    with pytest.raises(AssertionError, match="dv01x"):
        validate_fixture(path, fixture)


def test_pricing_validation_allows_dynamic_metric_keys_from_requested_base_metric() -> None:
    path, fixture = _deposit_fixture()
    fixture.expected = {"npv": 1.0, "dv01": 1.0, "bucketed_dv01::USD-OIS::1y": 1.0}
    fixture.tolerances = {metric: ToleranceEntry(abs=1e-9) for metric in fixture.expected}

    validate_fixture(path, fixture)


def test_manual_screenshot_paths_must_stay_under_screenshots_directory() -> None:
    path = DATA_ROOTS["pricing"] / "pricing/bloomberg/cap_floor/usd_cap_5y_atm_black.json"
    fixture = GoldenFixture.from_path(path)
    fixture.metadata.screenshots[0].path = "../cap_floor/usd_cap_5y_atm_black.json"

    with pytest.raises(AssertionError, match="screenshots/"):
        validate_fixture(path, fixture)


def test_pricing_validation_rejects_inconsistent_swaption_underlying_tenor() -> None:
    path = DATA_ROOTS["pricing"] / "pricing/regression_goldens/swaption/usd_swaption_normal_vol_self_test.json"
    fixture = GoldenFixture.from_path(path)
    fixture.body = deepcopy(fixture.body)
    spec = fixture.body["instrument"]["instrument"]["spec"]
    spec["underlying_fixed_leg"]["end"] = "2031-05-05"

    with pytest.raises(AssertionError, match="swaption"):
        validate_fixture(path, fixture)


@pytest.fixture
def comparison_report(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """Keep comparison-policy probes out of the analyst's pricing report."""
    monkeypatch.setattr(golden_conftest, "WORKSPACE_ROOT", tmp_path)
    return tmp_path / "target/golden-reports/golden-comparisons.csv"


def _compare_samples(samples: dict[str, float], allowed: tuple[str, ...]) -> None:
    # Dimensionless comparator inputs. An error of 100 is exactly on the recorded limit.
    golden_conftest._compare_metrics(
        "pricing/control.json",
        {"second": 2.0, "first": 1.0},
        {"first": ToleranceEntry(abs=0.001), "second": ToleranceEntry(abs=0.001)},
        samples,
        {key: _unresolved_entry(key) for key in allowed},
    )


def test_allowlisted_metric_mismatch_is_reported_not_fatal(comparison_report: Path) -> None:
    with pytest.warns(golden_conftest.ExpectedUnresolvedWarning, match=r"pricing/control.json::first:"):
        _compare_samples({"first": 101.0, "second": 2.0}, ("first",))
    with comparison_report.open(newline="") as report:
        first, second = csv.DictReader(report)
    assert (first["metric"], first["actual"], first["passed"]) == ("first", "101.000000000000", "false")
    assert (second["metric"], second["passed"]) == ("second", "true")


@pytest.mark.usefixtures("comparison_report")
def test_allowlist_cannot_hide_a_larger_or_nonfinite_gap() -> None:
    for sample in (102.0, -100.0, float("nan"), float("inf"), float("-inf")):
        with pytest.raises(AssertionError, match=r"outside documented gap[\s\S]*metric: first"):
            _compare_samples({"first": sample, "second": 2.0}, ("first",))


@pytest.mark.usefixtures("comparison_report")
def test_allowlisted_metric_pass_is_stale_and_fails() -> None:
    with pytest.raises(AssertionError, match=r"stale.*first"):
        _compare_samples({"first": 1.0, "second": 2.0}, ("first",))


@pytest.mark.usefixtures("comparison_report")
def test_unrelated_metric_mismatch_remains_fatal() -> None:
    with (
        pytest.warns(golden_conftest.ExpectedUnresolvedWarning, match="::first:"),
        pytest.raises(AssertionError, match="metric: second"),
    ):
        _compare_samples({"first": 101.0, "second": 102.0}, ("first",))


@pytest.fixture
def allowlist_path(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> Iterator[Path]:
    path = tmp_path / "known_benchmark_discrepancies.json"
    monkeypatch.setattr(golden_conftest, "KNOWN_NON_EXECUTABLE_PATH", path)
    monkeypatch.delenv("GOLDEN_IGNORE_NON_EXECUTABLE", raising=False)
    golden_conftest._known_unresolved_metrics.cache_clear()
    try:
        yield path
    finally:
        golden_conftest._known_unresolved_metrics.cache_clear()


def test_invalid_allowlisted_metric_fails(allowlist_path: Path) -> None:
    payload = _valid_allowlist_payload()
    payload["fixtures"][0]["metrics"][0]["metric"] = "not_a_metric"
    allowlist_path.write_text(json.dumps(payload))
    with pytest.raises(AssertionError, match=r"not_a_metric.*not expected"):
        golden_conftest.run_golden(payload["fixtures"][0]["path"])


def test_allowlist_never_suppresses_execution_errors(allowlist_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    payload = _valid_allowlist_payload()
    allowlist_path.write_text(json.dumps(payload))
    relative = payload["fixtures"][0]["path"]
    raw = json.loads(fixture_path(relative).read_text())
    raw["instrument"]["instrument"]["spec"]["discount_curve_id"] = "MISSING-OIS"
    path = allowlist_path.parent / relative
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(raw))
    monkeypatch.setitem(DATA_ROOTS, "pricing", allowlist_path.parent)
    assert "npv" in golden_conftest._known_unresolved_metrics()[relative]
    with pytest.raises(KeyError, match="MISSING-OIS"):
        golden_conftest.run_golden(relative)


def test_missing_allowlisted_fixture_fails_stale(allowlist_path: Path) -> None:
    payload = _valid_allowlist_payload()
    payload["fixtures"][0]["path"] = "pricing/deposit/does_not_exist.json"
    allowlist_path.write_text(json.dumps(payload))
    with pytest.raises(AssertionError, match="fixture does not exist"):
        golden_conftest._known_unresolved_metrics()


@pytest.mark.parametrize(
    ("scope", "payload"),
    [
        (
            "root",
            {
                "description": "test",
                "fixtures": [],
                "unknown": True,
            },
        ),
        (
            "fixture",
            {
                "description": "test",
                "fixtures": [
                    {
                        "path": "pricing/deposit/usd_deposit_3m.json",
                        "description": "test fixture",
                        "metrics": [],
                        "unknown": True,
                    }
                ],
            },
        ),
        (
            "metric",
            {
                "description": "test",
                "fixtures": [
                    {
                        "path": "pricing/deposit/usd_deposit_3m.json",
                        "description": "test fixture",
                        "metrics": [
                            {
                                "metric": "npv",
                                "reason": "known independent benchmark gap",
                                "evidence": "expected 1, actual 2",
                                "unknown": True,
                            }
                        ],
                    }
                ],
            },
        ),
    ],
)
def test_unresolved_parser_rejects_unknown_fields(scope: str, payload: object) -> None:
    with pytest.raises(AssertionError, match=rf"unknown {scope} field"):
        golden_conftest._parse_unresolved_allowlist(payload)


def test_unresolved_parser_rejects_blank_required_strings() -> None:
    mutations = [
        ("root description", lambda payload: payload.__setitem__("description", " ")),
        ("fixture path", lambda payload: payload["fixtures"][0].__setitem__("path", "")),
        (
            "fixture description",
            lambda payload: payload["fixtures"][0].__setitem__("description", " "),
        ),
        (
            "metric",
            lambda payload: payload["fixtures"][0]["metrics"][0].__setitem__("metric", ""),
        ),
        (
            "reason",
            lambda payload: payload["fixtures"][0]["metrics"][0].__setitem__("reason", " "),
        ),
        (
            "evidence",
            lambda payload: payload["fixtures"][0]["metrics"][0].__setitem__("evidence", ""),
        ),
    ]
    for _label, mutate in mutations:
        payload = _valid_allowlist_payload()
        mutate(payload)
        with pytest.raises(AssertionError, match="non-empty string"):
            golden_conftest._parse_unresolved_allowlist(payload)


def test_unresolved_parser_rejects_invalid_types() -> None:
    payloads: list[object] = [
        [],
        {"description": "test", "fixtures": {}},
        {"description": "test", "fixtures": [1]},
        {
            "description": "test",
            "fixtures": [
                {
                    "path": "pricing/deposit/usd_deposit_3m.json",
                    "description": "test fixture",
                    "metrics": {},
                }
            ],
        },
        {
            "description": "test",
            "fixtures": [
                {
                    "path": "pricing/deposit/usd_deposit_3m.json",
                    "description": "test fixture",
                    "metrics": [1],
                }
            ],
        },
    ]
    for payload in payloads:
        with pytest.raises(TypeError):
            golden_conftest._parse_unresolved_allowlist(payload)


def test_unresolved_parser_requires_a_positive_finite_gap() -> None:
    payload = _valid_allowlist_payload()
    metric = payload["fixtures"][0]["metrics"][0]
    for invalid in (None, True, "1", -1, 0, float("inf"), float("nan")):
        metric["max_abs_diff"] = invalid
        with pytest.raises(ValueError, match="max_abs_diff"):
            golden_conftest._parse_unresolved_allowlist(payload)


def test_unresolved_parser_rejects_duplicate_fixture_and_metric_entries() -> None:
    duplicate_fixture = _valid_allowlist_payload()
    duplicate_fixture["fixtures"].append(deepcopy(duplicate_fixture["fixtures"][0]))
    with pytest.raises(AssertionError, match="duplicate unresolved fixture"):
        golden_conftest._parse_unresolved_allowlist(duplicate_fixture)

    duplicate_metric = _valid_allowlist_payload()
    duplicate_metric["fixtures"][0]["metrics"].append(deepcopy(duplicate_metric["fixtures"][0]["metrics"][0]))
    with pytest.raises(AssertionError, match="duplicate unresolved metric"):
        golden_conftest._parse_unresolved_allowlist(duplicate_metric)


@pytest.mark.parametrize(
    ("value", "expected"),
    [
        (None, False),
        ("", False),
        ("0", False),
        ("false", False),
        ("FALSE", False),
        ("1", True),
        ("true", True),
        ("YES", True),
        ("on", True),
    ],
)
def test_strict_mode_env_truthiness(monkeypatch: pytest.MonkeyPatch, value: str | None, expected: bool) -> None:
    if value is None:
        monkeypatch.delenv("GOLDEN_IGNORE_NON_EXECUTABLE", raising=False)
    else:
        monkeypatch.setenv("GOLDEN_IGNORE_NON_EXECUTABLE", value)
    assert golden_conftest._strict_golden_mode_enabled() is expected


@pytest.mark.usefixtures("comparison_report")
def test_multiple_unresolved_warnings_are_sorted_by_metric() -> None:
    with pytest.warns(golden_conftest.ExpectedUnresolvedWarning) as captured:
        _compare_samples({"second": 102.0, "first": 101.0}, ("second", "first"))
    first, second = captured
    assert "::first:" in str(first.message)
    assert "::second:" in str(second.message)


@pytest.mark.usefixtures("comparison_report")
def test_metric_the_runner_did_not_produce_is_fatal() -> None:
    with pytest.raises(AssertionError, match="runner did not produce metric 'first'"):
        _compare_samples({"second": 2.0}, ("first",))


def _deposit_fixture() -> tuple[Path, GoldenFixture]:
    path = DATA_ROOTS["pricing"] / "pricing/quantlib/deposit/usd_deposit_3m.json"
    fixture = GoldenFixture.from_path(path)
    fixture.body = deepcopy(fixture.body)
    return path, fixture


def _valid_allowlist_payload() -> dict:
    return {
        "description": "test allowlist",
        "fixtures": [
            {
                "path": "pricing/quantlib/deposit/usd_deposit_3m.json",
                "description": "test fixture",
                "metrics": [
                    {
                        "metric": "npv",
                        "reason": "known benchmark gap",
                        "evidence": "expected 1, actual 2",
                        "max_abs_diff": 1.0,
                    }
                ],
            }
        ],
    }


def _unresolved_entry(metric: str) -> golden_conftest.UnresolvedMetric:
    return golden_conftest.UnresolvedMetric(
        metric=metric,
        reason="known independent benchmark gap",
        evidence="absolute difference up to 100",
        max_abs_diff=100.0,
    )


@pytest.mark.parametrize("actual", [1.01, 0.99, float("nan"), float("inf"), float("-inf")])
def test_comparison_rejects_out_of_tolerance_and_nonfinite_results(actual: float) -> None:
    result = compare("npv", actual, 1.0, ToleranceEntry(abs=0.001, rel=0.001))
    assert not result.passed
    assert "metric: npv" in result.failure_message("fixture.json")
