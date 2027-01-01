# FEATURES-021: Inclusive rolling OLS betas and current-row residuals

**Decision status:** Accepted 2026-11-17. Amended 2026-12-27: the function is `rolling_regression` and also returns the coefficients and R².

**Implementation status:** [Production code](../../../../finstack-quant/features/src/multi.rs). Window fits distinguish unavailable estimates from failed computation. All returned coefficients must be representable, even on exact lines.

**Validation status:** [Controls](../../../../finstack-quant/features/tests/features/fit_contract.rs) cover rank loss, exact lines and mixed-scale projections. See [verification and limits](README.md#verification).

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See [scope and source ledger](README.md).

## Accepted decision

1. Fit complete rows in the inclusive trailing window using the checked full-rank SVD contract. Require at least max(min_periods, p) complete rows, where p counts exposures and the intercept. The intercept defaults to on. Allow intercept-only fitting and reject a request with neither exposures nor an intercept. [Shared OLS](20-scaled-svd-neutralization.md).
2. Return four kinds of column: `intercept`, one `beta_<name>` per named factor, `r_squared` and `residual`. The names follow the rule of pipeline operations: not blank, not `values`, not repeated. Without an intercept there is no `intercept` column and R² is measured about zero. R² is missing when the responses of the window do not vary, or without an intercept when they are all zero. Betas and R² describe the window, so they are given at a row whose own data are missing, as `rolling_beta` does. A coefficient that cannot be represented fails the call.
3. The residual is the current row's observed minus fitted value in response units, with the current row included in its own fit. Return missing for an incomplete current row, insufficient complete rows, or rank deficiency. Preserve small representable residuals. Solver or arithmetic failures fail the whole call. [Numerical failure policy](02-parameters-missing-and-failure.md).

For exposures [1, 2, 3, 4] and responses [1, 1, 2, missing], a four-row window with minimum count 3 gives [missing, missing, 1/6, missing].

## Historical audit

The following observations and evidence describe the earlier audit. The current implementation and validation status appear above.

**Earlier implementation assessment.** Inclusive rolling fits and missing-window behavior are implemented. Empty-design admission and checked raw residual evaluation require reconciliation.

**Earlier validation.** Exact arithmetic checked rolling residuals with a missing current response. Rust fixtures were inspected. Empty-design and solver boundaries still require qualification.

## Observed scope and selection

`rolling_regression` uses the [scaled SVD solver](20-scaled-svd-neutralization.md) per entity and inclusive trailing row window. Parameters are positive `window` (default 1), `min_periods` (default window, <=window), and boolean `fit_intercept` (default true). Exposure columns and entity/order keys must match the response row count. The result holds the coefficients of the window and the residual at the current row, not a forecast.

## Ordered algorithm and failures

1. Validate parameters and shapes before scanning data; sort entities and order keys using the shared deterministic ordering.
2. For each trailing window, collect rows with finite y and every finite exposure. Require at least max(number_of_columns_including_intercept,min_periods) complete rows. Windows include missing rows in membership even though missing rows cannot count toward readiness.
3. Fit the same normalized full-rank SVD and exact-fit roundoff threshold described in FEATURES-020. No-fit from insufficient count, zero design width/spread or rank deficiency leaves the current output None and proceeds to the next row.
4. If a fit exists, evaluate only the current row. A missing current response/exposure gives None even if earlier complete rows support a fit. A finite complete current row is included in the estimation and its own fitted residual; this is an in-sample end-of-window residual, not a next-period forecast error.
5. SVD nonconvergence, solve errors or nonfinite coefficients are errors, not silently missing windows. Final nonfinite emitted residuals fail the entire public call. No partial result is returned.

Outputs retain dependent-variable units; time is entity-row position and lexical order, with no date interval or frequency conversion. A one-column intercept-only fit is possible when exposures is empty; no-intercept plus empty exposures has width zero and never fits. Exactly determined complete windows are allowed, often yielding roundoff-clamped zero residuals.

## Rationale, alternatives and evidence

Documentation explicitly distinguishes rolling rank-deficient None from cross-sectional whole-call failure. Proposed rationale is preserving a time series through unestimable windows, but whether that policy should expose diagnostic reasons remains a pending choice. Prior-only training windows, leave-one-out residuals, regularization and skipping to the latest finite observation would change the calculation and are not selected.

- Owning [rolling regression](../../../../finstack-quant/features/src/multi.rs): `rolling_regression`, `prepare_design`; [row windows](../../../../finstack-quant/features/src/index.rs).
- [Reference panels](../../../../finstack-quant/features/tests/data/README.md#multi-column-references) hold numpy coefficients, R² and residuals for two correlated factors with gaps, checked in all three hosts. One factor agrees with `rolling_beta`, and one series without gaps agrees with `econ.rolling_linear`.
- Inspected [transform tests](../../../../finstack-quant/features/tests/features/transforms.rs) expect final residual 1/3 for one hand three-row fit.
- Inspected [audit regressions](../../../../finstack-quant/features/tests/features/audit_regressions.rs): `rolling_regression_requires_the_configured_complete_row_count` requires four complete rows in a five-row window, gives final residual .5, and contrasts all-None singular rolling output with cross-sectional error. Exposure-unit sweeps also compare the final rolling residual to 1/6.

See the [baseline review](README.md#baseline-review) and [Features register](../FOLLOW_UPS.md#features).
