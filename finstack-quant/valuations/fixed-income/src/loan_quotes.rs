//! Quote arithmetic shared by loan-style instruments (term loans, revolving
//! credit facilities): discount-margin repricing, the discount-margin solve,
//! the running all-in rate, yield to maturity and the per-context schedule
//! cache. Each instrument supplies its own flows,
//! settlement date and outstanding path; nothing here reads an instrument.
//!
//! # Conventions
//!
//! - A discount margin is a constant additive spread (decimal) over the
//!   instrument's **discount curve** such that the PV of the contractual flows
//!   equals the target price. Each flow is discounted with the margin added to
//!   the periodically compounded zero rate implied by the base discount
//!   factor, the same mechanics as the bond Z-spread and FRN DM paths
//!   (Fabozzi; Bloomberg YAS).
//! - Quotes follow LSTA/LMA practice: a clean price applies to the funded
//!   outstanding at settlement plus accrued cash interest; the undrawn
//!   commitment is not part of the quote.
//!
//! # Quick Example
//! ```rust
//! use finstack_quant_core::math::Compounding;
//!
//! // The discount margin is quoted in the loan's own stated compounding.
//! assert_eq!(Compounding::QUARTERLY.periods_per_year(), Some(4));
//! ```

use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::growth;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::returns::{YieldBasis, xirr_on_basis};

use finstack_quant_cashflows::builder::CashFlowSchedule;
use std::collections::BTreeMap;

/// The context instrument's quote schedule, built by `build` on first use and
/// cached on the context's `internal_schedule` for later metrics.
///
/// # Errors
///
/// Returns an error when the context instrument is not a `T` or `build` fails.
pub(crate) fn cached_schedule<T: 'static>(
    context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    build: impl FnOnce(
        &T,
        &finstack_quant_core::market_data::context::MarketContext,
        Date,
    ) -> Result<CashFlowSchedule>,
) -> Result<std::sync::Arc<CashFlowSchedule>> {
    if let Some(schedule) = &context.internal_schedule {
        return Ok(std::sync::Arc::clone(schedule));
    }
    let schedule = std::sync::Arc::new(build(
        context.instrument_as::<T>()?,
        &context.curves,
        context.as_of,
    )?);
    context.internal_schedule = Some(std::sync::Arc::clone(&schedule));
    Ok(schedule)
}

/// Yield to maturity quoted on `basis`: the IRR of the price leg
/// `(settlement, price_leg)` (negative: the purchase outflow) and every cash
/// settlement flow of `schedule` dated after `settlement` (PIK excluded).
///
/// # Errors
///
/// Returns an error when the XIRR does not converge or a flow is not finite.
pub(crate) fn ytm_from_schedule(
    schedule: &CashFlowSchedule,
    settlement: Date,
    price_leg: f64,
    basis: YieldBasis,
) -> Result<f64> {
    let mut flows = vec![(settlement, price_leg)];
    flows.extend(
        schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() > settlement && cf.get_kind().is_cash_settlement())
            .map(|cf| (cf.get_date(), cf.get_amount().amount())),
    );
    xirr_on_basis(&flows, basis)
}

/// Contractual floating margin of `spec` as a decimal (`spread_bp × 1e-4`).
///
/// # Errors
///
/// Returns a validation error when `spread_bp` is not representable as `f64`.
pub(crate) fn floating_margin(
    spec: &finstack_quant_cashflows::builder::FloatingRateSpec,
) -> Result<f64> {
    use rust_decimal::prelude::ToPrimitive;

    Ok(spec.spread_bp.to_f64().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "floating spread_bp is not representable as f64".to_string(),
        )
    })? * 1e-4)
}

