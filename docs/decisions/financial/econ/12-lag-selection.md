# ECON-012 · Common-sample VAR lag selection

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`select_lags`](../../../../finstack-quant/econ/src/series/var.rs).

**Validation status** — Evidence located in [VAR tests](../../../../finstack-quant/econ/tests/series/var.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#dynamic-models).

## Scope and proposed rationale

Compare [VAR orders](../../../REFERENCES.md#econ-lags) from one through a
caller-supplied maximum P on the same outcome dates. Holding those dates
fixed keeps early observations from entering only shorter models. The
tradeoff is fewer observations for those models than a separate full-history
[VAR fit](06-var.md) would use.

## Selection and computation

1. For T equally spaced rows and k series, reserve the first P rows for
   lags. Each candidate uses `n = T − P` response rows, the same named series
   and the same intercept setting. A positive forecast horizon is required
   by the shared specification and has no effect on the scores.
2. Estimate each order p and take the log determinant of the innovation
   covariance with divisor n. Compute it as twice the sum of log diagonal
   entries of the lower Cholesky factor.
3. With `d = k(kp + intercept_flag)`, add `2d/n` for AIC,
   `2 ln(ln n) d/n` for Hannan–Quinn, and `ln(n) d/n` for BIC. Omit
   likelihood and parameter terms common to all orders.
4. Return every score and each criterion’s minimizing order. Exact ties
   retain the smaller order. A deficient design, singular innovations
   or insufficient common rows fail the comparison.

The result leaves the choice among criteria and any subsequent refit to
the caller. It gives no stability guarantee.

## Evidence

For a two-order example with six common response rows, the hand innovation
variances are `19/24` and `5/12`. Perturbing the first level changes only
the longer fit. A bivariate example checks the determinant and the count
of six parameters. Numeric comparisons use `2e-12 × max(1, |expected|)`.
