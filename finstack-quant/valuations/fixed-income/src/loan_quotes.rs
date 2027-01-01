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

/// Default positive absolute native-currency tolerance for the terminal
/// carrying-value residual check at discharge in [`oid_eir_schedule_from_flows`].
pub const DEFAULT_EIR_TERMINAL_TOLERANCE: f64 = 1e-4;

/// Default positive absolute native-currency dirty-price residual tolerance
/// for [`solve_discount_margin`].
pub const DEFAULT_DM_PRICE_TOLERANCE: f64 = 1e-4;

/// Explicit solver controls for checked discount-margin inversion
/// (record VALUATIONS-OTHER-FIXED-INCOME-06 §3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiscountMarginSolveControls {
    /// Finite lower endpoint of the explicit search bracket (annual decimal spread).
    pub lower: f64,
    /// Finite upper endpoint of the explicit search bracket (annual decimal spread, `lower < upper`).
    pub upper: f64,
    /// Positive finite coordinate tolerance for Brent's method (annual decimal spread).
    pub spread_tolerance: f64,
    /// Maximum Brent interior iterations (`>= 1`).
    pub max_iterations: usize,
    /// Positive finite absolute dirty-price residual tolerance in native currency.
    pub price_tolerance: f64,
}

impl DiscountMarginSolveControls {
    /// Validate that all solver controls are finite, ordered, and strictly positive.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if the bracket is
    /// non-finite or unordered, a tolerance is non-finite or non-positive, or
    /// `max_iterations == 0`.
    pub fn validate(&self) -> Result<()> {
        if !self.lower.is_finite() || !self.upper.is_finite() || self.lower >= self.upper {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin bracket must be finite and ordered (lower < upper), got [{}, {}]",
                self.lower, self.upper
            )));
        }
        if !self.spread_tolerance.is_finite() || self.spread_tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin spread_tolerance must be finite and positive, got {}",
                self.spread_tolerance
            )));
        }
        if self.max_iterations == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Discount margin max_iterations must be at least 1".to_string(),
            ));
        }
        if !self.price_tolerance.is_finite() || self.price_tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin price_tolerance must be finite and positive, got {}",
                self.price_tolerance
            )));
        }
        Ok(())
    }
}

/// Present value of `flows` at `settlement` with `dm` added to the zero rate
/// of each discount factor in the instrument's quote compounding.
///
/// Flows dated on or before `settlement` are skipped. With `dm = 0` the
/// result reproduces plain curve discounting of the same flows. Forward
/// pricing admits any signed cash strip (including future funding outflows).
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
/// Returns an error when a discount factor or source time is invalid, a flow
/// is non-finite, or the spread-adjusted compounding base is non-positive.
pub fn pv_with_discount_margin(
    flows: &[(Date, f64)],
    settlement: Date,
    disc: &dyn Discounting,
    compounding: finstack_quant_core::math::Compounding,
    dm: f64,
) -> Result<f64> {
    if !dm.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin must be finite, got {dm}"
        )));
    }
    let mut pv = NeumaierAccumulator::new();
    for (date, amount) in flows {
        if *date <= settlement {
            continue;
        }
        if !amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin flow amount on {date} must be finite, got {amount}"
            )));
        }
        let t = disc.time_between_dates(settlement, *date)?;
        if !t.is_finite() || t < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin source time from {settlement} to {date} must be finite and non-negative, got {t}"
            )));
        }
        let df = disc.df_between_dates(settlement, *date)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin relative factor from {settlement} to {date} must be finite and positive, got {df}"
            )));
        }
        let df_dm = if t == 0.0 {
            df
        } else {
            compounding.spread_discount_factor(df, t, dm)?
        };
        pv.add(amount * df_dm)?;
    }
    pv.get_total()
}

