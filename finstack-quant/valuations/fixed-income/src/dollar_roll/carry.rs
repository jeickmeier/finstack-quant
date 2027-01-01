//! Dollar roll surviving-face implied financing and roll specialness (Rec 15 §§5–6).
//!
//! Retires the legacy un-transported carry formula in favor of the matched
//! surviving-face financing balance:
//! ```text
//! F * (1 + r * tau) = B* + W   =>   r = (B* + W - F) / (F * tau)
//! ```
//! where `F` is dirty front proceeds per 100 opening face, `B*` is back dirty
//! price on the reference pool's surviving current face, `W` is the back-date
//! transported value of foregone P&I on an explicit qualified carry curve, and
//! `tau = actual_civil_days(front, back) / 360`.

use super::DollarRoll;
use crate::mbs_passthrough::pricer::{generate_cashflows, settlement_accrued_interest};
use crate::tba::pricer::resolve_assumed_pool;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};

/// Carry calculation result for surviving-face dollar-roll financing (Rec 15 §5).
#[derive(Debug, Clone, PartialEq)]
pub struct CarryResult {
    /// Implied surviving-face financing rate (annual decimal, simple ACT/360).
    pub implied_rate: f64,
    /// Clean dollar drop (`front_price - back_price`), points per 100 face.
    pub drop: f64,
    /// Actual civil days between effective front and back settlement dates.
    pub roll_days: i64,
    /// Foregone coupon income across the roll entitlement cut (per 100 opening face).
    pub coupon_income: f64,
    /// Reference principal paydown reducing surviving face at back settlement (per 100 opening face).
    pub principal_paydown: f64,
    /// Back-date transported value `W` of all foregone P&I (per 100 opening face).
    pub transported_cash_w: f64,
    /// Surviving current face percentage (`100 - principal_paydown`).
    pub surviving_face_pct: f64,
}

/// Simple surviving-face dollar-roll financing rate (Rec 15 §5):
/// `r = (B* + W - F) / (F * tau)`, with `tau = roll_days / 360`.
///
/// Allows finite negative rates and checks balance reproduction
/// `F * (1 + r * tau) == B* + W` within declared precision.
///
/// # Arguments
///
/// * `front_dirty` - Dirty front proceeds `F` per 100 opening face (`> 0`).
/// * `surviving_face_pct` - Reference surviving current face at back settlement
///   (e.g. `95.0`, must be `> 0`).
/// * `back_dirty_points` - Qualified back dirty price per 100 surviving face.
/// * `transported_cash_w` - Back-date transported value `W` of foregone P&I.
/// * `roll_days` - Actual civil days between front and back settlements (`> 0`).
///
/// # Errors
///
/// Rejects non-positive/non-finite `F`, surviving face, `roll_days`,
/// non-positive gross `1 + r * tau`, or failed balance reproduction.
pub fn financing_rate_from_surviving_face(
    front_dirty: f64,
    surviving_face_pct: f64,
    back_dirty_points: f64,
    transported_cash_w: f64,
    roll_days: i64,
) -> Result<f64> {
    if !front_dirty.is_finite() || front_dirty <= 0.0 {
        return Err(Error::Validation(format!(
            "front dirty proceeds F must be finite and positive, got {front_dirty}"
        )));
    }
    if !surviving_face_pct.is_finite() || surviving_face_pct <= 0.0 {
        return Err(Error::Validation(format!(
            "surviving face must be finite and positive, got {surviving_face_pct}"
        )));
    }
    if !back_dirty_points.is_finite() || !transported_cash_w.is_finite() {
        return Err(Error::Validation(
            "back_dirty_points and transported_cash_w must be finite".into(),
        ));
    }
    if roll_days <= 0 {
        return Err(Error::Validation(format!(
            "roll_days must be positive, got {roll_days}"
        )));
    }
    let tau = roll_days as f64 / 360.0;
    let b_star = surviving_face_pct * back_dirty_points / 100.0;
    let rhs = b_star + transported_cash_w;
    let implied_rate = (rhs - front_dirty) / (front_dirty * tau);
    let gross = 1.0 + implied_rate * tau;
    if !implied_rate.is_finite() || !gross.is_finite() || gross <= 0.0 {
        return Err(Error::Validation(format!(
            "implied financing rate ({implied_rate}) or gross factor ({gross}) is invalid"
        )));
    }
    // Check balance reproduction F * (1 + r * tau) == B* + W (Rec 15 §5).
    let lhs = front_dirty * gross;
    let tol = 1e-10 * front_dirty.max(rhs.abs()).max(1.0);
    if (lhs - rhs).abs() > tol {
        return Err(Error::Validation(format!(
            "surviving-face balance check failed: F*(1+r*tau)={lhs} vs B*+W={rhs}"
        )));
    }
    Ok(implied_rate)
}

