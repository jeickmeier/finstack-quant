//! Agency TBA pricing, SIFMA Chapter 8 delivery eligibility, bilateral
//! invoice rounding, and physical exchange reporting (Rec 15).

use super::{
    AgencyTba, DeliveredPoolLeg, PhysicalExchangeSide, PhysicalExchangeStatus, TbaDeliveryLot,
    TbaDeliveryState, TbaPhysicalExchange,
};
use crate::mbs_passthrough::pricer::{
    price_mbs_raw, quote_basis_pool, settlement_accrued_interest,
};
use crate::mbs_passthrough::{AgencyMbsPassthrough, AgencyProgram, PaymentDayRule, PoolType};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

/// SIFMA Chapter 8 permitted per-lot current-face variance (`±0.01%` = `1e-4`).
const SIFMA_LOT_VARIANCE_LIMIT: f64 = 1e-4;

/// SIFMA Chapter 8 maximum number of pools deliverable per million-dollar lot.
const SIFMA_MAX_POOLS_PER_LOT: usize = 3;

/// Whether a pool is good delivery into a TBA on `tba_agency` (Rec 15 §2).
///
/// Issuer alone is insufficient for UMBS cross-delivery: both FNMA and FHLMC
/// pools require explicit `umbs_eligible == true` evidence (legacy Freddie Mac
/// Gold PCs with 15th-day remittance are not UMBS-eligible). GNMA I and GNMA II
/// remain strictly separate TBA programs.
pub(crate) fn delivers_into(
    pool_agency: AgencyProgram,
    umbs_eligible: bool,
    tba_agency: AgencyProgram,
) -> bool {
    match tba_agency {
        AgencyProgram::Fnma | AgencyProgram::Fhlmc => {
            umbs_eligible && matches!(pool_agency, AgencyProgram::Fnma | AgencyProgram::Fhlmc)
        }
        AgencyProgram::GnmaI => pool_agency == AgencyProgram::GnmaI,
        AgencyProgram::GnmaII => pool_agency == AgencyProgram::GnmaII,
    }
}

/// Whether a single representative pool satisfies the UMBS 25th-day M+1
/// remittance profile (distinguishing UMBS from legacy 15th-day FHLMC Gold PCs).
fn is_umbs_remittance_profile(pool: &AgencyMbsPassthrough) -> bool {
    matches!(pool.agency, AgencyProgram::Fnma | AgencyProgram::Fhlmc)
        && pool.payment_rule.month_offset == 1
        && pool.payment_rule.payment_day == PaymentDayRule::ExactDay(25)
}

