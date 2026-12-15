"""Estimate policy effects, regressions, time series and economic systems.

Supply design matrices with observations in rows. All arrays are paired by
position. A dataframe's index does not realign a separate outcome vector.
Pass specifications and saved fits as dictionaries with the field names
in the schema namespace. Positional sequences and JSON strings in their
place raise TypeError. Unknown fields raise ValueError.

An active NumPy mask on a vector, matrix or individual matrix row raises
ValueError. Resolve missing observations explicitly before calling Econ.
All-false masks are accepted. Use None for missing Kalman observations.

Examples
--------
>>> from finstack_quant import econ
>>> spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
>>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
>>> [round(value, 3) for value in fit["coefficients"]]
[2.0, 1.3]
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
    panel_iv as panel_iv,
    predict as predict,
    predict_logit as predict_logit,
    predict_quantile as predict_quantile,
    predict_robust as predict_robust,
    quantile as quantile,
    rd as rd,
    robust as robust,
)
from finstack_quant.econ._evaluation import (
    evaluate_events as evaluate_events,
    evaluate_forecasts as evaluate_forecasts,
    explain_forecast as explain_forecast,
    forecast as forecast,
    sample as sample,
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

__all__ = [
    "adf",
    "anderson_rubin",
    "arima",
    "balance",
    "bellman",
    "coefficient_table",
    "correlogram",
    "decompose",
    "did",
    "equilibrium",
    "evaluate_events",
    "evaluate_forecasts",
    "explain_forecast",
    "fixed_effects",
    "forecast",
    "gmm",
    "hurst",
    "inverse_transform",
    "iv",
    "kalman",
    "leontief",
    "linear",
    "logit",
    "mean_reversion",
    "metric_test",
    "panel_dependence",
    "panel_iv",
    "pca",
    "predict",
    "predict_logit",
    "predict_quantile",
    "predict_robust",
    "project_pca",
    "quantile",
    "rd",
    "reconstruct_pca",
    "robust",
    "sample",
    "schema",
    "select_lags",
    "sharpe_test",
    "transform",
    "var",
]
