//! Dollar roll carry and implied financing calculations.
//!
//! The dollar roll drop implies a financing rate that can be compared
//! to repo rates to assess roll "specialness".
//!
//! Carry inputs (coupon income, principal paydown) are derived from the
//! MBS cashflow engine rather than stylized amortization, ensuring
//! consistency with the TBA pricer.

use super::DollarRoll;
use crate::mbs_passthrough::pricer::{generate_cashflows, settlement_accrued_interest};
use crate::tba::pricer::create_assumed_pool;
use finstack_quant_core::Result;

/// Carry calculation result.
#[derive(Debug, Clone)]
pub struct CarryResult {
    /// Implied financing rate (annualized, ACT/360)
    pub implied_rate: f64,
    /// Dollar drop (front price - back price)
    pub drop: f64,
    /// Roll period: calendar days between the front and back settlement dates
    pub roll_days: i64,
    /// Expected coupon income during roll period (per $100 face)
    pub coupon_income: f64,
    /// Expected principal paydown during roll period (per $100 face)
    pub principal_paydown: f64,
}

/// Simple surviving-face dollar-roll financing rate (Rec 15 §5):
/// `r = (B* + W - F) / (F * tau)`, with `tau = roll_days / 360`.
///
/// # Arguments
///
/// * `front_dirty` - Dirty front proceeds `F` per 100 opening face.
/// * `surviving_face_pct` - Reference surviving current face at back settlement (e.g. `95.0`).
/// * `back_dirty_points` - Qualified back dirty price per 100 surviving face.
/// * `transported_cash_w` - Back-date transported value `W` of foregone P&I.
/// * `roll_days` - Actual civil days between front and back settlements (`> 0`).
///
/// # Errors
///
/// Rejects non-positive/non-finite `F`, surviving face, `roll_days`, or gross `1 + r*tau`.
pub fn financing_rate_from_surviving_face(
    front_dirty: f64,
    surviving_face_pct: f64,
    back_dirty_points: f64,
    transported_cash_w: f64,
    roll_days: i64,
) -> Result<f64> {
    if !front_dirty.is_finite() || front_dirty <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "front dirty proceeds F must be finite and positive, got {front_dirty}"
        )));
    }
    if !surviving_face_pct.is_finite() || surviving_face_pct <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "surviving face must be finite and positive, got {surviving_face_pct}"
        )));
    }
    if !back_dirty_points.is_finite() || !transported_cash_w.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "back_dirty_points and transported_cash_w must be finite".into(),
        ));
    }
    if roll_days <= 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "roll_days must be positive, got {roll_days}"
        )));
    }
    let tau = roll_days as f64 / 360.0;
    let b_star = surviving_face_pct * back_dirty_points / 100.0;
    let implied_rate = (b_star + transported_cash_w - front_dirty) / (front_dirty * tau);
    let gross = 1.0 + implied_rate * tau;
    if !implied_rate.is_finite() || !gross.is_finite() || gross <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "implied financing rate ({implied_rate}) or gross factor ({gross}) is invalid"
        )));
    }
    Ok(implied_rate)
}

/// Surviving-face dollar-roll carry using an explicit carry discount curve (Rec 15 §5).
///
/// Advances the front generic pool from front settlement through back settlement,
/// computes dirty front proceeds `F`, back dirty price `B*` on surviving current face,
/// and transports every foregone P&I payment `C` to the back settlement date on
/// `carry_curve_id` (`C / D(pay, B)` if `pay < B`, `C` if `pay == B`, `C * D(B, pay)` if `pay > B`).
pub fn surviving_face_financing_rate(
    roll: &DollarRoll,
    market: &finstack_quant_core::market_data::context::MarketContext,
    carry_curve_id: &finstack_quant_core::types::CurveId,
) -> Result<CarryResult> {
    use finstack_quant_core::market_data::traits::Discounting;

    let days = roll.roll_days()?;
    let drop = roll.drop();
    let front_leg = roll.front_leg()?;
    let front_settle = roll.effective_front_settlement_date()?;
    let back_settle = roll.effective_back_settlement_date()?;
    let carry_curve = market.get_discount(carry_curve_id)?;

    let pool = create_assumed_pool(&front_leg)?;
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
                cf_total / df
            } else if pay == back_settle {
                cf_total
            } else {
                let df = carry_curve.df_between_dates(back_settle, pay)?;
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
    })
}

