"""Dupire local volatility: the `LocalVolSurface` class and the `local_vol` path process."""

import json
from pathlib import Path
import pickle

import pytest

from finstack_quant.core.market_data import VolSurface
from finstack_quant.models import bs_price
from finstack_quant.models.monte_carlo import simulate_paths
from finstack_quant.models.volatility import LocalVolSurface

EXPIRIES = [0.25, 0.5, 1.0, 2.0]
STRIKES = [80.0, 90.0, 100.0, 110.0, 120.0]
SMILE = [0.24, 0.22, 0.20, 0.19, 0.185]
FORWARDS = [100.5, 101.0, 102.0, 104.0]


def test_svi_wide_geometry_keeps_finite_variance() -> None:
    from finstack_quant.models.volatility import SviParams

    for rho, variance, vol in (
        (0.5, 0.9142135623730951, 0.9561451575849219),
        (-0.5, 1.9142135623730951, 1.3835510696656972),
    ):
        params = SviParams(0.0, 1e-308, rho, 1e308, 1e308)
        assert params.total_variance(0.0) == pytest.approx(variance, abs=1e-15)
        assert params.implied_vol(0.0, 1.0) == pytest.approx(vol, abs=1e-15)


def _skew() -> VolSurface:
    return VolSurface(
        "SKEW",
        EXPIRIES,
        STRIKES,
        [SMILE] * len(EXPIRIES),
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )


def _flat(vol: float = 0.2) -> VolSurface:
    return VolSurface(
        "FLAT",
        EXPIRIES,
        STRIKES,
        [[vol] * len(STRIKES)] * len(EXPIRIES),
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )


def test_flat_implied_vol_is_its_own_local_vol() -> None:
    local = LocalVolSurface.from_implied_vol(_flat(), FORWARDS, "flat", None, None)

    assert local.grid_shape == (4, 5)
    assert local.expiries == EXPIRIES
    assert local.strikes == STRIKES
    assert len(local.local_vols) == 20
    assert all(abs(vol - 0.2) < 1e-12 for vol in local.local_vols)
    assert abs(local.value(0.7, 93.0, "flat") - 0.2) < 1e-12
    # Flat outside the grid.
    assert local.value(9.0, 500.0, "flat") == local.local_vols[-1]


