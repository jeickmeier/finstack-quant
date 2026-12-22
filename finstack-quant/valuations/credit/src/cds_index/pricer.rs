//! CDS Index pricing engine and helpers.
//!
//! Provides deterministic valuation for CDS indices with two pricing modes:
//! 1) Single-curve mode prices the surviving notional on one index curve.
//! 2) Constituents mode aggregates live names on their own hazard curves.
//!
//! Both modes price each surviving position through the single-name CDS engine.
//!
//! Public API mirrors the CDS pricer surface for parity: NPV, par spread,
//! risky PV01, and leg PVs.

use crate::cds::CreditDefaultSwap;
use crate::cds::pricing::{
    coupon_periods, date_from_hazard_time, npv_full, par_legs, pv_premium_leg, pv_protection_leg,
    risky_pv01,
};
use crate::cds_index::{CdsIndex, IndexPricing};
use crate::constants::credit;
use crate::per_name::PerName;
use finstack_quant_cashflows::builder::merge_cashflow_schedules;
use finstack_quant_cashflows::builder::{CashFlowSchedule, Notional};
use finstack_quant_cashflows::{
    CashflowProvider, ScheduleBuildOpts, schedule_from_classified_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    Cs01Request, compute_parallel_cs01_with_provider_raw, require_hazard_replay,
};
use finstack_quant_valuations_core::recalibration::RecalibrationProvider;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Tolerance applied to the constituent weight sum when validating that ∑w ≈ 1.
///
/// Loose enough to accommodate fp64 accumulated rounding for 125-name baskets
/// with hand-entered fractional weights (e.g. `1.0/125.0` repeated 125 times).
const WEIGHT_SUM_TOL: f64 = 1e-6;

/// Tolerance for validating index_factor consistency with defaulted weights.
const INDEX_FACTOR_CONSISTENCY_TOL: f64 = 1e-6;

#[derive(Debug, Clone, Copy)]
struct ResolvedConstituent<'a> {
    ordinal: usize,
    reference_entity: &'a str,
    credit_curve_id: &'a CurveId,
    recovery_rate: f64,
    weight_effective: f64,
}

impl ResolvedConstituent<'_> {
    fn apply_to_cds(
        &self,
        index: &CdsIndex,
        cds: &mut CreditDefaultSwap,
    ) -> finstack_quant_core::Result<()> {
        cds.id = format!("{}-{:03}", index.id, self.ordinal).into();
        cds.notional = Money::new(
            index.notional.amount() * index.index_factor * self.weight_effective,
            index.notional.currency(),
        )?;
        cds.protection_leg.credit_curve_id = self.credit_curve_id.clone();
        cds.protection_leg.recovery_rate = self.recovery_rate;
        Ok(())
    }
}

impl CdsIndex {
    /// Compute instrument NPV from the perspective of `PayReceive`.
    ///
    /// NPV is computed by summing each resolved position and then
    /// applying the discounted contractual index upfront (`CdsIndex.upfront`).
    /// Upfronts paid before `as_of` are dropped.
    pub(crate) fn npv(&self, curves: &MarketContext, as_of: Date) -> Result<Money> {
        let currency = self.notional.currency();
        let mut total = sum_f64(self, curves, as_of, |cds, disc, surv| {
            npv_full(cds, disc, surv, as_of)
        })?;
        if let Some((date, amount)) = self.upfront.filter(|(date, _)| {
            crate::cds::cash_is_eligible(*date, as_of, self.include_valuation_date_cashflows)
        }) {
            let df = curves
                .get_discount(self.premium_leg.discount_curve_id.as_str())?
                .df_between_dates(as_of, date)?;
            let upfront = amount.amount() * df;
            total += match self.side {
                PayReceive::Pay => -upfront,
                PayReceive::Receive => upfront,
            };
        }
        Money::from_model_value(total, currency)
    }

    /// Present value of the protection leg, aggregated by pricing mode.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index hazard curve (`SingleCurve`) or every live constituent's hazard
    ///   curve (`Constituents`).
    /// - `as_of`: Valuation date; the PV is zero on or after the premium-leg end.
    ///
    /// # Returns
    ///
    /// The unsigned protection-leg PV (always non-negative) in the index notional
    /// currency.
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation or a curve is missing.
    pub fn pv_protection_leg(&self, curves: &MarketContext, as_of: Date) -> Result<Money> {
        sum_money(self, curves, as_of, |cds, disc, surv| {
            pv_protection_leg(cds, disc, surv, as_of)
        })
    }

    /// Present value of the premium leg, aggregated by pricing mode.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index hazard curve (`SingleCurve`) or every live constituent's hazard
    ///   curve (`Constituents`).
    /// - `as_of`: Valuation date; the PV is zero on or after the premium-leg end.
    ///
    /// # Returns
    ///
    /// The unsigned premium-leg PV (always non-negative) in the index notional
    /// currency.
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation or a curve is missing.
    pub fn pv_premium_leg(&self, curves: &MarketContext, as_of: Date) -> Result<Money> {
        sum_money(self, curves, as_of, |cds, disc, surv| {
            pv_premium_leg(cds, disc, surv, as_of)
        })
    }

    /// Par spread in basis points that sets the remaining running trade to zero.
    ///
    /// Both branches (`SingleCurve` and `Constituents`) divide the protection
    /// PV by the risky-annuity denominator. A spot index quote excludes
    /// previously earned coupons and any contractual upfront.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index or constituent hazard curves.
    /// - `as_of`: Valuation date.
    ///
    /// # Returns
    ///
    /// The par spread in basis points.
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation, a curve is missing, or
    /// the risky-annuity denominator is near zero.
    pub fn par_spread(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let mut numerator_protection_pv = 0.0;
        let mut denominator = 0.0;
        visit_positions(self, curves, as_of, |_, cds, disc, surv| {
            let (protection, annuity) = par_legs(cds, disc, surv, as_of)?;
            numerator_protection_pv += protection;
            denominator += annuity * cds.notional.amount();
            Ok(())
        })?;
        if denominator <= credit::PAR_SPREAD_DENOM_TOLERANCE {
            return Err(Error::Validation(
                "CDS Index par spread denominator near zero (risky annuity sum ≈ 0). \
                 This may indicate zero survival probability or expired protection."
                    .to_string(),
            ));
        }
        Ok(numerator_protection_pv / denominator * BASIS_POINTS_PER_UNIT)
    }

