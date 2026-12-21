"""Estimate policy effects and economic models and test investment strategies.

Supply design matrices with observations in rows. All arrays are paired by
position. A dataframe's index does not realign a separate outcome vector.
Pass specifications and saved fits as dictionaries with the field names
in the schema namespace. Positional sequences and JSON strings in their
place raise TypeError. Unknown fields raise ValueError.

An active NumPy mask on a vector, matrix or individual matrix row raises
ValueError. Resolve missing observations explicitly before calling Econ.
All-false masks are accepted. Use None for missing Kalman observations.

For financial research, joint_metric_test resamples all series together.
Use spread_study for a hedge estimated on an earlier training window and
signal_study for a cross section of securities with forward returns.
risk_replay evaluates forecasts using only observations available at each
forecast origin.

Examples
--------
>>> from finstack_quant import econ
>>> spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
>>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
>>> import numpy as np
>>> np.testing.assert_allclose(fit["coefficients"], [2.0, 1.3], atol=1e-10, rtol=0)
"""

from __future__ import annotations

from finstack_quant.econ import schema as schema
from finstack_quant.econ._diagnostics import (
    adf as adf,
    hurst as hurst,
    mean_reversion as mean_reversion,
    metric_test as metric_test,
    sharpe_test as sharpe_test,
)
from finstack_quant.econ._estimators import (
    anderson_rubin as anderson_rubin,
    coefficient_table as coefficient_table,
    did as did,
    fixed_effects as fixed_effects,
    gmm as gmm,
    iv as iv,
    linear as linear,
    logit as logit,
    panel_dependence as panel_dependence,
    predict as predict,
    predict_logit as predict_logit,
    predict_quantile as predict_quantile,
    predict_robust as predict_robust,
    quantile as quantile,
    rd as rd,
    robust as robust,
)
from finstack_quant.econ._evaluation import (
    ardl as ardl,
    combine_forecasts as combine_forecasts,
    conditional_var as conditional_var,
    evaluate_events as evaluate_events,
    evaluate_forecasts as evaluate_forecasts,
    explain_forecast as explain_forecast,
    nowcast as nowcast,
    nowcast_table as nowcast_table,
    predict_ardl as predict_ardl,
    sample as sample,
    simulate_ardl as simulate_ardl,
    splice_drivers as splice_drivers,
)
from finstack_quant.econ._models import (
    arima as arima,
    balance as balance,
    bellman as bellman,
    correlogram as correlogram,
    decompose as decompose,
    equilibrium as equilibrium,
    inverse_transform as inverse_transform,
    kalman as kalman,
    leontief as leontief,
    pca as pca,
    project_pca as project_pca,
    reconstruct_pca as reconstruct_pca,
    select_lags as select_lags,
    transform as transform,
    var as var,
)

from finstack_quant.econ._research import (
    adjust_p_values as adjust_p_values,
    chow_test as chow_test,
    cusum_test as cusum_test,
    deflated_sharpe as deflated_sharpe,
    fama_macbeth as fama_macbeth,
    forward_returns as forward_returns,
    joint_metric_test as joint_metric_test,
    reality_check as reality_check,
    rolling_linear as rolling_linear,
    signal_study as signal_study,
    spa_test as spa_test,
    wald_test as wald_test,
)
from finstack_quant.econ._spreads import (
    engle_granger as engle_granger,
    half_life_interval as half_life_interval,
    johansen as johansen,
    kpss as kpss,
    ou_fit as ou_fit,
    reversion_report as reversion_report,
    spread_study as spread_study,
    variance_ratio as variance_ratio,
)
from finstack_quant.econ._risk import (
    arch_lm as arch_lm,
    distribution_fit as distribution_fit,
    garch as garch,
    risk_backtest as risk_backtest,
    risk_replay as risk_replay,
    volatility_forecast as volatility_forecast,
)
from finstack_quant.econ._validation import (
    encompassing as encompassing,
    folds as folds,
    model_confidence_set as model_confidence_set,
    penalized as penalized,
    predict_penalized as predict_penalized,
    recalibrate as recalibrate,
)
from finstack_quant.econ._markets import (
    evaluate_signals as evaluate_signals,
    signals_table as signals_table,
    event_study as event_study,
    predictive as predictive,
)
from finstack_quant.econ._fundamentals import (
    breaks as breaks,
    dynamic_panel as dynamic_panel,
    mixed_effects as mixed_effects,
    nardl as nardl,
    predict_mixed as predict_mixed,
)
from finstack_quant.econ._credit import (
    competing_risks as competing_risks,
    evaluate_migration as evaluate_migration,
    evaluate_survival as evaluate_survival,
    facility_path as facility_path,
    migration as migration,
    predict_migration as predict_migration,
    predict_survival as predict_survival,
    survival as survival,
)
from finstack_quant.econ._dynamics import (
    bvar as bvar,
    dcc as dcc,
    dynamic_factor as dynamic_factor,
    dynamic_regression as dynamic_regression,
    ecm as ecm,
    factor_nowcast as factor_nowcast,
    local_projection as local_projection,
    news as news,
    panel_projection as panel_projection,
    regime as regime,
    threshold as threshold,
    vecm as vecm,
)

__all__ = [
    "adf",
    "adjust_p_values",
    "anderson_rubin",
    "arch_lm",
    "ardl",
    "arima",
    "balance",
    "bellman",
    "breaks",
    "bvar",
    "chow_test",
    "coefficient_table",
    "combine_forecasts",
    "competing_risks",
    "conditional_var",
    "correlogram",
    "cusum_test",
    "dcc",
    "decompose",
    "deflated_sharpe",
    "did",
    "distribution_fit",
    "dynamic_factor",
    "dynamic_panel",
    "dynamic_regression",
    "ecm",
    "encompassing",
    "engle_granger",
    "equilibrium",
    "evaluate_events",
    "evaluate_forecasts",
    "evaluate_migration",
    "evaluate_signals",
    "evaluate_survival",
    "event_study",
    "explain_forecast",
    "facility_path",
    "factor_nowcast",
    "fama_macbeth",
    "fixed_effects",
    "folds",
    "forward_returns",
    "garch",
    "gmm",
    "half_life_interval",
    "hurst",
    "inverse_transform",
    "iv",
    "johansen",
    "joint_metric_test",
    "kalman",
    "kpss",
    "leontief",
    "linear",
    "local_projection",
    "logit",
    "mean_reversion",
    "metric_test",
    "migration",
    "mixed_effects",
    "model_confidence_set",
    "nardl",
    "news",
    "nowcast",
    "nowcast_table",
    "ou_fit",
    "panel_dependence",
    "panel_projection",
    "pca",
    "penalized",
    "predict",
    "predict_ardl",
    "predict_logit",
    "predict_migration",
    "predict_mixed",
    "predict_penalized",
    "predict_quantile",
    "predict_robust",
    "predict_survival",
    "predictive",
    "project_pca",
    "quantile",
    "rd",
    "reality_check",
    "recalibrate",
    "reconstruct_pca",
    "regime",
    "reversion_report",
    "risk_backtest",
    "risk_replay",
    "robust",
    "rolling_linear",
    "sample",
    "schema",
    "select_lags",
    "sharpe_test",
    "signal_study",
    "signals_table",
    "simulate_ardl",
    "spa_test",
    "splice_drivers",
    "spread_study",
    "survival",
    "threshold",
    "transform",
    "var",
    "variance_ratio",
    "vecm",
    "volatility_forecast",
    "wald_test",
]
