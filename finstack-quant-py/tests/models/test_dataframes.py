"""Tests for model-owned pandas ``DataFrame`` accessors.

- ``models.monte_carlo``: ``PathSummary.to_dataframe``.
- ``models.correlation``: ``PortfolioLossResult.to_dataframe``
  / ``to_summary_dataframe``, ``TrancheLossStatistics.to_dataframe``.

Everything is built through public constructors and calculators, so the tests
stay self-contained.
"""

from __future__ import annotations

import numpy as np
import pandas as pd
import pytest

from finstack_quant.models.correlation import (
    CopulaSpec,
    CreditExposure,
    PortfolioLossConfig,
    PortfolioLossResult,
    simulate_portfolio_loss,
)
from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
from finstack_quant.models.monte_carlo import PathSummary, simulate_paths

# monte_carlo


def _gbm_spec(seed: int) -> dict[str, object]:
    return {
        "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
        "num_paths": 3,
        "seed": str(seed),
    }


def test_path_summary_to_dataframe_is_path_and_time_by_factor() -> None:
    summary = simulate_paths(_gbm_spec(7))
    df = summary.to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert list(df.index.names) == ["path", "time"]
    assert list(df.columns) == summary.factor_names == ["spot"]
    assert len(df) == summary.num_simulated_paths * len(summary.times)
    assert list(df["spot"]) == summary.values
    # One factor unstacks to the time-by-path table.
    wide = df["spot"].unstack("path")
    assert list(wide.index) == summary.times
    assert list(wide.columns) == [0, 1, 2]
    assert list(wide[1]) == summary.values[3:6]
    html = summary._repr_html_()
    assert isinstance(html, str)
    assert "<table" in html


def test_path_summary_to_dataframe_has_one_column_per_factor() -> None:
    summary = simulate_paths({
        **_gbm_spec(7),
        "process": {
            "type": "heston",
            "r": 0.04,
            "q": 0.01,
            "kappa": 2.0,
            "theta": 0.05,
            "vol_of_vol": 0.3,
            "rho": -0.7,
            "v0": 0.03,
        },
        "scheme": "qe_m",
        "use_parallel": False,
        "initial_state": [100.0],
        "antithetic": True,
    })
    df = summary.to_pandas()
    assert list(df.columns) == ["spot", "variance"]
    assert df.shape == (6 * 3, 2)
    assert list(df["spot"]) == summary.values[0::2]
    assert list(df["variance"]) == summary.values[1::2]
    assert df.loc[(5, 0.0)].tolist() == [100.0, 0.03]
    cube = summary.to_numpy()
    assert cube.shape == (6, 3, 2)
    assert cube.dtype == np.float64
    np.testing.assert_array_equal(cube.reshape(18, 2), df.to_numpy())
    np.testing.assert_array_equal(summary.terminal_values(), cube[:, -1, 0])
    np.testing.assert_array_equal(summary.terminal_values("variance"), cube[:, -1, 1])
    np.testing.assert_array_equal(summary.terminal_values(1), cube[:, -1, 1])
    cube[0, 0, 0] = -1.0
    assert summary.to_numpy()[0, 0, 0] == 100.0
    with pytest.raises(KeyError, match="missing"):
        summary.terminal_values("missing")
    with pytest.raises(IndexError, match="out of bounds"):
        summary.terminal_values(2)
    with pytest.raises(TypeError):
        summary.terminal_values(1.5)


def test_path_summary_from_json_rejects_an_inconsistent_shape() -> None:
    import json

    malformed = json.loads(simulate_paths(_gbm_spec(7)).to_json())
    malformed["values"] = [1.0]
    with pytest.raises(ValueError, match="dimensions"):
        PathSummary.from_json(json.dumps(malformed))


def test_path_summary_dataframe_is_reproducible_from_the_seed() -> None:
    """Two independent simulations on one seed export the identical frame.

    Re-exporting a single frozen summary — the previous assertion — proved
    nothing: the paths were already fixed. Re-simulating is what pins the
    determinism claim the seed argument exists for. A different seed must move
    the paths, otherwise the seed is being ignored.
    """
    first = simulate_paths(_gbm_spec(7)).to_pandas()
    second = simulate_paths(_gbm_spec(7)).to_pandas()
    pd.testing.assert_frame_equal(first, second)

    other_seed = simulate_paths(_gbm_spec(8)).to_pandas()
    assert list(other_seed.columns) == list(first.columns)
    assert not first.equals(other_seed), "a different seed must produce different paths"


def test_merton_paths_numpy_includes_initial_state_and_preserves_path_order() -> None:
    paths = MertonModel(
        100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ).simulate_paths(4, 2, 1.0, seed=42, stream=0, antithetic=False)
    matrix = paths.to_numpy()
    assert matrix.shape == (4, 3)
    assert matrix.dtype == np.float64
    np.testing.assert_array_equal(matrix[:, 0], [100.0] * 4)
    np.testing.assert_array_equal(paths.terminal_values(), matrix[:, -1])
    assert matrix[2, 1] == paths.get(2, 1)
    matrix[0, 0] = -1.0
    assert paths.get(0, 0) == 100.0