/// Calculate implied financing rate from dollar roll drop.
///
/// Carry inputs (coupon income and principal paydown between settlement
/// dates) are computed from the MBS cashflow engine using the same generic
/// assumed pool, including its prepayment model, that the TBA pricer uses.
///
/// # Formula
///
/// The roll seller delivers the pool at the front settlement for the dirty
/// front price and forgoes the coupon income and the paydown's pull-to-par
/// gain over the roll, but buys back cheaper by the drop. Break-even
/// financing on the dirty proceeds therefore satisfies:
///
/// ```text
/// implied_rate = (coupon_income + paydown × (100 − back_price)/100 − drop)
///                / (front_price + front_accrued) × (360 / days)
/// ```
///
/// `front_accrued` is the pass-through coupon accrued from the first of the
/// front settlement month to the front settlement date, per 100 of face.
/// A larger drop *lowers* the implied financing rate (the roll is special /
/// cheap to finance). Principal paid down at par is not a full-par cost: the
/// seller only forgoes the pull-to-par component `(100 − back_price)` per 100
/// of paydown.
///
/// # Arguments
///
/// * `roll` - Dollar roll whose prices, settlement dates, coupon and generic
///   TBA pool assumptions determine the carry.
///
/// # Errors
///
/// Returns an error when the settlement dates or the assumed pool cannot be
/// resolved, or when the pool projection fails.
pub fn implied_financing_rate(roll: &DollarRoll) -> Result<CarryResult> {
    let days = roll.roll_days()?;
    let drop = roll.drop();

    let front_leg = roll.front_leg()?;
    let front_settle = roll.effective_front_settlement_date()?;
    let back_settle = roll.effective_back_settlement_date()?;

    let pool = create_assumed_pool(&front_leg)?;
    let months = (back_settle.year() - front_settle.year()) * 12
        + i32::from(u8::from(back_settle.month()))
        - i32::from(u8::from(front_settle.month()));
    let cashflows = generate_cashflows(&pool, front_settle, Some(months as u32 + 1))?;
    let scale = 100.0 / pool.current_face.amount();
    let mut principal_paydown = 0.0;
    let mut coupon_income = 0.0;
    for cf in &cashflows {
        // Balance changes once at the next contractual monthly accrual boundary.
        let boundary = cf.period_end + time::Duration::days(1);
        let start = cf.period_start.max(front_settle);
        let end = boundary.min(back_settle);
        if end > start {
            coupon_income += cf.beginning_balance
                * pool.coupon
                * pool.day_count.year_fraction(
                    start,
                    end,
                    finstack_quant_core::dates::DayCountContext::default(),
                )?
                * scale;
        }
        if boundary > front_settle && boundary <= back_settle {
            principal_paydown += (cf.scheduled_principal + cf.prepayment) * scale;
        }
    }

    // Net financing benefit forgone by the roll seller: coupon income plus the
    // paydown's pull-to-par gain, less the drop captured by buying back cheaper.
    let net_benefit = coupon_income + principal_paydown * (100.0 - roll.back_price) / 100.0 - drop;

    let dirty_front = roll.front_price + settlement_accrued_interest(&pool, front_settle)? * scale;
    // `roll_days` rejects non-positive spans, so `days > 0` here.
    let implied_rate = (net_benefit / dirty_front) * (360.0 / days as f64);

    Ok(CarryResult {
        implied_rate,
        drop,
        roll_days: days,
        coupon_income,
        principal_paydown,
    })
}

