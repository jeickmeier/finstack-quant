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

use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext};
use finstack_quant_core::math::growth;
use finstack_quant_core::validation::validate_sorted_strict;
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

/// Result of geometrically linking sub-period returns over an explicit
/// contiguous valuation-date grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct LinkedReturn {
    /// Opening valuation date of the linked return sequence.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Closing valuation date of the linked return sequence.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Cumulative return over `[start, end]`: `Π(1 + r_i) − 1`.
    pub cumulative: f64,
    /// Annualised return under ACT/365F when `end` is on or after the first
    /// calendar anniversary of `start`; `None` for shorter horizons per GIPS 2020.
    pub annualised: Option<f64>,
    /// Whether `annualised` is populated (`end >= start.add_months(12)`).
    pub is_annualised: bool,
    /// Whether the final sub-period terminated with an exact `-100%` loss.
    pub terminal_loss: bool,
    /// Number of sub-periods linked.
    pub num_periods: usize,
}

impl Serialize for LinkedReturn {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for LinkedReturn {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let raw = Self::deserialize(deserializer)?;
        raw.validate().map_err(serde::de::Error::custom)?;
        Ok(raw)
    }
}

impl LinkedReturn {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.start >= self.end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn requires start ({}) strictly before end ({})",
                self.start, self.end
            )));
        }
        if self.num_periods == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "LinkedReturn requires at least one period".to_string(),
            ));
        }
        let expected_annualised = self.end >= self.start.add_months(12)?;
        if self.is_annualised != expected_annualised {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn is_annualised ({}) disagrees with calendar anniversary rule for [{}..{}]",
                self.is_annualised, self.start, self.end
            )));
        }
        if self.annualised.is_some() != self.is_annualised {
            return Err(finstack_quant_core::Error::Validation(
                "LinkedReturn annualised presence must match is_annualised".to_string(),
            ));
        }
        if !self.cumulative.is_finite() || self.cumulative < -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn cumulative ({}) must be finite and >= -1.0",
                self.cumulative
            )));
        }
        if self.terminal_loss {
            if self.cumulative.to_bits() != (-1.0_f64).to_bits() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinkedReturn with terminal_loss=true must have cumulative == -1.0 (got {})",
                    self.cumulative
                )));
            }
        } else if self.cumulative <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn without terminal_loss must have cumulative > -1.0 (got {})",
                self.cumulative
            )));
        }
        if let Some(ann) = self.annualised {
            if !ann.is_finite() || ann < -1.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinkedReturn annualised ({ann}) must be finite and >= -1.0"
                )));
            }
            if self.terminal_loss && ann.to_bits() != (-1.0_f64).to_bits() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinkedReturn with terminal_loss=true must have annualised == -1.0 (got {ann})"
                )));
            }
            if !self.terminal_loss && ann <= -1.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LinkedReturn without terminal_loss must have annualised > -1.0 (got {ann})"
                )));
            }
        }
        Ok(())
    }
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

