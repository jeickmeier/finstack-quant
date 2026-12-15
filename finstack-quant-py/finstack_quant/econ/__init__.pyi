"""Estimate policy effects, regressions, time series and economic systems.

Supply design matrices with observations in rows. All arrays are paired by
position. A dataframe's index does not realign a separate outcome vector.
Use an explicit specification dictionary and read fitted values by name.
The schema namespace describes each specification and result.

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
    "inverse_transform",
    "iv",
    "kalman",
    "leontief",
    "linear",
    "logit",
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
    "transform",
    "var",
]
