//! Portfolio performance measurement — TWRR, MWRR, and GIPS-style linking.
//!
//! The raw PV delta on `ReplaySummary.total_mtm_pnl` ignores external
//! cashflows (contributions, withdrawals, fees, dividends) and so
//! conflates manager alpha with client capital moves, which is not a
//! legitimate return under any industry standard.
//!
//! This module adds:
//!
//! * [`TwrrPeriod`] + [`twrr_modified_dietz`] — per-period return using
//!   the Modified-Dietz approximation
//!   `r = (EMV − BMV − Σ CF_i) / (BMV + Σ w_i · CF_i)`
//!   where `w_i = (T − t_i) / T` is the day-weighted cashflow fraction.
//!   This is the CFA / GIPS-standard sub-period return (GIPS 2020
//!   Standard 2.A.6) when a true time-weighted return is not available
//!   due to mid-period flows.
//!
//! * [`twrr_linked`] — geometric linking across sub-periods
//!   `R_total = Π (1 + r_i) − 1`.
//!   Produces the annualised return over the full horizon.
//!
//! * [`mwr_xirr`] — money-weighted return via the existing
//!   [`finstack_quant_core::cashflow::xirr`] solver. Returns the annualised
//!   dollar-weighted IRR of the cashflow stream, Newton-Raphson with
//!   fallback to bracketed bisection.
//!
//! # Conventions
//!
//! All monetary quantities are `f64` in this module to match the rest
//! of the `portfolio` crate's signatures (see workspace INVARIANTS.md
//! — Decimal migration is tracked as a separate work item). Times are
//! year-fractions produced by the caller's day-count convention; this
//! module is day-count agnostic.
//!
//! ## Dietz vs XIRR cashflow signs
//!
//! Modified Dietz and XIRR use **opposite** signs for the same economic
//! flow. Do not pass one signed series to both APIs without flipping.
//!
//! | Economic flow | [`crate::performance::DietzFlow::amount`] / [`TwrrPeriod`] | [`DatedCashflow`] / [`mwr_xirr`] |
//! | --- | --- | --- |
//! | Contribution into the portfolio | **positive** | **negative** |
//! | Withdrawal / distribution to the investor | **negative** | **positive** |
//! | Terminal market value | `ending_market_value` (not a flow) | **positive** |
//!
//! Dietz is written from the portfolio's books (GIPS / CFA): a contribution
//! increases assets under management. XIRR solves NPV = 0 from the
//! investor's cash account, so the opening investment is an outflow.
//!
//! # References
//!
//! - CFA Institute, *GIPS Standards* (2020 edition), §2.A — Calculation
//!   Methodology, Modified-Dietz, Time-Weighted Returns.
//! - Feibel, B. (2003). *Investment Performance Measurement.* Wiley.
//!   Ch. 2–4 (Dietz formulas), Ch. 9 (money-weighted return).
//! - Shaw, W. T. (1990). "On the solution of f(x) = 0 by Newton-Raphson
//!   when f has no simple root." (Context for Newton+Brent fallback in
//!   XIRR.) `docs/REFERENCES.md#brent-1973`

use finstack_quant_core::dates::Date;
use serde::{Deserialize, Serialize};

/// A single sub-period of a portfolio, with the information needed to
/// compute a Modified-Dietz return.
///
/// * `beginning_market_value` — portfolio PV at the period's start.
/// * `ending_market_value` — portfolio PV at the period's end.
/// * `cashflows` — external flows during the period. Each flow's
///   `fraction_of_period_remaining` is the time from the flow to the
///   period end divided by the total period length, i.e., the Dietz
///   weight `w_i = (T − t_i) / T ∈ [0, 1]`. A flow *at the start* of
///   the period has `w_i = 1`; a flow *at the end* has `w_i = 0`.
///
/// On the wire `cashflows` may be omitted, meaning a period with no external
/// flows; unknown keys are rejected.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TwrrPeriod {
    /// PV at period start.
    pub beginning_market_value: f64,
    /// PV at period end.
    pub ending_market_value: f64,
    /// External cashflows during the period.
    ///
    /// Sign convention: **positive** = contribution into the portfolio
    /// (capital added by the client); **negative** = withdrawal. This
    /// matches `ReplaySummary.total_pnl` conventions already in use in
    /// `portfolio::replay` and is the **opposite** of [`DatedCashflow`] /
    /// [`mwr_xirr`]. See the module-level Dietz vs XIRR table. Empty (the
    /// wire default when omitted) for a period with no external flows.
    #[serde(default)]
    pub cashflows: Vec<DietzFlow>,
}