    /// Risky PV01 aggregated by pricing mode.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index or constituent hazard curves.
    /// - `as_of`: Valuation date.
    ///
    /// # Returns
    ///
    /// The risky PV01 in absolute currency units (index notional currency).
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation or a curve is missing.
    pub fn risky_pv01(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        sum_f64(self, curves, as_of, |cds, disc, surv| {
            risky_pv01(cds, disc, surv, as_of)
        })
    }

    /// Build an informational projected premium/default schedule for the index.
    ///
    /// The schedule exposes expected cashflow timing for `CashflowProvider`
    /// consumers (treasury reports, schedule listings). It is a coarser
    /// approximation than the priced PV (which uses ISDA Standard Model
    /// integration); discounting this schedule and summing
    /// will agree with `npv()` only to within a few percent for benign curves.
    pub(crate) fn build_projected_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        let index = self;
        let mut schedule = match index.pricing {
            IndexPricing::SingleCurve => {
                let cds = index.to_synthetic_cds()?;
                let surv = curves.get_hazard(&cds.protection_leg.credit_curve_id)?;
                schedule_from_classified_flows(
                    project_cds_flows(&cds, surv.as_ref(), as_of)?,
                    index.premium_leg.day_count,
                    ScheduleBuildOpts {
                        notional_hint: Some(index.notional),
                        ..Default::default()
                    },
                )?
            }
            IndexPricing::Constituents => {
                let mut cds = index.to_synthetic_cds()?;
                let mut schedules = Vec::with_capacity(index.constituents.len());
                for_each_constituent(index, |position| {
                    position.apply_to_cds(index, &mut cds)?;
                    let surv = curves.get_hazard(position.credit_curve_id)?;
                    schedules.push(schedule_from_classified_flows(
                        project_cds_flows(&cds, surv.as_ref(), as_of)?,
                        index.premium_leg.day_count,
                        ScheduleBuildOpts {
                            notional_hint: Some(index.notional),
                            ..Default::default()
                        },
                    )?);
                    Ok(())
                })?;
                merge_cashflow_schedules(
                    schedules,
                    Notional::par(index.notional.amount(), index.notional.currency())?,
                    index.premium_leg.day_count,
                )?
            }
        };
        // The synthetic CDS carries no upfront, so the index upfront is added
        // and signed only here, with the same side convention as `npv`.
        if let Some((dt, amount)) = index.upfront.filter(|(dt, _)| {
            crate::cds::cash_is_eligible(*dt, as_of, index.include_valuation_date_cashflows)
        }) {
            schedule.push_flow(
                CashFlowParams::new(
                    dt,
                    None,
                    Money::new(amount.amount() * index.side.sign(), amount.currency())?,
                    CFKind::Fee,
                    0.0,
                    None,
                )
                .build()?,
            )?;
        }
        Ok(schedule)
    }

    /// Calculate CS01 under the default parallel credit-spread bump; the
    /// `Cs01` metric uses the configured `credit_spread_bump_bp` instead.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index or constituent hazard curves; each hazard curve must carry
    ///   bootstrap replay data.
    /// - `as_of`: Valuation date.
    /// - `provider`: Recalibration provider that re-bootstraps each hazard curve
    ///   under the par-spread bump.
    ///
    /// # Returns
    ///
    /// The central-difference CS01 in index notional currency per basis point
    /// of par spread.
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation, a curve is missing or
    /// lacks replay data, or a re-bootstrap fails.
    pub fn cs01(
        &self,
        curves: &MarketContext,
        as_of: Date,
        provider: &dyn RecalibrationProvider,
    ) -> Result<f64> {
        let bump_bp = finstack_quant_valuations_core::metrics::sensitivities::bump_config::SensitivitiesConfig::default()
            .credit_spread_bump_bp;
        self.cs01_with_bump(curves, as_of, provider, bump_bp)
    }

    /// CS01 (approximate) aggregated by pricing mode, central difference
    /// over a parallel `bump_bp` par-spread shock (basis points).
    pub(crate) fn cs01_with_bump(
        &self,
        curves: &MarketContext,
        as_of: Date,
        provider: &dyn RecalibrationProvider,
        bump_bp: f64,
    ) -> Result<f64> {
        let market = Arc::new(curves.clone());
        sum_f64(self, curves, as_of, |cds, disc, surv| {
            require_hazard_replay(surv, "CDS index CS01")?;
            compute_parallel_cs01_with_provider_raw(
                provider,
                Arc::clone(surv),
                Arc::clone(&market),
                Arc::clone(&market),
                &Cs01Request::generic(bump_bp, cds.premium_leg.discount_curve_id.clone()),
                |bumped| npv_full(cds, disc, bumped.as_ref(), as_of),
            )
        })
    }
}

