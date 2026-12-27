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
//!   where `w_i = (end − date_i) / (end − start)` is the calendar-day weight
//!   of a dated cashflow.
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
//!   dollar-weighted IRR of the cashflow stream via log-rate grid scanning and
//!   Brent refinement.
//!
//! # Conventions
//!
//! All monetary quantities are `f64` in this module to match the rest
//! of the `portfolio` crate's signatures (see workspace INVARIANTS.md
//! — Decimal migration is tracked as a separate work item).
//! Modified-Dietz flow weights are calendar-day fractions of the period;
//! linking annualises on ACT/365F.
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
//! - Brent, R. P. (1973). *Algorithms for Minimization Without Derivatives*
//!   (bracketed root refinement in XIRR). `docs/REFERENCES.md#brent-1973`

use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext};
use finstack_quant_core::math::{growth, stats::exact};
use finstack_quant_core::validation::validate_sorted_strict;
use serde::{Deserialize, Serialize};

/// A single dated sub-period of a portfolio, with the information needed to
/// compute a Modified-Dietz return.
///
/// * `start` / `end` — the period's opening and closing valuation dates.
/// * `beginning_market_value` — portfolio PV at `start`.
/// * `ending_market_value` — portfolio PV at `end`.
/// * `cashflows` — dated external flows during the period. Each flow's Dietz
///   weight is the share of the period left after it, in calendar days:
///   `w_i = (end − date_i) / (end − start) ∈ [0, 1)`. Flows lie in
///   `(start, end]`: the opening mark already includes start-date activity,
///   and a flow on `end` has `w_i = 0`.
///
/// On the wire `cashflows` may be omitted, meaning a period with no external
/// flows; unknown keys are rejected.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TwrrPeriod {
    /// Opening valuation date of the period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Closing valuation date of the period, strictly after `start`.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// PV at period start.
    pub beginning_market_value: f64,
    /// PV at period end.
    pub ending_market_value: f64,
    /// External cashflows during the period, each dated within `(start, end]`.
    ///
    /// Sign convention: **positive** = contribution into the portfolio
    /// (capital added by the client); **negative** = withdrawal. This
    /// matches `ReplaySummary.total_mtm_pnl` conventions already in use in
    /// `portfolio::replay` and is the **opposite** of [`DatedCashflow`] /
    /// [`mwr_xirr`]. See the module-level Dietz vs XIRR table. Empty (the
    /// wire default when omitted) for a period with no external flows.
    #[serde(default)]
    pub cashflows: Vec<DietzFlow>,
}

/// A single dated external cashflow within a TWRR sub-period.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DietzFlow {
    /// Date the flow enters or leaves the portfolio, within the period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Signed flow amount from the portfolio's books: positive = contribution
    /// into the portfolio; negative = withdrawal. Opposite of
    /// [`DatedCashflow::amount`].
    pub amount: f64,
}