/// Present value of `flows` at `settlement` with `dm` added to the zero rate
/// of each discount factor in the instrument's quote compounding.
///
/// Flows dated on or before `settlement` are skipped. With `dm = 0` the
/// result reproduces plain curve discounting of the same flows.
///
/// # Arguments
///
/// * `flows` - Dated signed cash amounts in the instrument currency (holder
///   view: receipts positive, funding legs negative).
/// * `settlement` - Anchor date the flows are discounted to.
/// * `disc` - Discount curve of the instrument.
/// * `compounding` - The instrument's quote compounding of the zero-rate
///   shift (record CORE-CONVENTIONS-007 #9).
/// * `dm` - Discount margin, decimal (`0.025` = 250 bp).
///
/// # Errors
///
/// Returns an error when a discount factor cannot be read from the curve or
/// the spread-adjusted compounding base is non-positive.
pub fn pv_with_discount_margin(
    flows: &[(Date, f64)],
    settlement: Date,
    disc: &dyn Discounting,
    compounding: finstack_quant_core::math::Compounding,
    dm: f64,
) -> Result<f64> {
    let mut pv = NeumaierAccumulator::new();
    for (date, amount) in flows {
        if *date <= settlement {
            continue;
        }
        let t = disc.time_between_dates(settlement, *date)?;
        let df = disc.df_between_dates(settlement, *date)?;
        let df_dm = compounding.spread_discount_factor(df, t, dm)?;
        pv.add(amount * df_dm)?;
    }
    pv.get_total()
}

/// Solve the discount margin whose repriced PV equals `target`.
///
/// Brent on the decimal spread axis with tolerance `1e-10` (about 0.001 bp)
/// and a ±500 bp starting bracket around `guess`; PV is strictly decreasing
/// in the margin, so the root is unique. The first pricing error inside the
/// objective is returned instead of a margin.
///
/// # Arguments
///
/// * `pv` - Repricing closure, normally [`pv_with_discount_margin`] bound to
///   the instrument's flows.
/// * `target` - Dirty target price in the instrument currency.
/// * `guess` - Initial margin, decimal; the contractual margin is the exact
///   solution for a par-quoted loan on a flat consistent curve.
///
/// # Errors
///
/// Returns the first error `pv` raised, an error when the solver fails, or an
/// error when the repriced dirty price fails to match `target`.
pub fn solve_discount_margin(
    pv: impl Fn(f64) -> Result<f64>,
    target: f64,
    guess: f64,
) -> Result<f64> {
    if !guess.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin initial guess must be finite, got {guess}"
        )));
    }
    if !target.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin target dirty price must be finite, got {target}"
        )));
    }
    let f_guess = pv(guess)? - target;
    let dm = if f_guess == 0.0 {
        guess
    } else {
        // PV is strictly decreasing in the discount margin: bracket on the
        // monotone half-line so widening never probes invalid negative spreads
        // when the solution lies above `guess` (or vice versa).
        let span = (guess.abs() * 2.0).max(2.0);
        let (min_bound, max_bound) = if f_guess > 0.0 {
            (guess, guess + span)
        } else {
            (guess - span, guess)
        };
        // The first repricing error aborts the solve and is reported as-is.
        BrentSolver::new(1e-10, 100)?.solve(
            |dm| Ok(pv(dm)? - target),
            guess,
            min_bound,
            max_bound,
            0.05,
            20,
        )?
    };
    if !dm.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Solved discount margin must be finite, got {dm}"
        )));
    }
    let residual = (pv(dm)? - target).abs();
    let tol = 1e-4 * target.abs().max(1.0);
    if !residual.is_finite() || residual > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin {dm} failed dirty-price residual gate: |PV - target| = {residual} > {tol}"
        )));
    }
    Ok(dm)
}