/// A single external cashflow within a TWRR sub-period.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DietzFlow {
    /// Signed flow amount from the portfolio's books: positive = contribution
    /// into the portfolio; negative = withdrawal. Opposite of
    /// [`DatedCashflow::amount`].
    pub amount: f64,
    /// Day-weighted fraction of the period from the flow to period end,
    /// `w = (T − t_flow) / T ∈ [0, 1]`. Flow at period start has `w = 1`;
    /// flow at period end has `w = 0`.
    pub fraction_of_period_remaining: f64,
}

/// Modified-Dietz per-period return.
///
/// ```text
/// r = (EMV − BMV − Σ CF_i) / (BMV + Σ w_i · CF_i)
/// ```
///
/// # Arguments
///
/// * `period` - Beginning and ending market values plus signed external flows
///   whose fractions specify the remaining portion of the measurement period.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when:
/// - a cashflow's `fraction_of_period_remaining` is non-finite or outside
///   `[0, 1]` (weights are never silently clamped);
/// - the Dietz denominator (BMV adjusted for weighted cashflows) is non-finite
///   or non-positive — a typical sign of an error-case portfolio (zero NAV
///   after redemptions, or mis-specified flows) where the return is not
///   meaningfully defined;
/// - the resulting return is non-finite (non-finite market values).
pub fn twrr_modified_dietz(period: &TwrrPeriod) -> finstack_quant_core::Result<f64> {
    for (index, flow) in period.cashflows.iter().enumerate() {
        if !flow.fraction_of_period_remaining.is_finite()
            || !(0.0..=1.0).contains(&flow.fraction_of_period_remaining)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Modified-Dietz cashflow {index} has fraction_of_period_remaining = {}; \
                 it must be finite and within [0, 1]",
                flow.fraction_of_period_remaining
            )));
        }
    }

    let numerator = period.ending_market_value
        - period.beginning_market_value
        - period.cashflows.iter().map(|f| f.amount).sum::<f64>();

    let denominator = period.beginning_market_value
        + period
            .cashflows
            .iter()
            .map(|f| f.fraction_of_period_remaining * f.amount)
            .sum::<f64>();

    if !denominator.is_finite() || denominator <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Modified-Dietz denominator (BMV + sum of weighted cashflows) is {denominator}; \
             it must be finite and strictly positive for the return to be defined"
        )));
    }

    let r = numerator / denominator;
    if !r.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Modified-Dietz return is non-finite ({r}); check that beginning and ending \
             market values and cashflow amounts are finite"
        )));
    }
    Ok(r)
}

/// Result of geometrically linking sub-period returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LinkedReturn {
    /// Cumulative return over the full horizon: `Π(1 + r_i) − 1`.
    pub cumulative: f64,
    /// Annualised return assuming the supplied `horizon_years` covers
    /// the full sequence of periods; equal to `cumulative` when
    /// `is_annualised` is false.
    pub annualised: f64,
    /// Whether `annualised` was annualised: true when `horizon_years` is at
    /// least one year. Shorter (or non-positive) horizons are reported
    /// cumulatively per GIPS 2020, so `annualised` then mirrors `cumulative`.
    pub is_annualised: bool,
    /// Number of sub-periods linked.
    pub num_periods: usize,
}

/// A dated cashflow amount for money-weighted return calculations.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedCashflow {
    /// Cashflow date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Signed amount from the investor's cash account: contributions are
    /// negative; terminal value or distributions back to the investor are
    /// positive. Opposite of [`DietzFlow::amount`].
    pub amount: f64,
}

