//! Public-API regressions for the September 2026 production quant audit.

#[test]
fn b8_cached_hw_risk_rebuilds_the_active_grid() {
    use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
    use finstack_quant_valuations::instruments::rates::swaption::{
        BermudanSwaption, BermudanSwaptionPricer, BermudanSwaptionPricerConfig,
        PreparedHullWhiteModel,
    };
    use finstack_quant_valuations::pricer::{ModelKey, PricerRegistry};
    let as_of = date!(2025 - 01 - 01);
    let mut swaption = BermudanSwaption::example().expect("example");
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();
    let curve = DiscountCurve::from_zero_rates(
        swaption.get_discount_curve_id().clone(),
        as_of,
        &[(1.0, 0.03), (20.0, 0.03)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("curve");
    let mut times = swaption.exercise_times(as_of).expect("exercises");
    times.push(2.123);
    let horizon = swaption.time_to_maturity(as_of).expect("horizon");
    let prepare = |curve: &DiscountCurve, sigma| {
        PreparedHullWhiteModel::prepare(
            HullWhiteCalibrationParams::new(0.12, sigma).expect("parameters"),
            47,
            curve,
            as_of,
            horizon,
            &times,
        )
        .expect("prepare")
    };
    let prepared = prepare(&curve, 0.025);
    // Independent converged references from `goldens/generators/quantlib/bermudan_hw1f_greeks.py`
    // (QuantLib 400x400 FdHullWhiteSwaptionEngine for delta/vega; 400-step HW1F
    // trinomial tree for expected exercise time). The 47-step tree carries ~2-3%
    // lattice-discretization tolerance around the converged PDE limit.
    let ql_delta = 23_759_783.701_993_29;
    let ql_vega = 390_525.741_051_964;
    let expected_time = 6.277_511_189_643_088;
    let mut registry = PricerRegistry::new();
    registry
        .register(BermudanSwaptionPricer::tree_with_config(
            BermudanSwaptionPricerConfig {
                prepared_model: Some(prepared),
                ..Default::default()
            },
        ))
        .expect("registry");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let result = registry
        .price_with_metrics(
            &swaption,
            ModelKey::HullWhite1F,
            &market,
            as_of,
            &[
                MetricId::Delta,
                MetricId::HwSigmaVega,
                MetricId::Theta,
                MetricId::ExpectedExerciseTime,
            ],
            PricingOptions::default(),
        )
        .expect("cached model risk");
    let delta = result.get_measures()["delta"];
    let vega = result.get_measures()["hw_sigma_vega"];
    assert!(
        (delta - ql_delta).abs() <= 0.03 * ql_delta,
        "cached-grid delta {delta} vs converged QuantLib FD {ql_delta}"
    );
    assert!(
        (vega - ql_vega).abs() <= 0.03 * ql_vega,
        "cached-grid vega {vega} vs converged QuantLib FD {ql_vega}"
    );
    assert!(result.get_measures()["theta"].is_finite());
    assert!(
        (result.get_measures()["expected_exercise_time"] - expected_time).abs() < 0.05,
        "expected_exercise_time {} vs 400-step HW tree {expected_time}",
        result.get_measures()["expected_exercise_time"]
    );
}

#[test]
fn m2_lsmc_partial_coupon_and_spread_match_cashflows() {
    use finstack_quant_valuations::instruments::rates::swaption::{
        BermudanSwaption, BermudanSwaptionPricer, BermudanSwaptionPricerConfig,
    };
    use finstack_quant_valuations::pricer::Pricer;
    use rust_decimal::Decimal;
    let as_of = date!(2025 - 01 - 01);
    let exercise = date!(2026 - 04 - 01);
    let mut swaption = BermudanSwaption::example().expect("example");
    swaption.exercise_schedule.exercise_dates = vec![exercise];
    let fixed = &mut swaption.underlying_fixed_leg;
    fixed.start = date!(2026 - 01 - 01);
    fixed.end = date!(2028 - 01 - 01);
    fixed.frequency = Tenor::annual();
    fixed.day_count = DayCount::Act365F;
    fixed.business_day_convention = BusinessDayConvention::Unadjusted;
    fixed.payment_lag_days = 0;
    fixed.rate = Decimal::new(2, 2);
    let float = &mut swaption.underlying_float_leg;
    float.start = fixed.start;
    float.end = fixed.end;
    float.frequency = fixed.frequency;
    float.day_count = fixed.day_count;
    float.business_day_convention = fixed.business_day_convention;
    float.payment_lag_days = 0;
    float.reset_lag_days = 0;
    float.forward_curve_id = fixed.discount_curve_id.clone();
    float.spread_bp = Decimal::from(100);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(1e-7);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::from_zero_rates(
                swaption.get_discount_curve_id().clone(),
                as_of,
                &[(10.0, 0.04)],
                Compounding::Continuous,
                DayCount::Act365F,
                InterpStyle::MonotoneConvex,
                ExtrapolationPolicy::Extend,
            )
            .expect("curve"),
        )
        .expect("insert market curve");
    // Deterministic USD limit on 10M. Remaining coupons cover 275 and
    // 365 days at 4% continuous, plus 1% spread, less 2% fixed. The 10-cent
    // tolerance covers simulation noise at sigma=1e-7.
    let expected = 486_151.115_710_302_84;
    let config = BermudanSwaptionPricerConfig {
        mc: Some(finstack_quant_models::rates::hw1f::Hw1fMcConfig {
            num_paths: 256,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    };
    let actual = BermudanSwaptionPricer::lsmc_with_config(config)
        .price_dyn(&swaption, &market, as_of)
        .expect("price")
        .value
        .amount();
    assert!(
        (actual - expected).abs() < 0.1,
        "actual={actual}, expected={expected}"
    );
}

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::{cashflow::CFKind, currency::Currency, money::Money};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, TermLoan,
};
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

#[test]
fn b11_icma_annuity_uses_quasi_coupon_periods_for_eom_stub() {
    use finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::fixed_leg_annuity;
    let start = date!(2024 - 01 - 31);
    let dates = [start, date!(2024 - 02 - 29), date!(2024 - 08 - 31)];
    let curve = DiscountCurve::builder("FLAT")
        .base_date(start)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let grid = finstack_quant_cashflows::builder::IcmaGrid {
        coupon_period: (date!(2023 - 08 - 31), date!(2024 - 02 - 29)),
        anchor: date!(2024 - 08 - 31),
    };
    let annuity = fixed_leg_annuity(
        &curve,
        DayCount::ActActIsma,
        Some(Tenor::semi_annual()),
        &dates,
        Some(grid),
    )
    .expect("ICMA annuity");
    // First stub: 29 days over the Aug-31/Feb-29 reference's 182 days.
    assert!((annuity - 0.579_670_329_670_329_6).abs() < 1e-12);
}

#[test]
fn b11_icma_annuity_retains_regular_grid_for_back_stub() {
    use finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::fixed_leg_annuity;
    let dates = [
        date!(2024 - 02 - 29),
        date!(2024 - 08 - 31),
        date!(2024 - 11 - 30),
    ];
    let curve = DiscountCurve::builder("FLAT")
        .base_date(dates[0])
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let grid = finstack_quant_cashflows::builder::IcmaGrid {
        coupon_period: (date!(2024 - 02 - 29), date!(2024 - 08 - 31)),
        anchor: date!(2024 - 08 - 31),
    };
    let value = fixed_leg_annuity(
        &curve,
        DayCount::ActActIsma,
        Some(Tenor::semi_annual()),
        &dates,
        Some(grid),
    )
    .expect("ICMA annuity");
    // Half-year coupon and 91-day stub against a 181-day reference period.
    assert!((value - 0.751_381_215_469_613_3).abs() < 1e-12, "{value}");
}

#[test]
fn b11_icma_bond_duration_and_convexity_use_yield_clock() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let start = date!(2024 - 02 - 29);
    let mut bond = {
    let __issue = start;
    let __maturity = date!(2025 - 02 - 28);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("ICMA-RISK".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("FLAT".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    if let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| input.day_count = DayCount::ActActIsma)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.grid = finstack_quant_core::dates::GridMode::EndOfMonth)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.frequency = Tenor::semi_annual())
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
            .expect("valid schedule update");
    }
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let curve = DiscountCurve::builder("FLAT")
        .base_date(start)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    // Two ICMA cashflows (USD 2 and USD 102). Solve the semiannual
    // yield offline, then take price-weighted time and second derivative
    // on that clock. Convexity is unscaled relative convexity (1/P) d²P/dy².
    for (as_of, dirty, ytm, expected_duration, expected_convexity) in [
        (
            start,
            100.0,
            0.04,
            0.990_196_078_431_372_5,
            1.422_906_725_166_037_5,
        ),
        (
            date!(2024 - 05 - 31),
            101.0,
            0.039_932_454_774_937_79,
            0.740_196_396_678_449_9,
            0.887_020_094_441_850_3,
        ),
    ] {
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::Ytm,
                    MetricId::DurationMac,
                    MetricId::Convexity,
                    MetricId::ZSpread,
                ],
                PricingOptions::default(),
            )
            .expect("ICMA risk");
        assert!((result.get_measures()["ytm"] - ytm).abs() < 1e-10);
        assert!((result.get_measures()["duration_mac"] - expected_duration).abs() < 1e-9);
        assert!((result.get_measures()["convexity"] - expected_convexity).abs() < 1e-10);
        let spread_price = finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::price_from_z_spread(
            &bond, &market, as_of, result.get_measures()["z_spread"]).expect("Z-spread reprice");
        assert!((spread_price - dirty).abs() < 1e-8);
    }
}