/// Running cash all-in rate of a schedule: cash interest and fees after
/// `as_of` divided by the time-weighted outstanding principal over the same
/// horizon. PIK interest is excluded from the numerator; a one-time fee dated
/// on `as_of` is excluded too (use the effective-rate metrics for
/// origination economics).
///
/// # Arguments
///
/// * `schedule` - Full cashflow schedule with `meta.issue_date` set, so the
///   outstanding path can be rebuilt.
/// * `as_of` - Valuation date; only later flows and balances count.
/// * `day_count` - Accrual day count used to time-weight the outstanding.
/// * `maturity` - Horizon the outstanding is integrated to.
///
/// # Errors
///
/// Returns an error when the outstanding path cannot be rebuilt or a year
/// fraction fails.
pub fn all_in_rate_from_schedule(
    schedule: &CashFlowSchedule,
    as_of: Date,
    day_count: DayCount,
    maturity: Date,
) -> Result<f64> {
    let cash_cost: f64 = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() > as_of)
        .filter_map(|cf| match cf.get_kind() {
            CFKind::Fixed
            | CFKind::Floating
            | CFKind::Stub
            | CFKind::Fee
            | CFKind::CommitmentFee
            | CFKind::UsageFee
            | CFKind::FacilityFee
            | CFKind::LcFee
            | CFKind::FrontingFee => Some(cf.get_amount().amount()),
            _ => None,
        })
        .sum();

    let out_path = schedule.outstanding_by_date()?;
    let mut time_weighted_outstanding = 0.0;
    let mut prev_date = as_of;
    let mut prev_outstanding = out_path
        .iter()
        .take_while(|(d, _)| *d <= as_of)
        .last()
        .map_or(0.0, |(_, amount)| amount.amount());
    for (d, amt) in &out_path {
        if *d <= as_of {
            continue;
        }
        let target = (*d).min(maturity);
        let yf = day_count.year_fraction(prev_date, target, DayCountContext::default())?;
        time_weighted_outstanding += prev_outstanding * yf;
        prev_date = target;
        prev_outstanding = amt.amount();
    }
    if prev_date < maturity {
        let yf = day_count.year_fraction(prev_date, maturity, DayCountContext::default())?;
        time_weighted_outstanding += prev_outstanding * yf;
    }
    if !time_weighted_outstanding.is_finite() || time_weighted_outstanding <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "all_in_rate requires positive time-weighted outstanding principal over ({as_of}, {maturity}], got {time_weighted_outstanding}"
        )));
    }
    Ok(cash_cost / time_weighted_outstanding)
}

/// Period-level effective-interest-rate amortization outputs for reporting.
#[derive(Debug, Clone)]
pub struct OidEirPeriod {
    /// Period end date.
    pub date: Date,
    /// OID amortization for the period: effective interest income less cash
    /// interest and fees.
    pub oid_amortization: Money,
    /// Amortized-cost carrying balance at the period end.
    pub closing_balance: Money,
}

/// Effective-interest-rate amortization schedule.
#[derive(Debug, Clone)]
pub struct OidEirSchedule {
    /// Effective interest rate (XIRR of the full flow set on the instrument
    /// day count), decimal.
    pub effective_rate: f64,
    /// Period-by-period amortization details.
    pub periods: Vec<OidEirPeriod>,
}