/// Modified-Dietz per-period return.
///
/// ```text
/// r = (EMV − BMV − Σ CF_i) / (BMV + Σ w_i · CF_i)
/// ```
///
/// # Arguments
///
/// * `period` - Dated period with its beginning and ending market values and
///   signed, dated external flows; each flow is weighted by the calendar days
///   from its date to `end` over the days from `start` to `end`.
///
/// # Errors
///
/// Returns [`crate::Error::Core`] wrapping
/// [`finstack_quant_core::Error::Input`] for nonfinite market values or flow
/// amounts, and [`crate::Error::InvalidInput`] when:
/// - `end` is not strictly after `start`, or a cashflow is dated outside
///   `(start, end]`;
/// - the Dietz denominator (BMV adjusted for weighted cashflows) is
///   non-positive — a typical sign of an error-case portfolio (zero NAV
///   after redemptions, or mis-specified flows) where the return is not
///   meaningfully defined;
/// - the exact return is below `-1`, or an exact
///   total loss occurs with a nonzero ending value.
///
/// A partial loss that rounds to `-1` raises [`crate::Error::NumericalRange`];
/// a nonzero result outside the finite nonzero binary64 range raises
/// [`crate::Error::Core`] wrapping [`finstack_quant_core::Error::Internal`].
pub fn twrr_modified_dietz(period: &TwrrPeriod) -> crate::Result<f64> {
    use num_traits::{One, Zero};

    // This scalar feeds a linker where -1 means an exact loss. Preserve the
    // original binary fractions through both flow netting and the final ratio.
    if period.end <= period.start {
        return Err(crate::Error::invalid_input(format!(
            "Modified-Dietz period end ({}) must be after its start ({})",
            period.end, period.start
        )));
    }
    let period_days = exact::rational((period.end - period.start).whole_days() as f64)?;
    let mut denominator = exact::rational(period.beginning_market_value)?;
    let mut numerator = exact::rational(period.ending_market_value)? - &denominator;
    for (index, flow) in period.cashflows.iter().enumerate() {
        if flow.date <= period.start || flow.date > period.end {
            return Err(crate::Error::invalid_input(format!(
                "Modified-Dietz cashflow {index} on {} lies outside the period ({}, {}]",
                flow.date, period.start, period.end
            )));
        }
        // Calendar-day weight (end − date) / (end − start), exact.
        let weight = exact::rational((period.end - flow.date).whole_days() as f64)? / &period_days;
        let amount = exact::rational(flow.amount)?;
        numerator -= &amount;
        denominator += amount * weight;
    }
    if denominator <= num_rational::BigRational::zero() {
        return Err(crate::Error::invalid_input(
            "Modified-Dietz denominator must be strictly positive",
        ));
    }
    let ratio = numerator / denominator;
    let wipeout = -num_rational::BigRational::one();
    if ratio < wipeout || (ratio == wipeout && period.ending_market_value != 0.0) {
        return Err(crate::Error::invalid_input(
            "Modified-Dietz requires a return above -1 or exact loss with zero ending value",
        ));
    }
    let rounded = exact::rational_to_f64(&ratio)?;
    if rounded <= -1.0 && ratio != wipeout {
        return Err(crate::Error::numerical_range(
            "Modified-Dietz partial loss rounds to -1",
        ));
    }
    Ok(rounded)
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
    /// A displayed return of `-1.0` can also arise by rounding positive wealth.
    pub terminal_loss: bool,
    /// Number of sub-periods linked.
    pub num_periods: usize,
}