#[test]
fn b12_dm_inversion_applies_settlement_once() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_valuations::instruments::fixed_income::bond::DiscountMarginCalculator;
    use finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::price_from_dm;
    use finstack_quant_valuations::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    let as_of = date!(2025 - 01 - 01);
    let mut bond =
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "DM-SETTLEMENT".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 150.into(),
                issue_date: date!(2025 - 01 - 02),
                maturity: date!(2028 - 01 - 03),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate,
        )
        .expect("bond");
    assert!(bond.settlement_convention.is_some());
    if let finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Floating(
        spec,
    ) = &mut bond.cashflow_spec
    {
        spec.rate_spec.reset_lag_days = 0;
    }
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let fwd = ForwardCurve::flat("USD-SOFR-3M", as_of, 0.03, DayCount::Act360).expect("forward");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let target = 0.015;
    let dirty = price_from_dm(&bond, &market, as_of, target).expect("DM price");
    let quotes = finstack_quant_valuations::instruments::fixed_income::bond::pricing::quote_conversions::compute_quotes(
        &bond, &market, as_of,
        finstack_quant_valuations::instruments::fixed_income::BondQuoteInput::DiscountMargin(target),
        PricingOptions::default()).expect("DM quote normalization");
    assert!((quotes.dirty_price_currency - dirty).abs() < 1e-8);
    assert!(quotes.asw_par.is_none() && quotes.asw_market.is_none());
    let mut quoted = bond;
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(quotes.clean_price_pct);
    let mut context = MetricContext::new(
        Arc::new(quoted),
        Arc::new(market),
        as_of,
        Money::from((1_000_000_i64, Currency::USD)),
        MetricContext::default_config(),
    );
    let dm = DiscountMarginCalculator
        .calculate(&mut context)
        .expect("DM solve");
    assert!((dm - target).abs() < 1e-9, "expected {target}, got {dm}");
}

