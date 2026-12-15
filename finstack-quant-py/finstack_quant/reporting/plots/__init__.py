"""Composable Matplotlib charts for ad hoc analysis of Finstack results.

Each call draws into one axes and returns it. Omit ``ax`` for a new figure.
Install the ``plots`` or ``notebooks`` extra to draw charts.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> from finstack_quant.reporting import plots
>>> fit = econ.linear(
...     [[1], [2], [3], [4]], [2, 3, 6, 7], {"names": ["x"], "intercept": True, "covariance": "hc1", "level": 0.95}
... )
>>> left, right = Figure().subplots(1, 2)
>>> plots.coefficients(fit, ax=left) is left
True
>>> plots.residuals(fit, ax=right) is right
True
"""

from ._markets import (
    calibration_residuals,
    discount_factors,
    key_rate_dv01,
    volatility_smile,
    volatility_surface,
    yield_curve,
)
from ._models import conditional_variance, pca_loadings, pca_scree, regime_probability
from ._portfolio import (
    correlation_heatmap,
    cumulative_returns,
    drawdown,
    return_distribution,
    risk_contributions,
    stress_heatmap,
)
from ._pricing import cashflow_ladder, expiry_payoff, pnl_waterfall, survival_curve
from ._regression import coefficients, correlogram, event_study, influence, residuals, rolling_coefficient
from ._research import (
    information_coefficient,
    quantile_returns,
    signal_decay,
    spread_history,
    spread_zscore,
    var_backtest,
)

__all__ = [
    "calibration_residuals",
    "cashflow_ladder",
    "coefficients",
    "conditional_variance",
    "correlation_heatmap",
    "correlogram",
    "cumulative_returns",
    "discount_factors",
    "drawdown",
    "event_study",
    "expiry_payoff",
    "influence",
    "information_coefficient",
    "key_rate_dv01",
    "pca_loadings",
    "pca_scree",
    "pnl_waterfall",
    "quantile_returns",
    "regime_probability",
    "residuals",
    "return_distribution",
    "risk_contributions",
    "rolling_coefficient",
    "signal_decay",
    "spread_history",
    "spread_zscore",
    "stress_heatmap",
    "survival_curve",
    "var_backtest",
    "volatility_smile",
    "volatility_surface",
    "yield_curve",
]
