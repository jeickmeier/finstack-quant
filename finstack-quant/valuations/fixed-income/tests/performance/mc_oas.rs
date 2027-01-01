//! Analytical zero-volatility and scaling tests for MBS MC-OAS.
//!
//! Verifies the zero-volatility analytical MBS OAS benchmark (Decision #17A
//! semiannual default and continuous companion) as well as antithetic scaling
//! stability under Rec 13 and Rec 14.

use crate::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, McOasConfig, PoolType,
    PrepaymentResponseSpec, calculate_mc_oas_detailed, frozen_strip_z_spread_from_clean,
};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_test_support::discount_forward_curves;
use time::macros::date;

const QUOTE_PCT: f64 = 95.0;

fn example_zero_vol_fixture() -> (AgencyMbsPassthrough, MarketContext, Date) {
    let as_of = date!(2025 - 01 - 01);
    let mut pool = AgencyMbsPassthrough::example().expect("example MBS");
    pool.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(QUOTE_PCT);
    let model = &mut pool.instrument_pricing_overrides.model_config;
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.0);
    let market = MarketContext::new()
        .insert(discount_forward_curves::flat_discount(
            "USD-OIS",
            as_of,
            0.05,
            DayCount::Act365F,
        ))
        .expect("insert market curve");
    (pool, market, as_of)
}

/// Independent zero-volatility (`hw1f_sigma = 0.0`) analytical MBS OAS check
/// (no RNG dependence). On the flat 5% curve of this case, the continuous OAS
/// is `-0.0035643923204365276` and semiannual (Decision #17A default) is
/// `2 (e^((0.05 - 0.00356439232)/2) - e^(0.05/2)) = -0.003651370645788798`.
#[test]
fn deterministic_zero_vol_mbs_oas_matches_analytical_annuity() {
    let (mut pool, market, as_of) = example_zero_vol_fixture();
    let config = McOasConfig::resolve(&pool, &market).expect("deterministic MC-OAS config");
    let res = calculate_mc_oas_detailed(&pool, QUOTE_PCT, &market, as_of, &config)
        .expect("zero-vol MBS OAS");
    assert_eq!(res.actual_trajectories, 0);
    let expected = -0.003_651_370_645_788_798;
    assert!(
        (res.oas - expected).abs() <= 1e-6,
        "zero-vol semiannual OAS={}, analytical={expected}",
        res.oas
    );

    // Continuous OAS coincides with deterministic frozen-strip Z-spread.
    pool.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(Compounding::Continuous);
    let cont_cfg = McOasConfig::resolve(&pool, &market).expect("continuous config");
    let cont_oas = calculate_mc_oas_detailed(&pool, QUOTE_PCT, &market, as_of, &cont_cfg)
        .expect("continuous oas");
    let z = frozen_strip_z_spread_from_clean(&pool, QUOTE_PCT, &market, as_of, &cont_cfg.solver)
        .expect("frozen strip z-spread");
    assert!(
        (cont_oas.oas - z.z_spread).abs() < 1e-11,
        "zero-vol continuous OAS {} vs frozen Z {}",
        cont_oas.oas,
        z.z_spread
    );
}

#[test]
fn simulated_antithetic_scaling_runs_cleanly() {
    let as_of = date!(2025 - 01 - 01);
    let months = 180_u32;
    let mut pool = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("MBS-OAS-SCALE"))
        .pool_id("MBS-OAS-SCALE-POOL".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((1_000_000_i64, Currency::USD)))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(months)
        .issue_date(as_of)
        .issue_loan_age_months(0)
        .maturity(as_of.add_months(months as i32).expect("maturity"))
        .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("psa"))
        .prepayment_response(
            PrepaymentResponseSpec::responsive(std::f64::consts::LN_2 / 0.01, 120, None)
                .expect("resp"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("pool");
    let model = &mut pool.instrument_pricing_overrides.model_config;
    model.mc_paths = Some(64);
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.01);
    model.mc_seed_scenario = Some("scale-check".into());
    model.mc_antithetic = Some(true);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (40.0, (-0.05 * 40.0_f64).exp())])
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let cfg = McOasConfig::resolve(&pool, &market).expect("cfg");
    let res = calculate_mc_oas_detailed(&pool, QUOTE_PCT, &market, as_of, &cfg).expect("oas");
    assert_eq!(res.num_groups, 64);
    assert_eq!(res.actual_trajectories, 128);
    assert!(res.oas.is_finite());
    assert!(res.price_residual.abs() <= cfg.solver.price_residual_tolerance);
}