/// Validate a complete SIFMA Chapter 8 multi-lot delivery allocation (Rec 15 §2).
///
/// Enforces per-lot independently:
/// - `lots` non-empty and `sum(lot.target_current_face) == tba.notional`
/// - `1..=3` pools per lot
/// - Per-lot `±0.01%` current-face variance on each lot individually
/// - Matching currency, coupon, original term, UMBS/program eligibility,
///   factor reconciliation, optional exact original-face stipulation, and
///   `issue_date <= settlement`.
pub(crate) fn validate_delivery_allocation(tba: &AgencyTba, lots: &[TbaDeliveryLot]) -> Result<()> {
    if lots.is_empty() {
        return Err(Error::Validation(format!(
            "AgencyTba '{}' delivery_allocation must contain at least one lot",
            tba.id
        )));
    }
    let settlement = tba.effective_settlement_date()?;
    let ccy = tba.notional.currency();
    let mut total_target = 0.0;

    for (lot_idx, lot) in lots.iter().enumerate() {
        if lot.target_current_face.currency() != ccy {
            return Err(Error::Validation(format!(
                "AgencyTba '{}' lot {lot_idx} target_current_face currency must match {ccy}",
                tba.id
            )));
        }
        let target = lot.target_current_face.amount();
        if !target.is_finite() || target <= 0.0 {
            return Err(Error::Validation(format!(
                "AgencyTba '{}' lot {lot_idx} target_current_face must be finite and positive, got {target}",
                tba.id
            )));
        }
        total_target += target;

        if lot.pools.is_empty() || lot.pools.len() > SIFMA_MAX_POOLS_PER_LOT {
            return Err(Error::Validation(format!(
                "AgencyTba '{}' lot {lot_idx} must contain 1..={SIFMA_MAX_POOLS_PER_LOT} allocated pools per SIFMA Ch. 8, got {}",
                tba.id,
                lot.pools.len()
            )));
        }

        let mut lot_delivered = 0.0;
        for (piece_idx, piece) in lot.pools.iter().enumerate() {
            piece.pool.validate()?;
            if piece.pool.current_face.currency() != ccy
                || piece.delivered_current_face.currency() != ccy
                || piece.delivered_original_face.currency() != ccy
            {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} currency must match {ccy}",
                    tba.id
                )));
            }
            if (piece.pool.coupon - tba.coupon).abs() > 1e-12 {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} coupon {} does not match TBA coupon {}",
                    tba.id, piece.pool.coupon, tba.coupon
                )));
            }
            if piece.original_term != tba.term {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} original_term {:?} does not match TBA term {:?}",
                    tba.id, piece.original_term, tba.term
                )));
            }
            if !delivers_into(piece.pool.agency, piece.umbs_eligible, tba.agency) {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} (agency {:?}, umbs_eligible={}) \
                     is not SIFMA Ch. 8 good delivery into {:?} TBA",
                    tba.id, piece.pool.agency, piece.umbs_eligible, tba.agency
                )));
            }
            if matches!(tba.agency, AgencyProgram::Fnma | AgencyProgram::Fhlmc)
                && !is_umbs_remittance_profile(&piece.pool)
            {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} does not have a UMBS 25th-day M+1 remittance profile",
                    tba.id
                )));
            }
            if piece.pool.issue_date > settlement {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} issue_date ({}) follows settlement ({settlement})",
                    tba.id, piece.pool.issue_date
                )));
            }
            let curr = piece.delivered_current_face.amount();
            let orig = piece.delivered_original_face.amount();
            if !curr.is_finite()
                || curr <= 0.0
                || !orig.is_finite()
                || orig <= 0.0
                || !piece.factor.is_finite()
                || piece.factor <= 0.0
                || piece.factor > 1.0
            {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} requires positive faces and factor in (0, 1]",
                    tba.id
                )));
            }
            let calc_curr = orig * piece.factor;
            if (calc_curr - curr).abs() > 0.01 {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} delivered_original_face * factor ({calc_curr}) \
                     disagrees with delivered_current_face ({curr})",
                    tba.id
                )));
            }
            if let Some(stip_orig) = piece.stipulated_original_face
                && stip_orig != piece.delivered_original_face
            {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' lot {lot_idx} piece {piece_idx} delivered_original_face ({}) \
                     violates exact stipulated_original_face ({stip_orig})",
                    tba.id, piece.delivered_original_face
                )));
            }
            lot_delivered += curr;
        }

        // SIFMA Ch. 8 ±0.01% per-lot current-face variance limit.
        let max_var = SIFMA_LOT_VARIANCE_LIMIT * target + 1e-9;
        let actual_var = (lot_delivered - target).abs();
        if actual_var > max_var {
            return Err(Error::Validation(format!(
                "AgencyTba '{}' lot {lot_idx} delivered current face ({lot_delivered}) violates \
                 SIFMA Ch. 8 ±0.01% per-lot variance against target ({target}): diff {actual_var} > {max_var}",
                tba.id
            )));
        }
    }

    let target_tol = 1e-6 * tba.notional.amount().max(1.0);
    if (total_target - tba.notional.amount()).abs() > target_tol {
        return Err(Error::Validation(format!(
            "AgencyTba '{}' sum of lot targets ({total_target}) does not match trade notional ({})",
            tba.id,
            tba.notional.amount()
        )));
    }
    Ok(())
}

/// Build an assumed [`AgencyMbsPassthrough`] from the TBA's expressly authored
/// [`GenericPoolAssumptions`](super::GenericPoolAssumptions) (no embedded defaults).
pub(crate) fn create_assumed_pool(tba: &AgencyTba) -> Result<AgencyMbsPassthrough> {
    let assumptions = tba.generic_assumptions.as_ref().ok_or_else(|| {
        Error::Validation(format!(
            "AgencyTba '{}' has no generic_assumptions; supply explicit generic_assumptions or assumed_pool",
            tba.id
        ))
    })?;
    assumptions.validate()?;
    let settlement_date = tba.effective_settlement_date()?;
    if assumptions.issue_date > settlement_date {
        return Err(Error::Validation(format!(
            "AgencyTba '{}' generic_assumptions.issue_date ({}) cannot follow settlement ({settlement_date})",
            tba.id, assumptions.issue_date
        )));
    }
    let settle_month_start = settlement_date
        .replace_day(1)
        .map_err(|err| Error::Validation(err.to_string()))?;
    let last_paid = if assumptions.issue_date < settle_month_start {
        Some(settle_month_start - time::Duration::days(1))
    } else {
        None
    };

    AgencyMbsPassthrough::builder()
        .id(InstrumentId::new(format!("{}-ASSUMED", tba.id.as_str())))
        .pool_id(format!("{}-POOL", tba.id.as_str()).into())
        .agency(tba.agency)
        .pool_type(PoolType::Generic)
        .original_face(Money::from_model_value(
            tba.notional.amount() / assumptions.pool_factor,
            tba.notional.currency(),
        )?)
        .current_face(tba.notional)
        .wac(assumptions.wac)
        .coupon(tba.coupon)
        .servicing_fee_bp_opt(assumptions.servicing_fee_bp)
        .guarantee_fee_bp_opt(assumptions.guarantee_fee_bp)
        .wam_months(assumptions.wam_months)
        .issue_date(assumptions.issue_date)
        .issue_loan_age_months(assumptions.issue_loan_age_months)
        .last_paid_accrual_end_opt(last_paid)
        .maturity(assumptions.maturity)
        .payment_rule(assumptions.payment_rule.clone())
        .prepayment_spec(assumptions.prepayment_spec.clone())
        .prepayment_response_opt(assumptions.prepayment_response.clone())
        .discount_curve_id(tba.discount_curve_id.clone())
        .day_count(DayCount::Thirty360)
        .build()
}