impl OidEirSchedule {
    /// Store `oid_eir_rate`, the total `effective_interest_adjustment` and the dated
    /// `effective_interest_adjustment` / `oid_eir_carrying_value` series on `context`,
    /// so requesting both metrics of one solve runs that solve once.
    pub(crate) fn record(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
        current: finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_core::Result<()> {
        use finstack_quant_valuations_core::metrics::MetricId;

        if current != MetricId::OidEirRate {
            context.insert_computed(MetricId::OidEirRate, self.effective_rate)?;
        }
        if current != MetricId::EffectiveInterestAdjustment {
            context.insert_computed(
                MetricId::EffectiveInterestAdjustment,
                self.total_amortization(),
            )?;
        }
        if !self.periods.is_empty() {
            context.store_bucketed_series(
                MetricId::EffectiveInterestAdjustment,
                self.periods
                    .iter()
                    .map(|p| (p.date.to_string(), p.oid_amortization.amount())),
            )?;
            context.store_bucketed_series(
                MetricId::custom("oid_eir_carrying_value"),
                self.periods
                    .iter()
                    .map(|p| (p.date.to_string(), p.closing_balance.amount())),
            )?;
        }
        Ok(())
    }

    /// Total OID amortization over all periods, in the schedule currency.
    pub(crate) fn total_amortization(&self) -> f64 {
        self.periods
            .iter()
            .map(|p| p.oid_amortization.amount())
            .sum()
    }
}

/// Build an effective-interest-rate amortization schedule from a full
/// cashflow schedule plus extra dated flows (an upfront fee or OID the
/// schedule itself does not carry).
///
/// Flows are bucketed by date: interest (`Fixed`, `Floating`, `Stub`),
/// fees when `include_fees`, amortization, prepayments, and notional funding legs. The
/// effective rate is the XIRR of the bucket totals on `day_count`; the
/// opening carrying amount is the first bucket's notional funding, and each
/// later period accretes it at the effective rate less the period's cash.
///
/// # Arguments
///
/// * `schedule` - Full cashflow schedule of the instrument.
/// * `extra_fees` - Dated signed amounts merged into the buckets as fees
///   (positive receipts to the holder), for example the upfront fee on the
///   funding date.
/// * `opening_funding` - Optional notional funding leg `(date, amount)` the
///   schedule does not carry (negative for a lender funding at the anchor);
///   it sets the opening carrying amount.
/// * `basis` - Annual basis of the effective rate; period accretion uses the
///   same clock.
/// * `currency` - Currency of the reported money amounts.
/// * `include_fees` - Whether fee flows enter the effective yield.
///
/// # Errors
///
/// Returns an error when there are no flows, the XIRR does not converge, a
/// year fraction fails or an amount is not representable as `Money`.
pub fn oid_eir_schedule_from_flows(
    schedule: &CashFlowSchedule,
    extra_fees: &[(Date, f64)],
    opening_funding: Option<(Date, f64)>,
    basis: YieldBasis,
    currency: finstack_quant_core::currency::Currency,
    include_fees: bool,
) -> Result<OidEirSchedule> {
    #[derive(Default)]
    struct Bucket {
        total: f64,
        interest: f64,
        notional: f64,
    }

    let mut buckets: BTreeMap<Date, Bucket> = BTreeMap::new();
    for cf in schedule.get_flows() {
        let amount = cf.get_amount().amount();
        match cf.get_kind() {
            CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                let b = buckets.entry(cf.get_date()).or_default();
                b.total += amount;
                b.interest += amount;
            }
            CFKind::Fee
            | CFKind::CommitmentFee
            | CFKind::UsageFee
            | CFKind::FacilityFee
            | CFKind::LcFee
            | CFKind::FrontingFee
                if include_fees =>
            {
                let b = buckets.entry(cf.get_date()).or_default();
                b.total += amount;
                b.interest += amount;
            }
            CFKind::Amortization | CFKind::PrePayment => {
                buckets.entry(cf.get_date()).or_default().total += amount;
            }
            CFKind::Notional => {
                let b = buckets.entry(cf.get_date()).or_default();
                b.total += amount;
                b.notional += amount;
            }
            _ => {}
        }
    }
    if include_fees {
        for (date, amount) in extra_fees {
            let b = buckets.entry(*date).or_default();
            b.total += amount;
            b.interest += amount;
        }
    }
    if let Some((date, amount)) = opening_funding {
        let b = buckets.entry(date).or_default();
        b.total += amount;
        b.notional += amount;
    }

    let flows: Vec<(Date, f64)> = buckets
        .iter()
        .map(|(d, b)| (*d, b.total))
        .filter(|(_, amt)| amt.abs() > 0.0)
        .collect();
    let effective_rate = xirr_on_basis(flows.as_slice(), basis)?;

