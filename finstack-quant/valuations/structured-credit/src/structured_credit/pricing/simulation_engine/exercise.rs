//! Call and put exercise for instrument collateral.
//!
//! A contractual schedule says nothing about *when* an issuer calls or a
//! holder puts, so the pool engine evaluates the deal's
//! [`CallExercisePolicy`] / [`PutExercisePolicy`] period by period against
//! each instrument's exercise windows. A decision redeems the instrument's
//! remaining balance at the window price: the par portion is a prepayment,
//! any premium above par is interest proceeds, and any discount below par is
//! a separate redemption discount (not a credit default loss).

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};

use crate::structured_credit::types::{CallExercisePolicy, PutExercisePolicy};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;

/// One exercise window: the instrument may be redeemed at `price_pct` of par
/// on any date in `[start, end]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ExerciseWindow {
    /// First exercise date.
    pub(super) start: Date,
    /// Last exercise date, inclusive.
    pub(super) end: Date,
    /// Redemption price as a percentage of par (100 = par).
    pub(super) price_pct: f64,
}

impl ExerciseWindow {
    /// `true` when some date of the window falls in `(prev_date, pay_date]`.
    pub(super) fn open_in(&self, prev_date: Date, pay_date: Date) -> bool {
        self.start <= pay_date && self.end > prev_date
    }
}

/// How the market rate is observed for the incentive rules
/// (`RefinancingIncentive` calls, `ReinvestmentIncentive` puts): the par
/// forward on the deal discount curve, plus the simulated path's departure
/// from that curve when the run carries a rate path.
#[derive(Clone, Copy)]
pub(super) struct RateView<'a> {
    /// Deal discount curve; `None` when no instrument needs it.
    pub(super) curve: Option<&'a dyn Discounting>,
    /// Additive shift of the simulated path over the curve forward
    /// (`0.0` on the deterministic curve).
    pub(super) shift: f64,
}

/// Fixed coupon schedule for incentive exercise comparisons, supporting both
/// constant and stepped fixed coupons.
#[derive(Debug, Clone)]
pub(super) enum FixedCouponSchedule {
    /// Constant annual decimal coupon.
    Constant(f64),
    /// Initial coupon plus chronological `(effective_date, rate)` step-ups.
    StepUp {
        initial_rate: f64,
        steps: Vec<(Date, f64)>,
    },
}

impl FixedCouponSchedule {
    /// Effective contractual coupon on `date`.
    pub(super) fn rate_at(&self, date: Date) -> f64 {
        match self {
            Self::Constant(rate) => *rate,
            Self::StepUp {
                initial_rate,
                steps,
            } => {
                let mut rate = *initial_rate;
                for &(step_date, step_rate) in steps {
                    if date >= step_date {
                        rate = step_rate;
                    }
                }
                rate
            }
        }
    }
}

/// Per-instrument exercise configuration, resolved at preparation.
#[derive(Debug, Clone)]
pub(super) struct ExerciseTerms {
    /// Issuer call windows, in schedule order.
    pub(super) calls: Vec<ExerciseWindow>,
    /// Holder put windows, in schedule order.
    pub(super) puts: Vec<ExerciseWindow>,
    /// Effective call policy.
    pub(super) call_policy: CallExercisePolicy,
    /// Effective put policy.
    pub(super) put_policy: PutExercisePolicy,
    /// Fixed coupon schedule (annual decimal) for the incentive rules; `None`
    /// for floating instruments, which never exercise under them.
    pub(super) fixed_coupon: Option<FixedCouponSchedule>,
    /// Contractual maturity, the end of the refinancing horizon.
    pub(super) maturity: Date,
    /// Period index the yield-to-worst rule redeems in, resolved at preparation.
    pub(super) worst_period: Option<usize>,
}

/// Redemption decided for one period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Redemption {
    /// Redemption price as a percentage of par.
    pub(super) price_pct: f64,
}

impl ExerciseTerms {
    /// Decide whether the instrument is redeemed in period `k`.
    ///
    /// Evaluates open calls and puts in chronological order of their window
    /// start dates: an earlier holder put executes ahead of a later issuer
    /// call, and same-date ties favor the holder put (Record 09 item 2).
    ///
    /// # Arguments
    ///
    /// * `k` - Index of the legal period being simulated.
    /// * `prev_date` - Period start (exclusive).
    /// * `pay_date` - Period payment date (inclusive).
    /// * `rate_view` - Market-rate source for the incentive rules.
    pub(super) fn evaluate(
        &self,
        k: usize,
        prev_date: Date,
        pay_date: Date,
        rate_view: RateView<'_>,
    ) -> Result<Option<Redemption>> {
        let call = self.evaluate_call_with_window(k, prev_date, pay_date, rate_view)?;
        let put = self.evaluate_put_with_window(prev_date, pay_date, rate_view)?;
        match (call, put) {
            (Some((call_start, call_red)), Some((put_start, put_red))) => {
                if put_start <= call_start {
                    Ok(Some(put_red))
                } else {
                    Ok(Some(call_red))
                }
            }
            (Some((_, call_red)), None) => Ok(Some(call_red)),
            (None, Some((_, put_red))) => Ok(Some(put_red)),
            (None, None) => Ok(None),
        }
    }