/// Visit each resolved position with its reference entity, `None` for the
/// single position of `SingleCurve` mode.
fn visit_positions(
    index: &CdsIndex,
    curves: &MarketContext,
    as_of: Date,
    mut visit: impl FnMut(
        Option<&str>,
        &CreditDefaultSwap,
        &DiscountCurve,
        &Arc<HazardCurve>,
    ) -> Result<()>,
) -> Result<()> {
    index.validate()?;
    // `to_synthetic_cds()` already applies `index_factor` to notional and
    // leaves the synthetic CDS without an upfront: the index applies its
    // own upfront once at the aggregate level in `npv`.
    let mut cds = index.to_synthetic_cds()?;
    if as_of >= index.premium_leg.end
        && !coupon_periods(&cds)?.iter().any(|period| {
            crate::cds::cash_is_eligible(
                period.payment_date,
                as_of,
                index.include_valuation_date_cashflows,
            )
        })
    {
        return Ok(());
    }
    let disc = curves.get_discount(&cds.premium_leg.discount_curve_id)?;
    match index.pricing {
        IndexPricing::SingleCurve => {
            let surv = curves.get_hazard(&cds.protection_leg.credit_curve_id)?;
            visit(None, &cds, disc.as_ref(), &surv)
        }
        IndexPricing::Constituents => {
            for_each_constituent(index, |position| {
                position.apply_to_cds(index, &mut cds)?;
                let surv = curves.get_hazard(position.credit_curve_id)?;
                visit(Some(position.reference_entity), &cds, disc.as_ref(), &surv)
            })?;
            Ok(())
        }
    }
}

/// Sum a per-CDS scalar metric over the resolved positions (one synthetic
/// CDS in `SingleCurve` mode, one per live constituent otherwise).
fn sum_f64(
    index: &CdsIndex,
    curves: &MarketContext,
    as_of: Date,
    f: impl Fn(&CreditDefaultSwap, &DiscountCurve, &Arc<HazardCurve>) -> Result<f64>,
) -> Result<f64> {
    let mut total = 0.0;
    visit_positions(index, curves, as_of, |_, cds, disc, surv| {
        total += f(cds, disc, surv)?;
        Ok(())
    })?;
    Ok(total)
}

/// Split a per-CDS default measure over the surviving names.
///
/// Each constituent's slice is the position pricing gives it. In
/// `SingleCurve` mode the surviving names hold equal slices of the index
/// position: `num_constituents` counts the original series, of which
/// `index_factor` survives, so the factor cancels and one name is
/// `1 / num_constituents` of the original notional.
///
/// # Errors
///
/// Returns an error when the index or a curve is invalid or missing, when two
/// surviving constituents share a reference entity, and in `SingleCurve` mode
/// when `num_constituents` is unset or leaves no whole surviving name.
pub(crate) fn per_name(
    index: &CdsIndex,
    curves: &MarketContext,
    as_of: Date,
    f: impl Fn(&CreditDefaultSwap, &DiscountCurve, &Arc<HazardCurve>) -> Result<f64>,
) -> Result<PerName> {
    if index.index_factor == 0.0 || as_of >= index.premium_leg.end {
        return Ok(PerName::anonymous(0.0));
    }
    let mut anonymous = 0.0;
    let mut by_name = BTreeMap::new();
    visit_positions(index, curves, as_of, |name, cds, disc, surv| {
        let value = f(cds, disc, surv)?;
        match name {
            Some(name) => {
                if by_name.insert(name.to_owned(), value).is_some() {
                    return Err(Error::Validation(format!(
                        "CDS Index '{}' lists reference entity '{name}' more than once; a \
                         default needs a distinct reference_entity for each constituent",
                        index.id
                    )));
                }
            }
            None => anonymous = value,
        }
        Ok(())
    })?;
    match index.pricing {
        IndexPricing::SingleCurve => Ok(PerName::anonymous(anonymous / surviving_names(index)?)),
        IndexPricing::Constituents => Ok(PerName::identified(by_name)),
    }
}

/// Surviving name count of a `SingleCurve` index.
fn surviving_names(index: &CdsIndex) -> Result<f64> {
    let original = index.num_constituents.ok_or_else(|| {
        Error::Validation(format!(
            "CDS Index '{}' needs num_constituents, the original pool size, to default one name",
            index.id
        ))
    })?;
    let surviving = index.index_factor * f64::from(original);
    if surviving < 1.0 - INDEX_FACTOR_CONSISTENCY_TOL {
        return Err(Error::Validation(format!(
            "CDS Index '{}' index_factor {} leaves no whole surviving name of {original}",
            index.id, index.index_factor
        )));
    }
    Ok(surviving)
}

/// [`sum_f64`] for currency-typed metrics; the sum is in the index
/// notional currency.
fn sum_money(
    index: &CdsIndex,
    curves: &MarketContext,
    as_of: Date,
    f: impl Fn(&CreditDefaultSwap, &DiscountCurve, &Arc<HazardCurve>) -> Result<Money>,
) -> Result<Money> {
    let mut total = Money::from((0_i64, index.notional.currency()));
    visit_positions(index, curves, as_of, |_, cds, disc, surv| {
        total = total.checked_add(f(cds, disc, surv)?)?;
        Ok(())
    })?;
    Ok(total)
}