/// Resolve the single assumed pool (for `assumed_pool` or `generic_assumptions`
/// TBAs), scaled proportionally to `target_face` on the buyer's settlement basis.
pub(crate) fn resolve_assumed_pool_for_face(
    tba: &AgencyTba,
    settlement: Date,
    target_face: Money,
) -> Result<AgencyMbsPassthrough> {
    if let Some(ref pool) = tba.assumed_pool {
        pool.validate()?;
        if tba
            .pool_factor
            .is_some_and(|factor| (factor - pool.factor()).abs() > 1e-12)
        {
            return Err(Error::Validation(
                "TBA pool_factor must agree with the explicitly supplied pool".into(),
            ));
        }
        if (pool.coupon - tba.coupon).abs() > 1e-12 {
            return Err(Error::Validation(format!(
                "TBA delivered pool pass-through coupon {} must equal the TBA coupon {}",
                pool.coupon, tba.coupon
            )));
        }
        let umbs_ok = is_umbs_remittance_profile(pool);
        if !delivers_into(pool.agency, umbs_ok, tba.agency) {
            return Err(Error::Validation(format!(
                "TBA delivered pool agency {:?} (umbs_profile={umbs_ok}) is not good delivery into a {:?} TBA",
                pool.agency, tba.agency
            )));
        }
        if pool.issue_date > settlement {
            return Err(Error::Validation(
                "TBA delivered pool must be issued on or before settlement".into(),
            ));
        }
        let mut resolved = quote_basis_pool(pool, settlement)?;
        let scale = target_face.amount() / resolved.current_face.amount();
        if !scale.is_finite()
            || scale <= 0.0
            || resolved.current_face.currency() != target_face.currency()
        {
            return Err(Error::Validation(
                "TBA assumed pool must have positive current face in the trade currency".into(),
            ));
        }
        resolved.original_face = Money::from_model_value(
            resolved.original_face.amount() * scale,
            target_face.currency(),
        )?;
        resolved.current_face = target_face;
        Ok(resolved)
    } else {
        let mut pool = create_assumed_pool(tba)?;
        if target_face != pool.current_face {
            let scale = target_face.amount() / pool.current_face.amount();
            pool.original_face = Money::from_model_value(
                pool.original_face.amount() * scale,
                target_face.currency(),
            )?;
            pool.current_face = target_face;
        }
        quote_basis_pool(&pool, settlement)
    }
}

/// Resolve the assumed pool at the trade's full notional and effective settlement.
pub(crate) fn resolve_assumed_pool(tba: &AgencyTba) -> Result<AgencyMbsPassthrough> {
    let settlement = tba.effective_settlement_date()?;
    resolve_assumed_pool_for_face(tba, settlement, tba.notional)
}

/// Round a positive/signed bilateral invoice amount half-up to 2 decimal places
/// (cents) per Rec 15 §3.
fn round_invoice_half_up(amount: f64) -> Result<f64> {
    let dec = Decimal::from_f64_retain(amount).ok_or_else(|| {
        Error::Validation(format!(
            "TBA invoice amount ({amount}) cannot be represented as Decimal"
        ))
    })?;
    let rounded = dec.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    rounded
        .to_f64()
        .ok_or_else(|| Error::Validation("rounded TBA invoice cannot be represented as f64".into()))
}