/// Geometrically link sub-period returns. GIPS 2020 §2.A.6.b.i.
///
/// # `horizon_years` convention
///
/// `horizon_years` is the elapsed time covered by the full sequence of
/// sub-periods, expressed as a **fraction of a 365-day calendar year**
/// (i.e. an annualization base of 365 calendar days). The function does
/// not assume a trading-day calendar and does *not* know about 252 / 360 /
/// 365.25 conventions — callers that report on a trading-day basis must
/// convert (e.g. `trading_days / 252` for ACT/252-quoted strategies)
/// before passing the value here.
///
/// Recommended computation at the call site:
/// `(end_date - start_date).whole_days() as f64 / 365.0`. This matches
/// GIPS guidance for periods longer than one year and keeps results
/// comparable across calendar regimes. Pass `0.0` (or any non-positive
/// value) to skip annualization and return only the cumulative figure. Per GIPS
/// 2020, horizons shorter than one year are also reported as cumulative rather
/// than annualized. In those cases the `annualised` field mirrors `cumulative`
/// and `is_annualised` is false, so a report can say which figure it shows.
///
/// # Arguments
///
/// * `periods` - Sequential sub-period returns as decimal fractions, such as
///   `0.02` for 2%; every value must be finite and greater than -1. A
///   complete loss terminates the return series and is rejected.
/// * `horizon_years` - Full elapsed horizon in 365-day calendar years; must be
///   finite. Values below one, including zero and negative values, skip
///   annualization.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when:
/// - `horizon_years` is NaN or infinite;
/// - any sub-period return is non-finite or at most -1;
/// - the compounded growth factor `Π(1 + r_i)` is non-finite or non-positive,
///   which means the portfolio was wiped out (or worse) and no geometric link
///   is defined.
pub fn twrr_linked(
    periods: &[f64],
    horizon_years: f64,
) -> finstack_quant_core::Result<LinkedReturn> {
    if !horizon_years.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "TWRR horizon_years is {horizon_years}; it must be a finite number of \
             365-day years (a non-positive horizon skips annualization)"
        )));
    }
    for (index, r) in periods.iter().enumerate() {
        if !r.is_finite() || *r <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TWRR sub-period return {index} is invalid ({r}); every linked \
                 sub-period return must be finite and greater than -1"
            )));
        }
    }
    // PORTFOLIO-ATTRIBUTION-004. Avoid losing small returns to rounding in
    // 1 + r and intermediate wealth products, including during annualization.
    let log_growth =
        finstack_quant_core::math::summation::neumaier_sum(periods.iter().map(|r| r.ln_1p()))?;
    let growth = log_growth.exp();
    if !growth.is_finite() || growth <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "TWRR compounded growth factor is {growth}; it must be finite and strictly \
             positive (a sub-period return of -100% or worse leaves the linked return undefined)"
        )));
    }
    let cumulative = log_growth.exp_m1();
    let is_annualised = horizon_years >= 1.0;
    let annualised = if is_annualised {
        (log_growth / horizon_years).exp_m1()
    } else {
        cumulative
    };
    Ok(LinkedReturn {
        cumulative,
        annualised,
        is_annualised,
        num_periods: periods.len(),
    })
}