fn delayed_draw_loan() -> TermLoan {
    let mut loan = TermLoan::example().expect("valid example");
    loan.issue_date = date!(2025 - 01 - 01);
    loan.maturity = date!(2026 - 01 - 01);
    loan.notional_limit = Money::from((1_200_000_i64, Currency::USD));
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Act360;
    loan.yield_basis = finstack_quant_valuations::metrics::returns::YieldBasis::Act360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.stub = StubKind::None;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(5, 2),
    };
    loan.amortization = AmortizationSpec::LinearBetween {
        start: loan.issue_date,
        end: loan.maturity,
    };
    loan.ddtl = Some(DdtlSpec {
        commitment: loan.notional_limit,
        availability_start: loan.issue_date,
        availability_end: date!(2025 - 09 - 01),
        draws: vec![
            DrawEvent {
                date: date!(2025 - 02 - 01),
                amount: Money::from((600_000_i64, Currency::USD)),
            },
            DrawEvent {
                date: date!(2025 - 08 - 01),
                amount: Money::from((300_000_i64, Currency::USD)),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(50),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    });
    loan
}

#[test]
fn b14_ddtl_linear_amortizes_each_draw_over_its_remaining_dates() {
    let loan = delayed_draw_loan();
    let schedule = loan
        .cashflow_schedule(&MarketContext::new(), loan.issue_date)
        .expect("cashflows");
    let repayments: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization && flow.get_amount().amount() > 0.0)
        .map(|flow| flow.get_amount().amount())
        .collect();
    assert_eq!(repayments, vec![150_000.0, 150_000.0, 300_000.0, 300_000.0]);
}