/// Compute an explicit finite in-domain search bracket `(lower, upper)` for
/// [`solve_discount_margin`] from the cash strip's curve factors and quote
/// compounding.
///
/// The lower bound respects the strict positivity boundary of periodic and
/// simple compounding denominators across all spread-sensitive flows.
///
/// # Arguments
///
/// * `flows` - Dated signed cash amounts in the instrument currency.
/// * `settlement` - Anchor date the flows are discounted to.
/// * `disc` - Discount curve of the instrument.
/// * `compounding` - The instrument's quote compounding convention.
///
/// # Errors
///
/// Returns an error when a source time or relative discount factor is invalid
/// or no finite ordered in-domain bracket exists.
pub fn discount_margin_bracket(
    flows: &[(Date, f64)],
    settlement: Date,
    disc: &dyn Discounting,
    compounding: finstack_quant_core::math::Compounding,
) -> Result<(f64, f64)> {
    use finstack_quant_core::math::Compounding;

    let mut domain_floor = f64::NEG_INFINITY;
    for (date, _) in flows {
        if *date <= settlement {
            continue;
        }
        let t = disc.time_between_dates(settlement, *date)?;
        if !t.is_finite() || t < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin source time from {settlement} to {date} must be finite and non-negative, got {t}"
            )));
        }
        let df = disc.df_between_dates(settlement, *date)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin relative factor from {settlement} to {date} must be finite and positive, got {df}"
            )));
        }
        if t == 0.0 {
            continue;
        }
        let flow_floor = match compounding {
            Compounding::Continuous => f64::NEG_INFINITY,
            Compounding::Periodic(m) => {
                let mf = f64::from(m.get());
                let base = finstack_quant_core::math::elementary::exp(
                    -finstack_quant_core::math::elementary::log(df) / (mf * t),
                );
                -mf * base
            }
            Compounding::Simple => -1.0 / (df * t),
        };
        if flow_floor.is_finite() {
            domain_floor = domain_floor.max(flow_floor);
        }
    }
    let lower = if domain_floor.is_finite() {
        (-0.95_f64).max(domain_floor + 1e-4)
    } else {
        -0.95
    };
    let upper = 10.0_f64;
    if !(lower.is_finite() && upper.is_finite() && lower < upper) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Cannot form finite in-domain discount margin bracket: [{lower}, {upper}]"
        )));
    }
    Ok((lower, upper))
}

/// Solve the discount margin whose repriced PV equals `target` on an explicit
/// finite bracket with checked monotonicity admission and an absolute
/// native-currency dirty-price residual gate (record VALUATIONS-OTHER-FIXED-INCOME-06 §3).
///
/// Netting of spread-sensitive cash occurs only when two flows share the exact
/// same `(t, DF)` factor coordinate. Inversion requires:
/// - a positive finite dirty `target` strictly above net spread-independent cash,
/// - non-negative net cash at every spread-sensitive coordinate, and
/// - at least one strictly positive net spread-sensitive coordinate.
///
/// Uses checked fallible Brent directly inside `[controls.lower, controls.upper]`
/// without any root guess or hidden bracket expansion, then reprices the
/// returned annual decimal spread against `flows` and verifies
/// `|PV(dm) - target| <= controls.price_tolerance`.
///
/// # Arguments
///
/// * `flows` - Dated signed cash amounts in the instrument currency.
/// * `settlement` - Anchor date the flows are discounted to.
/// * `disc` - Discount curve of the instrument.
/// * `compounding` - The instrument's quote compounding convention.
/// * `target` - Positive finite dirty target price in the instrument currency.
/// * `controls` - Explicit bracket, coordinate tolerance, iteration limit, and
///   absolute native-currency dirty-price residual tolerance.
///
/// # Errors
///
/// Returns an error when inputs or controls are invalid, the cash strip fails
/// monotonicity/sign admission, a curve lookup or compounding domain check
/// fails, Brent fails to find a root inside `[controls.lower, controls.upper]`,
/// or the repriced dirty price exceeds `controls.price_tolerance`.
pub fn solve_discount_margin(
    flows: &[(Date, f64)],
    settlement: Date,
    disc: &dyn Discounting,
    compounding: finstack_quant_core::math::Compounding,
    target: f64,
    controls: DiscountMarginSolveControls,
) -> Result<f64> {
    controls.validate()?;
    if !target.is_finite() || target <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin target dirty price must be finite and positive, got {target}"
        )));
    }

    // Group flows by identical factor coordinates `(t, df)`. Flows with `t == 0`
    // are spread-independent; flows with `t > 0` are spread-sensitive.
    let mut spread_independent = NeumaierAccumulator::new();
    let mut sensitive_by_coord: BTreeMap<(u64, u64), (f64, f64, NeumaierAccumulator)> =
        BTreeMap::new();
    for (date, amount) in flows {
        if *date <= settlement {
            continue;
        }
        if !amount.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin flow amount on {date} must be finite, got {amount}"
            )));
        }
        let t = disc.time_between_dates(settlement, *date)?;
        if !t.is_finite() || t < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin source time from {settlement} to {date} must be finite and non-negative, got {t}"
            )));
        }
        let df = disc.df_between_dates(settlement, *date)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin relative factor from {settlement} to {date} must be finite and positive, got {df}"
            )));
        }
        if t == 0.0 {
            spread_independent.add(amount * df)?;
        } else {
            let key = (t.to_bits(), df.to_bits());
            let entry = sensitive_by_coord
                .entry(key)
                .or_insert_with(|| (t, df, NeumaierAccumulator::new()));
            entry.2.add(*amount)?;
        }
    }

    let independent_cash = spread_independent.get_total()?;
    if target <= independent_cash {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin target dirty price ({target}) must strictly exceed net \
             spread-independent cash ({independent_cash})"
        )));
    }

    let mut sensitive: Vec<(f64, f64, f64)> = Vec::with_capacity(sensitive_by_coord.len());
    let mut has_positive_sensitive = false;
    for (_, (t, df, acc)) in sensitive_by_coord {
        let net_amount = acc.get_total()?;
        if net_amount < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Discount margin inversion requires non-negative net cash at every \
                 spread-sensitive coordinate; found {net_amount} at t={t}"
            )));
        }
        if net_amount > 0.0 {
            has_positive_sensitive = true;
            sensitive.push((t, df, net_amount));
        }
    }
    if !has_positive_sensitive {
        return Err(finstack_quant_core::Error::Validation(
            "Discount margin inversion requires at least one strictly positive spread-sensitive cashflow"
                .to_string(),
        ));
    }

    let eval_strip = |dm: f64| -> Result<f64> {
        let mut pv = NeumaierAccumulator::new();
        pv.add(independent_cash)?;
        for &(t, df, amount) in &sensitive {
            let df_dm = compounding.spread_discount_factor(df, t, dm)?;
            pv.add(amount * df_dm)?;
        }
        pv.get_total()
    };

    let dm = BrentSolver::new(controls.spread_tolerance, controls.max_iterations)?
        .solve_in_bracket(
            |dm| Ok(eval_strip(dm)? - target),
            controls.lower,
            controls.upper,
        )?;
    if !dm.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Solved discount margin must be finite, got {dm}"
        )));
    }
    let repriced = pv_with_discount_margin(flows, settlement, disc, compounding, dm)?;
    let residual = (repriced - target).abs();
    if !residual.is_finite() || residual > controls.price_tolerance {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin {dm} failed dirty-price residual gate: |PV - target| = {residual} > {}",
            controls.price_tolerance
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
    /// Effective interest adjustment for the period: effective interest income
    /// less contractual cash interest, contractual PIK, and admitted later
    /// integral fees.
    pub oid_amortization: Money,
    /// Amortized-cost carrying balance at the period end.
    pub closing_balance: Money,
}

