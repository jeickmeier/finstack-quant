# FACTOR-018: Annualized covariance and idiosyncratic horizon scaling

**Decision status:** Accepted 2026-11-17.

**Implementation status:** Forecast and matching configurations carry a common year fraction and agree on the annual issuer variance before horizon scaling.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Require one explicit finite nonnegative year fraction across Rust, Python, and WASM. Retire OneStep, NSteps, and Unconditional. Ten business days on a 252-day basis is 10/252 years.
2. Apply the same year fraction exactly once to both the authoritative annual systematic covariance and validated annual issuer residual variance. Take the square root after scaling when returning volatility. Preserve Ridge and LedoitWolf adjustments. Both Sample and EWMA use a flat variance rate across the horizon. [Systematic covariance](credit-covariance.md) · [Portfolio residual risk](../portfolio-attribution/13-credit-residual-risk-and-reporting.md).
3. Carry the horizon with the result and validate the forecast before handing it to portfolio risk. Reject invalid scales, missing required issuer state, and nonfinite results. A qualified zero horizon yields zero risk. For ten days on a 252-day basis, annual systematic variance of 252 bp² becomes 10 bp² and annual issuer variance of 100 bp² becomes 250/63 bp².

## Current implementation and evidence

[Forecasts](../../../../finstack-quant/factor/src/credit/forecast.rs)
require annual calibration, including the embedded matching configuration.
They scale the stored covariance once and take the issuer volatility root
after multiplying annual variance by years in scaled arithmetic. The
[matching row](../../../../finstack-quant/factor/src/credit/hierarchy/spec.rs)
and forecast must agree on both annual and horizon variance before
[portfolio use](../../../../finstack-quant/portfolio/src/factor_model/model/engine.rs).
Tests cover zero, ten business days, fractional and multiple years, invalid
scales, missing state and regularized covariance.

The four-year control exposes a former 25% disagreement. An override of
2.5 × 10⁻¹⁶⁶ in annual decimal spread is 2.5 × 10⁻¹⁶² annual bp. Its square
is about 1.265 units of `u = 2⁻¹⁰⁷⁴` bp². The stored annual variance rounds
to one unit. Four years therefore gives 4u and volatility 2⁻⁵³⁶ bp.
Scaling the unrounded square and rounding only at the end gave 5u.
The regression pins the annual value, matching variance and forecast
volatility. [Portfolio tests](../../../../finstack-quant/portfolio/src/factor_model/model/tests.rs)
exercise the combined risk handoff.

The [sovereign study](sovereign-study.md#forecasts-and-serial-dependence)
compares flat scaling with eight disjoint quarters in each holdout. The
2019–20 sample forecast of 167.4271 bp² exceeded the observed 136.5000 bp².
Serial dependence and changing volatility both limit interpretation.

## Historical audit

The following observations and test results describe earlier revisions
through December 2026. The current implementation and qualification status
appear above and in the [factor inventory](README.md).

**Historical implementation status:** Implemented; compared with the code on 2026-12-27. Every host takes one `years` fraction, and the forecast configuration carries it to the portfolio residual risk calculation.

**Historical validation status:** Tests check ten-day scaling, invalid horizons and measures, and that the portfolio scales systematic and residual variance once each. No out-of-sample forecast validation is implied.

### Observed choice and rationale

Forecast by scaling the calibrated authoritative covariance linearly in a requested year horizon, preserving Ridge/LedoitWolf adjustments. Sample and EWMA states use flat variance forecasts; no new observations or mean reversion are processed.

### Input domain and conventions

Stored covariance and idiosyncratic variances are annualized. The horizon is one finite nonnegative number of years. A ten-business-day horizon is 10/252. The former `OneStep`, `NSteps` and `Unconditional` choices are gone.

### Algorithm stages

1. Reject a horizon that is negative or not finite.
2. Validate the current model, which includes the covariance factor order and the annual basis of each issuer variance.
3. Multiply every stored covariance entry by the horizon and construct a validated FactorCovarianceMatrix. Do not rebuild from static_correlation or vol_state.factors.
4. Idiosyncratic lookup requires the issuer variance state; multiply stored Sample/EWMA variance by the same horizon, reject nonfinite/negative result, and return its square root. EWMA lambda is not used in this forecast.
5. `factor_model_at` clones the configuration, substitutes the scaled covariance and the caller's risk measure, records the horizon in the credit matching view, and validates the whole configuration, risk measure included, before returning it.

### Selection and controls

Horizon zero gives zero covariance and volatility after the same checks as any other horizon. Building the forecast wrapper only borrows the model; each forecast validates it.

### Limitations, failures, and fallbacks

Scaling may overflow, but covariance construction and idiosyncratic result checks reject nonfinite outputs. The matching view keeps annual issuer variances beside the horizon in `horizon_years`, and the portfolio scales them to that horizon under the [accepted portfolio residual contract](../portfolio-attribution/13-credit-residual-risk-and-reporting.md#accepted-decision-for-checked-issuer-residual-risk-and-hierarchy-reporting). A caller who replaces the covariance or the horizon alone must keep the two on the same basis; validation can only reject a zero horizon with a nonzero covariance.

### Alternatives and tradeoffs

Panel-frequency-relative horizons, actual day-count conversions, or mean-reverting forecasts would require an explicit clock/state model. Reconstructing covariance from volatility diagnostics would erase systematic regularization and is not an equivalent alternative.

### Implementation and evidence

- [src/credit/forecast.rs](../../../../finstack-quant/factor/src/credit/forecast.rs) — inspected implementation.

[src/credit/forecast.rs](../../../../finstack-quant/factor/src/credit/forecast.rs) tests locate zero/invalid scales, idiosyncratic overflow, the horizon handoff, and preservation of calibrated Ridge/LedoitWolf matrices. The mathematical square-root-of-time identity is conditional on the flat covariance assumption; no out-of-sample forecast validation is implied.