#[test]
fn b14_ddtl_usage_fee_begins_at_the_draw_date() {
    let loan = delayed_draw_loan();
    let schedule = loan
        .cashflow_schedule(&MarketContext::new(), loan.issue_date)
        .expect("cashflows");
    let fees: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Fee && flow.get_date() == date!(2025 - 04 - 01))
        .collect();
    // USD 600k drawn for 59 ACT/360 days at 50 bp.
    assert_eq!(fees.len(), 1);
    assert!((fees[0].get_amount().amount() - 491.666_666_666_666_7).abs() < 1e-8);
}

#[test]
fn b14_ddtl_original_principal_excludes_future_draws() {
    let mut loan = delayed_draw_loan();
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(5, 2),
    };
    let schedule = loan
        .cashflow_schedule(&MarketContext::new(), loan.issue_date)
        .expect("cashflows");
    let first = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Amortization)
        .expect("first repayment");
    assert_eq!(first.get_amount().amount(), 30_000.0);
}

#[test]
fn m28_model_yield_does_not_repeat_settlement_carry() {
    let mut loan = delayed_draw_loan();
    loan.ddtl = None;
    loan.amortization = AmortizationSpec::None;
    loan.day_count = DayCount::Act365F;
    // The yield is quoted on the matching ACT/365F basis (resolution O11).
    loan.yield_basis = finstack_quant_valuations::metrics::returns::YieldBasis::Act365F;
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(0, 1),
    };
    loan.calendar_id = None;
    loan.settlement_days = 7;
    let as_of = date!(2025 - 03 - 28);
    let curve = DiscountCurve::builder(loan.discount_curve_id.as_str())
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.904_837_418_035_959_5)]) // 5% continuously compounded
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat continuous curve");
    let result = loan
        .price_with_metrics(
            &MarketContext::new()
                .insert(curve)
                .expect("insert market curve"),
            as_of,
            &[MetricId::Ytm],
            PricingOptions::default(),
        )
        .expect("yield");
    let yield_value = result.get_measures()["ytm"];
    assert!(
        (yield_value - 0.051_271_096_376_024_04).abs() < 1e-9,
        "model settlement yield {yield_value} must equal annualized flat curve rate"
    );
}

#[test]
fn m28_coupon_date_purchase_uses_balance_after_settled_amortization() {
    let mut loan = delayed_draw_loan();
    loan.ddtl = None;
    loan.notional_limit = Money::from((1_000_000_i64, Currency::USD));
    loan.amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(25, 2),
    };
    loan.day_count = DayCount::Act365F;
    // The yield is quoted on the matching ACT/365F basis (resolution O11).
    loan.yield_basis = finstack_quant_valuations::metrics::returns::YieldBasis::Act365F;
    loan.calendar_id = None;
    loan.settlement_days = 2;
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let as_of = date!(2025 - 03 - 28);
    let settlement = loan.settlement_date(as_of).expect("settlement");
    assert_eq!(settlement, date!(2025 - 04 - 01));
    let curve = DiscountCurve::builder(loan.discount_curve_id.as_str())
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let result = loan
        .price_with_metrics(
            &MarketContext::new()
                .insert(curve)
                .expect("insert market curve"),
            as_of,
            &[MetricId::Ytm],
            PricingOptions::default(),
        )
        .expect("yield");
    let ytm = result.get_measures()["ytm"];
    // ACT/365F XIRR solved offline on the USD 750k outstanding after
    // settlement. Three USD 250k principal instalments accrue 5% on
    // declining balances for 91, 92 and 92 days. A 1e-8 yield budget
    // implies a tighter residual than the former 1e-8 relative PV test.
    assert!(
        (ytm - 0.050_944_456_991_392_495).abs() < 1e-8,
        "yield {ytm}"
    );
}