    let mut periods = Vec::new();
    let mut iter = buckets.iter();
    let (start_date, start_bucket) = iter
        .next()
        .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
    // The opening carrying amount is the net initial cash outflow (notional
    // funding net of any upfront fee or OID in the first bucket).
    let mut opening_balance = -start_bucket.total;
    let mut prev = *start_date;
    for (date, bucket) in iter {
        let yf = basis.year_fraction(prev, *date);
        let interest_income = opening_balance * growth::compound_rate(effective_rate, yf)?;
        let closing_balance = opening_balance + interest_income - bucket.total;
        let oid_amortization = interest_income - bucket.interest;
        periods.push(OidEirPeriod {
            date: *date,
            oid_amortization: Money::from_model_value(oid_amortization, currency)?,
            closing_balance: Money::from_model_value(closing_balance, currency)?,
        });
        opening_balance = closing_balance;
        prev = *date;
    }
    Ok(OidEirSchedule {
        effective_rate,
        periods,
    })
}

/// Unamortized original issue discount and upfront fees of a facility over its
/// life, from each date it was paid to the date it is fully amortized.
///
/// The amounts are the contractual path. [`Self::roll`] applies its shape to
/// whatever balance is still carried, so a balance reduced by a write-off keeps
/// amortizing at the original effective rate.
#[derive(Debug, Clone, PartialEq)]
pub struct OidSchedule {
    currency: finstack_quant_core::currency::Currency,
    points: Vec<OidPoint>,
}

/// One date of an [`OidSchedule`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct OidPoint {
    date: Date,
    /// Discount and fees paid on `date`.
    paid: f64,
    /// Unamortized balance on `date`, after `paid`.
    balance: f64,
}

/// What [`OidSchedule::roll`] returns for one interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OidRoll {
    /// Discount and fees paid in the interval.
    pub paid: Money,
    /// Unamortized balance at the end of the interval.
    pub closing: Money,
}

impl OidSchedule {
    /// Spread each of the dated `discounts` evenly by days to `end`, from its own
    /// date or from `start` when it was paid earlier.
    ///
    /// This is the treatment where no effective rate exists: a fee paid for a
    /// commitment rather than for funded principal, and a loan whose discount
    /// takes all of its proceeds.
    pub(crate) fn ratable(
        discounts: &BTreeMap<Date, f64>,
        start: Date,
        end: Date,
        currency: finstack_quant_core::currency::Currency,
    ) -> Self {
        let days = |from: Date, to: Date| (to - from).whole_days().max(0) as f64;
        let mut dates: std::collections::BTreeSet<Date> = discounts.keys().copied().collect();
        if !dates.is_empty() {
            dates.extend([start, end]);
        }
        let points = dates
            .into_iter()
            .map(|date| OidPoint {
                date,
                paid: discounts.get(&date).copied().unwrap_or(0.0),
                balance: discounts
                    .range(..=date)
                    .filter(|_| date < end)
                    .map(|(paid_on, amount)| {
                        let from = (*paid_on).max(start);
                        amount * days(date.max(from), end) / days(from, end)
                    })
                    .sum(),
            })
            .collect();
        Self { currency, points }
    }