/// Calculate roll specialness (implied rate vs. repo rate).
///
/// # Arguments
///
/// * `roll` - Dollar-roll contract whose front and back prices, settlement
///   dates, coupon, and TBA pool assumptions determine implied financing.
/// * `repo_rate` - Comparable annualized repo financing rate as a decimal on
///   the same ACT/360 basis used for the roll's implied financing rate.
///
/// # Returns
///
/// Roll specialness in basis points (positive = roll is special, i.e.
/// rolling is cheaper than repo financing).
///
/// # Errors
///
/// Propagates any error from [`implied_financing_rate`].
pub fn roll_specialness(roll: &DollarRoll, repo_rate: f64) -> Result<f64> {
    let carry = implied_financing_rate(roll)?;
    let specialness = repo_rate - carry.implied_rate;
    Ok(specialness * 10_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hand references for the SIFMA 12 March to 13 April 2026 roll.
    // The 30/360 coupon accrues on 100 for 19 days, then 99.85165469387552
    // for 12 days. Dirty proceeds are 98.62222222222222 per 100 and the
    // financing clock spans 32 actual days. Tolerances allow roundoff.
    #[test]
    fn test_implied_financing_rate() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");

        let result = implied_financing_rate(&roll).expect("should calculate");

        assert!(result.implied_rate > -0.20);
        assert!(result.implied_rate < 0.20);
        assert!((result.drop - 0.5).abs() < 1e-10);
        assert!(result.coupon_income > 0.0, "should have coupon income");
        assert!(
            result.principal_paydown >= 0.0,
            "paydown should be non-negative"
        );
    }

    /// Item 13 regression: coupon income must accrue on the *declining* MBS
    /// balance, not a constant 100 face.
    ///
    /// Over the roll the pool amortizes and prepays, so the balance earning
    /// the coupon shrinks. Accruing on a flat 100 face overstates income. This
    /// test checks the carry result's `coupon_income` is strictly below the
    /// (incorrect) flat-100 accrual whenever there is any principal paydown.
    #[test]
    fn coupon_income_accrues_on_declining_balance() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let result = implied_financing_rate(&roll).expect("ok");

        // There must be some paydown for the test to be meaningful.
        assert!(
            result.principal_paydown > 0.0,
            "expected positive principal paydown over the roll"
        );

        assert!((result.coupon_income - 0.344_246_650_702_945_2).abs() < 1e-9);
    }

    #[test]
    fn test_roll_specialness() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let repo_rate = 0.05;

        let specialness = roll_specialness(&roll, repo_rate).expect("should calculate");

        // 5% repo less -1.742860226613871% implied financing, in bp.
        let expected = 674.286_022_661_387_2;
        assert!(
            (specialness - expected).abs() < 1e-9,
            "specialness {specialness} should equal (repo − implied)·1e4 = {expected}"
        );

        // The example's 0.5-point drop over ~1 month dwarfs the carry, so the
        // roll screens strongly special (implied rate well below repo).
        assert!(specialness > 0.0, "example roll should be special");
        assert!(specialness < 2_000.0);
    }

    /// Independent reference from Rec 15:
    /// 30 civil days, front dirty 102.2, surviving balance 95, back dirty
    /// points 101.25, transported cash W = 5.49725 -> r = -0.0604990215264.
    #[test]
    fn surviving_face_formula_matches_rec15_example() {
        let rate = financing_rate_from_surviving_face(102.2, 95.0, 101.25, 5.49725, 30)
            .expect("surviving face financing rate");
        assert!(
            (rate - (-0.060_499_021_526_4)).abs() < 1e-11,
            "got {rate}, expected -0.0604990215264"
        );
    }

    #[test]
    fn surviving_face_financing_rate_runs_with_explicit_carry_curve() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::types::CurveId;
        use time::macros::date;

        let as_of = date!(2026 - 03 - 01);
        let mut roll = DollarRoll::example().expect("roll");
        roll.front_settlement_date = Some(date!(2026 - 03 - 11));
        roll.back_settlement_date = Some(date!(2026 - 04 - 11));
        let carry_curve = DiscountCurve::builder("USD-REPO")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.92)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new().insert(carry_curve).expect("market");
        let res = surviving_face_financing_rate(&roll, &market, &CurveId::new("USD-REPO"))
            .expect("surviving face carry");
        assert_eq!(res.roll_days, 31);
        assert!(res.principal_paydown > 0.0);
        assert!(res.implied_rate.is_finite());
        assert!(res.implied_rate < 0.0, "positive drop yields negative rate");
    }

    #[test]
    fn test_break_even_drop() {
        // The hand-solved back price for 4% financing includes the
        // paydown's pull to par at the new price.
        let mut roll = DollarRoll::example().expect("roll");
        roll.back_price = 98.504_191_177_243_36;
        let carry = implied_financing_rate(&roll).expect("carry");
        assert!((carry.drop - (-0.004_191_177_243_356_492)).abs() < 1e-10);
        assert!((carry.implied_rate - 0.04).abs() < 1e-12);
    }

    #[test]
    fn test_carry_at_example_drop() {
        let roll = DollarRoll::example().expect("roll");
        let result = implied_financing_rate(&roll).expect("carry");
        assert_eq!(result.roll_days, 32);
        assert_eq!(result.drop, 0.5);
        assert!((result.implied_rate - (-0.017_428_602_266_138_71)).abs() < 1e-12);
    }

    /// Regression: a larger drop must *lower* the implied financing
    /// rate (the roll is special / cheap to finance) and therefore *raise*
    /// specialness vs a fixed repo rate. The pre-fix convention
    /// (`net_benefit = drop + coupon − paydown`) moved both the wrong way.
    #[test]
    fn larger_drop_lowers_implied_rate_and_raises_specialness() {
        let base = DollarRoll::example().expect("DollarRoll example is valid");
        // Widen the drop by cheapening the back price.
        let mut wide = base.clone();
        wide.back_price = 97.75;
        assert!(wide.drop() > base.drop());

        let r_base = implied_financing_rate(&base).expect("base carry");
        let r_wide = implied_financing_rate(&wide).expect("wide carry");
        assert!(
            r_wide.implied_rate < r_base.implied_rate,
            "larger drop must lower implied financing rate: base={}, wide={}",
            r_base.implied_rate,
            r_wide.implied_rate
        );

        let repo = 0.05;
        let s_base = roll_specialness(&base, repo).expect("base specialness");
        let s_wide = roll_specialness(&wide, repo).expect("wide specialness");
        assert!(
            s_wide > s_base,
            "larger drop must raise specialness: base={s_base}bp, wide={s_wide}bp"
        );
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use time::macros::date;

    /// Hand calculation for a Mar 11 -> Apr 11 2026 roll (31 days) on the
    /// generic 30-year 4% pool, which is issued Mar 1 and is therefore in PSA
    /// seasoning month 1 in March (`0.2%` CPR at 100% PSA). March's principal is
    /// level-pay scheduled principal plus month-1 prepayment, paid down at the
    /// Apr 1 boundary:
    /// `S/B = i/((1+i)^360 - 1)` with `i = WAC/12`, `paydown = S + (100 - S) * SMM_1`.
    /// Coupon: 20 days (30/360) on 100, then 10 days on `100 - paydown`.
    /// Front accrued: Mar 1 -> Mar 11 = 10/360 of the 4% coupon.
    /// `implied = (coupon + paydown x (100 - 98)/100 - 0.5) / (98.5 + AI) x 360/31`.
    /// The old metric assumed a flat 0.5% SMM and divided by the clean price.
    #[test]
    fn implied_financing_uses_pool_prepayment_and_dirty_front_price() {
        let mut roll = DollarRoll::example().expect("roll");
        roll.front_settlement_date = Some(date!(2026 - 03 - 11));
        roll.back_settlement_date = Some(date!(2026 - 04 - 11));
        let paydown = 0.148_345_306_124_483_05;
        let expected = -0.019_297_456_329_493_198;
        let carry = implied_financing_rate(&roll).expect("carry");
        assert!(
            (carry.principal_paydown - paydown).abs() < 1e-10,
            "paydown {} versus {paydown}",
            carry.principal_paydown
        );
        assert!(
            (carry.implied_rate - expected).abs() < 1e-12,
            "implied {} versus {expected}",
            carry.implied_rate
        );
        let clean_basis = -0.019_319_224_469_740_794;
        assert!((carry.implied_rate - clean_basis).abs() > 1e-6);
    }

    #[test]
    fn carry_counts_one_paydown_and_coupon_on_30_360() {
        let mut roll = DollarRoll::example().expect("roll");
        roll.front_settlement_date = Some(date!(2026 - 03 - 11));
        roll.back_settlement_date = Some(date!(2026 - 04 - 11));
        let carry = implied_financing_rate(&roll).expect("carry");
        let principal = 0.148_345_306_124_483_05;
        assert!(
            (carry.principal_paydown - principal).abs() < 1e-10,
            "paydown {} versus {principal}",
            carry.principal_paydown
        );
        // Opening face accrues March 11-April 1, remaining face April 1-11.
        let coupon = 0.333_168_505_215_417_24;
        assert!(
            (carry.coupon_income - coupon).abs() < 1e-10,
            "coupon {} versus {coupon}",
            carry.coupon_income
        );
    }
}