#[test]
fn b1_bond_builder_requires_contractual_issue_date() {
    let bond = Bond::example().expect("valid example bond");
    let error = Bond::builder()
        .id(bond.id)
        .notional(bond.notional)
        .maturity(bond.maturity)
        .cashflow_spec(bond.cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(bond.discount_curve_id)
        .build()
        .expect_err("a missing issue date must not shorten the bond");
    assert!(
        error
            .to_string()
            .contains("missing required field 'issue_date'")
    );
}

#[test]
fn b2_cap_auto_uses_normal_quote_metadata_and_rejects_black_mismatch() {
    use finstack_quant_core::market_data::{
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::ForwardCurve,
    };
    use finstack_quant_valuations::instruments::rates::cap_floor::{
        CapFloor, CapFloorVolType, RateOptionType,
    };
    let as_of = date!(2024 - 01 - 02);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("DISC")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(ForwardCurve::flat("FWD", as_of, 0.02, DayCount::Act360).expect("forward"))
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("NORMAL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::Normal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.5, 1.5])
                .secondary_values(&[0.02])
                .row(&[0.008])
                .row(&[0.008])
                .build()
                .expect("surface"),
        );
    let mut option = CapFloor::new(
        finstack_quant_valuations::instruments::rates::cap_floor::CapFloorParams {
            id: "CAP-NORMAL".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.02,
            start_date: date!(2025 - 01 - 02),
            maturity: date!(2025 - 04 - 02),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "DISC".into(),
            index_id: None,
            forward_curve_id: "FWD".into(),
            vol_surface_id: "NORMAL".into(),
        },
    )
    .expect("cap");
    option.business_day_convention = BusinessDayConvention::Unadjusted;
    option.vol_type = CapFloorVolType::Normal;
    let normal = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("normal");
    // Bachelier reference for 2% continuous projection, 90/360
    // accrual, 366/365 expiry and 80 bp normal volatility. Evaluated
    // offline in USD, delta/gamma per unit forward, vega per 1 bp (0.0001) Normal vol.
    assert!((normal.value.amount() - 805.252_849_762_236).abs() < 1e-7);
    assert!((normal.get_measures()["delta"] - 125_623.529_891_520_26).abs() < 1e-7);
    assert!((normal.get_measures()["gamma"] - 12_449_659.960_406_851).abs() < 1e-5);
    assert!((normal.get_measures()["vega"] - 9.987_014_894_266_098).abs() < 1e-8);
    option.vol_type = CapFloorVolType::Lognormal;
    assert!(option.value(&market, as_of).is_err());
}

#[test]
fn b3_shifted_swaption_prices_shifted_positive_rates() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_models::volatility::sabr::SabrParameters;
    use finstack_quant_valuations::instruments::SettlementType;
    use finstack_quant_valuations::instruments::rates::VolatilityModel;
    use finstack_quant_valuations::instruments::rates::swaption::{CashSettlementMethod, Swaption};
    use finstack_quant_valuations::instruments::rates::{FixedLegSpec, FloatLegSpec};
    use rust_decimal::Decimal;
    let as_of = date!(2024 - 01 - 02);
    let curve = DiscountCurve::builder("DISC")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(ForwardCurve::flat("FWD", as_of, 0.02, DayCount::Act360).expect("forward"))
        .expect("insert market curve");
    let swap_start = date!(2025 - 01 - 02);
    let swap_end = date!(2030 - 01 - 02);
    let fixed = FixedLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        rate: Decimal::new(2, 2),
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        start: swap_start,
        end: swap_end,

        payment_lag_days: 0,
        end_of_month: false,
    };
    let float = FloatLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        index_id: "FWD".into(),
        forward_curve_id: CurveId::new("FWD"),
        spread_bp: Decimal::ZERO,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        start: swap_start,
        end: swap_end,
        compounding: FloatingLegCompounding::Simple,
        payment_lag_days: 0,
        end_of_month: false,
    };
    let mut option = Swaption::builder()
        .id(InstrumentId::new("SHIFTED"))
        .option_type(OptionType::Call)
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .expiry(swap_start)
        .settlement(SettlementType::Physical)
        .cash_settlement_method(CashSettlementMethod::CollateralizedCashPrice)
        .vol_model(VolatilityModel::Black)
        .vol_surface_id(CurveId::new("VOL"))
        .underlying_fixed_leg(fixed)
        .underlying_float_leg(float)
        .build()
        .expect("swaption");
    let base = option
        .price_black(&market, 0.3, as_of)
        .expect("black")
        .amount();
    option.vol_model = VolatilityModel::ShiftedBlack;
    option.sabr_params = Some(SabrParameters::new(0.03, 0.5, 0.5, -0.2, Some(0.03)).expect("sabr"));
    let shifted = option
        .price_black(&market, 0.3, as_of)
        .expect("shifted")
        .amount();
    // QuantLib 1.43 Black formula, 366/365 expiry, 30% volatility,
    // five-year annuity and flat continuous 2% ACT/360 projections
    // over the twenty contractual quarter-year periods.
    assert!((base - 12_911.300_359_618_21).abs() < 1e-7);
    assert!((shifted - 30_809.633_680_686_657).abs() < 1e-7);
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.3);
    let inputs = option
        .greek_inputs(&market, as_of)
        .expect("inputs")
        .expect("live option");
    assert!((inputs.forward - 0.020_340_434_657_265_05).abs() < 1e-12);
    assert!((inputs.time_to_expiry - 1.002_739_726_027_397_4).abs() < 1e-12);
    assert!((inputs.annuity - 5.0).abs() < 1e-12);
    option
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(30_809.633_680_686_657);
    let risk = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("shifted Greeks");
    // Offline Black derivatives under the 3% displacement, in USD
    // per unit forward and per 0.01 volatility respectively.
    assert!((risk.get_measures()["delta"] - 2_842_964.939_759_673_6).abs() < 1e-7);
    assert!((risk.get_measures()["gamma"] - 129_946_407.146_977_9).abs() < 1e-5);
    assert!((risk.get_measures()["vega"] - 990.621_328_138_192_7).abs() < 1e-7);
    let iv_controls =
        finstack_quant_models::closed_form::IvControls::new(20.0, 1e-12, 100, 1e-9, 1e-9)
            .expect("iv controls");
    let solved_iv = option
        .implied_vol(
            &market,
            as_of,
            Money::new(30_809.633_680_686_657, Currency::USD).expect("target premium"),
            &iv_controls,
        )
        .expect("shifted implied vol");
    assert!((solved_iv - 0.3).abs() < 1e-9);
    assert!(option.price_black(&market, f64::NAN, as_of).is_err());
}