/// Geometrically link sub-period returns over a contiguous valuation-date grid.
/// GIPS 2020 §2.A.6.b.i / provision 2.A.12.
///
/// Uses compensated log-growth accumulation so tiny returns near zero survive
/// linking and admits an exact `-1.0` return only in the final sub-period
/// (`terminal_loss = true`).
///
/// Annualisation uses Actual/365 Fixed (`end - start` days divided by 365) and
/// is populated (`annualised = Some(...)`, `is_annualised = true`) only when
/// `end` reaches or passes the first calendar anniversary of `start`
/// (`start.add_months(12)` via Core anchor-clamping rules). For example,
/// `2023-03-01` to `2024-02-29` spans 365 days yet precedes the anniversary on
/// `2024-03-01`, so `annualised` is `None`.
///
/// # Arguments
///
/// * `periods` - Nonempty sequential sub-period simple returns as decimal
///   fractions, such as `0.02` for +2%. Values must be finite and greater than
///   `-1.0`, except that an exact `-1.0` is admitted in the final interval.
/// * `valuation_dates` - Strictly increasing boundary dates spanning the
///   periods (`valuation_dates.len() == periods.len() + 1`).
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when:
/// - `periods` is empty;
/// - `valuation_dates.len() != periods.len() + 1` or dates are not strictly increasing;
/// - any sub-period return is non-finite, below `-1.0`, or `-1.0` before the final interval.
///
/// Returns [`finstack_quant_core::Error::Internal`] when cumulative or annualised
/// growth overflows binary64 or underflows to `-1.0` without a terminal loss.
pub fn twrr_linked(
    periods: &[f64],
    valuation_dates: &[Date],
) -> finstack_quant_core::Result<LinkedReturn> {
    if periods.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "TWRR linking requires at least one sub-period return".to_string(),
        ));
    }
    if valuation_dates.len() != periods.len() + 1 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "TWRR valuation_dates must have {} boundary dates for {} periods (got {})",
            periods.len() + 1,
            periods.len(),
            valuation_dates.len()
        )));
    }
    validate_sorted_strict(valuation_dates, "TWRR valuation_dates")?;

    let Some(comp) = growth::compound_total_with_status(periods)? else {
        return Err(finstack_quant_core::Error::Validation(
            "TWRR linking requires at least one sub-period return".to_string(),
        ));
    };
    if !comp.terminal && comp.total_return <= -1.0 {
        return Err(finstack_quant_core::Error::Internal(
            "TWRR compounded cumulative return underflowed to -1.0 without a terminal -100% loss"
                .to_string(),
        ));
    }

    let start = valuation_dates[0];
    let end = valuation_dates[valuation_dates.len() - 1];
    let is_annualised = end >= start.add_months(12)?;
    let annualised = if is_annualised {
        let horizon_years =
            DayCount::Act365F.year_fraction(start, end, DayCountContext::default())?;
        let ann = growth::annualize_log_growth(
            comp.log_growth,
            comp.terminal,
            horizon_years,
            "twrr_linked",
        )?;
        if !comp.terminal && ann <= -1.0 {
            return Err(finstack_quant_core::Error::Internal(
                "TWRR annualised return underflowed to -1.0 without a terminal -100% loss"
                    .to_string(),
            ));
        }
        Some(ann)
    } else {
        None
    };

    Ok(LinkedReturn {
        start,
        end,
        cumulative: comp.total_return,
        annualised,
        is_annualised,
        terminal_loss: comp.terminal,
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
        let expected = -500_000.0 / 10_600_000.0;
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
        let dates = [
            date!(2024 - 01 - 01),
            date!(2024 - 07 - 01),
            date!(2025 - 01 - 01),
        ];
        let linked = twrr_linked(&[0.05, 0.03], &dates).expect("finite");
        assert!((linked.cumulative - 0.0815).abs() < 1e-12);
        // 366 days over leap year 2024 under ACT/365F -> slightly below 0.0815
        let expected_ann = 1.0815_f64.powf(365.0 / 366.0) - 1.0;
        assert!((linked.annualised.expect("annualised") - expected_ann).abs() < 1e-12);
        assert!(linked.is_annualised);
        assert!(!linked.terminal_loss);
        assert_eq!(linked.num_periods, 2);
    }

    /// Annualisation over a 2-year non-leap horizon with 10% cumulative return.
    #[test]
    fn linked_return_annualises_over_multi_year_horizon() {
        let dates = [date!(2021 - 01 - 01), date!(2023 - 01 - 01)];
        let linked = twrr_linked(&[0.10], &dates).expect("finite");
        // annualised = (1.10)^(1/2) − 1 ≈ 4.88088%
        assert!((linked.annualised.expect("annualised") - 0.04880884817015154).abs() < 1e-12);
        assert!(linked.is_annualised);
    }

    #[test]
    fn linked_return_uses_calendar_anniversary_for_leap_year() {
        // 2023-03-01 to 2024-02-29 spans 365 days yet precedes the anniversary on 2024-03-01.
        let before_anniversary =
            twrr_linked(&[0.10], &[date!(2023 - 03 - 01), date!(2024 - 02 - 29)]).expect("finite");
        assert!(!before_anniversary.is_annualised);
        assert_eq!(before_anniversary.annualised, None);

        let on_anniversary =
            twrr_linked(&[0.10], &[date!(2023 - 03 - 01), date!(2024 - 03 - 01)]).expect("finite");
        assert!(on_anniversary.is_annualised);
        let expected_ann = 1.10_f64.powf(365.0 / 366.0) - 1.0;
        assert!((on_anniversary.annualised.expect("annualised") - expected_ann).abs() < 1e-12);

        // One-day window is never annualised.
        let one_day =
            twrr_linked(&[0.01], &[date!(2025 - 01 - 01), date!(2025 - 01 - 02)]).expect("one day");
        assert!(!one_day.is_annualised);
        assert_eq!(one_day.annualised, None);
    }

    #[test]
    fn linked_return_preserves_tiny_return_and_handles_terminal_loss_and_errors() {
        let dates = [date!(2021 - 01 - 01), date!(2023 - 01 - 01)];
        let tiny = twrr_linked(&[1e-17], &dates).expect("tiny survives");
        assert!((tiny.cumulative - 1e-17).abs() <= 1e-32);

        // Final -100% return is admitted with terminal_loss = true.
        let wiped = twrr_linked(
            &[0.10, -1.0],
            &[
                date!(2021 - 01 - 01),
                date!(2022 - 01 - 01),
                date!(2023 - 01 - 01),
            ],
        )
        .expect("final wipeout admitted");
        assert_eq!(wiped.cumulative, -1.0);
        assert_eq!(wiped.annualised, Some(-1.0));
        assert!(wiped.terminal_loss);

        // Non-final -1.0 and < -1.0 returns are rejected.
        for bad in [vec![-1.0, 0.5], vec![0.1, -1.1], vec![0.05, f64::NAN]] {
            let bad_dates: Vec<_> = (0..=bad.len())
                .map(|i| date!(2024 - 01 - 01).saturating_add(time::Duration::days(i as i64 * 30)))
                .collect();
            assert!(twrr_linked(&bad, &bad_dates).is_err());
        }

        // Partial losses whose compounded cumulative return rounds to -1.0 fail.
        let partial_underflow = vec![-0.999; 100];
        let partial_dates: Vec<_> = (0..=partial_underflow.len())
            .map(|i| date!(2024 - 01 - 01).saturating_add(time::Duration::days(i as i64)))
            .collect();
        assert!(twrr_linked(&partial_underflow, &partial_dates).is_err());

        // Cumulative overflow fails cleanly.
        assert!(
            twrr_linked(
                &[1e308, 1.0],
                &[
                    date!(2021 - 01 - 01),
                    date!(2022 - 01 - 01),
                    date!(2023 - 01 - 01)
                ]
            )
            .is_err()
        );

        // Empty periods, mismatched grid length, or unsorted dates fail.
        assert!(twrr_linked(&[], &[date!(2024 - 01 - 01)]).is_err());
        assert!(twrr_linked(&[0.05], &[date!(2024 - 01 - 01)]).is_err());
        assert!(twrr_linked(&[0.05], &[date!(2024 - 01 - 02), date!(2024 - 01 - 02)]).is_err());

        // Wire round-trip and malformed deserialization checks.
        let json = serde_json::to_string(&wiped).expect("serialize");
        let round: LinkedReturn = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(round, wiped);

        let bad_json = json.replace("\"terminal_loss\":true", "\"terminal_loss\":false");
        assert!(serde_json::from_str::<LinkedReturn>(&bad_json).is_err());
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