/// Surviving-face dollar-roll carry using an explicit qualified carry curve
/// (Rec 15 §5).
///
/// Advances the front reference pool through the front and back ownership cuts,
/// computes dirty front proceeds `F`, back dirty price `B*` on the surviving
/// current face, and transports every foregone P&I payment `C` to back
/// settlement `B` on `carry_curve_id` (`C / D(pay, B)` if `pay < B`, `C` if
/// `pay == B`, `C * D(B, pay)` if `pay > B`).
///
/// # Arguments
///
/// * `roll` - Dollar roll contract supplying front/back quotes, settlement
///   dates, and reference front-leg collateral.
/// * `market` - Market context supplying `carry_curve_id`.
/// * `carry_curve_id` - Explicit discount curve identifier used to transport
///   off-date foregone P&I cashflows to the back settlement date.
pub fn surviving_face_financing_rate(
    roll: &DollarRoll,
    market: &MarketContext,
    carry_curve_id: &CurveId,
) -> Result<CarryResult> {
    let days = roll.roll_days()?;
    let drop = roll.drop();
    let front_leg = roll.front_leg()?;
    let front_settle = roll.effective_front_settlement_date()?;
    let back_settle = roll.effective_back_settlement_date()?;
    let carry_curve = market.get_discount(carry_curve_id)?;

    let pool = resolve_assumed_pool(&front_leg)?;
    let months = (back_settle.year() - front_settle.year()) * 12
        + i32::from(u8::from(back_settle.month()))
        - i32::from(u8::from(front_settle.month()));
    let cashflows = generate_cashflows(&pool, front_settle, Some(months as u32 + 1))?;
    let scale = 100.0 / pool.current_face.amount();
    let mut principal_paydown = 0.0;
    let mut coupon_income = 0.0;
    let mut transported_w = 0.0;

    for cf in &cashflows {
        let boundary = cf.period_end + time::Duration::days(1);
        if boundary <= back_settle {
            principal_paydown += (cf.scheduled_principal + cf.prepayment) * scale;
            coupon_income += cf.interest * scale;
            let cf_total = (cf.interest + cf.scheduled_principal + cf.prepayment) * scale;
            let pay = cf.payment_date;
            let w_i = if pay < back_settle {
                let df = carry_curve.df_between_dates(pay, back_settle)?;
                if !df.is_finite() || df <= 0.0 {
                    return Err(Error::Validation(format!(
                        "carry curve '{carry_curve_id}' returned non-positive DF ({df}) on [{pay}, {back_settle}]"
                    )));
                }
                cf_total / df
            } else if pay == back_settle {
                cf_total
            } else {
                let df = carry_curve.df_between_dates(back_settle, pay)?;
                if !df.is_finite() || df <= 0.0 {
                    return Err(Error::Validation(format!(
                        "carry curve '{carry_curve_id}' returned non-positive DF ({df}) on [{back_settle}, {pay}]"
                    )));
                }
                cf_total * df
            };
            transported_w += w_i;
        }
    }

    let front_dirty = roll.front_price + settlement_accrued_interest(&pool, front_settle)? * scale;
    let back_dirty_points =
        roll.back_price + settlement_accrued_interest(&pool, back_settle)? * scale;
    let surviving_face_pct = 100.0 - principal_paydown;
    let implied_rate = financing_rate_from_surviving_face(
        front_dirty,
        surviving_face_pct,
        back_dirty_points,
        transported_w,
        days,
    )?;

    Ok(CarryResult {
        implied_rate,
        drop,
        roll_days: days,
        coupon_income,
        principal_paydown,
        transported_cash_w: transported_w,
        surviving_face_pct,
    })
}

/// Calculate roll specialness in basis points (`10_000 * (repo_rate - implied_rate)`)
/// using [`surviving_face_financing_rate`] (Rec 15 §§5–6).
///
/// # Arguments
///
/// * `roll` - Dollar roll contract.
/// * `market` - Market context supplying `carry_curve_id`.
/// * `carry_curve_id` - Explicit carry discount curve for transporting foregone P&I.
/// * `repo_rate` - Comparable simple ACT/360 annualized repo benchmark rate
///   (decimal, e.g. `0.04` for 4%).
pub fn surviving_face_roll_specialness(
    roll: &DollarRoll,
    market: &MarketContext,
    carry_curve_id: &CurveId,
    repo_rate: f64,
) -> Result<f64> {
    if !repo_rate.is_finite() {
        return Err(Error::Validation(format!(
            "repo_rate must be finite, got {repo_rate}"
        )));
    }
    let carry = surviving_face_financing_rate(roll, market, carry_curve_id)?;
    Ok((repo_rate - carry.implied_rate) * 10_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    /// Independent reference from Rec 15:
    /// 30 civil days, front dirty 102.2, surviving balance 95, back dirty
    /// points 101.25, transported cash W = 5.49725 ->
    /// r = -0.0604990215264, specialness vs 4% repo = +1,004.9902153 bp.
    #[test]
    fn surviving_face_formula_matches_rec15_example() {
        let rate = financing_rate_from_surviving_face(102.2, 95.0, 101.25, 5.49725, 30)
            .expect("surviving face financing rate");
        assert!(
            (rate - (-0.060_499_021_526_4)).abs() < 1e-11,
            "got {rate}, expected -0.0604990215264"
        );
        let spec_bp = (0.04 - rate) * 10_000.0;
        assert!(
            (spec_bp - 1_004.990_215_264).abs() < 1e-6,
            "spec_bp={spec_bp}"
        );
    }

    #[test]
    fn surviving_face_larger_drop_lowers_implied_rate_and_raises_specialness() {
        let as_of = date!(2026 - 03 - 01);
        let mut base = DollarRoll::example().expect("roll");
        base.front_settlement_date = Some(date!(2026 - 03 - 11));
        base.back_settlement_date = Some(date!(2026 - 04 - 11));
        let mut wide = base.clone();
        wide.back_price = 97.75;

        let carry_curve = DiscountCurve::builder("USD-REPO")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, (-0.04 * 2.0_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(carry_curve).expect("market");
        let curve_id = CurveId::new("USD-REPO");

        let r_base = surviving_face_financing_rate(&base, &market, &curve_id).expect("base");
        let r_wide = surviving_face_financing_rate(&wide, &market, &curve_id).expect("wide");
        assert!(r_wide.implied_rate < r_base.implied_rate);

        let s_base = surviving_face_roll_specialness(&base, &market, &curve_id, 0.05).expect("sb");
        let s_wide = surviving_face_roll_specialness(&wide, &market, &curve_id, 0.05).expect("sw");
        assert!(s_wide > s_base);
    }
}
