# COVENANTS-09: Lognormal overlay and analytic marginal breach probability

**Decision status:** Accepted 2026-11-17 for the positive-projection lognormal overlay, explicit clock and stable analytic tails.

**Implementation status:** Implemented and reconciled on 2026-12-28. Explicit stochastic reference date and volatility, stable log-ratio direct normal-tail evaluation avoiding upper-tail cancellation, validated output probabilities, and deterministic-only/indeterminate handling outside the positive domain are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Use the mean-preserving lognormal overlay on a valid positive base projection with positive time and volatility. Use the explicit reference date and divide elapsed calendar days by 365.25. The supplied annual log-volatility uses that basis. Hold trigger and denominator observations fixed. Report a marginal probability conditional on the projection and volatility. [Forecast composition](08-forecast-composition.md).
2. Use the exact base-case comparison when time or volatility is zero. A valid nonpositive projection retains its deterministic assessment and carries no modeled probability. Indeterminate, incomplete and unassessed tests carry no modeled probability. In the positive stochastic domain, a nonpositive threshold gives probability one for a maximum and zero for a minimum.
3. For positive thresholds, compute the standardized boundary from a stable log ratio and use the normal lower tail for a minimum and upper tail for a maximum. Validate the result before publishing a finite probability in `[0,1]`. Check extreme arithmetic and use stable equivalent expressions wherever the exact result remains representable. [Normal distribution reference](https://www.itl.nist.gov/div898/handbook/eda/section3/eda3661.htm).

## Observed model and formula

Analytic forecasting is selected explicitly with `ForecastMode::Analytic { volatility, reference_date }` and requires finite annualized log-volatility `volatility >= 0`, an explicit `reference_date` on or before every test date, and `Some(cutoff)` with finite `breach_probability_cutoff` in `[0, 1]` (deterministic mode requires `breach_probability_cutoff: None`). No volatility is calibrated or inferred.

For each active finite positive base projection `b`, elapsed time is `T = whole_calendar_days(test_date - reference_date) / 365.25` (ACT/365.25). The overlay is `V(T) = b * exp(-0.5 * sigma^2 * T + sigma * W(T))`, holding denominators and trigger observations fixed. Valid nonpositive finite base projections, indeterminate ratios, incomplete inputs, and unassessed outcomes (`Inactive`, `Waived`, `Untriggered`, `RequiresExternalAssessment`) retain their explicit deterministic `CovenantOutcome` and emit `None` for `breach_probability` and `breach_probability_stderr`.

When contractual `ComparisonRounding` applies, `ComparisonRounding::stochastic_boundary_f64` translates the rounded threshold into the exact continuous boundary `h` before evaluating the tail. For `h <= 0` with positive `b`, an upper-bound (`BoundKind::AtMost`) covenant returns probability `1.0` and a lower-bound (`BoundKind::AtLeast`) covenant returns `0.0`.

For positive `h`, `stable_log_ratio(h, b)` computes `ln(h / b)` via `((h - b) / b).ln_1p()` when `h / b` is finite and in `[0.5, 2.0]` (avoiding catastrophic rounding near unity), and `h.ln() - b.ln()` outside that interval, rejecting non-finite intermediates with `Error::Computation`. Letting `s = sigma * sqrt(T)`, the zero-dispersion limit (`s == 0.0`) returns the exact step indicator from `log_ratio`, and non-finite `s` maps cleanly to `z = +∞`. Otherwise `z = (log_ratio + 0.5 * sigma^2 * T) / s` and `lognormal_breach_probability` evaluates `norm_cdf(-z)` directly for `BoundKind::AtMost` and `norm_cdf(z)` for `BoundKind::AtLeast`—avoiding `1 - Phi(z)` upper-tail cancellation because core `norm_cdf` evaluates `0.5 * libm::erfc(-x * FRAC_1_SQRT_2)`. Output probabilities are validated to be finite and within `[0.0, 1.0]` before returning; analytic entries carry `breach_probability_stderr = Some(0.0)`.

## Rationale, alternatives and limitations

Direct upper-tail evaluation via `norm_cdf(-z)`, continuous rounding boundaries, near-unity `((h - b) / b).ln_1p()`, and checked intermediate/output validation keep marginal probabilities accurate across extreme scales, near-threshold inputs, and rare tails (e.g., at `z = 9`, `0.5 * erfc(9 / sqrt(2)) ≈ 1.12858840595384e-19`, whereas `1 - Phi(9)` cancels to `0.0` in binary64). Zero analytic standard error indicates absence of Monte Carlo sampling noise, not absence of model or volatility-calibration uncertainty. Joint numerator/denominator dynamics, default intensities, and first-passage barriers require separate models.

## Evidence

Owning [forecast orchestration and rounding boundaries](../../../../finstack-quant/covenants/src/forward/forecast.rs), [analytic lognormal probability and `stable_log_ratio`](../../../../finstack-quant/covenants/src/forward/sim.rs), [forecast contracts](../../../../finstack-quant/covenants/src/forward/types.rs), [core CDF](../../../../finstack-quant/core/src/math/special_functions/normal.rs), and [dated series wrappers](../../../../finstack-quant/covenants/src/series.rs). [Probability qualification tests](../../../../finstack-quant/covenants/tests/covenants/probability_qualification.rs) verify ACT/365.25 leap-year and lower-tail external references, rare-tail `z = 9` and extreme scales without cancellation, near-unity `((h - b) / b).ln_1p()` precision against an independent 50-digit Decimal reference, continuous comparison-rounding boundaries, and `None` probabilities on degenerate/nonpositive/indeterminate outcomes.

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