#[test]
fn m4_inflation_zero_strike_requires_normal_quotes_without_fabricated_conversion() {
    use finstack_quant_core::market_data::{
        scalars::InflationLag,
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::InflationCurve,
    };
    use finstack_quant_valuations::instruments::rates::cap_floor::RateOptionType;
    use finstack_quant_valuations::instruments::rates::inflation_cap_floor::InflationCapFloor;
    use finstack_quant_valuations::pricer::ModelKey;
    let as_of = date!(2024 - 01 - 15);
    let mut option = InflationCapFloor::example().expect("example");
    option.rate_option_type = RateOptionType::Floorlet;
    option.start_date = date!(2025 - 01 - 15);
    option.maturity = date!(2026 - 01 - 15);
    option.strike = rust_decimal::Decimal::ZERO;
    option.lag = Some(InflationLag::None);
    assert!(
        VolSurface::builder("USD-INFL-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0, 2.0])
            .secondary_values(&[0.0, 0.02])
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2])
            .build()
            .is_err()
    );
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::USD,
                        "first",
                    ),
                )
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .knots([(0.0, 300.0), (1.0, 306.0), (2.0, 312.12), (5.0, 331.224)])
                .build()
                .expect("inflation"),
        )
        .expect("insert market curve")
        .insert_inflation_index(
            finstack_quant_valuations_test_support::inflation::simple_index(
                "US-CPI",
                as_of,
                300.0,
                Currency::USD,
            ),
        )
        .insert_surface(
            VolSurface::builder("USD-INFL-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0, 2.0])
                .secondary_values(&[0.01, 0.02])
                .row(&[0.2, 0.2])
                .row(&[0.2, 0.2])
                .build()
                .expect("black surface"),
        );
    assert!(
        option
            .npv_with_model(&market, as_of, ModelKey::Black76)
            .is_err()
    );
    let market = market.insert_surface(
        VolSurface::builder("USD-INFL-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0, 2.5])
            .secondary_values(&[0.0, 0.02])
            .row(&[0.01, 0.01])
            .row(&[0.01, 0.01])
            .build()
            .expect("normal surface"),
    );
    assert!(
        option
            .npv_with_model(&market, as_of, ModelKey::Normal)
            .expect("normal floor")
            .amount()
            > 0.0
    );
}

#[test]
fn m3_prepared_hw_model_rejects_stale_curve_and_date() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
    use finstack_quant_valuations::instruments::rates::swaption::BermudanSwaptionTreeValuator;
    use finstack_quant_valuations::instruments::rates::swaption::{
        BermudanSwaption, PreparedHullWhiteModel,
    };
    let as_of = date!(2025 - 01 - 01);
    let mut swaption = BermudanSwaption::example().expect("example");
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();
    let curve = |rate: f64| {
        DiscountCurve::from_zero_rates(
            swaption.get_discount_curve_id().clone(),
            as_of,
            &[(20.0, rate)],
            Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::MonotoneConvex,
            ExtrapolationPolicy::Extend,
        )
        .expect("curve")
    };
    let original = curve(0.03);
    let times = swaption.exercise_times(as_of).expect("times");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.05, 0.01).expect("params"),
        30,
        &original,
        as_of,
        swaption.time_to_maturity(as_of).expect("maturity"),
        &times,
    )
    .expect("model");
    assert!(BermudanSwaptionTreeValuator::new(&swaption, &model, &original, as_of).is_ok());
    assert!(
        BermudanSwaptionTreeValuator::new(&swaption, &model, &curve(0.04), as_of).is_err(),
        "stale curve accepted"
    );
    assert!(
        BermudanSwaptionTreeValuator::new(&swaption, &model, &original, date!(2025 - 01 - 02))
            .is_err(),
        "stale valuation date accepted"
    );
    let unaligned = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.05, 0.01).expect("params"),
        7,
        &original,
        as_of,
        swaption.time_to_maturity(as_of).expect("maturity"),
        &[],
    )
    .expect("unaligned model");
    assert!(
        BermudanSwaptionTreeValuator::new(&swaption, &unaligned, &original, as_of).is_err(),
        "unsupported exercise was rounded to a grid node"
    );
    let short = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.05, 0.01).expect("params"),
        30,
        &original,
        as_of,
        times[times.len() - 1] + 0.1,
        &times,
    )
    .expect("short model");
    assert!(
        BermudanSwaptionTreeValuator::new(&swaption, &short, &original, as_of).is_err(),
        "cashflows beyond the prepared horizon were accepted"
    );
}

