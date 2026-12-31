"""Model diagnostics keep original IDs, time coordinates, stopping decisions and payoffs."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.models.capture import PathDataset
from finstack_quant.models.monte_carlo import EuropeanPricer, LsmcPricer, simulate_paths

_PUT = {
    "spot": 95,
    "strike": 100,
    "rate": 0.04,
    "dividend_yield": 0,
    "volatility": 0.2,
    "time_to_expiry": 1,
    "option_type": "put",
}
_GRID = {"type": "uniform", "num_steps": 12, "expiry": 1.0}


@pytest.fixture
def captured() -> PathDataset:
    policy = LsmcPricer({
        "time_grid": _GRID,
        "exercise_at_start": False,
        "training_paths": 512,
        "num_paths": 512,
        "seed": "17",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 3,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    })
    selection = {"mode": "sample", "count": 20, "seed": "7", "events": True}
    return policy.price_american(_PUT, capture=selection).capture.paths


def test_phase_paths_keep_factor_order_and_boxplots_use_requested_knots() -> None:
    paths = simulate_paths({
        "process": {
            "type": "heston",
            "r": 0.03,
            "q": 0.0,
            "kappa": 1.5,
            "theta": 0.04,
            "vol_of_vol": 0.2,
            "rho": -0.6,
            "v0": 0.04,
        },
        "scheme": "qe_m",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        "time_grid": {"type": "times", "times": [0.0, 0.125, 0.5, 1.0]},
        "num_paths": 42,
        "seed": "23",
    })
    fig = Figure()
    phase, boxes = fig.subplots(1, 2)
    assert paths.plot.state_phase("variance", "spot", count=2, ax=phase) is phase
    assert len(phase.lines) == 2
    states = paths.to_numpy()
    for i, line in enumerate(phase.lines):
        np.testing.assert_array_equal(line.get_xdata(), states[i, :, 1])
        np.testing.assert_array_equal(line.get_ydata(), states[i, :, 0])
    assert paths.plot.state_distribution(factor="variance", times=[0.5, 0.125], ax=boxes) is boxes
    assert [tick.get_text() for tick in boxes.get_xticklabels()] == ["0.5y\nn=42", "0.125y\nn=42"]
    # Matplotlib's boxes are in the state variable's native units.
    for i, box in zip([2, 1], boxes.patches, strict=True):
        ys = box.get_path().vertices[:, 1]
        np.testing.assert_allclose([min(ys), max(ys)], np.percentile(states[:, i, 1], [25, 75]))
    FigureCanvasAgg(fig).draw()


def test_captured_paths_end_at_exercise_and_keep_original_ids(captured: PathDataset) -> None:
    points = captured.points_table().to_pandas()
    fig = Figure()
    ax, boxes = fig.subplots(1, 2)
    assert captured.plot(count=30, ax=ax) is ax
    assert [int(line.get_gid()) for line in ax.lines] == points["path_id"].unique().tolist()
    assert len({len(line.get_xdata()) for line in ax.lines}) > 1
    for line in ax.lines:
        row = captured.path(int(line.get_gid()))
        np.testing.assert_array_equal(line.get_xdata(), row["times"])
        np.testing.assert_array_equal(line.get_ydata(), row["states"])
    assert captured.plot.events(kind="exercise", ax=ax) is ax
    events = captured.events_table().to_pandas()
    matched = events.loc[events["kind"] == "exercise"].merge(points, on=["path_id", "step", "time"])
    np.testing.assert_array_equal(ax.collections[0].get_offsets(), matched[["time", "spot"]].to_numpy())
    assert ax.get_legend_handles_labels()[1] == ["exercise"]
    captured.plot.state_distribution(times=[0.0, 1.0], ax=boxes)
    tails = points.loc[points["time"] == 1.0, "spot"]
    assert 0 < len(tails) < len(ax.lines)
    assert boxes.get_xticklabels()[1].get_text() == f"1y\nn={len(tails)}"
    FigureCanvasAgg(fig).draw()


@pytest.mark.parametrize("outcome", ["pv", "settlement"])
def test_payoffs_pair_actual_endpoints_by_physical_path(captured: PathDataset, outcome: str) -> None:
    ax = captured.plot.payoffs(outcome=outcome, ax=Figure().subplots())
    assert "USD per unit" in ax.get_ylabel()
    rows = captured.outcomes_table().to_pandas()
    states = captured.terminal_values()
    stopped = rows["termination_step"].notna().to_numpy()
    assert ax.get_legend_handles_labels()[1] == ["Full path", "Early stop"]
    for marker, mask in zip(ax.collections, [~stopped, stopped], strict=True):
        np.testing.assert_array_equal(
            marker.get_offsets().T, [states[mask], rows.loc[mask, outcome].to_numpy(dtype=float)]
        )


def test_refined_grid_uses_distinct_clock_and_states(captured: PathDataset) -> None:
    wire = json.loads(captured.to_json())
    wire["simulation_factors"] = [{"name": "rate", "unit": "decimal"}]
    for row in wire["paths"]:
        row["simulation_times"] = [0.0, 0.01, 0.02]
        row["simulation_states"] = [0.02, 0.025, 0.03]
    paths = PathDataset.from_json(json.dumps(wire))
    ax = paths.plot(factor="rate", grid="simulation", count=1, ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), [0.0, 0.01, 0.02])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), [0.02, 0.025, 0.03])


def test_unavailable_data_and_off_grid_events_never_get_a_false_state(captured: PathDataset) -> None:
    ax = Figure().subplots()
    missing = (
        EuropeanPricer(32, 1, False, False)
        .price_gbm(_PUT, _GRID, capture={"mode": "all", "states": False}, currency="USD")
        .capture.paths
    )
    with pytest.raises(ValueError, match="states enabled"):
        missing.plot(ax=ax)
    with pytest.raises(ValueError, match="matching events"):
        captured.plot.events(kind="unknown", ax=ax)
    wire = json.loads(captured.to_json())
    wire["paths"][0]["events"][0]["time"] = 0.001
    off_grid = PathDataset.from_json(json.dumps(wire))
    with pytest.raises(ValueError, match="off the observed grid"):
        off_grid.plot.events(ax=ax)
    with pytest.raises(ValueError, match="distinct observed"):
        captured.plot.state_distribution(times=[0.001], ax=ax)
    with pytest.raises(ValueError, match="distinct state"):
        captured.plot.state_phase("spot", "spot", ax=ax)
    with pytest.raises(TypeError, match="integer"):
        captured.plot(count=True, ax=ax)
    assert not ax.get_title()
    assert not ax.has_data()


def test_state_distribution_reads_decimal_states_in_percent() -> None:
    spec = {
        "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [0.05],
        "time_grid": {"type": "times", "times": [0.0, 1.0]},
        "num_paths": 20,
        "seed": "7",
    }
    ax = simulate_paths(spec).plot.state_distribution(percent=True, ax=Figure().subplots())
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    plain = simulate_paths(spec).plot.state_distribution(ax=Figure().subplots())
    assert not isinstance(plain.yaxis.get_major_formatter(), PercentFormatter)