    /// Par rate from `pay_date` to maturity on the deal curve plus the path
    /// shift; the incentive rules cannot run without the curve.
    fn market_rate(&self, rate_view: RateView<'_>, pay_date: Date, rule: &str) -> Result<f64> {
        let curve = rate_view.curve.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "{rule} exercise requires the deal discount curve"
            ))
        })?;
        Ok(par_forward_rate(curve, pay_date, self.maturity)? + rate_view.shift)
    }

    fn evaluate_call_with_window(
        &self,
        k: usize,
        prev_date: Date,
        pay_date: Date,
        rate_view: RateView<'_>,
    ) -> Result<Option<(Date, Redemption)>> {
        let open = || self.calls.iter().find(|w| w.open_in(prev_date, pay_date));
        match &self.call_policy {
            CallExercisePolicy::Contractual => Ok(None),
            CallExercisePolicy::FirstCall => Ok(open().map(|w| {
                (
                    w.start,
                    Redemption {
                        price_pct: w.price_pct,
                    },
                )
            })),
            CallExercisePolicy::Worst => Ok(match self.worst_period {
                Some(period) if period == k => open().map(|w| {
                    (
                        w.start,
                        Redemption {
                            price_pct: w.price_pct,
                        },
                    )
                }),
                _ => None,
            }),
            CallExercisePolicy::RefinancingIncentive { threshold_bp } => {
                let (Some(window), Some(schedule)) = (open(), self.fixed_coupon.as_ref()) else {
                    return Ok(None);
                };
                let coupon = schedule.rate_at(pay_date);
                let refinancing = self.market_rate(rate_view, pay_date, "refinancing-incentive")?;
                if (coupon - refinancing) * BASIS_POINTS_PER_UNIT > *threshold_bp {
                    Ok(Some((
                        window.start,
                        Redemption {
                            price_pct: window.price_pct,
                        },
                    )))
                } else {
                    Ok(None)
                }
            }
        }
    }

    fn evaluate_put_with_window(
        &self,
        prev_date: Date,
        pay_date: Date,
        rate_view: RateView<'_>,
    ) -> Result<Option<(Date, Redemption)>> {
        let open = || self.puts.iter().find(|w| w.open_in(prev_date, pay_date));
        match &self.put_policy {
            PutExercisePolicy::Never => Ok(None),
            PutExercisePolicy::FirstPut => Ok(open().map(|w| {
                (
                    w.start,
                    Redemption {
                        price_pct: w.price_pct,
                    },
                )
            })),
            PutExercisePolicy::ReinvestmentIncentive { threshold_bp } => {
                let (Some(window), Some(schedule)) = (open(), self.fixed_coupon.as_ref()) else {
                    return Ok(None);
                };
                let coupon = schedule.rate_at(pay_date);
                let reinvestment =
                    self.market_rate(rate_view, pay_date, "reinvestment-incentive")?;
                if (reinvestment - coupon) * BASIS_POINTS_PER_UNIT > *threshold_bp {
                    Ok(Some((
                        window.start,
                        Redemption {
                            price_pct: window.price_pct,
                        },
                    )))
                } else {
                    Ok(None)
                }
            }
        }
    }
}

/// Simple par forward rate of `curve` from `start` to `end` (ACT/365F).
///
/// # Errors
///
/// Returns `Error::Validation` when `end <= start` or the discount factor /
/// year fraction is not positive.
pub(super) fn par_forward_rate(curve: &dyn Discounting, start: Date, end: Date) -> Result<f64> {
    if end <= start {
        return Err(finstack_quant_core::Error::Validation(format!(
            "par forward rate requires end > start, got start={start}, end={end}"
        )));
    }
    let df = curve.df_between_dates(start, end)?;
    let tau = DayCount::Act365F.year_fraction(start, end, DayCountContext::default())?;
    if !df.is_finite() || df <= 0.0 || !tau.is_finite() || tau <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "par forward rate requires positive finite df and tau, got df={df}, tau={tau}"
        )));
    }
    Ok((1.0 / df - 1.0) / tau)
}

/// Inputs for [`worst_call_period`].
pub(super) struct WorstCallParams<'a> {
    /// Settlement date of the hypothetical purchase.
    pub(super) as_of: Date,
    /// Quoted clean price as a percentage of par.
    pub(super) price: f64,
    /// Accrued interest in currency units at `as_of`.
    pub(super) accrued: f64,
    /// Outstanding par at `as_of`.
    pub(super) opening_balance: f64,
    /// Payment date of each legal period.
    pub(super) period_dates: &'a [Date],
    /// Contractual interest, fees and repayments per period.
    pub(super) cash_by_period: &'a [f64],
    /// Contractual outstanding after each period.
    pub(super) balance_by_period: &'a [f64],
    /// Call windows to test; each is tried at the first period whose
    /// payment date is on or after the window start.
    pub(super) calls: &'a [ExerciseWindow],
}

