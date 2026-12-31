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
use crate::cds::isda_schedule::projected_flows;
use crate::cds::pricing::{
    npv_full, par_legs, pv_premium_leg_raw, pv_protection_leg_raw, risky_pv01, scheduled_pv01,
};
#[cfg(test)]
use crate::cds::pricing::{pv_premium_leg, pv_protection_leg, settlement_date};
use crate::cds_index::{CdsIndex, IndexPricing};
use crate::per_name::PerName;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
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

/// Bound for rounding in the original pool weights and the surviving sum.
const INDEX_FACTOR_CONSISTENCY_TOL: f64 = f64::EPSILON;

#[derive(Debug, Clone, Copy)]
struct ResolvedConstituent<'a> {
    ordinal: usize,
    reference_entity: &'a str,
    credit_curve_id: &'a CurveId,
    recovery_rate: f64,
    original_weight: f64,
}

impl ResolvedConstituent<'_> {
    fn apply_to_cds(
        &self,
        index: &CdsIndex,
        cds: &mut CreditDefaultSwap,
    ) -> finstack_quant_core::Result<()> {
        cds.id = format!("{}-{:03}", index.id, self.ordinal).into();
        cds.notional = Money::new(
            index.notional.amount() * self.original_weight,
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
        Money::from_model_value(self.npv_raw(curves, as_of)?, self.notional.currency())
    }

    /// Payment dates and accrual fractions already earned and still payable.
    fn earned_terms(&self, cds: &CreditDefaultSwap, as_of: Date) -> Result<Vec<(Date, f64)>> {
        use crate::cds::pricing::{coupon_accrual, coupon_periods};
        if as_of < self.premium_leg.start {
            return Ok(Vec::new());
        }
        let spot = crate::cds::IsdaCdsSchedule::applies_to(cds, as_of);
        let mut terms = Vec::new();
        for period in coupon_periods(cds)? {
            let completed = if spot && !period.is_final {
                period.accrual_end <= as_of.next_day().unwrap_or(as_of)
            } else {
                period.accrual_end <= as_of
            };
            let due = period.payment_date;
            if !completed
                || !crate::cds::cash_is_eligible(due, as_of, self.include_valuation_date_cashflows)
            {
                continue;
            }
            terms.push((due, coupon_accrual(cds, &period)?));
        }
        Ok(terms)
    }

    /// Hold the opening survivors fixed through a hypothetical roll. Confirmed
    /// opening entitlements survive unchanged until their elected cash boundary.
    pub(super) fn held_earned(
        &self,
        as_of: Date,
        rolled_date: Date,
        state: &mut super::CdsIndexSettlement,
    ) -> Result<()> {
        // Never fill in a missing payment that was already earned at opening.
        self.earned_coupons(as_of)?;
        state.earned.retain(|(due, _)| {
            crate::cds::cash_is_eligible(*due, rolled_date, self.include_valuation_date_cashflows)
        });
        if self.index_factor < 1.0 {
            let cds = self.coupon_contract();
            let premium = -self.notional.amount()
                * self.index_factor
                * crate::cds::pricing::spread_decimal(&cds)?;
            for (due, accrual) in self.earned_terms(&cds, rolled_date)? {
                if !state.earned.iter().any(|(date, _)| *date == due) {
                    state.earned.push((
                        due,
                        Money::from_model_value(premium * accrual, self.notional.currency())?,
                    ));
                }
            }
        }
        Ok(())
    }

    /// Return actual holder coupon rows and the amount already included by
    /// the surviving CDS slices on the same dates. A completed coupon is
    /// independent of future survival and the current outstanding factor.
    fn earned_coupons(
        &self,
        as_of: Date,
    ) -> Result<Vec<(finstack_quant_core::cashflow::CashFlow, f64)>> {
        let cds = self.coupon_contract();
        let rate = crate::cds::pricing::spread_decimal(&cds)?;
        let mut earned = self
            .settlement
            .as_ref()
            .map(|s| s.earned.iter().copied().collect::<BTreeMap<_, _>>())
            .unwrap_or_default();
        let mut rows = Vec::new();
        for (due, accrual) in self.earned_terms(&cds, as_of)? {
            let principal = self.side.sign() * self.notional.amount();
            let full_coupon = principal * rate * accrual;
            let cash = match earned.remove(&due) {
                Some(amount) => self.buyer_cash(due, amount, CFKind::Fixed)?,
                None if self.index_factor < 1.0 => {
                    return Err(Error::Validation(
                        "Missing CDS index earned coupon after exposure change".into(),
                    ));
                }
                None => CashFlowParams::new(
                    due,
                    None,
                    Money::from_model_value(full_coupon, self.notional.currency())?,
                    CFKind::Fixed,
                    accrual,
                    Some(rate),
                )
                .build()?,
            };
            let included = if as_of < self.premium_leg.end {
                full_coupon * self.index_factor
            } else {
                0.0
            };
            rows.push((cash, included));
        }
        if !earned.is_empty() {
            return Err(Error::Validation(
                "CDS index coupon does not match an earned payment date".into(),
            ));
        }
        Ok(rows)
    }

    fn cash_pv(
        &self,
        curves: &MarketContext,
        as_of: Date,
        due: Date,
        amount: Money,
    ) -> Result<f64> {
        if due == as_of || amount.amount() == 0.0 {
            return Ok(amount.amount());
        }
        let df = curves
            .get_discount(&self.premium_leg.discount_curve_id)?
            .df_between_dates(as_of, due)?;
        Ok(amount.amount() * df)
    }

    fn earned_pv(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let mut total = NeumaierAccumulator::new();
        for (row, included) in self.earned_coupons(as_of)? {
            let adjustment = Money::from_model_value(
                row.get_amount().amount() - included,
                self.notional.currency(),
            )?;
            total.add(self.cash_pv(curves, as_of, row.get_date(), adjustment)?)?;
        }
        total.get_total()
    }

    pub(super) fn npv_raw(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        let mut total = NeumaierAccumulator::new();
        total.add(sum_f64(self, curves, as_of, |cds, disc, surv| {
            npv_full(cds, disc, surv, as_of)
        })?)?;
        if let Some(state) = &self.settlement {
            for row in state.event_rows(self)? {
                total.add(self.cash_pv(curves, as_of, row.get_date(), row.get_amount())?)?;
            }
        }
        if let Some((date, amount)) = self.upfront.filter(|(date, _)| {
            crate::cds::cash_is_eligible(*date, as_of, self.include_valuation_date_cashflows)
        }) {
            let upfront = self.cash_pv(curves, as_of, date, amount)?;
            total.add(match self.side {
                PayReceive::Pay => -upfront,
                PayReceive::Receive => upfront,
            })?;
        }
        total.add(self.earned_pv(curves, as_of)?)?;
        total.get_total()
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
            pv_protection_leg_raw(cds, disc, surv, as_of)
        })
    }

    /// Present value of the premium leg, aggregated by pricing mode.
    ///
    /// # Arguments
    ///
    /// - `curves`: Market context holding the premium-leg discount curve and the
    ///   index hazard curve (`SingleCurve`) or every live constituent's hazard
    ///   curve (`Constituents`).
    /// - `as_of`: Valuation close. An earned but unpaid coupon can remain
    ///   after protection ends.
    ///
    /// # Returns
    ///
    /// The premium-leg PV in the index notional currency, before side sign.
    ///
    /// # Errors
    ///
    /// Returns an error when the index fails validation or a curve is missing.
    pub fn pv_premium_leg(&self, curves: &MarketContext, as_of: Date) -> Result<Money> {
        let live = sum_f64(self, curves, as_of, |cds, disc, surv| {
            pv_premium_leg_raw(cds, disc, surv, as_of)
        })?;
        Money::from_model_value(
            live + self.side.sign() * self.earned_pv(curves, as_of)?,
            self.notional.currency(),
        )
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
    /// the selected running annuity is nonpositive or unavailable.
    pub fn par_spread(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        if !self.has_live_coverage(as_of)? {
            return Err(Error::Validation(
                "CDS Index par spread requires live coverage and positive notional".into(),
            ));
        }
        let mut numerator_protection_pv = NeumaierAccumulator::new();
        let mut denominator = NeumaierAccumulator::new();
        visit_positions(self, curves, as_of, |_, cds, disc, surv| {
            let (protection, annuity) = par_legs(cds, disc, surv, as_of)?;
            numerator_protection_pv.add(protection)?;
            denominator.add(annuity * cds.notional.amount())?;
            Ok(())
        })?;
        let denominator = denominator.get_total()?;
        if denominator <= 0.0 {
            return Err(Error::Validation(
                "CDS Index par spread denominator is nonpositive. \
                 This may indicate zero survival probability or expired protection."
                    .to_string(),
            ));
        }
        let bp = numerator_protection_pv.get_total()? / denominator * BASIS_POINTS_PER_UNIT;
        if !bp.is_finite() {
            return Err(Error::Validation("Non-finite CDS Index par spread".into()));
        }
        Ok(bp)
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

    pub(crate) fn scheduled_pv01(&self, curves: &MarketContext, as_of: Date) -> Result<f64> {
        sum_f64(self, curves, as_of, |cds, disc, surv| {
            scheduled_pv01(cds, disc, surv, as_of)
        })
    }

    /// Opening obligations shared by the prospective ladder and period cash.
    fn booked_flows(&self, as_of: Date) -> Result<Vec<finstack_quant_core::cashflow::CashFlow>> {
        let state = self.validate_at(as_of)?;
        let index = self;
        let mut flows = index
            .earned_coupons(as_of)?
            .into_iter()
            .map(|(row, _)| row)
            .collect::<Vec<_>>();
        flows.extend(state.event_rows(index)?);
        // The synthetic CDS carries no upfront, so the index upfront is added
        // and signed only here, with the same side convention as `npv`.
        if let Some((dt, amount)) = index.upfront.filter(|(dt, _)| {
            crate::cds::cash_is_eligible(*dt, as_of, index.include_valuation_date_cashflows)
        }) {
            flows.push(
                CashFlowParams::new(
                    dt,
                    None,
                    Money::new(amount.amount() * index.side.sign(), amount.currency())?,
                    CFKind::Fee,
                    0.0,
                    None,
                )
                .build()?,
            );
        }
        Ok(flows)
    }

    /// Hold the opening roster over the roll. Only contractual payments and
    /// confirmed events enter receipts. Daily expected losses and accrued
    /// premium on hypothetical defaults belong to the projected ladder.
    pub(super) fn booked_period_cash(
        &self,
        curves: &MarketContext,
        start: Date,
        end: Date,
        currency: finstack_quant_core::currency::Currency,
    ) -> Result<finstack_quant_valuations_core::metrics::PeriodCash> {
        use crate::cds::pricing::{coupon_accrual, coupon_periods, spread_decimal};
        use finstack_quant_valuations_core::metrics::PeriodCash;
        let booked = self.booked_flows(start)?;
        let in_period = |due| {
            crate::cds::cash_is_eligible(due, start, self.include_valuation_date_cashflows)
                && !crate::cds::cash_is_eligible(due, end, self.include_valuation_date_cashflows)
        };
        let mut cash = PeriodCash::zero(currency);
        for row in &booked {
            let due = row.get_date();
            if in_period(due) {
                let income = matches!(
                    row.get_kind(),
                    CFKind::Fixed | CFKind::AccruedOnDefault | CFKind::Fee
                );
                cash = cash.checked_add(PeriodCash::paid_on(
                    row.get_amount(),
                    income,
                    curves,
                    due,
                    currency,
                )?)?;
            }
        }
        if self.index_factor > 0.0 && start < self.premium_leg.end {
            let cds = self.to_synthetic_cds()?;
            let premium = self.side.sign() * cds.notional.amount() * spread_decimal(&cds)?;
            for period in coupon_periods(&cds)? {
                let due = period.payment_date;
                if !in_period(due)
                    || booked
                        .iter()
                        .any(|row| row.get_kind() == CFKind::Fixed && row.get_date() == due)
                {
                    continue;
                }
                if period.accrual_end > due {
                    return Err(Error::Validation(
                        "CDS index coupon pays before it is earned".into(),
                    ));
                }
                let amount = Money::from_model_value(
                    premium * coupon_accrual(&cds, &period)?,
                    cds.notional.currency(),
                )?;
                cash =
                    cash.checked_add(PeriodCash::paid_on(amount, true, curves, due, currency)?)?;
            }
        }
        Ok(cash)
    }

    /// Build an informational projected premium/default schedule for the index.
    ///
    /// Scheduled coupons, daily protection and accrued-on-default rows are
    /// undiscounted. Same-day settlement represents intraday default times,
    /// so date-only rediscounting can differ from the analytic leg PV.
    pub(crate) fn build_projected_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        let index = self;
        let mut flows = self.booked_flows(as_of)?;
        if index.index_factor > 0.0 && as_of < index.premium_leg.end {
            match index.pricing {
                IndexPricing::SingleCurve => {
                    let cds = index.to_synthetic_cds()?;
                    let surv = curves.get_hazard(&cds.protection_leg.credit_curve_id)?;
                    flows.extend(projected_flows(&cds, surv.as_ref(), as_of)?);
                }
                IndexPricing::Constituents => {
                    let mut cds = index.to_synthetic_cds()?;
                    for_each_constituent(index, |position| {
                        position.apply_to_cds(index, &mut cds)?;
                        let surv = curves.get_hazard(position.credit_curve_id)?;
                        flows.extend(projected_flows(&cds, surv.as_ref(), as_of)?);
                        Ok(())
                    })?;
                }
            }
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            CashFlowMeta::new(CashflowRepresentation::Projected),
        )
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
        // Rebuild a shared source once per side and apply the identical
        // shocked hazard to each live member bound to it.
        let mut groups = BTreeMap::<CurveId, Vec<CreditDefaultSwap>>::new();
        visit_positions(self, curves, as_of, |_, cds, _, surv| {
            require_hazard_replay(surv, "CDS index CS01")?;
            groups
                .entry(cds.protection_leg.credit_curve_id.clone())
                .or_default()
                .push(cds.clone());
            Ok(())
        })?;
        if groups.is_empty() {
            return Ok(0.0);
        }
        let market = Arc::new(curves.clone());
        let discount = curves.get_discount(&self.premium_leg.discount_curve_id)?;
        let mut total = NeumaierAccumulator::new();
        for (id, positions) in groups {
            total.add(compute_parallel_cs01_with_provider_raw(
                provider,
                curves.get_hazard(&id)?,
                Arc::clone(&market),
                Arc::clone(&market),
                &Cs01Request::generic(bump_bp, self.premium_leg.discount_curve_id.clone()),
                |bumped| {
                    let mut pv = NeumaierAccumulator::new();
                    for cds in &positions {
                        pv.add(npv_full(cds, discount.as_ref(), &bumped, as_of)?)?;
                    }
                    pv.get_total()
                },
            )?)?;
        }
        total.get_total()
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
    if !index.has_live_coverage(as_of)? {
        return Ok(());
    }
    // `to_synthetic_cds()` already applies `index_factor` to notional and
    // leaves the synthetic CDS without an upfront: the index applies its
    // own upfront once at the aggregate level in `npv`.
    let mut cds = index.to_synthetic_cds()?;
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
pub(super) fn sum_f64(
    index: &CdsIndex,
    curves: &MarketContext,
    as_of: Date,
    f: impl Fn(&CreditDefaultSwap, &DiscountCurve, &Arc<HazardCurve>) -> Result<f64>,
) -> Result<f64> {
    let mut total = NeumaierAccumulator::new();
    visit_positions(index, curves, as_of, |_, cds, disc, surv| {
        total.add(f(cds, disc, surv)?)?;
        Ok(())
    })?;
    total.get_total()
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
    if !index.has_live_coverage(as_of)? {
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
    f: impl Fn(&CreditDefaultSwap, &DiscountCurve, &Arc<HazardCurve>) -> Result<f64>,
) -> Result<Money> {
    Money::from_model_value(sum_f64(index, curves, as_of, f)?, index.notional.currency())
}

/// Validate the complete original roster before removing any settled or
/// zero-weight names. Shared curves are allowed, shared identities are not.
pub(super) fn checked_roster(
    index: &CdsIndex,
) -> Result<BTreeMap<&str, &super::CdsIndexConstituent>> {
    if index.constituents.is_empty() || index.constituents.len() > u16::MAX as usize {
        return Err(Error::Validation(
            "CDS Index requires 1..=65535 constituents".into(),
        ));
    }
    let mut roster = BTreeMap::new();
    for constituent in &index.constituents {
        constituent.validate()?;
        let id = constituent.credit.reference_entity.as_str();
        if id.trim().is_empty()
            || constituent
                .credit
                .credit_curve_id
                .as_str()
                .trim()
                .is_empty()
        {
            return Err(Error::Validation(
                "CDS Index needs a nonempty member and curve id".into(),
            ));
        }
        if roster.insert(id, constituent).is_some() {
            return Err(Error::Validation(format!(
                "CDS Index '{}' lists reference entity '{id}' more than once",
                index.id
            )));
        }
        if !(0.0..=1.0).contains(&constituent.weight) {
            return Err(Error::Validation(format!(
                "CDS Index member '{id}' has invalid weight {}",
                constituent.weight
            )));
        }
    }
    let total = neumaier_sum(roster.values().map(|c| c.weight))?;
    if (total - 1.0).abs() > f64::EPSILON {
        return Err(Error::Validation(format!(
            "CDS Index constituent weights sum to {total}, expected 1.0"
        )));
    }
    let live = neumaier_sum(roster.values().filter(|c| !c.defaulted).map(|c| c.weight))?;
    // The wire factor is a consistency assertion in constituent mode.
    // Never multiply a member's original weight by it.
    if !index.index_factor.is_finite()
        || (index.index_factor - live).abs() > INDEX_FACTOR_CONSISTENCY_TOL
        || (index.index_factor == 0.0) != (live == 0.0)
    {
        let mismatch = if index.index_factor > live {
            "exceeds"
        } else {
            "is below"
        };
        return Err(Error::Validation(format!(
            "CDS Index '{}' index_factor {} {mismatch} 1 - sum_defaulted_weights (live weight {live})",
            index.id, index.index_factor
        )));
    }
    Ok(roster)
}

fn for_each_constituent<'a>(
    index: &'a CdsIndex,
    mut visit: impl FnMut(ResolvedConstituent<'a>) -> Result<()>,
) -> Result<usize> {
    let mut count = 0;
    for (reference_entity, constituent) in checked_roster(index)? {
        if constituent.defaulted || constituent.weight == 0.0 {
            continue;
        }
        count += 1;
        visit(ResolvedConstituent {
            ordinal: count,
            reference_entity,
            credit_curve_id: &constituent.credit.credit_curve_id,
            recovery_rate: constituent.credit.recovery_rate,
            original_weight: constituent.weight,
        })?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations_core::instruments::Instrument;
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

    fn full_snapshot(as_of: Date) -> crate::cds_index::CdsIndexSettlement {
        crate::cds_index::CdsIndexSettlement {
            as_of,
            events: vec![],
            earned: vec![],
        }
    }

    fn full_index(as_of: Date) -> CdsIndex {
        CdsIndex {
            settlement: Some(full_snapshot(as_of)),
            ..CdsIndex::example().expect("example")
        }
    }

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
    fn both_index_modes_require_a_snapshot_for_the_requested_close() -> Result<()> {
        let as_of = date(2025, 5, 8);
        let market = sample_market(as_of);
        let named = CdsIndex::example()?.with_constituents(vec![CdsIndexConstituent::active(
            CreditParams::new("A", 0.4, "CDX.NA.IG.HAZARD"),
            1.0,
        )]);
        for mut index in [CdsIndex::example()?, named] {
            for (snapshot, message) in [
                (None, "requires dated settlement state"),
                (
                    Some(full_snapshot(date(2025, 5, 7))),
                    "must match valuation close",
                ),
                (
                    Some(full_snapshot(date(2025, 5, 9))),
                    "must match valuation close",
                ),
            ] {
                index.settlement = snapshot;
                assert!(
                    index
                        .value(&market, as_of)
                        .unwrap_err()
                        .to_string()
                        .contains(message)
                );
                assert!(
                    index
                        .build_projected_schedule(&market, as_of)
                        .unwrap_err()
                        .to_string()
                        .contains(message)
                );
                assert!(index.held_for_roll(as_of, date(2025, 5, 9)).is_err());
            }
            index.settlement = Some(full_snapshot(as_of));
            assert!((index.value_raw(&market, as_of)? - 245_130.547_090_872_25).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn spot_clean_legs_reconcile_to_par_and_settlement_cash() -> Result<()> {
        let as_of = date(2026, 12, 16);
        let settlement = date(2026, 12, 21);
        let market = sample_market(as_of);
        let mut index = CdsIndex::example()?.with_index_factor(0.8);
        index.settlement = Some(crate::cds_index::CdsIndexSettlement {
            as_of,
            events: vec![],
            earned: vec![],
        });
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
    fn confirmed_cash_survives_wipeout_and_requires_current_nonduplicate_entitlements() -> Result<()>
    {
        use crate::cds_index::{CdsIndexSettlement, IndexEvent, IndexEventCash};
        let as_of = date(2026, 6, 22);
        let mut index = CdsIndex::example()?.with_index_factor(0.0);
        index.include_valuation_date_cashflows = true;
        index.premium_leg.start = date(2026, 3, 20);
        index.premium_leg.end = date(2026, 6, 20);
        let market = MarketContext::new();
        assert!(index.npv_raw(&market, as_of).is_err());
        let event = IndexEvent {
            id: "closing-auction".into(),
            reference_entity: None,
            effective: date(2026, 6, 20),
            cash: IndexEventCash::Components {
                due: as_of,
                protection: Money::from((63_000_i64, Currency::USD)),
                accrued: Money::from((-250_i64, Currency::USD)),
            },
        };
        let mut state = CdsIndexSettlement {
            as_of,
            events: vec![event.clone()],
            earned: vec![],
        };
        index.settlement = Some(state.clone());
        assert!(index.npv_raw(&market, as_of).is_err());
        state
            .earned
            .push((as_of, Money::from((-5_000_i64, Currency::USD))));
        index.settlement = Some(state.clone());
        // Confirmed buyer ledger on Monday is +63000 protection, -250
        // premium on the exited slice and -5000 earned on other slices.
        assert_eq!(index.npv_raw(&market, as_of)?, 57_750.0);
        assert!(index.to_synthetic_cds().is_err());
        let cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &index,
            &market,
            as_of,
            date(2026, 6, 23),
            Currency::USD,
        )?;
        assert_eq!(cash.total.amount(), 57_750.0);
        assert_eq!(cash.income.amount(), -5_250.0);
        let paid = index.held_for_roll(as_of, date(2026, 6, 23))?;
        assert_eq!(paid.value_raw(&market, date(2026, 6, 23))?, 0.0);
        assert_eq!(
            index
                .build_projected_schedule(&market, as_of)?
                .get_flows()
                .len(),
            3
        );
        index.side = PayReceive::Receive;
        assert_eq!(index.npv_raw(&market, as_of)?, -57_750.0);
        assert!(index.npv_raw(&market, date(2026, 6, 23)).is_err());
        state.events.push(event);
        index.settlement = Some(state);
        assert!(index.npv_raw(&market, as_of).is_err());
        Ok(())
    }

    #[test]
    fn held_roll_earns_the_surviving_coupon_without_authorizing_a_later_close() -> Result<()> {
        let opening = date(2026, 6, 19);
        let close = date(2026, 6, 20);
        let due = date(2026, 6, 22);
        let market =
            MarketContext::new().insert(flat_discount_with_tenor("USD-OIS", close, 0.0, 5.0))?;
        // The final coupon covers 93 ACT/360 days at 60 bp on USD 8m
        // or USD 0. Saturday maturity leaves the coupon due on Monday.
        for (factor, expected) in [(0.8, -12_400.0), (0.0, 0.0)] {
            let mut index = full_index(opening).with_index_factor(factor);
            index.premium_leg.start = date(2026, 3, 20);
            index.premium_leg.end = close;
            let held = index
                .theta_observed_state(&market, opening, close, index.default_model())?
                .expect("held index");
            assert!((held.value_raw(&market, close)? - expected).abs() < 1e-8);
            let paid = held
                .theta_observed_state(&market, close, due, index.default_model())?
                .expect("paid index");
            assert_eq!(paid.value_raw(&market, due)?, 0.0);
            // The live close still needs its own explicit earned cash.
            assert!(index.value_raw(&market, close).is_err());
            index.settlement = Some(full_snapshot(close));
            assert!(
                index
                    .value_raw(&market, close)
                    .unwrap_err()
                    .to_string()
                    .contains("Missing CDS index earned coupon")
            );
            assert!(index.held_for_roll(close, due).is_err());
        }
        Ok(())
    }

    #[test]
    fn final_earned_cash_needs_no_hazard_and_same_day_needs_no_market() -> Result<()> {
        let close = date(2026, 6, 20);
        let due = date(2026, 6, 22);
        let mut index = full_index(close);
        index.premium_leg.start = date(2026, 3, 20);
        index.premium_leg.end = close;
        let discount =
            MarketContext::new().insert(flat_discount_with_tenor("USD-OIS", close, 0.0, 5.0))?;
        // 93 inclusive ACT/360 days at 60 bp on USD 10m. Saturday
        // maturity rolls to Monday, so protection and coupon end separately.
        assert!((index.npv_raw(&discount, close)? + 15_500.0).abs() < 1e-8);
        assert_eq!(
            index
                .build_projected_schedule(&discount, close)?
                .get_flows()
                .len(),
            1
        );
        let empty = MarketContext::new();
        index.settlement = Some(full_snapshot(due));
        assert_eq!(index.npv_raw(&empty, due)?, 0.0);
        use finstack_quant_valuations_core::metrics::collect_period_cash;
        index.settlement = Some(full_snapshot(close));
        let cash = collect_period_cash(&index, &empty, close, due, Currency::USD)?;
        assert!((cash.total.amount() + 15_500.0).abs() < 1e-8);
        assert!((cash.income.amount() + 15_500.0).abs() < 1e-8);
        index.settlement = Some(full_snapshot(date(2026, 6, 19)));
        let cash = collect_period_cash(&index, &empty, date(2026, 6, 19), due, Currency::USD)?;
        assert!((cash.total.amount() + 15_500.0).abs() < 1e-8);
        let cash = collect_period_cash(&index, &empty, date(2026, 6, 19), close, Currency::USD)?;
        assert_eq!(cash.total.amount(), 0.0);
        index.settlement = Some(full_snapshot(due));
        index.include_valuation_date_cashflows = true;
        assert!((index.npv_raw(&empty, due)? + 15_500.0).abs() < 1e-8);
        index.settlement = Some(full_snapshot(close));
        let cash = collect_period_cash(&index, &empty, close, due, Currency::USD)?;
        assert_eq!(cash.total.amount(), 0.0);
        index.settlement = Some(full_snapshot(due));
        assert!(index.par_spread(&empty, due).is_err());
        Ok(())
    }

    #[test]
    fn spot_index_keeps_earned_coupon_until_payment() -> Result<()> {
        let close = date(2026, 12, 20);
        let payment = date(2026, 12, 21);
        let market = sample_market(close);
        let mut index = full_index(close);
        index.premium_leg.start = date(2026, 9, 21);

        // Replace the earned coupon with its contractual payment on a new trade.
        let flows = index
            .to_synthetic_cds()?
            .get_settlements(&market, close, close, true)?;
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
            index.settlement = Some(full_snapshot(as_of));
            new_trade.settlement = Some(full_snapshot(as_of));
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
    fn explicit_hazard_currency_must_match_the_index() -> Result<()> {
        let as_of = date(2025, 5, 8);
        let index = full_index(as_of);
        let wrong = HazardCurve::builder("CDX.NA.IG.HAZARD")
            .base_date(as_of)
            .currency(Currency::EUR)
            .recovery_rate(0.40)
            .knots([(5.0, 0.02)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()?;
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))?
            .insert(wrong)?;
        assert!(index.npv_raw(&market, as_of).is_err());
        assert!(index.build_projected_schedule(&market, as_of).is_err());
        Ok(())
    }

    #[test]
    fn clean_conventions_use_the_same_index_schedule_and_check_recovery() -> Result<()> {
        use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;

        let trade = date(2025, 5, 8);
        let market = sample_market(trade);
        let mut index = full_index(trade);
        let clean = 245_130.547_090_872_25;
        let actual = index.npv(&market, trade)?.amount();
        assert!((actual - clean).abs() < 1e-6, "{actual}");
        index.valuation_convention = CdsValuationConvention::BloombergCdswCleanFullPremium;
        assert!((index.npv(&market, trade)?.amount() - clean).abs() < 1e-6);

        // CREDIT-12 requires equality of represented recoveries, including
        // mismatches that were previously below the tolerance.
        index.protection_leg.recovery_rate = 0.400_000_000_000_000_24;
        assert!(index.npv(&market, trade).is_err());
        index.protection_leg.recovery_rate = 0.35;
        assert!(index.npv(&market, trade).is_err());
        Ok(())
    }

    #[test]
    fn positive_default_delay_preserves_the_synthetic_cds_contract() -> Result<()> {
        let as_of = date(2026, 12, 16);
        let market = sample_market(as_of);
        let mut index = full_index(as_of);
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
    fn constituent_positions_keep_original_notional_after_defaults() {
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
            resolved.push((cds.protection_leg.credit_curve_id.clone(), cds.notional));
            Ok(())
        })
        .expect("constituents should resolve");

        assert_eq!(count, 1);
        assert_eq!(resolved[0].0.as_str(), "LIVE-HAZARD");
        assert_eq!(resolved[0].1, Money::from((6_000_000_i64, Currency::USD)));
    }

    #[test]
    fn upfront_respects_pay_receive_sign() {
        let as_of = date(2024, 1, 1);
        let market = sample_market(as_of);
        let upfront = Money::from((125_000_i64, Currency::USD));

        // Paid on the valuation date, so the discount factor is exactly 1.
        let mut pay = full_index(as_of);
        pay.include_valuation_date_cashflows = true;
        pay.upfront = Some((as_of, upfront));
        let pay_base = full_index(as_of).npv(&market, as_of).expect("base pay npv");
        let pay_with_upfront = pay.npv(&market, as_of).expect("pay npv with upfront");

        let mut receive = full_index(as_of);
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
        let schedule = full_index(as_of)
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
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::AccruedOnDefault)
        );
        // CREDIT-14 daily cash, independently integrated with 60-digit
        // Decimal exponentials. Flat 2% ACT/365F from Jan 1, covered
        // after Mar 20 close, quarterly 60 bp ACT/360 on USD 10m.
        // Annual totals include scheduled, protection and default accrual.
        let expected = [
            (2024, 47_597.696_636_204_85),
            (2025, 57_063.137_631_194_375),
            (2026, 56_410.435_702_798_99),
            (2027, 55_290.326_205_339_99),
            (2028, 54_188.231_314_578_66),
            (2029, 49_612.957_689_587_12),
        ];
        let ladder = schedule.calendar_year_ladder().expect("ladder");
        assert_eq!(ladder.len(), expected.len());
        for (row, (year, amount)) in ladder.iter().zip(expected) {
            assert_eq!(row.get_year(), year);
            assert_eq!(row.get_principal_cash().amount(), 0.0);
            assert!(
                (row.get_other_cash().amount() - amount).abs() < 1e-6,
                "{row:?}"
            );
        }
    }

    #[test]
    fn npv_and_discounted_projected_schedule_match_their_respective_references() {
        let as_of = date(2024, 1, 1);
        let market = sample_market(as_of);
        let index = full_index(as_of);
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

        // The same independent daily expected cash as the ladder above,
        // discounted to Jan 1 at 3% ACT/365F on its settlement day label.
        // Analytic NPV uses intraday discounting and the CDS knot grid.
        assert!(
            (npv.amount() - 293_763.978_758_010_8).abs() < 1e-6,
            "{npv:?}"
        );
        assert!(
            (discounted_total.amount() - 293_739.765_968_762).abs() < 1e-6,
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
        check_index_legs(&full_index(as_of), &sample_market(as_of), as_of);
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

        let mut index = full_index(as_of);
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
    fn rejects_unexplained_factor_reduction_in_named_mode() {
        let mut index = CdsIndex::example().expect("example");
        index.pricing = IndexPricing::Constituents;
        index.index_factor = 0.8;
        index.constituents = vec![CdsIndexConstituent {
            credit: CreditParams::new("A", 0.40, "HZ-A"),
            weight: 1.0,
            defaulted: false,
        }];
        for_each_constituent(&index, |_| Ok(()))
            .expect_err("live original weights already account for the complete pool");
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

    #[test]
    fn settlement_delay_requires_explicit_calendar_when_positive() {
        use finstack_quant_core::dates::DateExt;
        let weekends_only = finstack_quant_core::dates::calendar_by_id_strict("weekends_only")
            .expect("weekends_only calendar");
        // Cover every weekday/weekend default date across a fortnight so the
        // weekend-crossing cases are exercised.
        let start = date(2025, 1, 1); // Wednesday
        for offset in 0..14 {
            let default_date = start + time::Duration::days(offset);
            for delay in [1_u16, 2, 3, 5] {
                let err = settlement_date(default_date, delay, None)
                    .expect_err("positive delay without calendar must fail");
                assert!(err.to_string().contains("calendar"), "{err}");

                let settle = settlement_date(default_date, delay, Some(weekends_only))
                    .expect("valid settlement date");
                assert!(
                    !settle.is_weekend(),
                    "settlement (default {default_date:?}, T+{delay}) must be a \
                     weekday, got {settle:?}"
                );
                assert!(
                    settle > default_date,
                    "T+{delay} settlement must follow the default date"
                );
            }
        }
        // T+0 is a pass-through (same date, no business-day roll).
        let d = date(2025, 1, 4); // Saturday
        assert_eq!(
            settlement_date(d, 0, None).expect("valid settlement date"),
            d,
            "T+0 settlement is a pass-through of the default date"
        );
    }

    #[test]
    fn project_cds_flows_preserves_hazard_day_count_context() -> Result<()> {
        let base_date = date(2025, 1, 2);
        let as_of = date(2025, 2, 3);
        let hazard = HazardCurve::builder("CDX.NA.IG.BUS252")
            .base_date(base_date)
            .currency(Currency::USD)
            .recovery_rate(0.40)
            .knots([(5.0, 0.02)])
            .day_count(finstack_quant_core::dates::DayCount::Bus252)
            .calendar_id("nyse")
            .build()?;
        let synthetic = CdsIndex::example()?.to_synthetic_cds()?;
        let flows = projected_flows(&synthetic, &hazard, as_of)?;
        assert!(
            !flows.is_empty(),
            "projected flows should succeed using the hazard curve's Bus/252 calendar context"
        );
        Ok(())
    }
}
