"""Statsmodels 0.15.0 controls for independent and correlated factor dynamics."""

import sys

import numpy as np
from statsmodels.tsa.api import VAR
from statsmodels.tsa.statespace.dynamic_factor_mq import DynamicFactorMQ
from statsmodels.tsa.statespace.kalman_smoother import KalmanSmoother

panel = np.array([[-1, 1], [2, 3], [0, 2], [1, 4], [2, 2], [-1, 0]], dtype=float)
scale = panel.std(axis=0, ddof=1)
z = (panel - panel.mean(axis=0)) / scale
model = DynamicFactorMQ(z, factors=1, factor_orders=1, idiosyncratic_ar1=False, standardize=False)
model.initialize_known(np.zeros(1), np.eye(1))

# The two normalized columns have positive correlation and equal variance.
score = z.sum(axis=1)
phi = np.linalg.lstsq(score[:-1, None], score[1:], rcond=None)[0][0]
score /= np.mean((score[1:] - phi * score[:-1]) ** 2) ** 0.5
loading = np.linalg.lstsq(score[:, None], z, rcond=None)[0][0]
noise = ((z - np.outer(score, loading)) ** 2).mean(axis=0)
previous = None
np.set_printoptions(precision=16)
sys.stdout.write(" ".join(model.param_names) + "\n")
for update in range(151):
    result = model.smooth([*loading, phi, 1, *noise], cov_type="none")
    done = previous is not None and abs(result.llf - previous) <= 1e-4 * (1 + abs(previous))
    if update == 0 or done:
        estimates = np.r_[update, result.llf - 6 * np.log(scale).sum(), phi, loading * scale, noise * scale**2]
        np.savetxt(sys.stdout, estimates[None, :])
        np.savetxt(sys.stdout, result.smoothed_state)
        np.savetxt(sys.stdout, result.forecast(3) * scale + panel.mean(axis=0))
    if done:
        break
    previous = result.llf
    f = result.smoothed_state[0]
    squares = result.smoothed_state_cov[0, 0] + f**2
    cross = result.smoothed_state_autocov[0, 0, :-1] + f[:-1] * f[1:]
    phi = cross.sum() / squares[:-1].sum()
    loading = (z.T @ f) / squares.sum()
    noise = ((z**2).sum(axis=0) - loading**2 * squares.sum()) / 6

# Unrestricted lag and covariance estimates for the two-block ragged case.
mixed = np.array([
    [-1, 2, 0, 1, 2, -1, 0, 2, 1, 3, -2, np.nan],
    [1, 3, 2, 4, 2, 0, 1, 0, 2, 4, 3, 1],
    [1, 5, -1, 3, 0, 5, 2, 0, 2, 4, 1, 3],
    [1, 2, -2, 5, 1, 4, 3, -1, 0, 3, 2, 2],
    [np.nan, np.nan, 2, np.nan, np.nan, 5, np.nan, np.nan, 0, np.nan, np.nan, 3],
]).T
unit = np.nanstd(mixed, axis=0, ddof=1)
location = np.nanmean(mixed, axis=0)
data = (mixed - location) / unit
columns = []
for block in (data[:, :2], data[:, 2:4]):
    x = np.nan_to_num(block)
    axes = np.linalg.svd(x, full_matrices=False)[2]
    columns.append((x @ axes[0]) * np.sign(axes[0, 0]))
scores = np.column_stack(columns)
scores /= np.sqrt(np.diag(VAR(scores).fit(2, trend="n").sigma_u_mle))
var = VAR(scores).fit(2, trend="n")
np.savetxt(sys.stdout, var.params.T)
np.savetxt(sys.stdout, var.sigma_u_mle)
drivers = scores[:, [0, 0, 1, 1, 0]]
drivers[2::3, 4] = scores[:, 0].reshape((-1, 3)).sum(axis=1)
slopes = np.nansum(drivers * data, axis=0) / np.sum((~np.isnan(data)) * drivers**2, axis=0)
errors = data - slopes * drivers
ar = np.linalg.lstsq(errors[:10, :1], errors[1:11, 0], rcond=None)[0][0]
white = np.nanmean(errors**2, axis=0)
white[0] /= 2
transition = np.zeros((9, 9))
transition[:2, [0, 1, 3, 4]] = var.params.T
transition[2, 2] = ar
transition[3:, :6] = np.eye(6)
design = np.zeros((5, 9))
design[np.arange(5), [0, 0, 1, 1, 0]] = slopes
design[4, [3, 6]] = slopes[4]
design[0, 2] = 1
process = np.zeros((3, 3))
process[:2, :2] = var.sigma_u_mle
process[2, 2] = white[0] * (1 - ar**2)
full = KalmanSmoother(k_endog=5, k_states=9, k_posdef=3)
full.bind(np.ascontiguousarray(np.vstack([data, np.full((3, 5), np.nan)])))
full.initialize_known(np.zeros(9), np.diag(np.tile([1, 1, white[0]], 3)))
full["selection"] = np.eye(9, 3)
full["transition"] = transition
full["state_cov"] = process
full["design"] = design
full["obs_cov"] = np.diag(white)
smoothed = full.smooth()
ll = smoothed.llf - (~np.isnan(data)).sum(axis=0) @ np.log(unit)
np.savetxt(sys.stdout, np.array([ll]))
np.savetxt(sys.stdout, smoothed.smoothed_state[:2, -3:].T)
np.savetxt(sys.stdout, smoothed.smoothed_state_cov[:2, :2, -1])
np.savetxt(sys.stdout, (design @ smoothed.smoothed_state[:, -3:]).T * unit + location)