/// Resolve deliverable pool legs, aggregate clean/accrued/dirty invoice, and
/// original-origin collateral PV `J(V)` for pricing and physical exchange.
fn resolve_delivery_pools_and_invoice(
    tba: &AgencyTba,
    settlement: Date,
    open_face: Money,
) -> Result<(Vec<AgencyMbsPassthrough>, f64, f64, f64)> {
    if let Some(lots) = &tba.delivery_allocation {
        validate_delivery_allocation(tba, lots)?;
        let scale = open_face.amount() / tba.notional.amount();
        let mut pools = Vec::new();
        let mut clean_total = 0.0;
        let mut accrued_total = 0.0;

        for lot in lots {
            for piece in &lot.pools {
                let piece_curr = piece.delivered_current_face.amount() * scale;
                let piece_orig = piece.delivered_original_face.amount() * scale;
                let mut buyer_pool = quote_basis_pool(&piece.pool, settlement)?;
                buyer_pool.current_face =
                    Money::from_model_value(piece_curr, tba.notional.currency())?;
                buyer_pool.original_face =
                    Money::from_model_value(piece_orig, tba.notional.currency())?;
                clean_total += piece_curr * tba.trade_price / 100.0;
                accrued_total += settlement_accrued_interest(&buyer_pool, settlement)?;
                pools.push(buyer_pool);
            }
        }
        let dirty_rounded = round_invoice_half_up(clean_total + accrued_total)?;
        Ok((pools, clean_total, accrued_total, dirty_rounded))
    } else {
        let pool = resolve_assumed_pool_for_face(tba, settlement, open_face)?;
        let clean = pool.current_face.amount() * tba.trade_price / 100.0;
        let accrued = settlement_accrued_interest(&pool, settlement)?;
        let dirty_exact = clean + accrued;
        Ok((vec![pool], clean, accrued, dirty_exact))
    }
}

/// Build the typed physical exchange contract for an agency TBA (Rec 15 §7).
pub(crate) fn build_physical_exchange(
    tba: &AgencyTba,
    side: PhysicalExchangeSide,
) -> Result<TbaPhysicalExchange> {
    tba.validate()?;
    let ccy = tba.notional.currency();
    let cash_sign = match side {
        PhysicalExchangeSide::Buy => -1.0,
        PhysicalExchangeSide::Sell => 1.0,
    };
    let sec_sign = -cash_sign;

    match &tba.delivery_state {
        TbaDeliveryState::CompletedDvp {
            completion_date,
            confirmed_invoice_cash,
            delivered_current_face,
            delivered_original_face,
        } => {
            let accrued_days = u32::from(completion_date.day() - 1);
            let accrued =
                delivered_current_face.amount() * tba.coupon * f64::from(accrued_days) / 360.0;
            let clean = confirmed_invoice_cash.amount() - accrued;
            let settle_month = completion_date
                .replace_day(1)
                .map_err(|e| Error::Validation(e.to_string()))?;
            let factor = delivered_current_face.amount() / delivered_original_face.amount();
            let leg = DeliveredPoolLeg {
                pool_id: format!("{}-DELIVERED", tba.id.as_str()).into(),
                agency: tba.agency,
                signed_original_face: Money::from_model_value(
                    sec_sign * delivered_original_face.amount(),
                    ccy,
                )?,
                signed_current_face: Money::from_model_value(
                    sec_sign * delivered_current_face.amount(),
                    ccy,
                )?,
                factor,
                factor_vintage: None,
                accrued_days,
                transferred_accrual_start: settle_month,
            };
            Ok(TbaPhysicalExchange {
                leg_id: tba.id.clone(),
                side,
                settlement_date: *completion_date,
                status: PhysicalExchangeStatus::Confirmed,
                agreed_current_face: tba.notional,
                delivered_current_face: *delivered_current_face,
                delivered_original_face: *delivered_original_face,
                clean_invoice_amount: Money::from_model_value(clean, ccy)?,
                accrued_interest: Money::from_model_value(accrued, ccy)?,
                signed_invoice_cash: Money::from_model_value(
                    cash_sign * confirmed_invoice_cash.amount(),
                    ccy,
                )?,
                security_legs: vec![leg],
            })
        }
        TbaDeliveryState::Open => build_open_or_pending_exchange(
            tba,
            side,
            cash_sign,
            sec_sign,
            tba.effective_settlement_date()?,
            tba.notional,
            PhysicalExchangeStatus::Projected,
        ),
        TbaDeliveryState::Failed {
            original_settlement_date,
            open_current_face,
            rescheduled_settlement_date,
            ..
        } => build_open_or_pending_exchange(
            tba,
            side,
            cash_sign,
            sec_sign,
            rescheduled_settlement_date.unwrap_or(*original_settlement_date),
            *open_current_face,
            PhysicalExchangeStatus::Failed,
        ),
        TbaDeliveryState::PartialDelivery {
            partial_settlement_date,
            open_current_face,
            remaining_settlement_date,
            ..
        } => build_open_or_pending_exchange(
            tba,
            side,
            cash_sign,
            sec_sign,
            remaining_settlement_date.unwrap_or(*partial_settlement_date),
            *open_current_face,
            PhysicalExchangeStatus::Partial,
        ),
    }
}

