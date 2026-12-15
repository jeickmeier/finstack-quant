# /// script
# requires-python = "==3.14.8"
# dependencies = [
#   "numpy==2.5.5", "scipy==1.18.1", "statsmodels==0.15.0", "pandas==3.1.2",
# ]
# ///
"""Reproduce the financial inference case from the repository root with uv."""

import hashlib
import json
from pathlib import Path
import platform
import warnings

import numpy as np
import scipy
from scipy.stats import chi2, chi2_contingency, f, power_divergence
import statsmodels
from statsmodels.regression.linear_model import OLS
from statsmodels.stats.diagnostic import breaks_cusumolsresid, het_arch
from statsmodels.stats.multitest import multipletests
from statsmodels.tools.sm_exceptions import InterpolationWarning
from statsmodels.tsa.stattools import coint, kpss
from statsmodels.tsa.vector_ar.vecm import coint_johansen


def _risk_case(returns: np.ndarray) -> list[float]:
    """Evaluate signed tail forecasts using uncentered moments and likelihood ratios."""
    n = returns.size
    innovations = np.maximum(-6.5 - returns, 0)
    hits = (innovations > 0).astype(int)
    observed = np.bincount(hits)
    lr = power_divergence(observed, np.array([0.8, 0.2]) * n, lambda_="log-likelihood").statistic
    transitions = np.bincount(hits[:-1] * 2 + hits[1:]).reshape(2, 2)
    independence = chi2_contingency(transitions, correction=False, lambda_="log-likelihood").statistic
    scores = np.column_stack((hits - 0.2, innovations / 0.2 - 4))
    omega = scores.T @ scores / n
    for lag, weight in [(1, 2 / 3), (2, 1 / 3)]:
        moment = scores[lag:].T @ scores[:-lag] / n
        omega += weight * (moment + moment.T)
    m = scores.mean(axis=0)
    test = n * (m @ np.linalg.solve(omega, m))
    return [chi2.sf(lr, 1), chi2.sf(independence, 1), chi2.sf(lr + independence, 2), chi2.sf(test, 2)]


def _finance_case() -> dict[str, object]:
    """Construct two random walks with one stationary linear combination."""
    rng = np.random.default_rng(61000)
    x, z = rng.integers(-5, 6, size=(2, 60)).cumsum(axis=1)
    spread = rng.integers(-7, 8, size=x.size)
    y = 2 * x + spread
    system = np.column_stack((y, x, z))

    # Regress changes on both factors to test alpha=0, beta[x]=2 together.
    returns = np.diff(y)
    design = np.column_stack((np.ones(len(returns)), np.diff(x), np.diff(z)))
    ols = OLS(returns, design).fit()
    hac = ols.get_robustcov_results(cov_type="HAC", maxlags=3, use_correction=False)
    wald = hac.wald_test((np.eye(3)[:2], np.array([0.0, 2.0])), use_f=False, scalar=True)
    cusum = breaks_cusumolsresid(ols.resid, ddof=3)
    arch = het_arch(ols.resid, nlags=3, ddof=3, result_object=True)
    split = 25
    rss = OLS(returns[:split], design[:split]).fit().ssr + OLS(returns[split:], design[split:]).fit().ssr
    df = len(returns) - 6
    chow = (ols.ssr - rss) / 3 / (rss / df)

    # Real roots can have a complex dtype. Check them explicitly before
    # using rank statistics, and use only the statistic for bounded KPSS.
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", np.exceptions.ComplexWarning)
        johansen = coint_johansen(system, det_order=0, k_ar_diff=2)
        np.testing.assert_allclose(johansen.eig.imag, 0.0, atol=1e-12)
        warnings.simplefilter("ignore", InterpolationWarning)
        kpss_stat = kpss(spread, regression="c", nlags=4, result_object=True)[0]
    eg = coint(y, x, trend="c", maxlag=2, autolag=None)
    p_values = [float(wald.pvalue), cusum[1], arch[1], f.sf(chow, 3, df), eg[1]]
    return {
        "levels": system.tolist(),
        "hac": hac.cov_params().tolist(),
        "wald": [wald.statistic, float(wald.pvalue)],
        "cusum": list(cusum[:2]),
        "arch": list(arch[:2]),
        "chow": [chow, f.sf(chow, 3, df)],
        "trace": johansen.trace_stat.tolist(),
        "max_eigen": johansen.max_eig_stat.tolist(),
        "eg": list(eg[:2]),
        "kpss": kpss_stat,
        "risk": _risk_case(returns),
        "adjusted": [multipletests(p_values, method=m)[1].tolist() for m in ("holm", "bonferroni", "fdr_bh", "fdr_by")],
    }


if __name__ == "__main__":
    path = Path(__file__)
    cases = [_finance_case()]
    data = json.dumps(cases, sort_keys=True, allow_nan=False)
    meta = {
        "suite_id": "econ_finance",
        "description": "Joint financial inference on the same three synthetic price series",
        "reference_source": {"name": "statsmodels", "version": statsmodels.__version__},
        "generated": {
            "at": "2026-12-14",
            "by": path.name,
            "command": "uv run --no-project --script finstack-quant/econ/tests/golden/finance.py",
        },
        "status": "provisional",
        "schema_version": 1,
        "extra": {
            "source": "https://www.statsmodels.org/stable/api.html",
            "python": platform.python_version(),
            "numpy": np.__version__,
            "scipy": scipy.__version__,
            "generator_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "sorted_cases_sha256": hashlib.sha256(data.encode()).hexdigest(),
            "abs_tolerance": 1e-10,
            "rel_tolerance": 1e-8,
        },
    }
    output = json.dumps({"meta": meta, "cases": cases}, indent=2, allow_nan=False)
    path.with_suffix(".json").write_text(output + "\n", encoding="utf-8")