impl Serialize for LinkedReturn {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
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
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.start >= self.end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn requires start ({}) strictly before end ({})",
                self.start, self.end
            )));
        }
        if self.num_periods == 0 || self.num_periods > (self.end - self.start).whole_days() as usize
        {
            return Err(finstack_quant_core::Error::Validation(
                "LinkedReturn requires at least one period and at most one per calendar day".into(),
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
        if self.terminal_loss && self.cumulative.to_bits() != (-1.0_f64).to_bits() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LinkedReturn with terminal_loss=true must have cumulative == -1.0 (got {})",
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
/// (`terminal_loss = true`). Positive residual wealth may round to a displayed
/// cumulative or annualised return of `-1.0` while `terminal_loss` remains false.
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
/// Returns [`crate::Error::InvalidInput`] when:
/// - `periods` is empty;
/// - `valuation_dates.len() != periods.len() + 1` or dates are not strictly increasing;
/// - any sub-period return is non-finite, below `-1.0`, or `-1.0` before the final interval.
///
/// Returns [`crate::Error::Core`] wrapping
/// [`finstack_quant_core::Error::Internal`] when cumulative or annualised
/// growth overflows binary64 or a nonzero annualised return underflows to zero.
pub fn twrr_linked(periods: &[f64], valuation_dates: &[Date]) -> crate::Result<LinkedReturn> {
    if periods.is_empty() {
        return Err(crate::Error::invalid_input(
            "TWRR linking requires at least one sub-period return",
        ));
    }
    if valuation_dates.len() != periods.len() + 1 {
        return Err(crate::Error::invalid_input(format!(
            "TWRR valuation_dates must have {} boundary dates for {} periods (got {})",
            periods.len() + 1,
            periods.len(),
            valuation_dates.len()
        )));
    }
    validate_sorted_strict(valuation_dates, "TWRR valuation_dates")?;

    let Some(comp) = growth::compound_total_with_status(periods)? else {
        return Err(crate::Error::invalid_input(
            "TWRR linking requires at least one sub-period return",
        ));
    };

    let start = valuation_dates[0];
    let end = valuation_dates[valuation_dates.len() - 1];
    let is_annualised = end >= start.add_months(12)?;
    let annualised = if is_annualised {
        let horizon_years =
            DayCount::Act365F.year_fraction(start, end, DayCountContext::default())?;
        Some(comp.annualized_display(horizon_years)?)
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
/// Net dated flows need both signs. A stream with several sign changes (a
/// withdrawal followed by a subscription) returns its unique root, or the
/// root closest to zero when there are several.
///
/// # Arguments
///
/// * `cashflows` - Dated investor-perspective cashflows: contributions are
///   negative and withdrawals or terminal value are positive. Dates may be
///   unsorted; equal dates are netted and zeros removed before solving.
///
/// # Errors
///
/// Propagates XIRR validation and numerical-solver errors as
/// [`crate::Error::Core`], including an insufficient or invalid cashflow
/// series, net flows of one sign only, no rate solving the stream, and
/// failure to find an accurate finite return greater than -1.
pub fn mwr_xirr(cashflows: &[DatedCashflow]) -> crate::Result<f64> {
    let flows: Vec<_> = cashflows
        .iter()
        .map(|flow| (flow.date, flow.amount))
        .collect();
    Ok(finstack_quant_core::cashflow::xirr(&flows)?)
}
/// Money-weighted return of one period written from the portfolio's books.
///
/// Takes the same input as [`twrr_modified_dietz`] and solves the investors'
/// XIRR of it: the beginning market value is paid in at `start`, each
/// external flow is paid in (a contribution) or taken out (a withdrawal) on
/// its date, and the ending market value is taken out at `end`, as if the
/// investors cashed out. The signs are flipped here, so the period's
/// cashflows keep the Dietz convention (contribution positive).
///
/// # Arguments
///
/// * `period` - Dated period with its beginning and ending market values and
///   signed external flows in the Dietz convention (positive = contribution
///   into the portfolio), each dated within `(start, end]`.
///
/// # Errors
///
/// Returns [`crate::Error::InvalidInput`] when `end` is not after `start` or a
/// flow is dated outside `(start, end]`, and every error of [`mwr_xirr`] for
/// the resulting investor cashflows.
pub fn mwr_xirr_from_period(period: &TwrrPeriod) -> crate::Result<f64> {
    if period.end <= period.start {
        return Err(crate::Error::invalid_input(format!(
            "Money-weighted period end ({}) must be after its start ({})",
            period.end, period.start
        )));
    }
    if let Some(flow) = period
        .cashflows
        .iter()
        .find(|flow| flow.date <= period.start || flow.date > period.end)
    {
        return Err(crate::Error::invalid_input(format!(
            "Cashflow on {} lies outside the period ({}, {}]",
            flow.date, period.start, period.end
        )));
    }
    let mut flows = Vec::with_capacity(period.cashflows.len() + 2);
    flows.push(DatedCashflow {
        date: period.start,
        amount: -period.beginning_market_value,
    });
    flows.extend(period.cashflows.iter().map(|flow| DatedCashflow {
        date: flow.date,
        amount: -flow.amount,
    }));
    flows.push(DatedCashflow {
        date: period.end,
        amount: period.ending_market_value,
    });
    mwr_xirr(&flows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    /// Independent single-period Modified-Dietz example.
    ///
    /// * BMV = 10 000 000
    /// * EMV = 10 500 000
    /// * Single contribution of 1 000 000 on day 4 of a 10-day period
    ///   (so w = 6/10 = 0.60).
    /// * Modified-Dietz:
    ///   `(10_500_000 − 10_000_000 − 1_000_000) / (10_000_000 + 0.60 · 1_000_000)`
    ///   `= −500_000 / 10_600_000`
    ///   `≈ −0.0471698113`.
    #[test]
    fn modified_dietz_matches_single_contribution_example() {
        let period = TwrrPeriod {
            start: date!(2024 - 01 - 01),
            end: date!(2024 - 01 - 11),
            beginning_market_value: 10_000_000.0,
            ending_market_value: 10_500_000.0,
            cashflows: vec![DietzFlow {
                date: date!(2024 - 01 - 05),
                amount: 1_000_000.0,
            }],
        };
        let r = twrr_modified_dietz(&period).expect("finite return");
        let expected = -0.04716981132075472;
        assert!(
            (r - expected).abs() < 1e-12,
            "Modified-Dietz result {r}, expected {expected}"
        );
    }

    /// One year with no flows: the money-weighted return is the simple
    /// return, 110 / 100 - 1 = 0.10, on the 365-day XIRR basis
    /// (2023-01-01 to 2024-01-01 is 365 days).
    #[test]
    fn mwr_from_period_without_flows_is_simple_return() {
        let period = TwrrPeriod {
            start: date!(2023 - 01 - 01),
            end: date!(2024 - 01 - 01),
            beginning_market_value: 100.0,
            ending_market_value: 110.0,
            cashflows: Vec::new(),
        };
        let r = mwr_xirr_from_period(&period).expect("rate");
        assert!((r - 0.10).abs() < 1e-10, "{r}");
    }

    /// The period form flips the Dietz signs: it equals `mwr_xirr` on the
    /// investor stream written by hand (-100 at start, -50 contribution,
    /// +170 at end).
    #[test]
    fn mwr_from_period_matches_investor_stream() {
        let period = TwrrPeriod {
            start: date!(2023 - 01 - 01),
            end: date!(2024 - 01 - 01),
            beginning_market_value: 100.0,
            ending_market_value: 170.0,
            cashflows: vec![DietzFlow {
                date: date!(2023 - 07 - 01),
                amount: 50.0,
            }],
        };
        let investor = [
            DatedCashflow {
                date: date!(2023 - 01 - 01),
                amount: -100.0,
            },
            DatedCashflow {
                date: date!(2023 - 07 - 01),
                amount: -50.0,
            },
            DatedCashflow {
                date: date!(2024 - 01 - 01),
                amount: 170.0,
            },
        ];
        let from_period = mwr_xirr_from_period(&period).expect("rate");
        let direct = mwr_xirr(&investor).expect("rate");
        assert_eq!(from_period.to_bits(), direct.to_bits());
    }

    #[test]
    fn mwr_from_period_rejects_flow_on_start() {
        let period = TwrrPeriod {
            start: date!(2023 - 01 - 01),
            end: date!(2024 - 01 - 01),
            beginning_market_value: 100.0,
            ending_market_value: 170.0,
            cashflows: vec![DietzFlow {
                date: date!(2023 - 01 - 01),
                amount: 50.0,
            }],
        };
        assert!(mwr_xirr_from_period(&period).is_err());
    }

    /// Zero-flow sanity: Modified-Dietz reduces to the simple return.
    #[test]
    fn modified_dietz_no_flows_equals_simple_return() {
        let period = TwrrPeriod {
            start: date!(2024 - 01 - 01),
            end: date!(2024 - 01 - 11),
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
            serde_json::from_str(r#"{"start":"2024-01-01","end":"2024-01-11","beginning_market_value":100.0,"ending_market_value":110.0}"#)
                .expect("cashflows defaults to empty");
        assert!(period.cashflows.is_empty());
        assert!((twrr_modified_dietz(&period).unwrap() - 0.10).abs() < 1e-15);
        for bad in [
            r#"{"start":"2024-01-01","end":"2024-01-11","beginning_market_value":100.0,"ending_market_value":110.0,"bogus":1}"#,
            r#"{"start":"2024-01-01","end":"2024-01-11","beginning_market_value":100.0,"ending_market_value":110.0,
                "cashflows":[{"date":"2024-01-05","amount":1.0,"bogus":1}]}"#,
        ] {
            let err = serde_json::from_str::<TwrrPeriod>(bad).unwrap_err();
            assert!(err.to_string().contains("unknown field `bogus`"), "{err}");
        }
    }

    #[test]
    fn minor6_modified_dietz_rejects_flows_outside_the_period() {
        for outside in [date!(2024 - 01 - 01), date!(2024 - 01 - 12)] {
            let period = TwrrPeriod {
                start: date!(2024 - 01 - 01),
                end: date!(2024 - 01 - 11),
                beginning_market_value: 100.0,
                ending_market_value: 110.0,
                cashflows: vec![DietzFlow {
                    date: outside,
                    amount: 10.0,
                }],
            };
            assert!(
                twrr_modified_dietz(&period).is_err(),
                "minor 6: a flow dated outside the period must not be clamped"
            );
        }
        let empty = TwrrPeriod {
            start: date!(2024 - 01 - 11),
            end: date!(2024 - 01 - 11),
            beginning_market_value: 100.0,
            ending_market_value: 110.0,
            cashflows: vec![],
        };
        assert!(twrr_modified_dietz(&empty).is_err());
    }

    /// Flow weights are calendar days to the end over the period's days:
    /// the worked example of a USD 900 contribution on 1 July 2024 into a
    /// USD 100 fund that ends 2024 at USD 1,200 has weight 184/366, so
    /// `r = (1200 − 100 − 900) / (100 + 900 · 184/366) = 200 / (100 + 452.459…)`
    /// `= 0.362017804154303…` (exact fraction 36600/101100 = 366/1011).
    #[test]
    fn modified_dietz_weights_flows_by_calendar_days() {
        let period = TwrrPeriod {
            start: date!(2024 - 01 - 01),
            end: date!(2025 - 01 - 01),
            beginning_market_value: 100.0,
            ending_market_value: 1200.0,
            cashflows: vec![DietzFlow {
                date: date!(2024 - 07 - 01),
                amount: 900.0,
            }],
        };
        assert_eq!(twrr_modified_dietz(&period).unwrap(), 0.3620178041543027);
    }

    /// Geometric linking of two sub-period returns.
    ///
    /// r_1 = +5%, r_2 = +3% over 1 year total:
    ///   cumulative = 1.05 · 1.03 − 1 = 0.0815
    ///   annualised = 0.08126851000451098 over 366 ACT/365F days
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
        let expected_ann = 0.08126851000451098;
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
        let expected_ann = 0.09971358593414124;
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
        assert!((tiny.annualised.unwrap() - 5e-18).abs() <= 1e-32);
        let lost = twrr_linked(
            &[f64::from_bits(1)],
            &[date!(2021 - 01 - 01), date!(2024 - 01 - 01)],
        );
        assert!(matches!(
            lost,
            Err(crate::Error::Core(finstack_quant_core::Error::Internal(_)))
        ));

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

        // Rounded display does not turn 100 partial losses into a wipeout.
        let partial_underflow = vec![-0.999; 100];
        let partial_dates: Vec<_> = (0..=partial_underflow.len())
            .map(|i| date!(2024 - 01 - 01).saturating_add(time::Duration::days(i as i64)))
            .collect();
        let partial = twrr_linked(&partial_underflow, &partial_dates).expect("positive balance");
        assert_eq!(partial.cumulative, -1.0);
        assert!(!partial.terminal_loss);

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

        for invalid in [
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":0.1,"annualised":-1,"terminal_loss":true,"is_annualised":true,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":-1,"annualised":-0.9,"terminal_loss":true,"is_annualised":true,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":-1.1,"annualised":-1,"terminal_loss":false,"is_annualised":true,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2021-01-02","cumulative":0.1,"annualised":null,"terminal_loss":false,"is_annualised":false,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2021-01-02","cumulative":0.1,"annualised":null,"terminal_loss":false,"is_annualised":false,"num_periods":0}"#,
            r#"{"start":"2021-01-01","end":"2021-01-01","cumulative":0.1,"annualised":null,"terminal_loss":false,"is_annualised":false,"num_periods":1}"#,
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":0.1,"annualised":null,"terminal_loss":false,"is_annualised":true,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":0.1,"annualised":null,"terminal_loss":false,"is_annualised":false,"num_periods":2}"#,
            r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":0.1,"annualised":-1.01,"terminal_loss":false,"is_annualised":true,"num_periods":2}"#,
        ] {
            assert!(serde_json::from_str::<LinkedReturn>(invalid).is_err());
        }
    }

    #[test]
    fn linked_return_rounds_display_independently_from_final_loss() {
        use finstack_quant_core::table::TableColumnData as Column;

        // Remaining growth 2^-30 squared rounds to a -1 return. Its two-year
        // annualization is exactly -1 + 2^-30. Other ACT/365F values use a
        // 90-digit decimal worksheet with exact binary64 input returns.
        #[derive(Deserialize)]
        struct Case {
            returns: Vec<f64>,
            dates: Vec<finstack_quant_core::wire::DateWire>,
            expected: LinkedReturn,
        }
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/data/linked_return_status.json"))
                .expect("fixed geometric and ACT/365F references");
        for case in cases {
            let dates = case.dates.into_iter().map(|d| d.0).collect::<Vec<_>>();
            let linked = twrr_linked(&case.returns, &dates).expect("valid request");
            let wire = serde_json::to_string(&linked).unwrap();
            let restored: LinkedReturn = serde_json::from_str(&wire).unwrap();
            assert_eq!(restored, linked);
            let expected = case.expected;
            assert_eq!(linked.start, expected.start);
            assert_eq!(linked.end, expected.end);
            assert_eq!(linked.num_periods, expected.num_periods);
            assert_eq!(linked.terminal_loss, expected.terminal_loss);
            assert_eq!(linked.is_annualised, expected.is_annualised);
            assert_eq!(linked.cumulative, expected.cumulative);
            let table = restored.to_table().expect("one-row return table");
            let column = |name| &table.column(name).unwrap().data;
            assert_eq!(column("start"), &Column::Date(vec![expected.start]));
            assert_eq!(column("end"), &Column::Date(vec![expected.end]));
            assert_eq!(
                column("num_periods"),
                &Column::NullableInt64(vec![Some(expected.num_periods as i64)])
            );
            assert_eq!(
                column("terminal_loss"),
                &Column::NullableBoolean(vec![Some(expected.terminal_loss)])
            );
            assert_eq!(
                column("is_annualised"),
                &Column::NullableBoolean(vec![Some(expected.is_annualised)])
            );
            assert_eq!(
                column("cumulative"),
                &Column::NullableFloat64(vec![Some(expected.cumulative)])
            );
            let Column::NullableFloat64(annual) = column("annualised") else {
                unreachable!("annualised must be a nullable number")
            };
            assert_eq!(annual.len(), 1);
            if let Some(value) = expected.annualised {
                if value == -1.0 || value == 1e-17 {
                    assert_eq!(linked.annualised, Some(value));
                    assert_eq!(annual[0], Some(value));
                } else {
                    // Annualisation involves two elementary functions and a day-count division.
                    assert!((linked.annualised.unwrap() - value).abs() <= 4e-16);
                    assert!((annual[0].unwrap() - value).abs() <= 4e-16);
                }
            } else {
                assert_eq!(linked.annualised, None);
                assert_eq!(annual[0], None);
            }
        }
    }

    #[test]
    fn scalar_returns_do_not_encode_positive_wealth_as_wipeout() {
        let mut period = TwrrPeriod {
            start: date!(2024 - 01 - 01),
            end: date!(2024 - 01 - 11),
            beginning_market_value: 1.0,
            ending_market_value: 1e-20,
            cashflows: vec![],
        };
        assert!(matches!(
            twrr_modified_dietz(&period),
            Err(crate::Error::NumericalRange(_))
        ));
        period.ending_market_value = 0.0;
        assert_eq!(twrr_modified_dietz(&period).unwrap(), -1.0);
        period.cashflows.push(DietzFlow {
            date: date!(2024 - 01 - 11),
            amount: 1.0,
        });
        assert!(twrr_modified_dietz(&period).is_err());
        period.ending_market_value = 1.0;
        assert!(twrr_modified_dietz(&period).is_err());
        assert!(growth::annualize_log_growth(-60.0, false, 1.0, "CAGR").is_err());
        assert_eq!(
            growth::annualize_log_growth(f64::NEG_INFINITY, true, 1.0, "CAGR").unwrap(),
            -1.0
        );
    }

    /// Zero denominator (full-redemption mid-period) → validation error.
    #[test]
    fn modified_dietz_errors_on_zero_denominator() {
        let period = TwrrPeriod {
            start: date!(2024 - 01 - 01),
            end: date!(2024 - 01 - 11),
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
