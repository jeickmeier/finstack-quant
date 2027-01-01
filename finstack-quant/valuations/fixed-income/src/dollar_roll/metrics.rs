//! Dollar roll risk and surviving-face carry metrics (Rec 15 §§5–6).
//!
//! Both `ImpliedFinancingRate` and `RollSpecialness` are wired to the accepted
//! Rec 15 §5 surviving-face formula `r = (B* + W - F) / (F * tau)` on an
//! explicit qualified carry/repo curve (no fallback to `discount_curve_id`).

use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

/// Implied financing rate metric calculator (Rec 15 §5).
///
/// Uses [`super::carry::surviving_face_financing_rate`] on the roll's explicit
/// `carry_curve_id` (or shared `repo_curve_id`; never falls back to
/// `discount_curve_id`).
pub(crate) struct ImpliedFinancingRateCalculator;

impl MetricCalculator for ImpliedFinancingRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let roll: &crate::dollar_roll::DollarRoll = context.instrument_as()?;
        let carry_curve_id = roll.effective_carry_curve_id()?;
        let result = super::carry::surviving_face_financing_rate(
            roll,
            context.curves.as_ref(),
            carry_curve_id,
        )?;
        Ok(result.implied_rate)
    }
}

/// Roll specialness metric calculator (Rec 15 §§5–6).
///
/// Compares the simple ACT/360 repo benchmark rate
/// `r_repo = (1 / D_repo(front, back) - 1) / tau` on the explicit
/// `repo_curve_id` against [`super::carry::surviving_face_financing_rate`],
/// returning `10_000 * (r_repo - r_implied)` in basis points.
pub(crate) struct RollSpecialnessCalculator;

impl MetricCalculator for RollSpecialnessCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let roll: &crate::dollar_roll::DollarRoll = context.instrument_as()?;
        let front = roll.effective_front_settlement_date()?;
        let back = roll.effective_back_settlement_date()?;
        let accrual = finstack_quant_core::dates::DayCount::Act360.year_fraction(
            front,
            back,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        let repo_curve_id = roll.repo_curve_id.as_ref().ok_or_else(|| {
            Error::Validation(format!(
                "DollarRoll '{}': explicit repo_curve_id is required for roll specialness \
                 (no implicit fallback to discount_curve_id)",
                roll.id
            ))
        })?;
        let carry_curve_id = roll.carry_curve_id.as_ref().unwrap_or(repo_curve_id);
        let curve = context.curves.get_discount(repo_curve_id)?;
        let df = curve.df_between_dates(front, back)?;
        let repo_rate = (-df.ln()).exp_m1() / accrual;
        super::carry::surviving_face_roll_specialness(
            roll,
            context.curves.as_ref(),
            carry_curve_id,
            repo_rate,
        )
    }
}

