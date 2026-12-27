"""Composable Matplotlib charts for ad hoc analysis of Finstack results.

A market curve, cashflow schedule, ``Performance`` or ``ValuationResult`` draws
itself, as in ``curve.plot()``: see :mod:`~finstack_quant.reporting.accessors`.
The functions here draw everything else.

Each call draws into one axes and returns it. Omit ``ax`` for a new figure.
Empty panels receive Finstack's cobalt theme. Drawing on an existing series
keeps the panel's color cycle. No global Matplotlib settings are changed.
Install the ``plots`` or ``notebooks`` extra to draw charts.

Amount axes carry thousands separators and never an offset or exponent.
Charts of cash flows, balances, values, P&L and losses read amounts from one
million in millions ("USD m") and from one billion in billions ("USD bn"),
with the scale in the axis label; repricing and metric charts keep whole
units. Only tick and label text change: the plotted data stay in currency
units, so overlays such as ``ax.axvline(value.amount)`` use the original
amounts. An overlay or shared axis keeps the first chart's scale, and a
label the caller set before plotting keeps whole units. A ``unit=``
argument names values entered in another unit and keeps them unscaled.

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

from ._analytics import lookback_returns, rolling_metric
from ._attribution import pnl_detail, return_contributions
from ._benchmark import factor_betas, rolling_greeks
from ._capital import ecl_profile, ecl_scenarios, lbo_exit_bridge, peer_multiples, recovery_waterfall, relative_value
from ._covenants import breach_probability, covenant_headroom, covenant_test
from ._credit_derivatives import cds_legs, cds_option_smile, cds_spread_curve, tranche_losses
from ._curves import yield_components, yield_forecast
from ._dcf import dcf_cashflows, dcf_distribution, dcf_grid, equity_bridge
from ._derivatives import fx_forward_curve, hedge_pnl, option_profile, price_profile
from ._dynamics import path_events, path_payoffs, state_distribution, state_phase
from ._econometrics import (
    forecast_errors,
    forecast_path,
    forecast_revision,
    impulse_response,
    kalman_state,
    output_decomposition,
    quantile_calibration,
    variance_decomposition,
)
from ._exposure import effective_exposure, exposure_profile, im_profile, xva_breakdown, xva_buckets
from ._factor import factor_contributions, factor_pnl, factor_sensitivities, risk_budget
from ._features import signal_heatmap, signal_history
from ._fixed_income import pik_toggle, price_spread, price_yield, spread_duration
from ._fundamentals import (
    borrowing_coverage,
    capital_structure_cashflows,
    check_summary,
    credit_ratios,
    credit_scores,
    maturity_wall,
    normalization_walk,
    statement_trend,
    statement_variance,
)
from ._holdings import (
    brinson_attribution,
    campisi_attribution,
    holdings,
    portfolio_cashflows,
    portfolio_replay,
    portfolio_sensitivity,
    portfolio_weights,
)
from ._instruments import metric_comparison
from ._ladders import delta_ladder, gamma_ladder, pnl_ladder
from ._margin import (
    frtb_charges,
    frtb_scenarios,
    frtb_sensitivities,
    im_breakdown,
    margin_by_netting_set,
    saccr_addons,
    vm_calls,
)
from ._markets import sabr_smile
from ._metrics import futures_curve, metric_grid, metric_history
from ._models import conditional_variance, pca_loadings, pca_scree, regime_probability
from ._option_diagnostics import exercise_values, payoff_distribution, pricing_tree
from ._payments import projected_fixings
from ._portfolio import correlation_heatmap, execution_cost, portfolio_loss, risk_contributions, stress_heatmap
from ._pricing import pnl_waterfall
from ._private_markets import fund_multiples, property_coverage
from ._regression import coefficients, correlogram, event_study, influence, metric_tests, residuals, rolling_coefficient
from ._research import (
    information_coefficient,
    quantile_returns,
    signal_decay,
    spread_history,
    spread_zscore,
    var_backtest,
)
from ._scenarios import (
    forecast_fan,
    horizon_returns,
    horizon_sweep,
    quantile_fan,
    scenario_comparison,
    tornado,
    variance_bridge,
)
from ._securitized import prepayment_sensitivity, revolver_utilization
from ._simulation import estimate_profile, exercise_boundary, mc_convergence, simulated_paths, terminal_distribution
from ._valuation import cs01

__all__ = [
    "borrowing_coverage",
    "breach_probability",
    "brinson_attribution",
    "campisi_attribution",
    "capital_structure_cashflows",
    "cds_legs",
    "cds_option_smile",
    "cds_spread_curve",
    "check_summary",
    "coefficients",
    "conditional_variance",
    "correlation_heatmap",
    "correlogram",
    "covenant_headroom",
    "covenant_test",
    "credit_ratios",
    "credit_scores",
    "cs01",
    "dcf_cashflows",
    "dcf_distribution",
    "dcf_grid",
    "delta_ladder",
    "ecl_profile",
    "ecl_scenarios",
    "effective_exposure",
    "equity_bridge",
    "estimate_profile",
    "event_study",
    "execution_cost",
    "exercise_boundary",
    "exercise_values",
    "exposure_profile",
    "factor_betas",
    "factor_contributions",
    "factor_pnl",
    "factor_sensitivities",
    "forecast_errors",
    "forecast_fan",
    "forecast_path",
    "forecast_revision",
    "frtb_charges",
    "frtb_scenarios",
    "frtb_sensitivities",
    "fund_multiples",
    "futures_curve",
    "fx_forward_curve",
    "gamma_ladder",
    "hedge_pnl",
    "holdings",
    "horizon_returns",
    "horizon_sweep",
    "im_breakdown",
    "im_profile",
    "impulse_response",
    "influence",
    "information_coefficient",
    "kalman_state",
    "lbo_exit_bridge",
    "lookback_returns",
    "margin_by_netting_set",
    "maturity_wall",
    "mc_convergence",
    "metric_comparison",
    "metric_grid",
    "metric_history",
    "metric_tests",
    "normalization_walk",
    "option_profile",
    "output_decomposition",
    "path_events",
    "path_payoffs",
    "payoff_distribution",
    "pca_loadings",
    "pca_scree",
    "peer_multiples",
    "pik_toggle",
    "pnl_detail",
    "pnl_ladder",
    "pnl_waterfall",
    "portfolio_cashflows",
    "portfolio_loss",
    "portfolio_replay",
    "portfolio_sensitivity",
    "portfolio_weights",
    "prepayment_sensitivity",
    "price_profile",
    "price_spread",
    "price_yield",
    "pricing_tree",
    "projected_fixings",
    "property_coverage",
    "quantile_calibration",
    "quantile_fan",
    "quantile_returns",
    "recovery_waterfall",
    "regime_probability",
    "relative_value",
    "residuals",
    "return_contributions",
    "revolver_utilization",
    "risk_budget",
    "risk_contributions",
    "rolling_coefficient",
    "rolling_greeks",
    "rolling_metric",
    "sabr_smile",
    "saccr_addons",
    "scenario_comparison",
    "signal_decay",
    "signal_heatmap",
    "signal_history",
    "simulated_paths",
    "spread_duration",
    "spread_history",
    "spread_zscore",
    "state_distribution",
    "state_phase",
    "statement_trend",
    "statement_variance",
    "stress_heatmap",
    "terminal_distribution",
    "tornado",
    "tranche_losses",
    "var_backtest",
    "variance_bridge",
    "variance_decomposition",
    "vm_calls",
    "xva_breakdown",
    "xva_buckets",
    "yield_components",
    "yield_forecast",
]