    /// Effective-interest amortization of the dated `discounts` of a funded
    /// facility.
    ///
    /// `flows` is the holder's dated cash including the discounts, and `draws` the
    /// principal funded on each date. Two carrying values roll at their own
    /// effective rates: one funded net of a discount, one funded without it. Their
    /// difference is the unamortized discount. It equals the discount when it is
    /// paid and zero after the last flow, and a moving coupon rate does not enter
    /// it.
    ///
    /// Each discount belongs to the draw of its date, or to all the principal then
    /// carried when nothing is drawn. A later draw shares the cash that follows it
    /// with the earlier ones in proportion to their undiscounted carrying values,
    /// so its size and discount do not change how theirs amortize. A discount paid
    /// before the first draw is held until then.
    ///
    /// The discounts are spread evenly to the last flow when a draw has no positive
    /// net proceeds, or when one effective rate for the whole facility leaves
    /// earlier draws without a positive carrying value.
    pub(crate) fn effective(
        flows: &BTreeMap<Date, f64>,
        discounts: &BTreeMap<Date, f64>,
        draws: &BTreeMap<Date, f64>,
        basis: YieldBasis,
        currency: finstack_quant_core::currency::Currency,
    ) -> Result<Self> {
        if discounts.is_empty() {
            return Ok(Self {
                currency,
                points: Vec::new(),
            });
        }
        let (Some((&first, _)), Some((&end, _))) =
            (draws.first_key_value(), flows.last_key_value())
        else {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        };
        // Cash before the first draw other than a discount, such as a commitment
        // fee on an undrawn facility, earns no yield.
        let mut undiscounted: BTreeMap<Date, f64> = flows
            .range(first..)
            .map(|(date, amount)| (*date, *amount))
            .collect();
        let mut paid_on = BTreeMap::<Date, f64>::new();
        let mut balances = BTreeMap::<Date, f64>::new();
        let mut held = 0.0;
        for (date, amount) in discounts {
            *paid_on.entry((*date).max(first)).or_default() += amount;
            if *date < first {
                held += amount;
                balances.insert(*date, held);
            } else {
                *undiscounted.entry(*date).or_default() -= amount;
            }
        }
        let carried = carrying_path(&undiscounted, basis)?;
        let peak = carried
            .values()
            .fold(0.0_f64, |peak, balance| peak.max(balance.abs()));

        balances.extend(carried.keys().map(|date| (*date, 0.0)));
        for (start, discount) in paid_on.range(..end) {
            let total = carried.get(start).copied().unwrap_or(0.0);
            let principal = draws.get(start).copied().unwrap_or(total);
            if principal <= *discount || total <= 0.0 {
                return Ok(Self::ratable(discounts, first, end, currency));
            }
            // Share of the facility that carries this discount.
            let mut share = principal / total;
            let mut face = BTreeMap::from([(*start, principal)]);
            let mut net = BTreeMap::from([(*start, discount - principal)]);
            for (date, total) in carried.range(*start..).skip(1) {
                let drawn = draws.get(date).copied().unwrap_or(0.0);
                let cash = undiscounted.get(date).copied().unwrap_or(0.0) + drawn;
                net.insert(*date, share * cash);
                if drawn > 0.0 {
                    let kept = 1.0 - drawn / total;
                    // A loan repaid in full before the draw keeps nothing, up to rounding.
                    if *total <= 0.0 || kept < -1e-9 {
                        return Ok(Self::ratable(discounts, first, end, currency));
                    }
                    share *= kept.max(0.0);
                }
                face.insert(*date, share * total);
            }
            for (date, net) in carrying_path(&net, basis)? {
                *balances.entry(date).or_default() += face.get(&date).copied().unwrap_or(0.0) - net;
            }
        }
        // The paths end at zero up to the precision of the solved rates.
        if let Some(last) = balances.get_mut(&end) {
            if last.abs() > 1e-7 * peak {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "discount amortization does not close: {last} {currency} remains on {end}"
                )));
            }
            *last = 0.0;
        }
        let points = balances
            .into_iter()
            .map(|(date, balance)| OidPoint {
                date,
                paid: discounts.get(&date).copied().unwrap_or(0.0),
                balance,
            })
            .collect();
        Ok(Self { currency, points })
    }

    /// Contractual unamortized balance carried into `date`, before any discount
    /// paid on it.
    ///
    /// Between two dates of the schedule the balance moves evenly by days.
    ///
    /// # Arguments
    ///
    /// * `date` - Date to read. Before the first payment, and from the date of
    ///   full amortization on, the balance is zero.
    ///
    /// # Errors
    ///
    /// Returns an error when the amount is not representable as [`Money`].
    pub fn unamortized_before(&self, date: Date) -> Result<Money> {
        Money::from_model_value(self.balance_before(date), self.currency)
    }

    fn balance_before(&self, date: Date) -> f64 {
        let next = self.points.partition_point(|point| point.date < date);
        let (Some(from), Some(to)) = (
            next.checked_sub(1).and_then(|last| self.points.get(last)),
            self.points.get(next),
        ) else {
            return 0.0;
        };
        let target = to.balance - to.paid;
        let elapsed =
            (date - from.date).whole_days() as f64 / (to.date - from.date).whole_days() as f64;
        from.balance + (target - from.balance) * elapsed
    }

    /// Carry an unamortized balance from the start of `start` to the start of
    /// `end`.
    ///
    /// The balance falls in the same proportion as the contractual one, and
    /// discount paid in the interval is added in full on its date. With the
    /// contractual opening balance the result is the contractual closing one.
    /// Amortization of the interval is `opening + paid - closing`.
    ///
    /// # Arguments
    ///
    /// * `opening` - Balance carried into `start`, net of past write-offs, in the
    ///   schedule's currency.
    /// * `start` - First day of the interval; discount paid on it is included.
    /// * `end` - Day after the interval; discount paid on it is excluded.
    ///
    /// # Errors
    ///
    /// Returns an error when `opening` is in another currency or an amount is not
    /// representable as [`Money`].
    pub fn roll(&self, opening: Money, start: Date, end: Date) -> Result<OidRoll> {
        if opening.currency() != self.currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.currency,
                actual: opening.currency(),
            });
        }
        let kept = |to: f64, from: f64| if from > 0.0 { to / from } else { 0.0 };
        let mut balance = opening.amount();
        let mut contractual = self.balance_before(start);
        let mut paid = 0.0;
        for point in self
            .points
            .iter()
            .filter(|point| point.date >= start && point.date < end)
        {
            balance = balance * kept(point.balance - point.paid, contractual) + point.paid;
            contractual = point.balance;
            paid += point.paid;
        }
        balance *= kept(self.balance_before(end), contractual);
        Ok(OidRoll {
            paid: Money::from_model_value(paid, self.currency)?,
            closing: Money::from_model_value(balance, self.currency)?,
        })
    }
}

