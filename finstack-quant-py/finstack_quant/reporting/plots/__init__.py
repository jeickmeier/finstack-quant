"""Composable Matplotlib charts for ad hoc analysis of Finstack results.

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

from ._analytics import lookback_returns, monthly_returns, period_returns, risk_return, rolling_metric
from ._attribution import pnl_detail, return_contributions
from ._benchmark import capture_ratios, factor_betas, relative_performance, rolling_greeks
from ._capital import ecl_profile, ecl_scenarios, lbo_exit_bridge, peer_multiples, recovery_waterfall, relative_value
from ._covenants import breach_probability, covenant_headroom, covenant_test
from ._credit_derivatives import cds_legs, cds_option_smile, cds_spread_curve, tranche_losses
from ._curves import (
    calibration_jacobian,
    cohort_support,
    fitted_curves,
    forward_curve,
    inflation_curve,
    price_curve,
    yield_components,
    yield_forecast,
)
from ._dcf import dcf_cashflows, dcf_distribution, dcf_grid, equity_bridge
from ._derivatives import fx_forward_curve, hedge_pnl, option_profile, price_profile, vega_heatmap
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
from ._fixed_income import (
    breakeven_ladder,
    convertible_ladder,
    pik_toggle,
    price_spread,
    price_yield,
    spread_duration,
    workout_ladder,
)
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
from ._instruments import (
    base_correlation,
    cashflow_profile,
    debt_service,
    hazard_rates,
    metric_comparison,
    outstanding_balance,
)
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
from ._markets import (
    bucketed_cs01,
    calibration_residuals,
    cs01,
    discount_factors,
    key_rate_dv01,
    sabr_smile,
    volatility_smile,
    volatility_surface,
    yield_curve,
)
from ._metrics import carry_bridge, futures_curve, metric_buckets, metric_grid, metric_history, theta_bridge
from ._models import conditional_variance, pca_loadings, pca_scree, regime_probability
from ._option_diagnostics import exercise_values, fx_delta_smile, payoff_distribution, pricing_tree
from ._payments import accrued_interest, cashflow_buckets, coupon_rates, projected_fixings
from ._portfolio import (
    correlation_heatmap,
    cumulative_returns,
    drawdown,
    execution_cost,
    pnl_distribution,
    portfolio_loss,
    return_distribution,
    risk_contributions,
    stress_heatmap,
)
from ._pricing import cashflow_ladder, expiry_payoff, pnl_waterfall, survival_curve
from ._private_markets import basket_weights, fund_cashflows, fund_multiples, property_cashflows, property_coverage
from ._rates import cashflow_pv_bridge, inflation_index_ratio, leg_pv, sabr_grid, swaption_smile
from ._regression import (
    coefficients,
    correlogram,
    event_study,
    influence,
    metric_tests,
    residuals,
    rolling_coefficient,
)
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
from ._securitized import (
    default_curve,
    excess_spread,
    facility_cashflows,
    pool_credit_flows,
    prepayment_sensitivity,
    prepayment_speed,
    revolver_utilization,
)
from ._simulation import (
    estimate_profile,
    exercise_boundary,
    mc_convergence,
    simulated_paths,
    terminal_distribution,
)
from ._structured import (
    coverage_cushion,
    credit_enhancement,
    payment_waterfall,
    pool_balances,
    pool_concentration,
    pool_factor,
    tranche_cashflows,
    tranche_scenarios,
)

__all__ = [
    "accrued_interest",
    "base_correlation",
    "basket_weights",
    "borrowing_coverage",
    "breach_probability",
    "breakeven_ladder",
    "brinson_attribution",
    "bucketed_cs01",
    "calibration_jacobian",
    "calibration_residuals",
    "campisi_attribution",
    "capital_structure_cashflows",
    "capture_ratios",
    "carry_bridge",
    "cashflow_buckets",
    "cashflow_ladder",
    "cashflow_profile",
    "cashflow_pv_bridge",
    "cds_legs",
    "cds_option_smile",
    "cds_spread_curve",
    "check_summary",
    "coefficients",
    "cohort_support",
    "conditional_variance",
    "convertible_ladder",
    "correlation_heatmap",
    "correlogram",
    "coupon_rates",
    "covenant_headroom",
    "covenant_test",
    "coverage_cushion",
    "credit_enhancement",
    "credit_ratios",
    "credit_scores",
    "cs01",
    "cumulative_returns",
    "dcf_cashflows",
    "dcf_distribution",
    "dcf_grid",
    "debt_service",
    "default_curve",
    "delta_ladder",
    "discount_factors",
    "drawdown",
    "ecl_profile",
    "ecl_scenarios",
    "effective_exposure",
    "equity_bridge",
    "estimate_profile",
    "event_study",
    "excess_spread",
    "execution_cost",
    "exercise_boundary",
    "exercise_values",
    "expiry_payoff",
    "exposure_profile",
    "facility_cashflows",
    "factor_betas",
    "factor_contributions",
    "factor_pnl",
    "factor_sensitivities",
    "fitted_curves",
    "forecast_errors",
    "forecast_fan",
    "forecast_path",
    "forecast_revision",
    "forward_curve",
    "frtb_charges",
    "frtb_scenarios",
    "frtb_sensitivities",
    "fund_cashflows",
    "fund_multiples",
    "futures_curve",
    "fx_delta_smile",
    "fx_forward_curve",
    "gamma_ladder",
    "hazard_rates",
    "hedge_pnl",
    "holdings",
    "horizon_returns",
    "horizon_sweep",
    "im_breakdown",
    "im_profile",
    "impulse_response",
    "inflation_curve",
    "inflation_index_ratio",
    "influence",
    "information_coefficient",
    "kalman_state",
    "key_rate_dv01",
    "lbo_exit_bridge",
    "leg_pv",
    "lookback_returns",
    "margin_by_netting_set",
    "maturity_wall",
    "mc_convergence",
    "metric_buckets",
    "metric_comparison",
    "metric_grid",
    "metric_history",
    "metric_tests",
    "monthly_returns",
    "normalization_walk",
    "option_profile",
    "output_decomposition",
    "outstanding_balance",
    "path_events",
    "path_payoffs",
    "payment_waterfall",
    "payoff_distribution",
    "pca_loadings",
    "pca_scree",
    "peer_multiples",
    "period_returns",
    "pik_toggle",
    "pnl_detail",
    "pnl_distribution",
    "pnl_ladder",
    "pnl_waterfall",
    "pool_balances",
    "pool_concentration",
    "pool_credit_flows",
    "pool_factor",
    "portfolio_cashflows",
    "portfolio_loss",
    "portfolio_replay",
    "portfolio_sensitivity",
    "portfolio_weights",
    "prepayment_sensitivity",
    "prepayment_speed",
    "price_curve",
    "price_profile",
    "price_spread",
    "price_yield",
    "pricing_tree",
    "projected_fixings",
    "property_cashflows",
    "property_coverage",
    "quantile_calibration",
    "quantile_fan",
    "quantile_returns",
    "recovery_waterfall",
    "regime_probability",
    "relative_performance",
    "relative_value",
    "residuals",
    "return_contributions",
    "return_distribution",
    "revolver_utilization",
    "risk_budget",
    "risk_contributions",
    "risk_return",
    "rolling_coefficient",
    "rolling_greeks",
    "rolling_metric",
    "sabr_grid",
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
    "survival_curve",
    "swaption_smile",
    "terminal_distribution",
    "theta_bridge",
    "tornado",
    "tranche_cashflows",
    "tranche_losses",
    "tranche_scenarios",
    "var_backtest",
    "variance_bridge",
    "variance_decomposition",
    "vega_heatmap",
    "vm_calls",
    "volatility_smile",
    "volatility_surface",
    "workout_ladder",
    "xva_breakdown",
    "xva_buckets",
    "yield_components",
    "yield_curve",
    "yield_forecast",
]