# models.correlation


_PORTFOLIO_NOTIONAL = 2_000.0


def _portfolio_loss_result() -> PortfolioLossResult:
    """Twenty names over 5,000 paths, so the loss distribution has interior mass.

    Independent NumPy replay of Philox4x32-10 with FNV-1a streams keyed
    by owner and role (FF delimiter), path index as block, Box-Muller and
    a Gaussian 5% threshold. Counts of 0 through 11 defaults are 2377,
    1324, 678, 343, 143, 87, 24, 11, 8, 3, 1, 1. USD 60 loss per name.
    Expected shortfalls use the worst 50 scenarios.
    """
    exposures = [CreditExposure(f"N{index}", 100.0, 0.05, 0.6, [0.4]) for index in range(20)]
    config = PortfolioLossConfig(5_000, 42, 0.99, CopulaSpec.gaussian())
    return simulate_portfolio_loss(exposures, config)


def test_portfolio_loss_distribution_dataframe_is_one_row_per_path() -> None:
    result = _portfolio_loss_result()
    df = result.to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert list(df.columns) == ["loss"]
    assert len(df) == len(result.losses)
    assert list(df["loss"]) == pytest.approx(list(result.losses))


def test_portfolio_loss_summary_dataframe_is_one_row() -> None:
    result = _portfolio_loss_result()
    df = result.to_summary_table().to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == [
        "expected_loss",
        "var",
        "expected_shortfall",
        "confidence",
        "num_paths",
    ]
    row = df.iloc[0]
    assert row["expected_loss"] == pytest.approx(60.588)
    assert row["var"] == pytest.approx(300.0)
    assert row["expected_shortfall"] == pytest.approx(411.6)
    assert row["confidence"] == pytest.approx(0.99)
    assert row["num_paths"] == len(result.losses) == 5_000
    # The three loss statistics are ordered, and therefore distinct: a frame
    # that rendered one of them into all three columns fails here.
    assert row["expected_loss"] < row["var"] < row["expected_shortfall"]


_TRANCHE_COLUMNS = [
    "attachment",
    "detachment",
    "tranche_notional",
    "expected_loss_fraction",
    "expected_loss_amount",
    "var_fraction",
    "var_amount",
    "expected_shortfall_fraction",
    "expected_shortfall_amount",
    "prob_attachment_breached",
    "prob_full_writedown",
]


def test_tranche_loss_statistics_to_dataframe_is_one_row() -> None:
    """A mezzanine tranche the loss distribution straddles, so no two cells tie."""
    stats = _portfolio_loss_result().tranche_loss_statistics(5.0, 20.0, _PORTFOLIO_NOTIONAL)
    df = stats.to_pandas()
    assert isinstance(df, pd.DataFrame)
    assert len(df) == 1
    assert list(df.columns) == _TRANCHE_COLUMNS

    row = df.iloc[0]
    assert row["attachment"] == pytest.approx(0.05)
    assert row["detachment"] == pytest.approx(0.20)
    assert row["tranche_notional"] == pytest.approx(stats.tranche_notional) == pytest.approx(300.0)
    # Every one of the eleven columns takes a different value.
    assert len({float(row[column]) for column in df.columns}) == len(_TRANCHE_COLUMNS)

    for scale in ("fraction", "amount"):
        expected_loss = float(row[f"expected_loss_{scale}"])
        value_at_risk = float(row[f"var_{scale}"])
        shortfall = float(row[f"expected_shortfall_{scale}"])
        assert shortfall >= value_at_risk >= expected_loss > 0.0, scale

    assert row["expected_loss_fraction"] == pytest.approx(0.06124)
    assert row["expected_loss_amount"] == pytest.approx(18.372)
    assert row["var_fraction"] == pytest.approx(0.6666666666666666)
    assert row["var_amount"] == pytest.approx(200.0)
    assert row["expected_shortfall_fraction"] == pytest.approx(0.9226666666666667)
    assert row["expected_shortfall_amount"] == pytest.approx(276.8)
    assert row["prob_attachment_breached"] == pytest.approx(0.2598)
    assert row["prob_full_writedown"] == pytest.approx(0.0048)


def test_tranche_loss_statistics_concat_into_a_capital_structure() -> None:
    result = _portfolio_loss_result()
    tranches = [(0.0, 3.0), (3.0, 7.0), (7.0, 100.0)]
    table = pd.concat(
        [result.tranche_loss_statistics(a, d, _PORTFOLIO_NOTIONAL).to_pandas() for a, d in tranches],
        ignore_index=True,
    )
    assert len(table) == len(tranches)
    assert list(table["attachment"]) == pytest.approx([0.0, 0.03, 0.07])
    assert list(table["detachment"]) == pytest.approx([0.03, 0.07, 1.0])
    # Subordination: junior tranches lose a strictly larger fraction.
    assert list(table["expected_loss_fraction"]) == pytest.approx([0.5246, 0.2259, 0.005935483870967742])
    assert list(table["expected_loss_amount"]) == pytest.approx([31.476, 18.072, 11.04])
    assert result.expected_loss == pytest.approx(60.588)