fn build_open_or_pending_exchange(
    tba: &AgencyTba,
    side: PhysicalExchangeSide,
    cash_sign: f64,
    sec_sign: f64,
    settlement: Date,
    open_face: Money,
    status: PhysicalExchangeStatus,
) -> Result<TbaPhysicalExchange> {
    let ccy = tba.notional.currency();
    let (pools, clean_total, accrued_total, dirty_amount) =
        resolve_delivery_pools_and_invoice(tba, settlement, open_face)?;
    let dirty_rounded = round_invoice_half_up(dirty_amount)?;
    let accrued_days = u32::from(settlement.day() - 1);
    let settle_month = settlement
        .replace_day(1)
        .map_err(|e| Error::Validation(e.to_string()))?;

    let mut total_curr = 0.0;
    let mut total_orig = 0.0;
    let mut security_legs = Vec::with_capacity(pools.len());
    for pool in &pools {
        let curr = pool.current_face.amount();
        let orig = pool.original_face.amount();
        total_curr += curr;
        total_orig += orig;
        security_legs.push(DeliveredPoolLeg {
            pool_id: pool.pool_id.clone(),
            agency: pool.agency,
            signed_original_face: Money::from_model_value(sec_sign * orig, ccy)?,
            signed_current_face: Money::from_model_value(sec_sign * curr, ccy)?,
            factor: pool.factor(),
            factor_vintage: pool.factor_vintage.clone(),
            accrued_days,
            transferred_accrual_start: settle_month,
        });
    }

    Ok(TbaPhysicalExchange {
        leg_id: tba.id.clone(),
        side,
        settlement_date: settlement,
        status,
        agreed_current_face: tba.notional,
        delivered_current_face: Money::from_model_value(total_curr, ccy)?,
        delivered_original_face: Money::from_model_value(total_orig, ccy)?,
        clean_invoice_amount: Money::from_model_value(clean_total, ccy)?,
        accrued_interest: Money::from_model_value(accrued_total, ccy)?,
        signed_invoice_cash: Money::from_model_value(cash_sign * dirty_rounded, ccy)?,
        security_legs,
    })
}

/// Price a TBA forward from valuation origin `V`: `J(V) - D(V, S) * K_S` (Rec 15 §4).
pub(crate) fn price_tba(tba: &AgencyTba, market: &MarketContext, as_of: Date) -> Result<Money> {
    let value = price_tba_raw(tba, market, as_of)?;
    Money::from_model_value(value, tba.notional.currency())
}