/// Money-weighted return via XIRR. Thin convenience wrapper over
/// [`finstack_quant_core::cashflow::xirr`] for symmetry with [`twrr_linked`].
///
/// The sign convention expected by `xirr` is that contributions
/// (capital in) are **negative** and withdrawals / terminal value
/// are **positive** — opposite to [`DietzFlow::amount`] above — because
/// XIRR solves the PV-zero condition from the investor's perspective.
/// Callers coming from Dietz-flow input should flip signs at the
/// boundary.
///
/// The returned annualized rate uses the core XIRR helper's `Act/365F` basis.
/// Net dated flows must change sign exactly once. Nonconventional streams
/// with additional sign changes are rejected because their return can be
/// ambiguous; this function does not select among multiple roots.
///
/// # Arguments
///
/// * `cashflows` - Dated investor-perspective cashflows: contributions are
///   negative and withdrawals or terminal value are positive. Dates may be
///   unsorted; equal dates are netted and zeros removed before requiring
///   exactly one sign change.
///
/// # Errors
///
/// Propagates XIRR validation and numerical-solver errors, including an
/// insufficient or invalid cashflow series, more than one net sign change,
/// and failure to find an accurate finite return greater than -1.
pub fn mwr_xirr(cashflows: &[DatedCashflow]) -> finstack_quant_core::Result<f64> {
    let flows: Vec<_> = cashflows
        .iter()
        .map(|flow| (flow.date, flow.amount))
        .collect();
    finstack_quant_core::cashflow::xirr(&flows)
}
#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    /// Canonical single-period Modified-Dietz from the CFA Institute
    /// GIPS Handbook worked example:
    ///
    /// * BMV = 10 000 000
    /// * EMV = 10 500 000
    /// * Single contribution of 1 000 000 at 40% of the way through
    ///   the period (so w = 0.60).
    /// * Modified-Dietz:
    ///   `(10_500_000 − 10_000_000 − 1_000_000) / (10_000_000 + 0.60 · 1_000_000)`
    ///   `= −500_000 / 10_600_000`
    ///   `≈ −0.0471698113`.
    #[test]
    fn modified_dietz_matches_canonical_gips_example() {
        let period = TwrrPeriod {
            beginning_market_value: 10_000_000.0,
            ending_market_value: 10_500_000.0,
            cashflows: vec![DietzFlow {
                amount: 1_000_000.0,
                fraction_of_period_remaining: 0.60,
            }],
        };
        let r = twrr_modified_dietz(&period).expect("finite return");
        let expected = -0.04716981132075472;
        assert!(
            (r - expected).abs() < 1e-12,
            "Modified-Dietz deviates from GIPS reference: r = {r}, expected = {expected}"
        );
    }

    /// Zero-flow sanity: Modified-Dietz reduces to the simple return.
    #[test]
    fn modified_dietz_no_flows_equals_simple_return() {
        let period = TwrrPeriod {
            beginning_market_value: 100.0,
            ending_market_value: 110.0,
            cashflows: vec![],
        };
        let r = twrr_modified_dietz(&period).unwrap();
        assert!((r - 0.10).abs() < 1e-15);
    }

    /// The wire form owns the omitted-flows meaning (no flows) and rejects
    /// unknown keys, so both hosts' JSON paths agree.
    #[test]
    fn twrr_period_wire_defaults_cashflows_and_rejects_unknown_keys() {
        let period: TwrrPeriod =
            serde_json::from_str(r#"{"beginning_market_value":100.0,"ending_market_value":110.0}"#)
                .expect("cashflows defaults to empty");
        assert!(period.cashflows.is_empty());
        assert!((twrr_modified_dietz(&period).unwrap() - 0.10).abs() < 1e-15);
        for bad in [
            r#"{"beginning_market_value":100.0,"ending_market_value":110.0,"bogus":1}"#,
            r#"{"beginning_market_value":100.0,"ending_market_value":110.0,
                "cashflows":[{"amount":1.0,"fraction_of_period_remaining":0.5,"bogus":1}]}"#,
        ] {
            let err = serde_json::from_str::<TwrrPeriod>(bad).unwrap_err();
            assert!(err.to_string().contains("unknown field `bogus`"), "{err}");
        }
    }

    #[test]
    fn minor6_modified_dietz_rejects_out_of_range_flow_weights() {
        let period = TwrrPeriod {
            beginning_market_value: 100.0,
            ending_market_value: 110.0,
            cashflows: vec![DietzFlow {
                amount: 10.0,
                fraction_of_period_remaining: 1.01,
            }],
        };

        assert!(
            twrr_modified_dietz(&period).is_err(),
            "minor 6: Dietz flow weights outside [0, 1] must not be clamped"
        );
    }

    /// Geometric linking of two sub-period returns.
    ///
    /// r_1 = +5%, r_2 = +3% over 1 year total:
    ///   cumulative = 1.05 · 1.03 − 1 = 0.0815
    ///   annualised = 0.0815 (already annual)
    #[test]
    fn linked_return_two_subperiods() {
        let linked = twrr_linked(&[0.05, 0.03], 1.0).expect("finite");
        assert!((linked.cumulative - 0.0815).abs() < 1e-12);
        assert!((linked.annualised - 0.0815).abs() < 1e-12);
        assert!(linked.is_annualised, "a one-year horizon is annualised");
        assert_eq!(linked.num_periods, 2);
    }

    #[test]
    fn linked_return_retains_small_subperiod_gains() {
        // Decimal powers of 1.000001 at 200,000 and 100,000 periods,
        // respectively, minus one. Allow binary64 transcendental rounding.
        let linked = twrr_linked(&vec![0.000001; 200_000], 2.0).expect("finite");
        assert!((linked.cumulative - 0.22140263601998155).abs() < 1e-15);
        assert!((linked.annualised - 0.10517086281713994).abs() < 1e-15);
    }

    /// Annualisation over a 2-year horizon with 10% cumulative return.
    #[test]
    fn linked_return_annualises_over_multi_year_horizon() {
        let linked = twrr_linked(&[0.10], 2.0).expect("finite");
        // annualised = (1.10)^(1/2) − 1 ≈ 4.88088%
        assert!((linked.annualised - 0.04880884817015154).abs() < 1e-12);
        assert!(linked.is_annualised);
    }

    #[test]
    fn minor7_linked_return_does_not_annualise_sub_one_year_horizon() {
        let linked = twrr_linked(&[0.10], 0.5).expect("finite");

        assert!((linked.annualised - 0.10).abs() < 1e-15);
        assert!((linked.cumulative - 0.10).abs() < 1e-15);
        assert!(
            !linked.is_annualised,
            "the flag says the figure is cumulative"
        );
        let skipped = twrr_linked(&[0.10], 0.0).expect("finite");
        assert!(
            !skipped.is_annualised,
            "a non-positive horizon skips annualization"
        );
        assert!((skipped.annualised - 0.10).abs() < 1e-15);
        assert!((skipped.cumulative - 0.10).abs() < 1e-15);
        let negative = twrr_linked(&[0.10], -1.0).expect("finite");
        assert!(!negative.is_annualised);
    }

    /// A blank horizon field (NaN) or an overflowing one (infinity) is an
    /// error, not a silent cumulative or a zero annualised return.
    #[test]
    fn linked_return_rejects_non_finite_horizon() {
        for horizon in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let error = twrr_linked(&[0.05, 0.03], horizon).expect_err("non-finite horizon");
            assert!(
                matches!(error, finstack_quant_core::Error::Validation(ref message)
                    if message.contains("horizon_years")),
                "{error}"
            );
        }
    }

    /// Non-finite period → validation error.
    #[test]
    fn linked_return_rejects_non_finite_period() {
        assert!(twrr_linked(&[0.05, f64::NAN], 1.0).is_err());
    }

    #[test]
    fn linked_return_rejects_complete_loss_subperiods() {
        for periods in [[-2.0, -2.0], [-1.0, 0.5], [0.1, -1.1]] {
            assert!(twrr_linked(&periods, 1.0).is_err());
        }
        assert!((twrr_linked(&[0.1, -0.1], 1.0).unwrap().cumulative + 0.01).abs() < 1e-12);
    }

    /// Zero denominator (full-redemption mid-period) → validation error.
    #[test]
    fn modified_dietz_errors_on_zero_denominator() {
        let period = TwrrPeriod {
            beginning_market_value: 0.0,
            ending_market_value: 0.0,
            cashflows: vec![],
        };
        assert!(twrr_modified_dietz(&period).is_err());
    }

    /// MWR convenience wrapper round-trips a known XIRR case: invest
    /// 100 at t=0 and redeem 110 at t=1y → IRR = 10%.
    #[test]
    fn mwr_xirr_round_trip_single_year() {
        let flows = [
            (date!(2025 - 01 - 01), -100.0),
            (date!(2026 - 01 - 01), 110.0),
        ];
        let irr = mwr_xirr(
            &flows
                .iter()
                .map(|&(date, amount)| DatedCashflow { date, amount })
                .collect::<Vec<_>>(),
        )
        .expect("solver converges");
        assert!((irr - 0.10).abs() < 1e-6);
    }
}
