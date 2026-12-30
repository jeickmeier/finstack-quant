"""Independent fixed seasonal ARIMA references for the offline evidence record."""

import json
import sys

import numpy as np
import statsmodels
from statsmodels.tsa.statespace.sarimax import SARIMAX

cases = []
Y = np.array([1, 3, 2, 4, 6, 3, 4, 6, 7, 5, 3, 5, 9, 7, 8, 8, 9, 8, 6, 4], dtype=float)
X = np.array([2, 4, 1, 0, 3, 8, 4, 1, 2, 3, 4, 2, 1, 2, 5, 2, 3, 1, 2, 3], dtype=float)
future = np.array([3, 5, 7, 3, 1, 5, 1, 2], dtype=float)
for diff in [False, True]:
    model = SARIMAX(
        Y, X, order=(1, 1, 1), seasonal_order=(1, 1, 1, 4), use_exact_diffuse=True, simple_differencing=diff
    )
    model.ssm.tolerance = 0
    f = model.filter([0.6, 0.45, -0.3, 0.4, 0.25, 1.8])
    pred = f.get_forecast(steps=8, exog=future)
    cases.append({
        "simple_differencing": diff,
        "nobs_diffuse": int(f.nobs_diffuse),
        "likelihood": float(f.llf_obs[f.nobs_diffuse :].sum()),
        "innovations": f.forecasts_error[0].tolist(),
        "variances": f.forecasts_error_cov[0, 0].tolist(),
        "predictions": pred.predicted_mean.tolist(),
        "forecast_variance": pred.var_pred_mean.tolist(),
    })
ma = SARIMAX([3, 2, 1, 4], order=(0, 0, 1)).filter([0.7, 2.0])
ma_forecast = ma.get_forecast(steps=2)
cases.append({
    "ma": 0.7,
    "likelihood": ma.llf,
    "predictions": ma_forecast.predicted_mean.tolist(),
    "forecast_variance": ma_forecast.var_pred_mean.tolist(),
})
json.dump({"statsmodels": statsmodels.__version__, "cases": cases}, sys.stdout, indent=2)