/// Register dollar roll metrics with the registry.
pub(crate) fn register_dollar_roll_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::DollarRoll,
        metrics: [
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (ImpliedFinancingRate, ImpliedFinancingRateCalculator),
            (RollSpecialness, RollSpecialnessCalculator)
        ]
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dollar_roll::DollarRoll;
    use crate::mbs_passthrough::{AgencyProgram, MbsPaymentRule, PrepaymentResponseSpec};
    use crate::tba::{GenericPoolAssumptions, TbaTerm};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, SifmaSettlementClass};
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn metrics_wire_to_surviving_face_financing_and_reject_missing_repo() {
        let as_of = date!(2026 - 03 - 01);
        let mut roll = DollarRoll::example().expect("roll");
        roll.front_settlement_date = Some(date!(2026 - 03 - 11));
        roll.back_settlement_date = Some(date!(2026 - 04 - 11));
        roll.repo_curve_id = None;

        // Missing carry/repo curve must fail both ImpliedFinancingRate and RollSpecialness.
        let mut empty_ctx = MetricContext::new(
            Arc::new(roll.clone()),
            Arc::new(MarketContext::new()),
            as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        assert!(
            ImpliedFinancingRateCalculator
                .calculate(&mut empty_ctx)
                .is_err()
        );
        assert!(RollSpecialnessCalculator.calculate(&mut empty_ctx).is_err());

        // With explicit REPO curve, metrics match surviving_face_financing_rate exactly.
        roll.repo_curve_id = Some(CurveId::new("REPO"));
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 1.0)])
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("ois"),
            )
            .expect("ins")
            .insert(
                DiscountCurve::builder("REPO")
                    .base_date(as_of)
                    .day_count(DayCount::Act360)
                    .knots([(0.0, 1.0), (5.0, (-0.0375 * 5.0_f64).exp())])
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("repo"),
            )
            .expect("ins");

        // Independent 60-digit Python Decimal reference (Rec 15 §5 surviving-face
        // financing over 2026-03-11..2026-04-11 = 31 days ACT/360, FNMA 30Y 4%/4.5%
        // 100 PSA front pool, month-1 pay date 2026-04-27 USNY Following, flat 3.75%
        // continuous ACT/360 REPO curve):
        //   implied_financing_rate = -0.01939191878484587
        //   repo_simple            =  0.03756061209963030
        //   roll_specialness       = 569.5253088447617 bp
        const EXPECTED_IMPLIED_RATE: f64 = -0.019_391_918_784_845_87;
        const EXPECTED_SPECIALNESS_BP: f64 = 569.525_308_844_761_7;

        let res = roll
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::ImpliedFinancingRate, MetricId::RollSpecialness],
                PricingOptions::default(),
            )
            .expect("metrics");
        assert!(
            (res.get_measures()["implied_financing_rate"] - EXPECTED_IMPLIED_RATE).abs() < 1e-12,
            "implied_financing_rate={}",
            res.get_measures()["implied_financing_rate"]
        );
        assert!(
            (res.get_measures()["roll_specialness"] - EXPECTED_SPECIALNESS_BP).abs() < 1e-9,
            "roll_specialness={}",
            res.get_measures()["roll_specialness"]
        );
    }

    /// Rec 15 §6: DollarRoll::rate_risk_rebuild must shift front and back legs
    /// independently rather than applying the front leg's prepayment shift to
    /// both legs.
    #[test]
    fn dollar_roll_rate_risk_rebuild_shifts_front_and_back_legs_independently() {
        let as_of = date!(2026 - 01 - 15);
        let mut roll = DollarRoll::example().expect("roll");
        // Give the back leg a distinct prepayment speed (200 PSA vs front 100 PSA)
        // so copying front's shifted prepayment onto back would be immediately obvious!
        if let Some(back_gen) = &mut roll.back_generic_assumptions {
            back_gen.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("200 psa");
        }

        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, (-0.04 * 40.0_f64).exp())])
                    .interp(InterpStyle::LogLinear)
                    .day_count(DayCount::Act365F)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("ois"),
            )
            .expect("ins");
        let bumped = market
            .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
                .into_bump(BumpSpec::parallel_bp(50.0))])
            .expect("bump");

        let rebuilt_box = roll
            .rate_risk_rebuild(&market, &bumped, as_of)
            .expect("rebuild")
            .expect("some");
        let rebuilt = rebuilt_box
            .as_any()
            .downcast_ref::<DollarRoll>()
            .expect("DollarRoll");

        let front_smm = rebuilt
            .front_assumed_pool
            .as_ref()
            .expect("rebuilt front")
            .prepayment_spec
            .smm(30)
            .expect("front smm");
        let back_smm = rebuilt
            .back_assumed_pool
            .as_ref()
            .expect("rebuilt back")
            .prepayment_spec
            .smm(30)
            .expect("back smm");
        // Back leg started at 200 PSA vs front 100 PSA, so shifted SMMs must differ!
        assert!(
            back_smm > 1.5 * front_smm,
            "back leg must shift independently: front_smm={front_smm}, back_smm={back_smm}"
        );
    }

    /// Exact verification of the golden `fnma_30y_4pct_roll_ref` scenario under
    /// Rec 15 §5 surviving-face financing (so Wave 8 has exact pinned values).
    #[test]
    fn golden_roll_ref_surviving_face_values_are_exact() {
        let as_of = date!(2025 - 01 - 15);
        let rule = MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule");
        let front_gen = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2025 - 08 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2055 - 08 - 01),
            payment_rule: rule.clone(),
            prepayment_spec: PrepaymentModelSpec::constant_cpr(0.0).expect("0 cpr"),
            prepayment_response: Some(PrepaymentResponseSpec::frozen()),
        };
        let back_gen = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2025 - 09 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2055 - 09 - 01),
            payment_rule: rule,
            prepayment_spec: PrepaymentModelSpec::constant_cpr(0.0).expect("0 cpr"),
            prepayment_response: Some(PrepaymentResponseSpec::frozen()),
        };
        let roll = DollarRoll::builder()
            .id(InstrumentId::new("FN30-4.0-ROLL-0825-0925-REF"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .front_settlement_year(2025)
            .front_settlement_month(8)
            .back_settlement_year(2025)
            .back_settlement_month(9)
            .front_settlement_date(date!(2025 - 08 - 14))
            .back_settlement_date(date!(2025 - 09 - 11))
            .front_price(98.5)
            .back_price(98.0)
            .front_generic_assumptions(front_gen)
            .back_generic_assumptions(back_gen)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .repo_curve_id(CurveId::new("USD-REPO"))
            .build()
            .expect("roll");

        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .knots([
                        (0.0, 1.0),
                        (1.0, 0.955_997_481_833_1),
                        (35.0, 0.207_007_552_681_152_65),
                    ])
                    .build()
                    .expect("ois"),
            )
            .expect("ins")
            .insert(
                DiscountCurve::builder("USD-REPO")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .knots([
                        (0.0, 1.0),
                        (1.0, 0.960_789_439_152_323_2),
                        (35.0, 0.246_596_963_941_606_43),
                    ])
                    .build()
                    .expect("repo"),
            )
            .expect("ins");

        let res = roll
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::ImpliedFinancingRate,
                    MetricId::RollSpecialness,
                    MetricId::Dv01,
                ],
                PricingOptions::default(),
            )
            .expect("metrics");
        let ifr = res.get_measures()["implied_financing_rate"];
        let spec = res.get_measures()["roll_specialness"];
        let dv01 = res.get_measures()["dv01"];
        // Exact offline 60-digit Decimal Rec 15 §5 surviving-face references for
        // the published FNMA 30Y 4% 0% CPR dollar roll fixture (`fnma_30y_4pct_roll_ref`):
        // W = (0.13168530982588069 + 1/3) * exp(-0.04 * 14/365) = 0.46430573692529381
        // F = 98.5 + 4 * 13/360 = 98.64444444444444444
        // B* = 99.86831469017411931 * (98.0 + 4 * 10/360) / 100 = 97.98191319047083039
        // r = (B* + W - F) / (F * 28/360) = -0.02583636417615605
        // specialness = (r_repo - r) * 10_000 = 653.4901010928266 bp
        assert!(
            (ifr - (-0.025_836_364_176_156_05)).abs() < 1e-12,
            "ifr={ifr}"
        );
        assert!((spec - 653.490_101_092_826_6).abs() < 1e-9, "spec={spec}");
        assert!((dv01 - 35.224_124_109_081_46).abs() < 1e-6, "dv01={dv01}");
    }
}