fn for_each_constituent<'a>(
    index: &'a CdsIndex,
    mut visit: impl FnMut(ResolvedConstituent<'a>) -> Result<()>,
) -> Result<usize> {
    if index.constituents.is_empty() {
        return Err(Error::Validation(format!(
            "CDS Index '{}' has pricing=Constituents but no constituents supplied",
            index.id
        )));
    }
    if !index.index_factor.is_finite() || index.index_factor < 0.0 {
        return Err(Error::Validation(format!(
            "CDS Index '{}' has invalid index_factor {} (must be finite and >= 0)",
            index.id, index.index_factor
        )));
    }
    for (i, constituent) in index.constituents.iter().enumerate() {
        if !constituent.weight.is_finite() || constituent.weight < 0.0 {
            return Err(Error::Validation(format!(
                "CDS Index '{}' constituent #{} ('{}') has invalid weight {} \
                     (must be finite and >= 0)",
                index.id,
                i + 1,
                constituent.credit.credit_curve_id,
                constituent.weight
            )));
        }
        if !(0.0..1.0).contains(&constituent.credit.recovery_rate) {
            return Err(Error::Validation(format!(
                "CDS Index '{}' constituent #{} ('{}') has recovery_rate {} \
                     outside [0, 1)",
                index.id,
                i + 1,
                constituent.credit.credit_curve_id,
                constituent.credit.recovery_rate
            )));
        }
    }
    let sum_w: f64 = index
        .constituents
        .iter()
        .map(|constituent| constituent.weight)
        .sum();
    if (sum_w - 1.0).abs() > WEIGHT_SUM_TOL {
        return Err(Error::Validation(format!(
            "CDS Index '{}' constituent weights sum to {} (expected 1.0 \
                 within tolerance {})",
            index.id, sum_w, WEIGHT_SUM_TOL
        )));
    }
    let defaulted_sum_w: f64 = index
        .constituents
        .iter()
        .filter(|constituent| constituent.defaulted)
        .map(|constituent| constituent.weight)
        .sum();
    let expected_factor_max = 1.0 - defaulted_sum_w;
    if index.index_factor > expected_factor_max + INDEX_FACTOR_CONSISTENCY_TOL {
        return Err(Error::Validation(format!(
            "CDS Index '{}' index_factor {} exceeds 1 - sum_defaulted_weights = {} \
                 (defaulted weights total {})",
            index.id, index.index_factor, expected_factor_max, defaulted_sum_w
        )));
    }
    if defaulted_sum_w > INDEX_FACTOR_CONSISTENCY_TOL
        && index.index_factor < expected_factor_max - INDEX_FACTOR_CONSISTENCY_TOL
    {
        return Err(Error::Validation(format!(
            "CDS Index '{}' index_factor {} is below 1 - sum_defaulted_weights = {} \
                 with defaults declared (defaulted weights total {}, tolerance {}). \
                 If you intend to model additional externally-tracked defaults, mark \
                 the corresponding constituents as defaulted instead of shrinking the \
                 factor below the declared total.",
            index.id,
            index.index_factor,
            expected_factor_max,
            defaulted_sum_w,
            INDEX_FACTOR_CONSISTENCY_TOL
        )));
    }

    let active_count = index
        .constituents
        .iter()
        .filter(|constituent| !constituent.defaulted)
        .count();
    if active_count == 0 {
        return Ok(0);
    }
    let active_sum_w: f64 = index
        .constituents
        .iter()
        .filter(|constituent| !constituent.defaulted)
        .map(|constituent| constituent.weight)
        .sum();
    let norm = if active_count != index.constituents.len() && active_sum_w > 0.0 {
        active_sum_w
    } else {
        1.0
    };
    for (ordinal, constituent) in index
        .constituents
        .iter()
        .filter(|constituent| !constituent.defaulted)
        .enumerate()
    {
        visit(ResolvedConstituent {
            ordinal: ordinal + 1,
            reference_entity: &constituent.credit.reference_entity,
            credit_curve_id: &constituent.credit.credit_curve_id,
            recovery_rate: constituent.credit.recovery_rate,
            weight_effective: constituent.weight / norm,
        })?;
    }
    Ok(active_count)
}

