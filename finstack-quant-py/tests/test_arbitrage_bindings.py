"""Behavioral contracts for volatility-surface arbitrage bindings."""

import pytest

from finstack_quant.core.market_data import VolSurface
from finstack_quant.models.volatility import ArbitrageReport, check_surface, check_surface_grid


def test_surface_report_keys_match_stub_contract() -> None:
    report = check_surface_grid(
        [0.5, 1.0],
        [90.0, 100.0, 110.0],
        vols=[[0.20, 0.19, 0.20], [0.21, 0.20, 0.21]],
        forward_prices=[100.0],
    )

    assert report.status == "passed"
    assert report.total_violations == 0
    # The count maps are the sparse Rust `counts_by_*` maps: a clean surface has none.
    assert all(entry["status"] == "passed" for entry in report.coverage)
    assert report.counts_by_type == {}

    # Violation rows are the serde form of the Rust `ArbitrageViolation`.
    expected_violation_keys = {
        "violation_type",
        "location",
        "magnitude",
        "description",
    }
    assert all(set(violation) == expected_violation_keys for violation in report.violations)
    assert report.to_pandas().empty
    assert type(report).from_json(report.to_json()).status == "passed"


def _surface(vols: list[list[float]], **kwargs: str) -> VolSurface:
    opts = {
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        **kwargs,
    }
    return VolSurface("SPX-VOL", [1.0, 2.0], [90.0, 100.0, 110.0], vols, **opts)


def test_check_surface_passes_a_flat_surface_with_a_partial_config() -> None:
    surface = _surface([[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]])

    report = check_surface(surface, {"forward_prices": [100.0]})

    assert report.status == "passed"
    assert report.total_violations == 0
    assert report.vol_surface_id == "SPX-VOL"
    # JSON text of the same serde shape is refused.
    with pytest.raises(ValueError, match="invalid ArbitrageCheckConfig: invalid type: string"):
        check_surface(surface, '{"forward_prices": [100.0]}')


def test_check_surface_reports_a_butterfly_violation() -> None:
    # A spike in the middle strike makes call prices concave in strike.
    surface = _surface([[0.2, 0.6, 0.2], [0.2, 0.6, 0.2]])

    report = check_surface(
        surface,
        {"forward_prices": [100.0], "check_calendar_spread": False, "check_local_vol_density": False},
    )

    assert report.status == "failed"
    assert report.counts_by_type.get("butterfly", 0) > 0
    assert set(report.counts_by_type) == {"butterfly"}


def test_known_vertical_breach_precedes_incomplete_density_and_calendar_coverage() -> None:
    def screen(high_strike_vol: float) -> ArbitrageReport:
        surface = VolSurface(
            "SPREAD",
            [1.0],
            [100.0, 110.0],
            [[0.1, high_strike_vol]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )
        return check_surface(surface, {"forward_prices": [100.0], "check_call_price_spreads": True})

    assert screen(0.1).status == "incomplete"
    failed = screen(0.5)
    assert failed.status == "failed"
    assert failed.counts_by_type["vertical_spread"] == 1
    assert any(c["status"] == "incomplete" for c in failed.coverage)


def test_check_surface_rejects_missing_forwards_normal_quotes_and_unknown_fields() -> None:
    lognormal = _surface([[0.2, 0.2, 0.2], [0.2, 0.2, 0.2]])
    normal = _surface([[0.01, 0.01, 0.01], [0.01, 0.01, 0.01]], quote_type="normal")

    with pytest.raises(ValueError, match="forward prices are required"):
        check_surface(lognormal, {})
    with pytest.raises(ValueError, match="stores 'normal' quotes"):
        check_surface(normal, {"forward_prices": [100.0]})
    with pytest.raises(ValueError, match="unknown field"):
        check_surface(lognormal, {"forward_prices": [100.0], "forwards": [100.0]})