#[test]
fn m11_hw_greeks_use_the_active_parameters_and_tree_grid() {
    use finstack_quant_valuations::instruments::rates::swaption::BermudanSwaption;
    let as_of = date!(2025 - 01 - 01);
    let mut swaption = BermudanSwaption::example().expect("example");
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.12);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.025);
    swaption
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(70);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::from_zero_rates(
                swaption.get_discount_curve_id().clone(),
                as_of,
                &[(20.0, 0.03)],
                Compounding::Continuous,
                DayCount::Act365F,
                InterpStyle::MonotoneConvex,
                ExtrapolationPolicy::Extend,
            )
            .expect("curve"),
        )
        .expect("insert market curve");
    let base = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::HwSigmaVega],
            PricingOptions::default()
                .with_model(finstack_quant_valuations::pricer::ModelKey::HullWhite1F),
        )
        .expect("risk");
    // Independent converged QuantLib 400x400 FdHullWhiteSwaptionEngine references
    // from `goldens/generators/quantlib/bermudan_hw1f_greeks.py` (delta per unit
    // rate, vega per 0.01 sigma; 1.5% discretization allowance for 70-step tree).
    let ql_delta = 23_759_783.701_993_29;
    let ql_vega = 390_525.741_051_964;
    let delta = base.get_measures()["delta"];
    let vega = base.get_measures()["hw_sigma_vega"];
    assert!(
        (delta - ql_delta).abs() <= 0.015 * ql_delta,
        "70-step delta {delta} vs converged QuantLib FD {ql_delta}"
    );
    assert!(
        (vega - ql_vega).abs() <= 0.015 * ql_vega,
        "70-step vega {vega} vs converged QuantLib FD {ql_vega}"
    );
}