fn project_cds_flows(
    cds: &CreditDefaultSwap,
    survival: &HazardCurve,
    as_of: Date,
) -> Result<Vec<CashFlow>> {
    let mut schedule = CashflowProvider::cashflow_schedule(cds, &MarketContext::new(), as_of)?;
    let premium_sign = cds.side.sign();
    let protection_sign = -premium_sign;
    let loss_given_default = 1.0 - cds.protection_leg.recovery_rate;

    schedule.retain_flows(|flow| {
        crate::cds::cash_is_eligible(flow.get_date(), as_of, cds.include_valuation_date_cashflows)
    })?;
    let mut prev_survival = if as_of <= survival.base_date() {
        1.0
    } else {
        let t = survival.day_count().year_fraction(
            survival.base_date(),
            as_of,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        survival.sp(t)?
    };
    let conditioning_survival = prev_survival.max(f64::EPSILON);
    let mut projected_flows = Vec::with_capacity(schedule.get_flows().len() * 2);
    let mut previous_premium_date = as_of;

    for flow in schedule.into_flows() {
        if matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub) {
            let t = survival.day_count().year_fraction(
                survival.base_date(),
                flow.get_date(),
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            let current_survival = survival.sp(t)?;
            let delta_default = (prev_survival - current_survival).max(0.0);
            let conditional_default = delta_default / conditioning_survival;
            let conditional_survival = current_survival / conditioning_survival;
            // Mid-period default credits half the coupon (accrual on default).
            let projected_survival = conditional_survival + 0.5 * conditional_default;
            let projected_premium = flow.get_amount().amount().abs() * projected_survival;
            if projected_premium.abs() > f64::EPSILON {
                projected_flows.push(
                    finstack_quant_core::cashflow::CashFlowParams {
                        amount: Money::from_model_value(
                            projected_premium * premium_sign,
                            flow.get_amount().currency(),
                        )?,
                        ..finstack_quant_core::cashflow::CashFlowParams::from(&flow)
                    }
                    .build()?,
                );
            }
            if delta_default > 0.0 {
                let default_date =
                    midpoint_default_date(survival, previous_premium_date, flow.get_date())?;
                let settlement_date =
                    settlement_date_with_delay(default_date, cds.protection_leg.settlement_delay)?;
                projected_flows.push(
                    CashFlowParams::new(
                        settlement_date,
                        None,
                        Money::from_model_value(
                            cds.notional.amount()
                                * loss_given_default
                                * conditional_default
                                * protection_sign,
                            cds.notional.currency(),
                        )?,
                        CFKind::ProtectionPayment,
                        0.0,
                        None,
                    )
                    .build()?,
                );
            }
            previous_premium_date = flow.get_date();
            prev_survival = current_survival;
        }
    }

    Ok(projected_flows)
}

fn midpoint_default_date(survival: &HazardCurve, start_date: Date, end_date: Date) -> Result<Date> {
    let t_start = survival.day_count().year_fraction(
        survival.base_date(),
        start_date,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    let t_end = survival.day_count().year_fraction(
        survival.base_date(),
        end_date,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    Ok(date_from_hazard_time(survival, 0.5 * (t_start + t_end)))
}

/// Resolve the cash-settlement date for a default occurring on
/// `default_date`, given a business-day settlement delay.
///
/// `settlement_delay` is a count of *business days* (T+N per ISDA). With
/// no holiday calendar available on this projection path, the delay is
/// applied via [`DateExt::add_weekdays`], which advances by whole
/// weekdays — so the result is **always a weekday**. The previous
/// implementation converted the business-day count to calendar days via
/// a `365 / business_days_per_year` ratio and added that as a raw
/// `Duration`, which could land the settlement on a Saturday or Sunday.
/// `add_weekdays` is both weekend-safe and an exact (rather than
/// ratio-approximated) weekday count.
fn settlement_date_with_delay(default_date: Date, settlement_delay: u16) -> Result<Date> {
    if settlement_delay == 0 {
        return Ok(default_date);
    }
    default_date.add_weekdays(i32::from(settlement_delay))
}

#[cfg(test)]
mod tests {
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    use super::*;
    use crate::CreditParams;
    use crate::cds_index::CdsIndexConstituent;
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    fn sample_market(as_of: Date) -> MarketContext {
        let hazard = HazardCurve::builder("CDX.NA.IG.HAZARD")
            .base_date(as_of)
            .currency(Currency::USD)
            .recovery_rate(0.40)
            .knots([(5.0, 0.02)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve should build");

        MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
    }

    #[test]
    fn spot_clean_legs_reconcile_to_par_and_settlement_cash() -> Result<()> {
        let as_of = date(2026, 12, 16);
        let settlement = date(2026, 12, 21);
        let market = sample_market(as_of);
        let mut index = CdsIndex::example()?.with_index_factor(0.8);
        index.premium_leg.start = date(2026, 9, 21);
        assert_eq!(index.protection_leg.settlement_delay, 0);
        let disc = market.get_discount("USD-OIS")?;
        let hazard = market.get_hazard("CDX.NA.IG.HAZARD")?;
        let synthetic = index.to_synthetic_cds()?;
        assert_eq!(
            synthetic.notional,
            Money::from((8_000_000_i64, Currency::USD))
        );
        assert_eq!(
            index.pv_protection_leg(&market, as_of)?,
            pv_protection_leg(&synthetic, disc.as_ref(), &hazard, as_of)?
        );
        assert_eq!(
            index.pv_premium_leg(&market, as_of)?,
            pv_premium_leg(&synthetic, disc.as_ref(), &hazard, as_of)?
        );
        assert_eq!(
            index.risky_pv01(&market, as_of)?,
            risky_pv01(&synthetic, disc.as_ref(), &hazard, as_of)?
        );
        let mut at_par = index.clone();
        at_par.premium_leg.coupon_bp =
            rust_decimal::Decimal::try_from(index.par_spread(&market, as_of)?)
                .expect("valid par spread");
        assert!(at_par.npv(&market, as_of)?.amount().abs() < 1e-6);

        // Exact flat-intensity integrals on USD 8m outstanding, ACT/360
        // default accrual with half-day bias and the Dec 21 rebate.
        for (label, actual, expected) in [
            (
                "protection",
                index.pv_protection_leg(&market, as_of)?.amount(),
                268_572.187_660_433_1,
            ),
            (
                "full premium",
                index.pv_premium_leg(&market, as_of)?.amount(),
                147_231.871_978_349_17,
            ),
            (
                "clean PV01",
                index.risky_pv01(&market, as_of)?,
                2_260.610_635_370_419_5,
            ),
            (
                "par spread in bp",
                index.par_spread(&market, as_of)?,
                118.805_150_899_604_34,
            ),
            (
                "buyer NPV",
                index.npv(&market, as_of)?.amount(),
                132_935.549_538_207_97,
            ),
        ] {
            assert!((actual - expected).abs() < 1e-6, "{label} {actual}");
        }
        index.side = PayReceive::Receive;
        let seller = index.npv(&market, as_of)?.amount();
        assert!((seller + 132_935.549_538_207_97).abs() < 1e-6, "{seller}");
        index.upfront = Some((settlement, Money::from((50_000_i64, Currency::USD))));
        let mut booked = index.to_synthetic_cds()?;
        booked.upfront = index.upfront;
        let booked_npv = npv_full(&booked, disc.as_ref(), &hazard, as_of)?;
        let index_npv = index.npv(&market, as_of)?.amount();
        assert!(
            (booked_npv + 82_956.093_261_811_24).abs() < 1e-6,
            "{booked_npv}"
        );
        assert!(
            (index_npv + 82_956.093_261_811_24).abs() < 1e-6,
            "{index_npv}"
        );
        Ok(())
    }

    #[test]
    fn spot_index_keeps_earned_coupon_until_payment() -> Result<()> {
        let close = date(2026, 12, 20);
        let payment = date(2026, 12, 21);
        let market = sample_market(close);
        let mut index = CdsIndex::example()?;
        index.premium_leg.start = date(2026, 9, 21);

        // Replace the earned coupon with its contractual payment on a new trade.
        let flows = index.to_synthetic_cds()?.dated_cashflows(&market, close)?;
        let &(due, coupon) = flows.first().expect("earned coupon");
        assert_eq!(due, payment);
        // 91 ACT/360 days at 60 bp on USD 10m.
        assert!((coupon.amount() + 15_166.666_666_666_666).abs() < 1e-6);
        let mut new_trade = index.clone();
        new_trade.premium_leg.start = payment;
        assert!((index.par_spread(&market, close)? - 118.806_820_633_500_2).abs() < 1e-9);
        assert!((index.risky_pv01(&market, close)? - 2_816.200_348_602_931).abs() < 1e-9);
        assert_eq!(
            index.par_spread(&market, close)?,
            new_trade.par_spread(&market, close)?
        );
        assert_eq!(
            index.risky_pv01(&market, close)?,
            new_trade.risky_pv01(&market, close)?
        );
        assert!(index.npv(&market, close)?.amount() < new_trade.npv(&market, close)?.amount());
        new_trade.upfront = Some((payment, Money::new(15_166.666_666_666_666, Currency::USD)?));
        let mut compare = |as_of, include_today| -> Result<f64> {
            index.include_valuation_date_cashflows = include_today;
            new_trade.include_valuation_date_cashflows = include_today;
            let expected = new_trade.npv(&market, as_of)?.amount();
            let actual = index.npv(&market, as_of)?.amount();
            assert!((actual - expected).abs() < 1e-6);
            Ok(actual)
        };
        // The flat-hazard clean mark excludes the earned premium. On the
        // preceding close the USD coupon is still discounted one day.
        let prior = compare(close, false)?;
        let ex_coupon = compare(payment, false)?;
        let cum_coupon = compare(payment, true)?;
        assert!((prior - 150_446.368_625_741_4).abs() < 1e-6, "{prior}");
        assert!(
            (ex_coupon - 165_472.321_934_815_76).abs() < 1e-6,
            "{ex_coupon}"
        );
        assert!(
            (cum_coupon - 150_305.655_268_149_1).abs() < 1e-6,
            "{cum_coupon}"
        );
        Ok(())
    }

    #[test]
    fn clean_conventions_use_the_same_index_schedule_and_check_recovery() -> Result<()> {
        use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;

        let trade = date(2025, 5, 8);
        let market = sample_market(trade);
        let mut index = CdsIndex::example()?;
        let clean = 245_130.547_090_872_25;
        let actual = index.npv(&market, trade)?.amount();
        assert!((actual - clean).abs() < 1e-6, "{actual}");
        index.valuation_convention = CdsValuationConvention::BloombergCdswCleanFullPremium;
        assert!((index.npv(&market, trade)?.amount() - clean).abs() < 1e-6);

        index.protection_leg.recovery_rate = 0.400_000_000_000_000_24;
        assert!((index.npv(&market, trade)?.amount() - clean).abs() < 1e-6);
        index.protection_leg.recovery_rate = 0.35;
        assert!(index.npv(&market, trade).is_err());
        Ok(())
    }

    #[test]
    fn positive_default_delay_preserves_the_synthetic_cds_contract() -> Result<()> {
        let as_of = date(2026, 12, 16);
        let market = sample_market(as_of);
        let mut index = CdsIndex::example()?;
        index.protection_leg.settlement_delay = 3;
        let delayed = index.npv(&market, as_of)?.amount();
        // Offline Decimal integration, 3 business days after default per
        // the QuantLib Federal Reserve calendar for both contingent legs.
        assert!((delayed - 166_041.724_329_494_68).abs() < 1e-6, "{delayed}");
        let synthetic = index.to_synthetic_cds()?;
        let disc = market.get_discount("USD-OIS")?;
        let hazard = market.get_hazard("CDX.NA.IG.HAZARD")?;
        assert!((delayed - npv_full(&synthetic, disc.as_ref(), &hazard, as_of)?).abs() < 1e-6);
        index.protection_leg.settlement_delay = 0;
        let immediate = index.npv(&market, as_of)?.amount();
        assert!(
            (immediate - 166_169.436_922_759_95).abs() < 1e-6,
            "{immediate}"
        );
        assert!(immediate > delayed);
        Ok(())
    }

    #[test]
    fn constituent_positions_skip_defaulted_names_and_renormalize_live_weights() {
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        index.index_factor = 0.6;
        index.constituents = vec![
            CdsIndexConstituent {
                credit: CreditParams::new("LIVE", 0.40, "LIVE-HAZARD"),
                weight: 0.6,
                defaulted: false,
            },
            CdsIndexConstituent {
                credit: CreditParams::new("DEFAULTED", 0.40, "DEFAULTED-HAZARD"),
                weight: 0.4,
                defaulted: true,
            },
        ];

        let mut resolved = Vec::new();
        let mut cds = index.to_synthetic_cds().expect("index contract");
        let count = for_each_constituent(&index, |position| {
            position.apply_to_cds(&index, &mut cds)?;
            resolved.push((
                cds.protection_leg.credit_curve_id.clone(),
                position.weight_effective,
                cds.notional,
            ));
            Ok(())
        })
        .expect("constituents should resolve");

        assert_eq!(count, 1);
        assert_eq!(resolved[0].0.as_str(), "LIVE-HAZARD");
        assert!((resolved[0].1 - 1.0).abs() < 1e-12);
        assert_eq!(resolved[0].2, Money::from((6_000_000_i64, Currency::USD)));
    }

    #[test]
    fn upfront_respects_pay_receive_sign() {
        let as_of = date(2024, 1, 1);
        let market = sample_market(as_of);
        let upfront = Money::from((125_000_i64, Currency::USD));

        // Paid on the valuation date, so the discount factor is exactly 1.
        let mut pay = CdsIndex::example().expect("example");
        pay.include_valuation_date_cashflows = true;
        pay.upfront = Some((as_of, upfront));
        let pay_base = CdsIndex::example()
            .expect("example")
            .npv(&market, as_of)
            .expect("base pay npv");
        let pay_with_upfront = pay.npv(&market, as_of).expect("pay npv with upfront");

        let mut receive = CdsIndex::example().expect("example");
        receive.side = finstack_quant_valuations_core::instruments::PayReceive::Receive;
        let mut receive_with_upfront = receive.clone();
        receive_with_upfront.include_valuation_date_cashflows = true;
        receive_with_upfront.upfront = Some((as_of, upfront));
        let receive_base = receive.npv(&market, as_of).expect("base receive npv");
        let receive_total = receive_with_upfront
            .npv(&market, as_of)
            .expect("receive npv with upfront");

        // Forward-starting 60 bp CDX. Independent 32-node Gauss-Legendre
        // integration of 2% exponential defaults and ACT/360 accrual.
        // The forward CDS convention samples 3% discount factors on the
        // nearest civil day at 25 steps/year and each curve knot, with
        // log-linear discounting between dates. Upfront is USD 125,000.
        assert!(
            (pay_base.amount() - 293_763.978_758_010_8).abs() < 1e-8,
            "{pay_base:?}"
        );
        assert!((pay_with_upfront.amount() - 168_763.978_758_010_8).abs() < 1e-8);
        assert!((receive_base.amount() + 293_763.978_758_010_8).abs() < 1e-8);
        assert!((receive_total.amount() + 168_763.978_758_010_8).abs() < 1e-8);
    }

    #[test]
    fn projected_schedule_contains_premium_and_default_rows() {
        let as_of = date(2024, 1, 1);
        let market = sample_market(as_of);
        let schedule = CdsIndex::example()
            .expect("example")
            .build_projected_schedule(&market, as_of)
            .expect("projected schedule should build");

        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        );
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::ProtectionPayment)
        );
        // Protection is settlement cash, so the cash ladder counts it.
        let amounts: Vec<f64> = schedule
            .get_flows()
            .iter()
            .map(|cf| cf.get_amount().amount())
            .collect();
        // Offline expected cash by payment year. The projection starts
        // January 1, samples 2% exponential survival on adjusted quarterly
        // dates and credits half a coupon on a mid-period default.
        let expected = [
            (2024, 69_935.600_085_267_4),
            (2025, 57_765.137_864_749_99),
            (2026, 56_156.914_897_419_13),
            (2027, 55_047.949_905_277_31),
            (2028, 54_254.408_219_723_7),
            (2029, 52_885.070_160_260_05),
        ];
        let ladder = schedule.calendar_year_ladder(&amounts).expect("ladder");
        assert_eq!(ladder.len(), expected.len());
        for (row, (year, amount)) in ladder.iter().zip(expected) {
            assert_eq!(row.year, year);
            assert_eq!(row.principal, 0.0);
            assert!((row.non_principal - amount).abs() < 1e-6, "{row:?}");
        }
    }

    #[test]
    fn npv_and_discounted_projected_schedule_match_their_respective_references() {
        let as_of = date(2024, 1, 1);
        let market = sample_market(as_of);
        let index = CdsIndex::example().expect("example");
        let schedule = index
            .build_projected_schedule(&market, as_of)
            .expect("projected schedule should build");
        let discount = market.get_discount("USD-OIS").expect("discount curve");
        let flows: Vec<_> = schedule
            .get_flows()
            .iter()
            .map(|flow| (flow.get_date(), flow.get_amount()))
            .collect();
        let discounted_total =
            finstack_quant_core::cashflow::npv(discount.as_ref(), as_of, &flows, false)
                .expect("discounted projected rows should sum");
        let npv = index.npv(&market, as_of).expect("index npv");

        // The Jan 1 projection discounts midpoint flows at 3%, whereas
        // the forward contract integrates defaults from March 20.
        assert!(
            (npv.amount() - 293_763.978_758_010_8).abs() < 1e-6,
            "{npv:?}"
        );
        assert!(
            (discounted_total.amount() - 319_552.865_135_939_9).abs() < 1e-6,
            "{discounted_total:?}"
        );
    }

    fn check_index_legs(index: &CdsIndex, market: &MarketContext, as_of: Date) {
        // The sample index and both constituents have the same flat hazard.
        // Quotes use the forward CDS quadrature described in the upfront test.
        let synthetic = index.to_synthetic_cds().expect("synthetic CDS");
        let disc = market.get_discount("USD-OIS").expect("discount curve");
        let hazard = market.get_hazard("CDX.NA.IG.HAZARD").expect("index hazard");
        for (label, actual, expected) in [
            (
                "synthetic NPV",
                npv_full(&synthetic, disc.as_ref(), &hazard, as_of).expect("CDS NPV"),
                293_763.978_758_010_8,
            ),
            (
                "synthetic protection",
                pv_protection_leg(&synthetic, disc.as_ref(), &hazard, as_of)
                    .expect("CDS protection")
                    .amount(),
                593_766.303_945_168,
            ),
            (
                "synthetic premium",
                pv_premium_leg(&synthetic, disc.as_ref(), &hazard, as_of)
                    .expect("CDS premium")
                    .amount(),
                300_002.325_187_157_24,
            ),
            (
                "index NPV",
                index.npv(market, as_of).expect("NPV").amount(),
                293_763.978_758_010_8,
            ),
            (
                "index protection",
                index
                    .pv_protection_leg(market, as_of)
                    .expect("protection")
                    .amount(),
                593_766.303_945_168,
            ),
            (
                "index premium",
                index
                    .pv_premium_leg(market, as_of)
                    .expect("premium")
                    .amount(),
                300_002.325_187_157_24,
            ),
            (
                "par spread in bp",
                index.par_spread(market, as_of).expect("par spread"),
                118.752_340_384_311_1,
            ),
        ] {
            assert!((actual - expected).abs() < 1e-6, "{label} {actual}");
        }
        let mut at_par = index.clone();
        at_par.premium_leg.coupon_bp =
            rust_decimal::Decimal::try_from(index.par_spread(market, as_of).expect("par spread"))
                .expect("par coupon");
        assert!(at_par.npv(market, as_of).expect("par NPV").amount().abs() < 1e-6);
        let premium = at_par.pv_premium_leg(market, as_of).expect("par premium");
        assert!((premium.amount() - 593_766.303_945_168).abs() < 1e-6);
    }

    #[test]
    fn single_curve_legs_match_synthetic_cds_and_balance_at_par() {
        let as_of = date(2024, 1, 1);
        check_index_legs(
            &CdsIndex::example().expect("example"),
            &sample_market(as_of),
            as_of,
        );
    }

    #[test]
    fn constituent_legs_match_synthetic_cds_and_balance_at_par() {
        let as_of = date(2024, 1, 1);
        let mut market = sample_market(as_of);
        // Add per-constituent hazard curves (re-use the index curve id for
        // simplicity since flat hazards make modes agree).
        market = market
            .insert(
                HazardCurve::builder("HZ-A")
                    .base_date(as_of)
                    .currency(Currency::USD)
                    .recovery_rate(0.40)
                    .knots([(5.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard A"),
            )
            .expect("insert market curve");
        market = market
            .insert(
                HazardCurve::builder("HZ-B")
                    .base_date(as_of)
                    .currency(Currency::USD)
                    .recovery_rate(0.40)
                    .knots([(5.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard B"),
            )
            .expect("insert market curve");

        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        index.constituents = vec![
            CdsIndexConstituent {
                credit: CreditParams::new("A", 0.40, "HZ-A"),
                weight: 0.5,
                defaulted: false,
            },
            CdsIndexConstituent {
                credit: CreditParams::new("B", 0.40, "HZ-B"),
                weight: 0.5,
                defaulted: false,
            },
        ];

        check_index_legs(&index, &market, as_of);
    }

    #[test]
    fn rejects_index_factor_inconsistent_with_defaulted_weights() {
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        // No defaults but index_factor > 1 should be rejected.
        index.index_factor = 1.2;
        index.constituents = vec![CdsIndexConstituent {
            credit: CreditParams::new("A", 0.40, "HZ-A"),
            weight: 1.0,
            defaulted: false,
        }];
        let err = for_each_constituent(&index, |_| Ok(()))
            .expect_err("inconsistent index_factor should fail");
        let msg = format!("{err}");
        assert!(msg.contains("index_factor"), "got: {msg}");
    }

    #[test]
    fn rejects_index_factor_understated_relative_to_declared_defaults() {
        // Q4: when the constituent list declares defaults, the
        // consistency check is two-sided — an index_factor strictly below
        // `1 − sum_defaulted_weights` would silently shrink the surviving
        // notional further than the declared defaults justify.
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        // 20% declared default → factor should be 0.8; we set 0.5 to
        // simulate the bug.
        index.index_factor = 0.5;
        index.constituents = vec![
            CdsIndexConstituent {
                credit: CreditParams::new("A", 0.40, "HZ-A"),
                weight: 0.8,
                defaulted: false,
            },
            CdsIndexConstituent {
                credit: CreditParams::new("B", 0.40, "HZ-B"),
                weight: 0.2,
                defaulted: true,
            },
        ];
        let err = for_each_constituent(&index, |_| Ok(()))
            .expect_err("understated index_factor should fail when defaults are declared");
        let msg = format!("{err}");
        assert!(msg.contains("index_factor"), "got: {msg}");
    }

    #[test]
    fn allows_index_factor_below_one_with_no_declared_defaults() {
        // Complementary invariant: `index_factor < 1.0` is permitted when
        // no constituents are flagged as defaulted (e.g. SingleCurve mode
        // or external default tracking). This must NOT be rejected by the
        // Q4 lower-bound check.
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        index.index_factor = 0.8;
        index.constituents = vec![CdsIndexConstituent {
            credit: CreditParams::new("A", 0.40, "HZ-A"),
            weight: 1.0,
            defaulted: false,
        }];
        for_each_constituent(&index, |_| Ok(()))
            .expect("factor < 1 with no declared defaults must be accepted");
    }

    #[test]
    fn rejects_negative_constituent_weight() {
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        index.constituents = vec![
            CdsIndexConstituent {
                credit: CreditParams::new("A", 0.40, "HZ-A"),
                weight: 1.5,
                defaulted: false,
            },
            CdsIndexConstituent {
                credit: CreditParams::new("B", 0.40, "HZ-B"),
                weight: -0.5,
                defaulted: false,
            },
        ];
        let err =
            for_each_constituent(&index, |_| Ok(())).expect_err("negative weight should fail");
        let msg = format!("{err}");
        assert!(
            msg.contains("invalid weight"),
            "expected weight error, got: {msg}"
        );
    }

    /// Item 10: the settlement-delay fallback must never land on a weekend.
    /// `settlement_date_with_delay` applies the business-day delay via
    /// weekday arithmetic, so the result is always a weekday regardless of
    /// where the default date falls.
    #[test]
    fn settlement_delay_fallback_never_lands_on_weekend() {
        use finstack_quant_core::dates::DateExt;
        // Cover every weekday/weekend default date across a fortnight so the
        // weekend-crossing cases are exercised.
        let start = date(2025, 1, 1); // Wednesday
        for offset in 0..14 {
            let default_date = start + time::Duration::days(offset);
            for delay in [1_u16, 2, 3, 5] {
                let settle =
                    settlement_date_with_delay(default_date, delay).expect("valid settlement date");
                assert!(
                    !settle.is_weekend(),
                    "settlement (default {default_date:?}, T+{delay}) must be a \
                     weekday, got {settle:?}"
                );
                // The settlement must be strictly after the default date.
                assert!(
                    settle > default_date,
                    "T+{delay} settlement must follow the default date"
                );
            }
        }
        // T+0 is a pass-through (same date, no business-day roll).
        let d = date(2025, 1, 4); // Saturday
        assert_eq!(
            settlement_date_with_delay(d, 0).expect("valid settlement date"),
            d,
            "T+0 settlement is a pass-through of the default date"
        );
    }
}