def test_calibration_replays_term_structure_and_simulates_at_hidden_tenors() -> None:
    market = VolSurface(
        "TERM",
        [1.0, 2.0],
        [90.0, 100.0, 110.0],
        [[0.2] * 3, [0.15] * 3],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    calibrated = LocalVolSurface.calibrate(market, 100.0, [100.0, 100.0], [0.98, 0.95], 1e-10)
    assert calibrated.kind == "calibrated"
    assert calibrated.value(0.0, 100.0, "flat") == pytest.approx(0.2)
    assert calibrated.value(1.0, 100.0, "flat") == pytest.approx(0.07071067811865475)
    assert LocalVolSurface.from_json(calibrated.to_json()).to_json() == calibrated.to_json()

    skew = LocalVolSurface.calibrate(_skew(), 100.0, [100.0] * 4, [1.0] * 4, 0.03)

    def paths(grid: LocalVolSurface, times: list[float]) -> list[float]:
        result = simulate_paths({
            "process": {
                "type": "local_vol",
                "boundary": "flat",
                "r": 0.0,
                "q": 0.0,
                "surface": json.loads(grid.to_json()),
            },
            "scheme": "log_euler",
            "use_parallel": False,
            "initial_state": [100.0],
            "time_grid": {"type": "times", "times": times},
            "num_paths": 4,
            "seed": "813",
            "antithetic": True,
        })
        assert result.times == times
        return result.values[len(times) - 1 :: len(times)]

    assert paths(skew, [0.0, 2.0]) == paths(skew, [0.0, *EXPIRIES])
    diagnostic = LocalVolSurface.from_implied_vol(market, [100.0, 100.0], "flat", None, None)
    with pytest.raises(ValueError, match="pointwise"):
        paths(diagnostic, [0.0, 2.0])


def test_skewed_surface_has_a_steeper_local_skew() -> None:
    local = LocalVolSurface.from_implied_vol(_skew(), FORWARDS, "flat", None, None)

    assert local.value(1.0, 90.0, "flat") > 0.22
    assert local.value(1.0, 110.0, "flat") < 0.19
    assert local.value(1.0, 100.0, "flat") == local.local_vols[12]
    smoothed = LocalVolSurface.from_implied_vol(_skew(), FORWARDS, "flat", None, 10.0)
    assert smoothed.value(1.0, 80.0, "flat") < local.value(1.0, 80.0, "flat")
    assert smoothed.value(1.0, 120.0, "flat") > local.value(1.0, 120.0, "flat")
    with pytest.raises(ValueError, match="sigma_strikes"):
        LocalVolSurface.from_implied_vol(_skew(), FORWARDS, "flat", None, 0.0)


def test_explicit_grid_round_trips_and_tabulates() -> None:
    local = LocalVolSurface([1.0, 2.0], [100.0, 200.0], [0.1, 0.2, 0.3, 0.4])

    assert local.value(1.5, 150.0, "flat") == pytest.approx(0.25, abs=1e-15)
    assert json.loads(local.to_json()) == {
        "expiries": [1.0, 2.0],
        "strikes": [100.0, 200.0],
        "kind": "explicit",
        "local_vols": [0.1, 0.2, 0.3, 0.4],
    }
    pickled = pickle.loads(pickle.dumps(local))  # noqa: S301 - trusted in-process round trip
    for restored in (LocalVolSurface.from_json(local.to_json()), pickled):
        assert restored.to_json() == local.to_json()
    assert repr(local) == "LocalVolSurface(expiries=2, strikes=2)"

    frame = local.to_pandas()
    assert list(frame.columns) == ["expiry", "strike", "local_vol"]
    grid = frame.pivot(index="expiry", columns="strike", values="local_vol")
    assert list(grid.index) == [1.0, 2.0]
    assert list(grid.columns) == [100.0, 200.0]
    assert grid.loc[2.0, 100.0] == 0.3
    assert "<table" in (local._repr_html_() or "")
    # Same grid coordinates as the implied surface it came from.
    implied = _skew().to_pandas().pivot(index="expiry", columns="secondary_value", values="vol")
    extracted = (
        LocalVolSurface
        .from_implied_vol(_skew(), FORWARDS, "flat", None, None)
        .to_pandas()
        .pivot(index="expiry", columns="strike", values="local_vol")
    )
    assert list(extracted.index) == list(implied.index)
    assert list(extracted.columns) == list(implied.columns)


@pytest.mark.parametrize(
    ("expiries", "strikes", "vols"),
    [
        ([], [100.0], []),
        ([2.0, 1.0], [100.0], [0.2, 0.2]),
        ([1.0], [0.0, 100.0], [0.2, 0.2]),
        ([1.0], [100.0, 110.0], [0.2]),
        ([1.0], [100.0, 110.0], [0.2, -0.1]),
    ],
)
def test_invalid_grids_are_value_errors(expiries: list[float], strikes: list[float], vols: list[float]) -> None:
    with pytest.raises(ValueError, match="LocalVolSurface"):
        LocalVolSurface(expiries, strikes, vols)


def test_invalid_json_is_a_value_error() -> None:
    with pytest.raises(ValueError, match="invalid LocalVolSurface JSON"):
        LocalVolSurface.from_json('{"expiries": [1.0], "strikes": [100.0], "local_vols": [0.2], "extra": 1}')
    with pytest.raises(ValueError, match="invalid LocalVolSurface JSON"):
        LocalVolSurface.from_json('{"expiries": [1.0], "strikes": [100.0], "local_vols": [-0.2]}')


def test_extraction_errors_are_value_errors() -> None:
    with pytest.raises(ValueError, match="one forward per expiry"):
        LocalVolSurface.from_implied_vol(_flat(), [100.0], "flat", None, None)
    with pytest.raises(ValueError, match="forwards must be finite and positive"):
        LocalVolSurface.from_implied_vol(_flat(), [100.0, 100.0, -1.0, 100.0], "flat", None, None)
    with pytest.raises(ValueError, match="sigma_strikes"):
        LocalVolSurface.from_implied_vol(_flat(), FORWARDS, "flat", None, -1.0)

    calendar = VolSurface(
        "BAD",
        [0.5, 1.0, 2.0],
        STRIKES,
        [[0.25] * 5, [0.25] * 5, [0.15] * 5],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    with pytest.raises(ValueError, match="calendar arbitrage"):
        LocalVolSurface.from_implied_vol(calendar, [100.0] * 3, "flat", None, None)
    butterfly = VolSurface(
        "BAD",
        [0.5, 1.0, 2.0],
        [70.0, 85.0, 100.0, 115.0, 130.0],
        [[0.20, 0.45, 0.20, 0.45, 0.20]] * 3,
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    with pytest.raises(ValueError, match="butterfly arbitrage"):
        LocalVolSurface.from_implied_vol(butterfly, [100.0] * 3, "flat", None, None)
    normal = VolSurface(
        "N",
        EXPIRIES,
        STRIKES,
        [SMILE] * 4,
        secondary_axis="strike",
        quote_type="normal",
        interpolation_mode="vol",
    )
    with pytest.raises(ValueError, match="stores 'normal' quotes"):
        LocalVolSurface.from_implied_vol(normal, FORWARDS, "flat", None, None)


def test_black_scholes_reference_price() -> None:
    exact = bs_price({
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.03,
        "dividend_yield": 0.01,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    })
    assert exact == pytest.approx(8.827321225352126, abs=1e-12)


def test_flat_local_vol_matches_seeded_gbm_spots() -> None:
    rate, div_yield, sigma, expiry = 0.03, 0.01, 0.2, 1.0
    flat = LocalVolSurface([0.5, 1.0], [50.0, 150.0], [sigma] * 4)
    paths = simulate_paths({
        "process": {
            "type": "local_vol",
            "boundary": "flat",
            "r": rate,
            "q": div_yield,
            "surface": json.loads(flat.to_json()),
        },
        "scheme": "log_euler",
        "use_parallel": False,
        "initial_state": [100.0],
        "time_grid": {"type": "uniform", "expiry": expiry, "num_steps": 10},
        "num_paths": 20_000,
        "seed": "11",
        "antithetic": True,
    })

    assert paths.factor_names == ["spot"]
    stride = len(paths.times)
    terminal = paths.values[stride - 1 :: stride]
    # Independent NumPy replay of Philox4x32-10 with seed 11, exact flat
    # GBM transitions and 20,000 antithetic pairs (first three pairs).
    assert paths.num_simulated_paths == len(terminal) == 40_000
    assert terminal[:6] == pytest.approx(
        [
            84.15997039738072,
            118.82133457013701,
            119.24285890733569,
            83.86246431554495,
            104.69075922108114,
            95.51941426733241,
        ],
        abs=1e-10,
    )

    with pytest.raises(ValueError, match="scheme 'exact' is not available for process 'local_vol'"):
        simulate_paths({
            "process": {
                "type": "local_vol",
                "boundary": "flat",
                "r": rate,
                "q": div_yield,
                "surface": json.loads(flat.to_json()),
            },
            "scheme": "exact",
            "use_parallel": False,
            "antithetic": False,
            "initial_state": [100.0],
            "time_grid": {"type": "uniform", "expiry": expiry, "num_steps": 2},
            "num_paths": 2,
            "seed": "1",
        })


def test_original_skew_quotes_match_discounted_black_call_premiums() -> None:
    spot, rate, dividend = 100.0, 0.04, 0.01
    times, strikes = [0.5, 1.0], [90.0, 100.0, 110.0]
    quotes = [[0.22, 0.20, 0.19], [0.23, 0.21, 0.20]]
    expected = json.loads((Path(__file__).parents[1] / "data/monte_carlo_references.json").read_text())["local_vol"]
    for i, t in enumerate(times):
        for j, strike in enumerate(strikes):
            pv = bs_price({
                "spot": spot,
                "strike": strike,
                "rate": rate,
                "dividend_yield": dividend,
                "volatility": quotes[i][j],
                "time_to_expiry": t,
                "option_type": "call",
            })
            assert pv == pytest.approx(expected["calls"][i][j], abs=1e-10)


def test_changing_forward_local_vol_matches_fitted_grid_and_seeded_paths() -> None:
    spot, rate, dividend = 100.0, 0.04, 0.01
    times, strikes = [0.5, 1.0], [90.0, 100.0, 110.0]
    quotes = [[0.22, 0.20, 0.19], [0.23, 0.21, 0.20]]
    expected = json.loads((Path(__file__).parents[1] / "data/monte_carlo_references.json").read_text())["local_vol"]
    market = VolSurface(
        "CARRY", times, strikes, quotes, secondary_axis="strike", quote_type="black_lognormal", interpolation_mode="vol"
    )
    budget = 0.02
    local = LocalVolSurface.calibrate(market, spot, expected["forwards"], expected["discounts"], budget)
    assert local.local_vols == pytest.approx(expected["nodes"], abs=0.001)
    buckets = [(0.0, 90.0), (0.0, 100.0), (0.0, 110.0), (0.5, 90.0), (0.5, 100.0), (0.5, 110.0)]
    for node, (start, strike) in zip(expected["nodes"], buckets, strict=True):
        assert local.value(start, strike, "flat") == pytest.approx(node, abs=0.001)
    paths = simulate_paths({
        "process": {
            "type": "local_vol",
            "boundary": "flat",
            "r": rate,
            "q": dividend,
            "surface": json.loads(local.to_json()),
        },
        "scheme": "log_euler",
        "use_parallel": False,
        "initial_state": [spot],
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 40},
        "num_paths": 20_000,
        "seed": "2709",
        "antithetic": True,
    })
    values = paths.values
    for i, t in enumerate(times):
        terminal = values[paths.times.index(t) :: len(paths.times)]
        assert paths.num_simulated_paths == len(terminal) == 40_000
        assert terminal[:4] == pytest.approx(expected["first_pairs"][i], abs=0.1)


def test_irregular_expiry_slopes_and_calendar_union() -> None:
    from finstack_quant.models.volatility import check_surface

    def grid(times: list[float], rows: list[list[float]]) -> VolSurface:
        return VolSurface(
            "GRID",
            times,
            [80.0, 100.0, 120.0],
            rows,
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )

    irregular = grid([1.0, 2.0, 5.0], [[0.1] * 3, [0.1414213562373095] * 3, [0.22360679774997896] * 3])
    local = LocalVolSurface.from_implied_vol(irregular, [100.0] * 3, "strict", None, None)
    assert local.value(2.0, 100.0, "flat") == pytest.approx(0.20)
    times = [1.0, 2.0, 2.1, 5.0]
    dip = grid(
        times, [[0.1414213562373095] * 3, [0.1414213562373095] * 3, [0.13627702877384937] * 3, [0.1341640786499874] * 3]
    )
    with pytest.raises(ValueError, match="expiry 2, strike 80"):
        LocalVolSurface.from_implied_vol(dip, [100.0] * 4, "strict", None, None)
    assert check_surface(dip, {"forward_prices": [100.0] * 4, "check_local_vol_density": True}).status == "failed"
    market = grid([1.0, 2.0], [[0.2] * 3, [0.3, 0.1, 0.3]])
    for fwd, status in [(110.0, "failed"), (150.0, "incomplete"), (200.0, "incomplete")]:
        report = check_surface(market, {"forward_prices": [100.0, fwd], "total_variance_abs_tol": 0.0})
        assert report.status == status


def test_svi_validates_minimum_and_strict_right_wing() -> None:
    from finstack_quant.models.volatility import SviParams

    for a, b in [(-1e-15, 0.0), (0.04, 2.0)]:
        with pytest.raises(ValueError, match=r"minimum|Roger Lee"):
            SviParams(a, b, 0.0, 0.0, 0.1)


def test_svi_density_at_a_narrow_vertex() -> None:
    from finstack_quant.models.volatility import SviParams

    params = SviParams(0.04, 0.1, 0.0, 0.0, 1e-200)
    assert params.durrleman_g(0.0) == pytest.approx(5e198)


def test_local_vol_requires_supported_coordinates() -> None:
    local = LocalVolSurface([1.0], [100.0], [0.2])
    assert local.value(1.0, 100.0, "strict") == 0.2
    with pytest.raises(ValueError, match="out of bounds"):
        local.value(0.0, 100.0, "strict")
    with pytest.raises(ValueError, match="positive spot"):
        local.value(1.0, 0.0, "flat")