pub(crate) fn price_tba_raw(tba: &AgencyTba, market: &MarketContext, as_of: Date) -> Result<f64> {
    tba.validate()?;

    let (settlement_date, open_face, extra_comp) = match &tba.delivery_state {
        TbaDeliveryState::CompletedDvp { .. } => return Ok(0.0),
        TbaDeliveryState::Open => {
            let settle = tba.effective_settlement_date()?;
            if as_of > settle {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}': valuation date ({as_of}) is after settlement date ({settle}); \
                     supply CompletedDvp, Failed, or PartialDelivery state",
                    tba.id
                )));
            }
            (settle, tba.notional, 0.0)
        }
        TbaDeliveryState::Failed {
            open_current_face,
            rescheduled_settlement_date,
            fail_compensation,
            ..
        } => {
            let settle = rescheduled_settlement_date.ok_or_else(|| {
                Error::Validation(format!(
                    "AgencyTba '{}': Failed delivery without rescheduled_settlement_date has no qualified valuation route",
                    tba.id
                ))
            })?;
            if as_of > settle {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}': valuation date ({as_of}) follows rescheduled settlement ({settle})",
                    tba.id
                )));
            }
            (
                settle,
                *open_current_face,
                fail_compensation.map_or(0.0, |m| m.amount()),
            )
        }
        TbaDeliveryState::PartialDelivery {
            open_current_face,
            remaining_settlement_date,
            compensation,
            ..
        } => {
            let settle = remaining_settlement_date.ok_or_else(|| {
                Error::Validation(format!(
                    "AgencyTba '{}': PartialDelivery without remaining_settlement_date has no qualified valuation route",
                    tba.id
                ))
            })?;
            if as_of > settle {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}': valuation date ({as_of}) follows remaining_settlement_date ({settle})",
                    tba.id
                )));
            }
            (
                settle,
                *open_current_face,
                compensation.map_or(0.0, |m| m.amount()),
            )
        }
    };

    let (pools, _clean, _accrued, dirty_invoice) =
        resolve_delivery_pools_and_invoice(tba, settlement_date, open_face)?;

    let mut pool_pv = 0.0;
    for pool in &pools {
        pool_pv += price_mbs_raw(pool, market, as_of)?;
    }

    let discount_curve = market.get_discount(&tba.discount_curve_id)?;
    let df_to_settle = if as_of == settlement_date {
        1.0
    } else {
        discount_curve.df_between_dates(as_of, settlement_date)?
    };
    Ok(pool_pv - dirty_invoice * df_to_settle + extra_comp * df_to_settle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mbs_passthrough::{MbsPaymentRule, PrepaymentResponseSpec};
    use crate::tba::{TbaAllocatedPool, TbaTerm};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::SifmaSettlementClass;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.99),
                (1.0, 0.96),
                (5.0, 0.80),
                (40.0, 0.20),
            ])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    fn make_pool(
        id: &str,
        agency: AgencyProgram,
        coupon: f64,
        rule: MbsPaymentRule,
        orig: f64,
        curr: f64,
    ) -> AgencyMbsPassthrough {
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new(id))
            .pool_id(id.into())
            .agency(agency)
            .pool_type(PoolType::Specified)
            .original_face(Money::from_model_value(orig, Currency::USD).expect("orig"))
            .current_face(Money::from_model_value(curr, Currency::USD).expect("curr"))
            .wac(coupon + 0.005)
            .coupon(coupon)
            .wam_months(360)
            .issue_date(date!(2026 - 03 - 01))
            .issue_loan_age_months(0)
            .maturity(date!(2056 - 03 - 01))
            .payment_rule(rule)
            .prepayment_spec(PrepaymentModelSpec::constant_cpr(0.0).expect("cpr"))
            .prepayment_response(PrepaymentResponseSpec::frozen())
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("pool")
    }

    /// Rec 15 independent arithmetic check:
    /// Agreed current face 1,000,000, allocated original face 1,250,000 at
    /// factor 0.80004000 -> 1,000,050 delivered current face (within ±0.01%).
    /// Clean 101.25, coupon 5.5%, 10/360 accrued -> half-up invoice 1,014,078.48.
    #[test]
    fn sifma_ch8_allocation_invoice_matches_rec15_arithmetic() {
        let rule = MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule");
        let pool = make_pool(
            "FN-5.5",
            AgencyProgram::Fnma,
            0.055,
            rule,
            1_250_000.0,
            1_000_050.0,
        );
        let lot = TbaDeliveryLot {
            target_current_face: Money::from((1_000_000_i64, Currency::USD)),
            pools: vec![TbaAllocatedPool {
                pool,
                original_term: TbaTerm::ThirtyYear,
                umbs_eligible: true,
                delivered_current_face: Money::from((1_000_050_i64, Currency::USD)),
                delivered_original_face: Money::from((1_250_000_i64, Currency::USD)),
                factor: 0.800_04,
                stipulated_original_face: None,
            }],
        };

        let tba = AgencyTba::builder()
            .id(InstrumentId::new("FN30-5.5-202603"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.055)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2026)
            .settlement_month(3)
            .settlement_date(date!(2026 - 03 - 11)) // day 11 -> 10/360 accrued
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .trade_price(101.25)
            .delivery_allocation(vec![lot])
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect("valid allocation TBA");

        let exch = tba
            .physical_exchange(PhysicalExchangeSide::Buy)
            .expect("exchange");
        assert_eq!(exch.delivered_current_face.amount(), 1_000_050.0);
        // Half-up rounded invoice = 1,014,078.48 (negative for buyer).
        assert!((exch.signed_invoice_cash.amount() - (-1_014_078.48)).abs() < 1e-9);
        assert_eq!(exch.security_legs.len(), 1);
        assert_eq!(exch.security_legs[0].accrued_days, 10);
        assert_eq!(
            exch.security_legs[0].signed_current_face.amount(),
            1_000_050.0
        );
    }

    /// Rec 15 §2: a $2M total near target must still fail if either individual
    /// $1M lot exceeds ±0.01% variance, and legacy non-UMBS FHLMC Gold PCs
    /// must be rejected for UMBS delivery.
    #[test]
    fn sifma_ch8_enforces_per_lot_variance_and_umbs_eligibility() {
        let umbs_rule = MbsPaymentRule::for_agency(AgencyProgram::Fhlmc, "usny").expect("rule");
        let gold_rule = MbsPaymentRule::fhlmc_gold("usny").expect("gold");

        // Lot 1: +$150 over $1M (exceeds ±$100); Lot 2: -$150 under $1M (total is exact $2M!).
        let p1 = make_pool(
            "P1",
            AgencyProgram::Fnma,
            0.04,
            umbs_rule.clone(),
            1_000_150.0,
            1_000_150.0,
        );
        let p2 = make_pool(
            "P2",
            AgencyProgram::Fhlmc,
            0.04,
            umbs_rule,
            999_850.0,
            999_850.0,
        );
        let lots = vec![
            TbaDeliveryLot {
                target_current_face: Money::from((1_000_000_i64, Currency::USD)),
                pools: vec![TbaAllocatedPool {
                    pool: p1,
                    original_term: TbaTerm::ThirtyYear,
                    umbs_eligible: true,
                    delivered_current_face: Money::from((1_000_150_i64, Currency::USD)),
                    delivered_original_face: Money::from((1_000_150_i64, Currency::USD)),
                    factor: 1.0,
                    stipulated_original_face: None,
                }],
            },
            TbaDeliveryLot {
                target_current_face: Money::from((1_000_000_i64, Currency::USD)),
                pools: vec![TbaAllocatedPool {
                    pool: p2,
                    original_term: TbaTerm::ThirtyYear,
                    umbs_eligible: true,
                    delivered_current_face: Money::from((999_850_i64, Currency::USD)),
                    delivered_original_face: Money::from((999_850_i64, Currency::USD)),
                    factor: 1.0,
                    stipulated_original_face: None,
                }],
            },
        ];
        let err = AgencyTba::builder()
            .id(InstrumentId::new("FN30-2M-FAIL"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2026)
            .settlement_month(3)
            .notional(Money::from((2_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .delivery_allocation(lots)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect_err("per-lot variance breach must fail even when aggregate is exact");
        assert!(err.to_string().contains("±0.01% per-lot variance"), "{err}");

        // Legacy FHLMC Gold PC (non-UMBS) must be rejected into FNMA UMBS TBA.
        let gold = make_pool(
            "GOLD",
            AgencyProgram::Fhlmc,
            0.04,
            gold_rule,
            1_000_000.0,
            1_000_000.0,
        );
        let gold_lot = vec![TbaDeliveryLot {
            target_current_face: Money::from((1_000_000_i64, Currency::USD)),
            pools: vec![TbaAllocatedPool {
                pool: gold,
                original_term: TbaTerm::ThirtyYear,
                umbs_eligible: false,
                delivered_current_face: Money::from((1_000_000_i64, Currency::USD)),
                delivered_original_face: Money::from((1_000_000_i64, Currency::USD)),
                factor: 1.0,
                stipulated_original_face: None,
            }],
        }];
        let err = AgencyTba::builder()
            .id(InstrumentId::new("FN30-GOLD-REJECT"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2026)
            .settlement_month(3)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .delivery_allocation(gold_lot)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect_err("non-UMBS FHLMC Gold PC must be rejected");
        assert!(
            err.to_string().contains("not SIFMA Ch. 8 good delivery"),
            "{err}"
        );
    }

    #[test]
    fn pre_delivery_tba_respects_explicit_settlement_and_extinguishment() {
        use crate::tba::GenericPoolAssumptions;
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2027 - 01 - 14);
        let settlement = date!(2027 - 01 - 15);
        let generic = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2027 - 01 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2057 - 01 - 01),
            payment_rule: MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule"),
            prepayment_spec: PrepaymentModelSpec::psa(1.0).expect("100 psa"),
            prepayment_response: None,
        };
        let tba = AgencyTba::builder()
            .id(InstrumentId::new("FN30-4.0-202701"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2027)
            .settlement_month(1)
            .settlement_date(settlement)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .generic_assumptions(generic)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect("TBA");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.99),
                (1.0, 0.96),
                (5.0, 0.80),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        let market = MarketContext::new().insert(disc).expect("insert curve");

        for metric in [MetricId::Theta, MetricId::CarryTotal] {
            let error = tba
                .price_with_metrics(&market, as_of, &[metric], PricingOptions::default())
                .expect_err("physical settlement requires delivery state");
            assert!(
                error
                    .to_string()
                    .contains("physical settlement on 2027-01-15"),
                "{error}"
            );
        }
        // On settlement day itself, the forward still prices J(V) - K_S (no date-only zero).
        // Independent 60-digit Python Decimal reference for FNMA 30Y 4% 100 PSA
        // (issue 2027-01-01, USNY Following 25th payment date, linear DF curve based at
        // 2027-01-14, trade price 98.5, 14/360 accrued = 15,555.555556):
        // J(S) - K_S = 370,165.18540563434.
        let on_settle = price_tba(&tba, &market, settlement).expect("same-day pre-DVP prices");
        assert!(
            (on_settle.amount() - 370_165.185_405_634_34).abs() < 1e-6,
            "expected same-day TBA PV 370165.18540563434, got {}",
            on_settle.amount()
        );
        // After settlement day without a post-DVP state, pricing rejects (Rec 15 §4).
        let err = price_tba(&tba, &market, date!(2027 - 01 - 16))
            .expect_err("post-settlement TBA requires explicit post-DVP state");
        assert!(err.to_string().contains("after settlement date"), "{err}");
    }

    #[test]
    fn dvp_fail_and_partial_delivery_states_behave_per_rec15() {
        let as_of = date!(2027 - 03 - 15); // after March 11 settlement
        let market = create_test_market(as_of);
        let mut tba = AgencyTba::example().expect("tba");

        // Open past settlement -> error.
        assert!(price_tba(&tba, &market, as_of).is_err());

        // CompletedDvp -> zero PV.
        tba.delivery_state = TbaDeliveryState::CompletedDvp {
            completion_date: date!(2027 - 03 - 11),
            confirmed_invoice_cash: Money::from((9_861_111_i64, Currency::USD)),
            delivered_current_face: tba.notional,
            delivered_original_face: tba.notional,
        };
        assert_eq!(
            price_tba(&tba, &market, as_of).expect("closed").amount(),
            0.0
        );

        // Failed without rescheduled date -> unavailable (error).
        tba.delivery_state = TbaDeliveryState::Failed {
            original_settlement_date: date!(2027 - 03 - 11),
            open_current_face: tba.notional,
            rescheduled_settlement_date: None,
            fail_compensation: None,
        };
        assert!(price_tba(&tba, &market, as_of).is_err());

        // Failed with authorized rescheduled date -> values open face + discounted compensation.
        // Independent 60-digit Python Decimal reference (issue 2027-03-01, LogLinear USD-OIS
        // anchored 2027-03-15, rescheduled settle 2027-03-18 with 17/360 accrued and $1,000
        // compensation): J(V) - (K_S - 1000) * DF(V, S) = -45,650.50385822592.
        tba.delivery_state = TbaDeliveryState::Failed {
            original_settlement_date: date!(2027 - 03 - 11),
            open_current_face: tba.notional,
            rescheduled_settlement_date: Some(date!(2027 - 03 - 18)),
            fail_compensation: Some(Money::from((1_000_i64, Currency::USD))),
        };
        let fail_pv = price_tba(&tba, &market, as_of)
            .expect("rescheduled fail")
            .amount();
        assert!(
            (fail_pv - (-45_650.503_858_225_92)).abs() < 1e-6,
            "expected rescheduled fail PV -45650.50385822592, got {fail_pv}"
        );

        // PartialDelivery with remaining_settlement_date -> values remaining 50% open face.
        // Independent 60-digit Python Decimal reference (5M open face, no compensation):
        // J_5M(V) - K_5M * DF(V, S) = -23,325.08674540430.
        tba.delivery_state = TbaDeliveryState::PartialDelivery {
            partial_settlement_date: date!(2027 - 03 - 11),
            settled_current_face: Money::from((5_000_000_i64, Currency::USD)),
            settled_invoice_cash: Money::from((4_930_556_i64, Currency::USD)),
            open_current_face: Money::from((5_000_000_i64, Currency::USD)),
            remaining_settlement_date: Some(date!(2027 - 03 - 18)),
            compensation: None,
        };
        let partial_pv = price_tba(&tba, &market, as_of).expect("partial").amount();
        assert!(
            (partial_pv - (-23_325.086_745_404_3)).abs() < 1e-6,
            "expected partial delivery PV -23325.08674540430, got {partial_pv}"
        );
        let exch = tba
            .physical_exchange(PhysicalExchangeSide::Buy)
            .expect("partial exch");
        assert_eq!(exch.status, PhysicalExchangeStatus::Partial);
        assert_eq!(exch.delivered_current_face.amount(), 5_000_000.0);
    }

    #[test]
    fn tba_cashflow_provider_rejects_money_only_schedule() {
        let tba = AgencyTba::example().expect("tba");
        let as_of = date!(2027 - 01 - 15);
        let market = create_test_market(as_of);
        let err =
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(&tba, &market, as_of)
                .expect_err("TBA must reject money-only schedule");
        assert!(err.to_string().contains("physically settled forward"));
        let pv = tba.base_value(&market, as_of).expect("pv");
        assert!(pv.amount().abs() < tba.notional.amount());
    }
}