/// Independent QuantLib 400x400 FdHullWhiteSwaptionEngine vega (USD per 0.01
/// absolute sigma) from `goldens/generators/quantlib/bermudan_hw1f_greeks.py`,
/// with 1% lattice-discretization allowance for the 60-step tree.
#[test]
fn bermudan_hw_sigma_vega_uses_absolute_bump() {
    use finstack_quant_valuations::instruments::rates::swaption::BermudanSwaption;
    let as_of = date!(2025 - 01 - 01);
    let sigma = 0.008;
    let mut swaption = BermudanSwaption::example().expect("example");
    swaption.underlying_float_leg.forward_curve_id = swaption.get_discount_curve_id().clone();
    let config = &mut swaption.instrument_pricing_overrides.model_config;
    config.hw1f_mean_reversion = Some(0.05);
    config.hw1f_sigma = Some(sigma);
    config.tree_steps = Some(60);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::from_zero_rates(
                swaption.get_discount_curve_id().clone(),
                as_of,
                &[(20.0, 0.03)],
                Compounding::Continuous,
                DayCount::Act365F,
                InterpStyle::MonotoneConvex,
                ExtrapolationPolicy::Extend,
            )
            .expect("curve"),
        )
        .expect("insert market curve");
    let reported = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::HwSigmaVega],
            PricingOptions::default()
                .with_model(finstack_quant_valuations::pricer::ModelKey::HullWhite1F),
        )
        .expect("risk")
        .get_measures()["hw_sigma_vega"];
    let expected: f64 = 503_741.420_801_676_6;
    assert!(
        (reported - expected).abs() <= 0.01 * expected,
        "hw_sigma_vega: expected {expected} (1% tree tolerance), got {reported}"
    );
}

#[test]
fn b13_unpaid_principal_remains_exposed_to_credit_recovery() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let issue = date!(2024 - 03 - 01);
    let maturity = date!(2025 - 03 - 01); // Saturday; paid on Monday March 3.
    let mut bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("UNPAID".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("D".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.credit_curve_id = Some("H".into());
    if let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| input.frequency = Tenor::annual())
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.day_count = DayCount::Act365F)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Following)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.calendar_id = Some("weekends_only".into()))
            .expect("valid schedule update");
    }
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("D")
                .base_date(maturity)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            HazardCurve::builder("H")
                .base_date(maturity)
                .recovery_rate(0.4)
                .knots([(1.0, 0.2)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        )
        .expect("insert market curve");
    // Two ACT/365F days at 20% hazard, USD 105 survival and 40 recovery.
    let expected = 104.928_806_140_746_69;
    let actual = bond.value(&market, maturity).expect("price").amount();
    assert!(
        (actual - expected).abs() < 1e-8,
        "actual={actual}, expected={expected}"
    );
}