/// Effective-interest-rate amortization schedule.
#[derive(Debug, Clone)]
pub struct OidEirSchedule {
    /// Effective interest rate (XIRR of the full flow set on the reporting
    /// `YieldBasis`), decimal.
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

    /// Total effective interest adjustment over all periods, in the schedule currency.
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
/// Flows are bucketed by date: cash interest (`Fixed`, `Floating`, `Stub`),
/// economic PIK (`CFKind::Pik`, included in contractual interest comparison
/// and excluded from net cash per record VALUATIONS-OTHER-FIXED-INCOME-06 §8),
/// fee categories explicitly authorized in `fee_spec`, amortization,
/// prepayments, and notional funding legs. The effective rate is the XIRR of
/// the non-zero net cash bucket totals on `basis`; the opening carrying amount
/// is the opposite of the first bucket's strictly negative net cash, and each
/// later period accretes unrounded carrying value at the effective rate less
/// the period's net cash. The terminal unrounded carrying balance at legal
/// discharge is verified against `terminal_tolerance` without plugging.
///
/// # Arguments
///
/// * `schedule` - Full cashflow schedule of the instrument.
/// * `extra_fees` - Dated signed upfront/origination amounts merged into the
///   buckets when `fee_spec.includes_upfront()` is true (positive receipts to
///   the holder).
/// * `opening_funding` - Optional notional funding leg `(date, amount)` the
///   schedule does not carry (negative for a lender funding at the anchor);
///   it sets the opening carrying amount.
/// * `basis` - Annual basis of the effective rate; period accretion uses the
///   same clock.
/// * `currency` - Currency of the reported money amounts.
/// * `fee_spec` - Explicit per-fee integral eligibility specification
///   (record VALUATIONS-OTHER-FIXED-INCOME-06 §7).
/// * `terminal_tolerance` - Positive finite absolute Money tolerance for the
///   terminal unrounded carrying-value residual check at discharge.
///
/// # Errors
///
/// Returns an error when `terminal_tolerance` is non-positive or non-finite,
/// there are no flows, the opening net funding bucket is non-negative, the
/// XIRR does not converge, the terminal unrounded carrying balance exceeds
/// `terminal_tolerance`, or an amount is not representable as `Money`.
pub fn oid_eir_schedule_from_flows(
    schedule: &CashFlowSchedule,
    extra_fees: &[(Date, f64)],
    opening_funding: Option<(Date, f64)>,
    basis: YieldBasis,
    currency: finstack_quant_core::currency::Currency,
    fee_spec: &crate::loan_terms::OidEirSpec,
    terminal_tolerance: f64,
) -> Result<OidEirSchedule> {
    if !terminal_tolerance.is_finite() || terminal_tolerance <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "OID/EIR terminal carrying-value tolerance must be finite and positive, got {terminal_tolerance}"
        )));
    }

    #[derive(Default)]
    struct Bucket {
        total: f64,
        interest: f64,
        notional: f64,
    }

    let mut buckets: BTreeMap<Date, Bucket> = BTreeMap::new();
    for cf in schedule.get_flows() {
        let kind = cf.get_kind();
        let amount = cf.get_amount().amount();
        match kind {
            CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                let b = buckets.entry(cf.get_date()).or_default();
                b.total += amount;
                b.interest += amount;
            }
            CFKind::Pik => {
                // PIK is a non-cash contractual interest capitalization:
                // exclude from net cash (`total`), include in contractual
                // interest (`interest`) on its economic effective date so
                // par-funded PIK loans report zero effective interest
                // adjustment (Rec 06 §8).
                let pik_interest = cf
                    .get_principal_delta()
                    .map_or(amount, |delta| delta.amount());
                let effective_date = cf.get_balance_date().unwrap_or_else(|| cf.get_date());
                let b = buckets.entry(effective_date).or_default();
                b.interest += pik_interest;
            }
            CFKind::Fee
            | CFKind::CommitmentFee
            | CFKind::UsageFee
            | CFKind::FacilityFee
            | CFKind::LcFee
            | CFKind::FrontingFee
                if fee_spec.includes_kind(kind) =>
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
    if fee_spec.includes_upfront() {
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
    if !start_bucket.total.is_finite() || start_bucket.total >= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "OID/EIR schedule must open with a strictly negative net funding bucket on {start_date}, got {}",
            start_bucket.total
        )));
    }
    // The opening carrying amount is the net initial cash outflow (notional
    // funding net of any authorized upfront fee or OID in the first bucket).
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
    if !opening_balance.is_finite() || opening_balance.abs() > terminal_tolerance {
        return Err(finstack_quant_core::Error::Validation(format!(
            "OID/EIR terminal carrying value failed discharge residual gate: |{opening_balance}| > {terminal_tolerance} {currency}"
        )));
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

    /// A compounding domain failure surfaces directly rather than expanding silently.
    #[test]
    fn discount_margin_solve_propagates_domain_and_monotonicity_errors() {
        let settlement = date!(2025 - 01 - 15);
        let disc =
            DiscountCurve::flat("USD-OIS", settlement, 0.04, DayCount::Act365F).expect("curve");
        // Non-monotone strip with a net negative cashflow at a spread-sensitive date
        // (+120, -180, +80) supports forward pricing but must fail DM inversion (Rec 06 §3).
        let signed_flows = vec![
            (date!(2026 - 01 - 15), 120.0),
            (date!(2027 - 01 - 15), -180.0),
            (date!(2028 - 01 - 15), 80.0),
        ];
        let fwd = pv_with_discount_margin(
            &signed_flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::ANNUAL,
            0.02,
        )
        .expect("forward pricing admits signed strip");
        assert!(fwd.is_finite());

        let err = solve_discount_margin(
            &signed_flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::ANNUAL,
            20.0,
            DiscountMarginSolveControls {
                lower: -0.5,
                upper: 5.0,
                spread_tolerance: 1e-12,
                max_iterations: 100,
                price_tolerance: 1e-6,
            },
        )
        .expect_err("non-monotone strip must fail inversion");
        assert!(err.to_string().contains("non-negative net cash"), "{err}");

        // A bracket that does not contain the root must fail without hidden expansion.
        let flows = vec![(date!(2026 - 01 - 15), 105.0)];
        let err = solve_discount_margin(
            &flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            90.0,
            DiscountMarginSolveControls {
                lower: 0.0,
                upper: 0.05,
                spread_tolerance: 1e-12,
                max_iterations: 100,
                price_tolerance: 1e-6,
            },
        )
        .expect_err("root outside explicit bracket must not expand");
        assert!(!err.to_string().is_empty());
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
        let (lower, upper) = discount_margin_bracket(
            &flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        )
        .expect("bracket");
        let dm = solve_discount_margin(
            &flows,
            settlement,
            &disc,
            finstack_quant_core::math::Compounding::SEMI_ANNUAL,
            target,
            DiscountMarginSolveControls {
                lower,
                upper,
                spread_tolerance: 1e-12,
                max_iterations: 100,
                price_tolerance: 1e-6,
            },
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
        let (lower, upper) = discount_margin_bracket(
            &flows,
            base,
            &disc,
            finstack_quant_core::math::Compounding::ANNUAL,
        )
        .expect("bracket");
        let dm = solve_discount_margin(
            &flows,
            base,
            &disc,
            finstack_quant_core::math::Compounding::ANNUAL,
            target,
            DiscountMarginSolveControls {
                lower,
                upper,
                spread_tolerance: 1e-12,
                max_iterations: 100,
                price_tolerance: 1e-6,
            },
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

    #[test]
    fn oid_eir_par_pik_loan_has_zero_effective_interest_adjustment_and_selective_fees() {
        use crate::loan_terms::{IntegralFeeKind, OidEirSpec};
        use finstack_quant_core::cashflow::CashFlowParams;
        use finstack_quant_core::currency::Currency;

        // Rec 06 §8 independent arithmetic: par funding 100, contractual PIK 10,
        // redemption 110 after 365 days -> EIR = 10%, total adjustment = 0, terminal carry = 0.
        let d0 = date!(2025 - 01 - 01);
        let d1 = date!(2026 - 01 - 01);
        let usd = Currency::USD;
        let schedule = CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(
                    d0,
                    None,
                    Money::new(-100.0, usd).unwrap(),
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(Money::new(100.0, usd).unwrap(), d0)
                .build()
                .unwrap(),
                CashFlowParams::new(d1, None, Money::zero(usd), CFKind::Pik, 1.0, Some(0.10))
                    .with_principal(Money::new(10.0, usd).unwrap(), d1)
                    .build()
                    .unwrap(),
                // Non-integral service/commitment fee of 1.50 on d1.
                CashFlowParams::new(
                    d1,
                    None,
                    Money::new(1.5, usd).unwrap(),
                    CFKind::CommitmentFee,
                    1.0,
                    None,
                )
                .build()
                .unwrap(),
                CashFlowParams::new(
                    d1,
                    None,
                    Money::new(110.0, usd).unwrap(),
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(Money::new(-110.0, usd).unwrap(), d1)
                .build()
                .unwrap(),
            ],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: d0,
                balance: Money::zero(usd),
                through_date: d1,
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .expect("pik schedule");

        // Without Commitment elected as integral: service fee excluded, EIR = 10%, adjustment = 0.
        let eir_plain = oid_eir_schedule_from_flows(
            &schedule,
            &[],
            None,
            YieldBasis::Act365F,
            usd,
            &OidEirSpec::default(),
            DEFAULT_EIR_TERMINAL_TOLERANCE,
        )
        .expect("par PIK EIR");
        assert!(
            (eir_plain.effective_rate - 0.10).abs() < 1e-10,
            "{}",
            eir_plain.effective_rate
        );
        assert!(
            eir_plain.total_amortization().abs() < 1e-8,
            "{}",
            eir_plain.total_amortization()
        );
        assert!(eir_plain.periods[0].closing_balance.amount().abs() < 1e-8);

        // With Commitment explicitly elected: fee enters EIR (11.5%), adjustment still 0 (fee is
        // contractual period fee in bucket.interest).
        let eir_with_comm = oid_eir_schedule_from_flows(
            &schedule,
            &[],
            None,
            YieldBasis::Act365F,
            usd,
            &OidEirSpec::new([IntegralFeeKind::Commitment]),
            DEFAULT_EIR_TERMINAL_TOLERANCE,
        )
        .expect("PIK + commitment fee EIR");
        assert!(
            (eir_with_comm.effective_rate - 0.115).abs() < 1e-10,
            "{}",
            eir_with_comm.effective_rate
        );
        assert!(eir_with_comm.total_amortization().abs() < 1e-8);
    }
}