/// Carrying value on each date of `flows`, after that date's cash, rolled at the
/// effective rate of the flows on `basis`.
fn carrying_path(flows: &BTreeMap<Date, f64>, basis: YieldBasis) -> Result<BTreeMap<Date, f64>> {
    let dated: Vec<(Date, f64)> = flows
        .iter()
        .map(|(date, amount)| (*date, *amount))
        .filter(|(_, amount)| *amount != 0.0)
        .collect();
    let rate = xirr_on_basis(&dated, basis)?;
    let mut path = BTreeMap::new();
    let mut carried: Option<(Date, f64)> = None;
    for (date, amount) in flows {
        let grown = match carried {
            Some((previous, balance)) => {
                let elapsed = basis.year_fraction(previous, *date);
                balance * (1.0 + growth::compound_rate(rate, elapsed)?)
            }
            None => 0.0,
        };
        let balance = grown - amount;
        path.insert(*date, balance);
        carried = Some((*date, balance));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    #[test]
    fn compounding_margin_keeps_nonadditive_source_time_after_roll() {
        let settlement = date!(2025 - 01 - 30);
        let curve = DiscountCurve::flat("USD-OIS", date!(2025 - 01 - 29), 0.0, DayCount::Thirty360)
            .unwrap()
            .condition(settlement)
            .unwrap();
        // Jan 29 source sees one day from Jan 30 to Jan 31 even though
        // resetting the origin to Jan 30 would collapse the interval.
        // Offline 100-digit Decimal, 1,000 paid at a 1% semiannual margin.
        let pv = pv_with_discount_margin(
            &[(date!(2025 - 01 - 31), 1_000.0)],
            settlement,
            &curve,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            0.01,
        )
        .unwrap();
        assert!((pv - 999.9722918199285).abs() < 5e-13);
    }

    /// A repricing failure surfaces as that error, not as a solver failure.
    #[test]
    fn discount_margin_solve_propagates_the_pricing_error() {
        let market = finstack_quant_core::market_data::context::MarketContext::new();
        let err = solve_discount_margin(
            |dm| {
                let curve = market.get_discount("USD-OIS")?;
                pv_with_discount_margin(
                    &[(date!(2026 - 01 - 15), 105.0)],
                    date!(2025 - 01 - 15),
                    curve.as_ref(),
                    finstack_quant_core::math::Compounding::SEMI_ANNUAL,
                    dm,
                )
            },
            100.0,
            0.02,
        )
        .expect_err("missing discount curve");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::MissingCurve {ref requested, ..})
                if requested == "USD-OIS"
            ),
            "{err}"
        );
    }

    #[test]
    fn zero_margin_reproduces_curve_discounting_and_solve_recovers_it() {
        let settlement = date!(2025 - 01 - 15);
        let disc =
            DiscountCurve::flat("USD-OIS", settlement, 0.04, DayCount::Act365F).expect("curve");
        let flows = vec![
            (date!(2025 - 07 - 15), 30.0),
            (date!(2026 - 01 - 15), 1_030.0),
        ];
        // Offline DCF for ACT/365F days 181 and 365. Shift the
        // semiannual-equivalent zeros by zero and 125 bp respectively.
        let plain = 1_019.023_916_779_891_8;
        let target = 1_006.831_605_113_848_9;
        let pv0 = pv_with_discount_margin(
            &flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            0.0,
        )
        .expect("pv");
        assert!((pv0 - plain).abs() < 1e-9);
        let shifted = pv_with_discount_margin(
            &flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            0.0125,
        )
        .expect("pv");
        assert!((shifted - target).abs() < 1e-9);
        let dm = solve_discount_margin(
            |dm| {
                pv_with_discount_margin(
                    &flows,
                    settlement,
                    &disc,
                    finstack_quant_core::math::Compounding::SEMI_ANNUAL,
                    dm,
                )
            },
            target,
            0.0,
        )
        .expect("solve");
        assert!((dm - 0.0125).abs() < 1e-9, "{dm}");
    }

    #[test]
    fn solve_discount_margin_accepts_distressed_spread_and_all_in_rate_rejects_zero_balance_time() {
        let base = date!(2025 - 01 - 01);
        let mat = date!(2026 - 01 - 01);
        let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("D")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .build()
            .expect("disc");
        let flows = vec![(mat, 100.0)];
        // Independent rational target for ANNUAL zero rate r=1/24 and dm=0.65:
        // 100 / (1 + 1/24 + 0.65) = 12000 / 203 = 59.113_300_492_610_84 (> 5000 bp cap).
        let target = 59.113_300_492_610_84;
        let dm = solve_discount_margin(
            |spread| {
                pv_with_discount_margin(
                    &flows,
                    base,
                    &disc,
                    finstack_quant_core::math::Compounding::ANNUAL,
                    spread,
                )
            },
            target,
            0.05,
        )
        .expect("must solve above 5000 bp");
        assert!((dm - 0.65).abs() < 1e-9, "{dm}");

        let zero_balance = CashFlowSchedule::from_flows(
            Vec::new(),
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: base,
                balance: Money::from((0_i64, finstack_quant_core::currency::Currency::USD)),
                through_date: mat,
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .expect("zero-balance schedule");
        let err = all_in_rate_from_schedule(&zero_balance, base, DayCount::Act360, mat)
            .expect_err("zero balance-time must fail");
        assert!(err.to_string().contains("positive"), "{err}");
    }
}