/// Yield-to-worst period: the exercise (or maturity) that minimises the
/// holder's yield given `price` (clean percentage of par) plus `accrued`
/// paid at `as_of`.
///
/// Uses the dirty purchase price `-(price / 100 * opening_balance + accrued)`.
/// Propagates XIRR solve failures rather than skipping candidates, and rejects
/// exact ties among distinct candidate exits so the caller must elect a policy.
pub(super) fn worst_call_period(params: WorstCallParams<'_>) -> Result<Option<usize>> {
    let WorstCallParams {
        as_of,
        price,
        accrued,
        opening_balance,
        period_dates,
        cash_by_period,
        balance_by_period,
        calls,
    } = params;
    if opening_balance <= 0.0 || period_dates.is_empty() {
        return Ok(None);
    }
    if !price.is_finite() || price <= 0.0 || !accrued.is_finite() || accrued < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "yield-to-worst requires positive finite clean price and nonnegative accrued, got price={price}, accrued={accrued}"
        )));
    }
    let purchase = -(price / 100.0 * opening_balance + accrued);
    let yield_to = |end_period: usize, redemption_pct: Option<f64>| -> Result<f64> {
        let mut flows: Vec<(Date, f64)> = Vec::with_capacity(end_period + 2);
        flows.push((as_of, purchase));
        for k in 0..=end_period {
            flows.push((period_dates[k], cash_by_period[k]));
        }
        if let Some(pct) = redemption_pct {
            flows.push((
                period_dates[end_period],
                pct / 100.0 * balance_by_period[end_period],
            ));
        }
        let y = finstack_quant_core::cashflow::xirr(&flows)?;
        if !y.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "yield-to-worst candidate produced non-finite XIRR".into(),
            ));
        }
        Ok(y)
    };
    const TIE_TOL: f64 = 1e-12;
    let last = period_dates.len() - 1;
    let mat_yield = yield_to(last, None)?;
    let mut best_yield = mat_yield;
    let mut best_period: Option<usize> = None;
    let mut tied = false;

    for window in calls {
        let Some(k) = period_dates.iter().position(|d| *d >= window.start) else {
            continue;
        };
        let prev = if k > 0 { period_dates[k - 1] } else { as_of };
        if !window.open_in(prev, period_dates[k]) || balance_by_period[k] <= 0.0 {
            continue;
        }
        let y = yield_to(k, Some(window.price_pct))?;
        if y < best_yield - TIE_TOL {
            best_yield = y;
            best_period = Some(k);
            tied = false;
        } else if (y - best_yield).abs() <= TIE_TOL && best_period != Some(k) {
            tied = true;
        }
    }
    if tied {
        return Err(finstack_quant_core::Error::Validation(
            "yield-to-worst call candidates tied on minimum yield; select an explicit exercise policy"
                .into(),
        ));
    }
    Ok(best_period)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    #[test]
    fn earlier_put_wins_over_later_call_and_tie_favors_put() {
        let prev = date!(2025 - 01 - 01);
        let pay = date!(2025 - 04 - 01);
        let rate_view = RateView {
            curve: None,
            shift: 0.0,
        };
        let earlier_put = ExerciseTerms {
            calls: vec![ExerciseWindow {
                start: date!(2025 - 03 - 01),
                end: date!(2026 - 01 - 01),
                price_pct: 102.0,
            }],
            puts: vec![ExerciseWindow {
                start: date!(2025 - 02 - 01),
                end: date!(2026 - 01 - 01),
                price_pct: 99.0,
            }],
            call_policy: CallExercisePolicy::FirstCall,
            put_policy: PutExercisePolicy::FirstPut,
            fixed_coupon: None,
            maturity: date!(2030 - 01 - 01),
            worst_period: None,
        };
        assert_eq!(
            earlier_put.evaluate(0, prev, pay, rate_view).expect("eval"),
            Some(Redemption { price_pct: 99.0 })
        );

        let tie = ExerciseTerms {
            calls: vec![ExerciseWindow {
                start: date!(2025 - 02 - 01),
                end: date!(2026 - 01 - 01),
                price_pct: 102.0,
            }],
            ..earlier_put
        };
        assert_eq!(
            tie.evaluate(0, prev, pay, rate_view).expect("eval"),
            Some(Redemption { price_pct: 99.0 })
        );
    }

    #[test]
    fn par_forward_rate_rejects_non_increasing_dates() {
        let as_of = date!(2025 - 01 - 01);
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("curve");
        assert!(par_forward_rate(&curve, as_of, as_of).is_err());
        assert!(par_forward_rate(&curve, date!(2025 - 02 - 01), as_of).is_err());
    }
}
