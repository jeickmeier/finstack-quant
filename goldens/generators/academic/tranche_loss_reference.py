"""Independent finite-pool Gaussian loss references (Vasicek 1987; Hull & White 2004).

Run: uv run --no-project --with scipy==1.18.1 python goldens/generators/academic/tranche_loss_reference.py
prints the expected losses of production_tranche_loss_reference.json. Add
--distribution to print the default-count probabilities of pool_loss_distribution.json.
Uses SciPy's binomial CDF identity and QUADPACK adaptive Gauss-Kronrod
integration, with a separate composite Gauss-Legendre cross-check.
https://docs.scipy.org/doc/scipy/reference/generated/scipy.integrate.quad.html
No finstack pricing or probability functions are used.
"""

import json
import math
import sys
import warnings

import numpy as np
from scipy.integrate import IntegrationWarning, quad, quad_vec
from scipy.special import ndtr, ndtri, roots_legendre
from scipy.stats import binom

warnings.simplefilter("error", IntegrationWarning)
cases = [
    (125, 0.01, 0.3, 0.03),
    (125, 0.05, 0.7, 0.03),
    (125, 0.10, 0.95, 0.07),
    (125, 0.05, 0.99, 0.03),
    (125, 0.001, 0.3, 0.1),
    (10, 0.05, 0.3, 0.03),
    (125, 0.08, 0.95, 0.15),
    (125, 0.08, 0.95, 0.30),
    (125, 0.08, 0.99, 0.15),
    (125, 0.08, 0.99, 0.30),
]
RECOVERY = 0.4


def default_count_probabilities(n, pd, rho):
    """Probabilities of 0 to n defaults, by adaptive Gauss-Kronrod and by composite Gauss-Legendre."""
    threshold = ndtri(pd)
    counts = np.arange(n + 1)

    def integrand(z):
        conditional_pd = ndtr((threshold - math.sqrt(rho) * z) / math.sqrt(1 - rho))
        return np.exp(binom.logpmf(counts, n, conditional_pd) - z * z / 2) / math.sqrt(2 * math.pi)

    value, error = quad_vec(
        integrand, -10, 10, epsabs=1e-13, epsrel=1e-15, norm="max", limit=2000, points=list(range(-9, 10))
    )
    # At 0.99 correlation each count probability is a narrow peak in the factor.
    width = 1 / 16
    nodes, weights = roots_legendre(32)
    check = sum(
        width / 2 * weight * integrand(a + width / 2 * (node + 1))
        for a in np.arange(-10, 10, width)
        for node, weight in zip(nodes, weights, strict=True)
    )
    gap = float(np.max(np.abs(value - check)))
    if error > 1e-13 or gap > 1e-13 or abs(math.fsum(value) - 1) > 1e-13:
        raise ValueError(f"Reference not converged: error={error}, gap={gap}, mass={math.fsum(value)}")
    return value, error, gap


if sys.argv[1:] == ["--distribution"]:
    distributions = []
    for n, pd, rho in dict.fromkeys((n, pd, rho) for n, pd, rho, _ in cases):
        value, error, gap = default_count_probabilities(n, pd, rho)
        distributions.append({
            "n": n,
            "pd": pd,
            "correlation": rho,
            "recovery": RECOVERY,
            "losses": [(1 - RECOVERY) * count / n for count in range(n + 1)],
            "probabilities": value.tolist(),
            "estimated_error": error,
            "legendre_gap": gap,
        })
    print(
        json.dumps(
            {
                "source": "SciPy 1.18.1 binomial log mass; adaptive quad_vec checked against composite GL32",
                "units": "Losses are fractions of pool notional for 0 to n defaults. Probabilities are decimals.",
                "tolerance": {
                    "losses": 1e-15,
                    "probabilities": 2e-10,
                    "reason": "Losses are rounding only. Each probability is the difference of two factor "
                    "expectations with an absolute budget of 1e-10 each. The reference error is below 1e-13.",
                },
                "cases": distributions,
            },
            indent=2,
        )
    )
    sys.exit()
rows = []
for n, pd, rho, cap in cases:
    unit_loss = (1 - RECOVERY) / n
    count_below_cap = min(n, math.floor(cap / unit_loss))
    threshold = ndtri(pd)

    def integrand(z, threshold=threshold, rho=rho, unit_loss=unit_loss, n=n, count_below_cap=count_below_cap, cap=cap):
        """Conditional binomial capped loss multiplied by normal density."""
        conditional_pd = ndtr((threshold - math.sqrt(rho) * z) / math.sqrt(1 - rho))
        conditional_loss = unit_loss * n * conditional_pd * binom.cdf(
            count_below_cap - 1, n - 1, conditional_pd
        ) + cap * binom.sf(count_below_cap, n, conditional_pd)
        return conditional_loss * np.exp(-z * z / 2) / math.sqrt(2 * math.pi)

    value, error = quad(integrand, -10, 10, epsabs=1e-13, epsrel=1e-12, points=list(range(-9, 10)), limit=500)
    nodes, weights = roots_legendre(32)
    check = sum(0.125 * np.dot(weights, integrand(a + 0.125 * (nodes + 1))) for a in np.arange(-10, 10, 0.25))
    if error > 1e-13 or abs(value - check) > 1e-13:
        raise ValueError(f"Reference not converged: value={value}, error={error}, check={check}")
    rows.append({
        "n": n,
        "pd": pd,
        "correlation": rho,
        "cap": cap,
        "recovery": RECOVERY,
        "expected_loss": value,
        "estimated_error": error,
        "independent_legendre": float(check),
    })
print(
    json.dumps(
        {
            "source": "SciPy 1.18.1 binomial CDF; QUADPACK and composite GL32",
            "gaussian_tail_mass_bound": math.erfc(10 / math.sqrt(2)),
            "cases": rows,
        },
        indent=2,
    )
)
