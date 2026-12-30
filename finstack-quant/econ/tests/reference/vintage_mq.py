"""Replay the six-month two-vintage DynamicFactorMQ control with statsmodels 0.15.0."""

import sys

import numpy as np
from statsmodels.tsa.statespace.dynamic_factor_mq import DynamicFactorMQ

np.set_printoptions(precision=17)
for row in [[np.nan, np.nan], [2.0, -0.5]]:
    data = np.array([
        [1.0, np.nan, np.nan],
        [0.0, 1.0, np.nan],
        [np.nan, 0.5, 2.0],
        [1.0, 1.0, np.nan],
        [2.0, 1.0, np.nan],
        [*row, np.nan],
    ])
    model = DynamicFactorMQ(
        data, k_endog_monthly=2, factors=1, factor_orders=1, idiosyncratic_ar1=False, standardize=False
    )
    model.initialize_known(np.zeros(10), np.eye(10))
    fit = model.smooth([1.0, 2.0, 1.0, 0.5, 1.0, 1.0, 2.0, 1.0])
    forecast = fit.get_prediction(information_set="smoothed").predicted_mean[-1]
    sys.stdout.write(f"{fit.llf} {fit.smoothed_state[:, -1]} {forecast}\n")
