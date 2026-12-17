use super::build::*;
use super::engine::*;
use super::policy::*;
use super::state::*;
use crate::bond::{Bond, CallPut, CashflowSpec, ReturnFloorKind};
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::FloatingCouponReplayState;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::monte_carlo::pricer::polynomial::PolynomialDegree;
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditPathCheckpoint, RatesCreditTree,
};
use time::Duration;

use crate::bond::CallPutSchedule;
use finstack_quant_core::cashflow::CashFlowParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Tenor};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig,
};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use rust_decimal::Decimal;

fn replay_template(
    tree: &RatesCreditTree,
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<ReplayTemplate> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    ReplayTemplate::new(tree, bond, market, as_of, &schedule)
}

fn price_fixture(
    tree: &RatesCreditTree,
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    config: &BondLsmcConfig,
) -> finstack_quant_core::Result<BondLsmcResult> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    price_bond_lsmc(tree, bond, market, as_of, config, &schedule)
}

#[test]
fn bond_lsmc_requires_two_independent_pricing_estimators() {
    for antithetic in [false, true] {
        for paths in [0, 1, 2] {
            let config = BondLsmcConfig {
                paths,
                antithetic,
                seed: 1,
                oas_bp: 0.0,
                target_ci_half_width: None,
            };
            match config.validate() {
                Ok(()) => assert_eq!(paths, 2),
                Err(error) => {
                    assert!(paths < 2);
                    assert!(error.to_string().contains("independent pricing estimators"));
                }
            }
        }
    }
}

fn synthetic_daily_template(days: usize, with_daily_make_whole: bool) -> ReplayTemplate {
    let states = days + 1;
    let make_whole_claims = if with_daily_make_whole {
        (0..days)
            .map(|decision_index| MakeWholeClaim {
                exercise_step: decision_index,
                decision_index,
                basis_index: 0,
            })
            .collect()
    } else {
        Vec::new()
    };
    let make_whole_bases = if with_daily_make_whole {
        vec![MakeWholeBasis {
            interval_adjustments: vec![1.0; days],
        }]
    } else {
        Vec::new()
    };
    ReplayTemplate {
        times: (0..=days).map(|day| day as f64 / 365.0).collect(),
        step_dates: vec![None; states],
        static_cash: vec![Vec::new(); states],
        balance_events: vec![Vec::new(); states],
        floating: Vec::new(),
        floating_reset_ids: vec![Vec::new(); states],
        floating_accrual_start_ids: vec![Vec::new(); states],
        floating_payment_ids: vec![Vec::new(); states],
        floating_balance_ids: vec![Vec::new(); states],
        static_accruals: Vec::new(),
        static_distributions: vec![Vec::new(); states],
        static_redemption_pik: 0.0,
        exercise: vec![Vec::new(); states],
        decision_steps: (0..=days).collect(),
        initial_outstanding: 100.0,
        redemption_step: Some(days),
        call_friction_cents: 0.0,
        recovery_rate: 0.4,
        return_floor: None,
        historical_distribution_cash: 0.0,
        historical_distribution_target_pv: 0.0,
        make_whole_claims,
        make_whole_bases,
        max_rate_history_steps: 0,
    }
}

fn term_reset_history(as_of: Date) -> finstack_quant_core::market_data::scalars::ScalarTimeSeries {
    use finstack_quant_core::dates::DateExt;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let cal = finstack_quant_core::dates::calendar_by_id_strict("usny").unwrap();
    let reset = as_of.add_business_days(-2, cal).unwrap();
    ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(reset, 0.04)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
}

fn stochastic_test_market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.03_f64).exp()),
            (2.0, (-0.06_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("test discount curve");
    let term_forward = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, (-0.04_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("term forward curve");
    let overnight_forward = ForwardCurve::flat(
        "USD-SOFR",
        as_of,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("overnight forward curve");
    let observed = (1..=35)
        .rev()
        .map(|days| as_of - time::Duration::days(days))
        .filter(|date| {
            !matches!(
                date.weekday(),
                time::Weekday::Saturday | time::Weekday::Sunday
            )
        })
        .map(|d| (d, 0.04))
        .collect();
    let overnight_history = finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        observed,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();
    MarketContext::new()
        .insert_series(term_reset_history(as_of))
        .insert_series(overnight_history)
        .insert(discount)
        .expect("insert market curve")
        .insert(term_forward)
        .expect("insert market curve")
        .insert(overnight_forward)
        .expect("insert market curve")
}

fn stochastic_test_bond(as_of: Date, maturity: Date) -> Bond {
    Bond::builder()
        .id("LSMC_OPTION_ORDERING".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::quarterly(), DayCount::Act365F)
                .expect("finite coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("test bond")
}

fn term_pik_test_bond(as_of: Date, maturity: Date) -> Bond {
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.id = "LSMC_TERM_PIK".into();
    bond.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR-3M"),
        200.0,
        Tenor::semi_annual(),
        DayCount::Act360,
        Some(2),
    )
    .expect("term floating specification");
    bond.quote_compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating constructor returned a non-floating specification");
    };
    spec.coupon_type = CouponType::Pik;
    spec.rate_spec.index_floor_bp = Some(Decimal::from(100));
    spec.rate_spec.all_in_cap_bp = Some(Decimal::from(800));

    bond
}

fn overnight_pik_test_bond(as_of: Date, maturity: Date) -> Bond {
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.id = "LSMC_OVERNIGHT_PIK".into();
    bond.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR"),
        200.0,
        Tenor::quarterly(),
        DayCount::Act360,
        Some(0),
    )
    .expect("overnight floating specification");
    bond.quote_compounding = finstack_quant_core::math::Compounding::QUARTERLY;
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating constructor returned a non-floating specification");
    };
    spec.coupon_type = CouponType::Pik;
    spec.rate_spec.compounding = Some(
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        },
    );
    spec.rate_spec.overnight_basis = Some(DayCount::Act360);
    spec.rate_spec.fixing_calendar_id = Some("weekends_only".into());
    spec.rate_spec.index_floor_bp = Some(Decimal::from(100));
    spec.rate_spec.index_cap_bp = Some(Decimal::from(300));

    bond
}

#[test]
fn overnight_replay_preserves_index_rates_across_curve_clocks() {
    let as_of = time::macros::date!(2024 - 03 - 01);
    let maturity = time::macros::date!(2024 - 03 - 31);
    let tree = stochastic_test_tree(31);
    let bond = overnight_pik_test_bond(as_of, maturity);
    for (day_count, curve_rate) in [
        (DayCount::Act360, 360.0 * (1.0_f64 + 0.04 / 360.0).ln()),
        (DayCount::Act365F, 365.0 * (1.0_f64 + 0.04 / 360.0).ln()),
    ] {
        let forward = ForwardCurve::flat("USD-SOFR", as_of, curve_rate, day_count)
            .expect("equivalent forward curve");
        let market = stochastic_test_market(as_of)
            .insert(forward)
            .expect("insert market curve");
        let template =
            replay_template(&tree, &bond, &market, as_of).expect("overnight replay template");
        let FloatingRateModel::Overnight(model) = &template.floating[0].rate_model else {
            unreachable!("overnight coupon");
        };
        let mut projected = 0;
        for (&observation, source) in &model.sources {
            if let ObservedRateSource::Conditional(source) = source {
                projected += 1;
                let days = if observation.weekday() == time::Weekday::Friday {
                    3
                } else {
                    1
                };
                let expected =
                    ((1.0_f64 + 0.04 / 360.0).powi(days) - 1.0) * 360.0 / f64::from(days);
                assert!(
                    (source.base_index_rate - expected).abs() < 1e-12,
                    "{day_count:?} must preserve the ACT/360 index rate"
                );
            }
        }
        assert!(projected > 0, "regression requires projected observations");
    }
}

#[test]
fn overnight_replay_uses_the_selected_sofr_release_on_monday() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let friday = time::macros::date!(2025 - 01 - 10);
    let monday = time::macros::date!(2025 - 01 - 13);
    let tree = stochastic_test_tree(3);
    let bond = overnight_pik_test_bond(friday, monday);
    let spec = bond.cashflow_spec.floating_coupon_spec().unwrap();
    let discount = stochastic_test_market(monday)
        .get_discount("USD-OIS")
        .unwrap();
    let forward = ForwardCurve::flat("USD-SOFR", friday, 0.06, DayCount::Act360).unwrap();
    let market = MarketContext::new().insert(forward).unwrap();
    let history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(friday, 0.03)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let pending = market.clone().insert_series(history);
    let replay = |snapshot: &MarketContext| {
        build_overnight_coupon(
            &tree,
            snapshot,
            discount.as_ref(),
            monday,
            tree.time_grid().unwrap(),
            (friday, monday),
            spec,
        )
    };
    let rate = |snapshot: &MarketContext| {
        let model = replay(snapshot).unwrap().0;
        let ObservedRateSource::Fixed(rate) = model.sources[&friday] else {
            panic!("the completed Friday–Monday value interval has no future model state");
        };
        rate
    };
    let alpha = 3.0 / 360.0;
    assert!((rate(&pending) - (0.06_f64 * alpha).exp_m1() / alpha).abs() < 1e-12);
    let released = pending
        .with_published_fixings(monday, vec!["USD-SOFR".into()])
        .unwrap();
    assert_eq!(rate(&released), 0.03);
    let missing = market
        .with_published_fixings(monday, vec!["USD-SOFR".into()])
        .unwrap();
    assert!(replay(&missing).is_err());
}

#[test]
fn early_overnight_payment_finishes_published_lookback_carry() {
    let as_of = time::macros::date!(2024 - 03 - 01);
    let maturity = time::macros::date!(2024 - 03 - 31);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(31);
    let mut bond = overnight_pik_test_bond(as_of, maturity);
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating coupon");
    };
    spec.rate_spec.compounding = Some(
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 2,
        },
    );
    spec.coupon_type = CouponType::Cash;
    spec.schedule.business_day_convention = BusinessDayConvention::Preceding;
    spec.schedule.calendar_id = "weekends_only".into();
    let template = replay_template(&tree, &bond, &market, as_of).expect("early-payment template");
    let coupon = &template.floating[0];
    assert_eq!(
        coupon.compiled.period().payment_date,
        time::macros::date!(2024 - 03 - 29)
    );
    assert!(coupon.compiled.period().payment_date < coupon.compiled.period().accrual_end);
    let mut path = Vec::new();
    tree.sample_path_into(41, 0, false, &mut path)
        .expect("path");
    let FloatingRateModel::Overnight(model) = &coupon.rate_model else {
        unreachable!("overnight model");
    };
    let mut full = FloatingCouponReplayState::default();
    coupon
        .compiled
        .capture_notional(&mut full, 100.0)
        .expect("accrual-start notional");
    coupon
        .compiled
        .advance_overnight(&mut full, maturity, |slice| {
            model.sources[&slice.observation_date].rate(&path)
        })
        .expect("full known observations");
    let expected = coupon
        .compiled
        .settle(&full)
        .expect("full coupon")
        .cash_amount;
    let config = BondLsmcConfig {
        paths: 2,
        antithetic: false,
        seed: 41,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    let mut payment = StepReplay::default();
    for step in 0..=coupon.payment_step {
        payment = cursor
            .advance_step(&template, &bond, &path, &config, step)
            .expect("coupon replay");
    }
    let static_cash: f64 = template.static_cash[coupon.payment_step]
        .iter()
        .map(|event| event.amount_at_step)
        .sum();
    assert!((payment.current_cash - static_cash - expected).abs() < 1e-10);
}

#[test]
fn early_overnight_payment_rejects_unknown_fixings_after_payment() {
    let as_of = time::macros::date!(2024 - 03 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(31);
    let mut bond = overnight_pik_test_bond(as_of, time::macros::date!(2024 - 03 - 31));
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating coupon");
    };
    // TARGET closes on Good Friday, so the cash share pays on Thursday while
    // the explicitly weekends-only fixing calendar still requires Friday. A
    // PIK share has no payment: it is dated at its capitalization (record
    // CORE-CONVENTIONS-015 #6), so only the cash payment can precede a fixing.
    spec.schedule.calendar_id = "target2".into();
    spec.schedule.business_day_convention = BusinessDayConvention::Preceding;
    spec.coupon_type = CouponType::Split {
        cash_fraction: Decimal::new(4, 1),
        pik_fraction: Decimal::new(6, 1),
    };
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("preceding payment schedule");
    let pik = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Pik)
        .expect("PIK coupon");
    assert_eq!(
        pik.get_date(),
        pik.get_balance_date().expect("principal row balance date")
    );
    assert_eq!(
        pik.get_balance_date().expect("principal row balance date"),
        time::macros::date!(2024 - 03 - 31)
    );
    let cash = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Floating)
        .expect("cash coupon");
    assert_eq!(cash.get_date(), time::macros::date!(2024 - 03 - 28));
    let error = replay_template(&tree, &bond, &market, as_of)
        .err()
        .expect("unknown Friday fixing must reject early payment");
    assert!(
        error.to_string().contains("observation after payment"),
        "{error}"
    );
}

#[test]
fn past_overnight_payment_retains_only_fully_determined_pending_pik() {
    let issue = time::macros::date!(2024 - 03 - 01);
    let maturity = time::macros::date!(2024 - 03 - 31);
    let tree = stochastic_test_tree(4);
    let mut bond = overnight_pik_test_bond(issue, maturity);
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating coupon");
    };
    // TARGET pays the cash share on Thursday; the weekends-only index still
    // needs a Friday fixing that is unpublished at either the Thursday
    // payment origin or the Friday origin after payment. The PIK share is
    // dated at Sunday's capitalization (record CORE-CONVENTIONS-015 #6).
    spec.schedule.calendar_id = "target2".into();
    spec.schedule.business_day_convention = BusinessDayConvention::Preceding;
    spec.coupon_type = CouponType::Split {
        cash_fraction: Decimal::new(4, 1),
        pik_fraction: Decimal::new(6, 1),
    };
    for as_of in [
        time::macros::date!(2024 - 03 - 28),
        time::macros::date!(2024 - 03 - 29),
    ] {
        let market = stochastic_test_market(as_of);
        let schedule = bond
            .full_cashflow_schedule(&market, as_of)
            .expect("preceding payment schedule");
        let pik = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::Pik)
            .expect("PIK coupon");
        assert_eq!(
            pik.get_date(),
            pik.get_balance_date().expect("principal row balance date")
        );
        assert_eq!(
            pik.get_balance_date().expect("principal row balance date"),
            maturity
        );
        // The pending PIK share capitalizes after the origin, so it is replayed
        // with its unpublished Friday fixing simulated, never frozen.
        let template = replay_template(&tree, &bond, &market, as_of)
            .expect("pending PIK replays its unobserved fixing");
        assert_eq!(template.floating.len(), 1);
        // Only the PIK share is still ahead of the origin: the Thursday cash
        // share settled and must not be paid again at capitalization.
        let coupon = &template.floating[0];
        assert!(!coupon.pays_cash, "as_of {as_of}");
        assert!(coupon.capitalizes);
        assert!(template.floating_payment_ids.iter().all(Vec::is_empty));
        assert_eq!(
            template.floating_balance_ids[coupon.effective_end_step],
            vec![0]
        );
    }

    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating coupon");
    };
    // Friday payment followed by a Saturday origin has only fully observed
    // Friday carry remaining before Sunday's economic capitalization.
    spec.coupon_type = CouponType::Pik;
    spec.schedule.calendar_id = "weekends_only".into();

    let as_of = time::macros::date!(2024 - 03 - 30);
    let fixings = (0..29)
        .map(|day| issue + time::Duration::days(day))
        .filter(|date| {
            !matches!(
                date.weekday(),
                time::Weekday::Saturday | time::Weekday::Sunday
            )
        })
        .map(|date| (date, 0.04))
        .collect();
    let market = stochastic_test_market(as_of).insert_series(
        finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            fixings,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("published business-day fixings"),
    );
    // The PIK row is dated at Sunday's capitalization, after the Saturday
    // origin (record CORE-CONVENTIONS-015 #6), so it replays as a floating
    // coupon whose remaining carry is fully observed: every path capitalizes
    // the same determined amount.
    let template = replay_template(&tree, &bond, &market, as_of)
        .expect("fully determined weekend carry replays pending PIK");
    assert_eq!(template.floating.len(), 1);
    let coupon = &template.floating[0];
    let config = BondLsmcConfig {
        paths: 64,
        antithetic: true,
        seed: 23,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let mut sampled = Vec::new();
    tree.sample_path_into(23, 0, false, &mut sampled)
        .expect("factor path");
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=coupon.effective_end_step {
        cursor
            .advance_step(&template, &bond, &sampled, &config, step)
            .expect("replay through capitalization");
    }
    let pik = cursor.outstanding - 100.0;
    // Sixteen one-day weekday weights, four full Friday weekends, and the
    // last Friday's two-day carry, daily capped at 3%, plus a 2% spread.
    let growth = (1.0_f64 + 0.03 / 360.0).powi(16)
        * (1.0_f64 + 0.03 * 3.0 / 360.0).powi(4)
        * (1.0 + 0.03 * 2.0 / 360.0);
    assert!((pik - 100.0 * (growth - 1.0 + 0.02 * 30.0 / 360.0)).abs() < 1e-10);
}

#[test]
fn term_icma_long_stub_replays_its_original_nominal_grid() {
    let as_of = time::macros::date!(2025 - 01 - 15);
    let maturity = time::macros::date!(2025 - 02 - 28);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(95);
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR-3M"),
        0.0,
        Tenor::monthly(),
        DayCount::ActActIsma,
        Some(0),
    )
    .expect("floating specification");
    bond.cashflow_spec.schedule_mut().stub = finstack_quant_core::dates::StubKind::LongBack;
    let template = replay_template(&tree, &bond, &market, as_of).expect("long stub replay");
    assert_eq!(template.floating.len(), 1);
    let compiled = &template.floating[0].compiled;
    let mut state = FloatingCouponReplayState::default();
    compiled.observe_term(&mut state, 0.06).expect("rate");
    compiled
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    let accrued = compiled
        .accrued_amount(&state, time::macros::date!(2025 - 02 - 22))
        .expect("partial second period");
    assert!((accrued - 6.0 * (1.0 + 7.0 / 28.0) / 12.0).abs() < 1e-12);
}

#[test]
fn term_act365l_balance_segments_replay_the_full_coupon_leap_denominator() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    let as_of = time::macros::date!(2023 - 12 - 01);
    let maturity = time::macros::date!(2024 - 03 - 01);
    let market = stochastic_test_market(as_of);
    // The December 1 fixing settles December 5 and matures March 5.
    let tree = stochastic_test_tree(95);
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.cashflow_spec = CashflowSpec::floating(
        CurveId::new("USD-SOFR-3M"),
        200.0,
        Tenor::quarterly(),
        DayCount::Act365L,
        Some(0),
    )
    .expect("term floating specification");
    bond.quote_compounding = finstack_quant_core::math::Compounding::QUARTERLY;
    bond.cashflow_spec = CashflowSpec::amortizing(
        bond.cashflow_spec,
        AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    time::macros::date!(2023 - 12 - 15),
                    Money::from((50_i64, Currency::USD)),
                ),
                (maturity, Money::from((0_i64, Currency::USD))),
            ],
        },
    );
    let template = replay_template(&tree, &bond, &market, as_of)
        .expect("term segments retain the original ACT/365L denominator");
    assert_eq!(template.floating.len(), 2);
    assert!((template.floating[0].compiled.period().accrual_factor - 14.0 / 366.0).abs() < 1e-12);
    assert!((template.floating[1].compiled.period().accrual_factor - 77.0 / 366.0).abs() < 1e-12);
    let mut path = Vec::new();
    tree.sample_path_into(41, 0, false, &mut path)
        .expect("path");
    let mut expected = 0.0;
    for (coupon, notional) in template.floating.iter().zip([100.0, 50.0]) {
        let FloatingRateModel::Term(source) = &coupon.rate_model else {
            unreachable!("term observation");
        };
        let index_rate = source.rate(&path).expect("term fixing");
        let mut state = FloatingCouponReplayState::default();
        coupon
            .compiled
            .capture_notional(&mut state, notional)
            .expect("segment notional");
        coupon
            .compiled
            .observe_term(&mut state, index_rate)
            .expect("segment fixing");
        expected += coupon
            .compiled
            .settle(&state)
            .expect("segment coupon")
            .cash_amount;
    }
    let config = BondLsmcConfig {
        paths: 2,
        antithetic: false,
        seed: 41,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let payment_step = template.floating[0].payment_step;
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    let mut payment = StepReplay::default();
    for step in 0..=payment_step {
        payment = cursor
            .advance_step(&template, &bond, &path, &config, step)
            .expect("replay");
    }
    let static_cash: f64 = template.static_cash[payment_step]
        .iter()
        .map(|event| event.amount_at_step)
        .sum();
    assert!((payment.current_cash - static_cash - expected).abs() < 1e-10);
}

#[test]
fn segmented_overnight_templates_reject_loss_of_full_coupon_scope() {
    use finstack_quant_cashflows::builder::{
        AmortizationSpec, OvernightIndexConstraintApplication,
    };
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    for application in [
        OvernightIndexConstraintApplication::Daily,
        OvernightIndexConstraintApplication::Period,
    ] {
        let mut bond = overnight_pik_test_bond(as_of, maturity);
        let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
            unreachable!("floating coupon");
        };
        spec.coupon_type = CouponType::Cash;
        spec.rate_spec.overnight_index_constraints = application;
        bond.cashflow_spec = CashflowSpec::amortizing(
            bond.cashflow_spec,
            AmortizationSpec::StepRemaining {
                schedule: vec![
                    (
                        time::macros::date!(2025 - 02 - 01),
                        Money::from((50_i64, Currency::USD)),
                    ),
                    (maturity, Money::from((0_i64, Currency::USD))),
                ],
            },
        );
        let error = replay_template(&tree, &bond, &market, as_of)
            .err()
            .expect("segmented overnight coupon needs original contract metadata");
        assert!(
            error.to_string().contains("segmented overnight coupon"),
            "{error}"
        );
    }
}

#[test]
fn floating_pik_uses_accrual_boundaries_with_lagged_and_early_cash_dates() {
    use finstack_quant_core::dates::BusinessDayConvention;
    for (as_of, maturity, frequency, payment_lag_days, convention, days) in [
        (
            time::macros::date!(2025 - 01 - 15),
            time::macros::date!(2026 - 01 - 15),
            Tenor::semi_annual(),
            2,
            BusinessDayConvention::Unadjusted,
            369,
        ),
        (
            time::macros::date!(2024 - 03 - 01),
            time::macros::date!(2024 - 09 - 01),
            Tenor::quarterly(),
            0,
            BusinessDayConvention::Preceding,
            186,
        ),
    ] {
        let market = stochastic_test_market(as_of);
        let tree = stochastic_test_tree(days);
        let mut bond = term_pik_test_bond(as_of, maturity);
        let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
            unreachable!("floating coupon");
        };
        spec.coupon_type = CouponType::Split {
            cash_fraction: Decimal::new(4, 1),
            pik_fraction: Decimal::new(6, 1),
        };
        spec.schedule.frequency = frequency;
        spec.rate_spec.reset_frequency = frequency;
        spec.schedule.calendar_id = "weekends_only".into();
        spec.schedule.business_day_convention = convention;
        spec.schedule.adjust_accrual_dates = false;
        spec.schedule.payment_lag_days = payment_lag_days;
        let template = replay_template(&tree, &bond, &market, as_of).expect("template");
        let first = &template.floating[0];
        let next = &template.floating[1];
        assert_ne!(first.payment_step, first.effective_end_step);
        assert_eq!(first.effective_end_step, next.accrual_start_step);
        let schedule = bond
            .full_cashflow_schedule(&market, as_of)
            .expect("schedule");
        let first_pik = schedule
            .get_flows()
            .iter()
            .find(|flow| {
                flow.get_kind() == CFKind::Pik
                    && flow.get_balance_date().expect("principal row balance date")
                        == first.compiled.period().accrual_end
            })
            .expect("first PIK")
            .get_principal_delta()
            .expect("PIK delta")
            .amount();
        let first_cash = schedule
            .get_flows()
            .iter()
            .find(|flow| {
                flow.get_kind() == CFKind::Floating
                    && flow.get_date() == first.compiled.period().payment_date
            })
            .expect("first cash coupon")
            .get_amount()
            .amount();
        let mut path = Vec::new();
        tree.sample_path_into(57, 0, false, &mut path)
            .expect("path");
        let config = BondLsmcConfig {
            paths: 2,
            antithetic: false,
            seed: 57,
            oas_bp: 0.0,
            target_ci_half_width: None,
        };
        let mut cursor = ReplayCursor::new(&template).expect("cursor");
        for step in 0..=first.effective_end_step {
            let state = cursor
                .advance_step(&template, &bond, &path, &config, step)
                .expect("replay");
            if step == first.payment_step {
                assert!((state.current_cash - first_cash).abs() < 1e-10);
            }
            if step < first.effective_end_step {
                assert!((cursor.outstanding - 100.0).abs() < 1e-10);
            }
            if first.payment_step <= step && step < first.effective_end_step {
                let date = template.step_dates[step].expect("daily date");
                assert!(
                    template
                        .accrued_state(date, &cursor.floating)
                        .expect("pending accrued PIK")
                        .1
                        > 0.0
                );
            }
        }
        let captured = cursor.floating[1].notional().expect("capture");
        assert!((captured - 100.0 - first_pik).abs() < 1e-10);
        assert_eq!(
            template
                .accrued_state(first.compiled.period().accrual_end, &cursor.floating)
                .expect("capitalized PIK")
                .1,
            0.0
        );
        if first.payment_step > first.effective_end_step {
            let accrued = template
                .accrued_state(first.compiled.period().accrual_end, &cursor.floating)
                .expect("cash pending after PIK capitalization");
            assert!((accrued.0 - first_cash).abs() < 1e-10);
            for step in first.effective_end_step + 1..=first.payment_step {
                let state = cursor
                    .advance_step(&template, &bond, &path, &config, step)
                    .expect("lagged cash replay");
                if step == first.payment_step {
                    assert!((state.current_cash - first_cash).abs() < 1e-10);
                }
            }
        }
        if payment_lag_days == 0 {
            let redemption_step = template.redemption_step.expect("redemption");
            let mut terminal = StepReplay::default();
            for step in first.effective_end_step + 1..=redemption_step {
                terminal = cursor
                    .advance_step(&template, &bond, &path, &config, step)
                    .expect("replay");
            }
            let last_id = template.floating.len() - 1;
            let last = &template.floating[last_id];
            assert!(redemption_step < last.effective_end_step);
            let pending = last
                .compiled
                .settle(&cursor.floating[last_id])
                .expect("locked PIK")
                .pik_amount;
            let snapshot = template
                .decision_snapshot(
                    &bond,
                    redemption_step,
                    &path,
                    terminal,
                    &cursor.floating,
                    None,
                )
                .expect("redemption snapshot");
            assert!((snapshot.hold_redemption - cursor.outstanding - pending).abs() < 1e-10);
            assert_eq!(
                template
                    .accrued_state(last.compiled.period().payment_date, &cursor.floating)
                    .expect("accrued")
                    .1,
                0.0
            );
        }
    }
}

#[test]
fn scheduled_amortization_reduces_balance_before_lagged_cash_settlement() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::dates::BusinessDayConvention;
    let as_of = time::macros::date!(2025 - 01 - 15);
    let maturity = time::macros::date!(2026 - 01 - 15);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(369);
    let mut bond = stochastic_test_bond(as_of, maturity);
    let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec else {
        unreachable!("fixed coupon");
    };
    spec.schedule.calendar_id = "weekends_only".into();
    spec.schedule.business_day_convention = BusinessDayConvention::Unadjusted;
    spec.schedule.adjust_accrual_dates = false;
    spec.schedule.payment_lag_days = 2;
    bond.cashflow_spec = CashflowSpec::amortizing(
        bond.cashflow_spec,
        AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: Decimal::new(25, 2),
        },
    );
    let template = replay_template(&tree, &bond, &market, as_of).expect("template");
    let effective = time::macros::date!(2025 - 04 - 15);
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let repayment = schedule
        .get_flows()
        .iter()
        .find(|flow| {
            flow.get_kind() == CFKind::Amortization
                && flow.get_balance_date().expect("principal row balance date") == effective
        })
        .expect("first repayment");
    assert!(repayment.get_date() > effective);
    let effective_step =
        exact_grid_step(&template.times, as_of, effective).expect("effective step");
    let cash_step =
        exact_grid_step(&template.times, as_of, repayment.get_date()).expect("cash step");
    assert_eq!(template.balance_events[effective_step][0].delta, -25.0);
    assert!(template.balance_events[cash_step].is_empty());
    let mut path = Vec::new();
    tree.sample_path_into(59, 0, false, &mut path)
        .expect("path");
    let config = BondLsmcConfig {
        paths: 2,
        antithetic: false,
        seed: 59,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=effective_step {
        cursor
            .advance_step(&template, &bond, &path, &config, step)
            .expect("replay");
    }
    assert_eq!(cursor.outstanding, 75.0);
}

#[test]
fn explicit_principal_delta_preserves_movements_paid_on_redemption_date() {
    let issue = time::macros::date!(2025 - 01 - 01);
    let effective = time::macros::date!(2025 - 04 - 15);
    let payment = time::macros::date!(2025 - 04 - 17);
    let bond = stochastic_test_bond(issue, payment);
    let draw = CashFlowParams::new(
        payment,
        None,
        Money::from((-10_i64, Currency::USD)),
        CFKind::Notional,
        0.0,
        None,
    )
    .with_principal(Money::from((25_i64, Currency::USD)), effective)
    .build()
    .expect("valid cashflow");
    let redemption = {
        let cash = Money::from((125_i64, Currency::USD));
        CashFlowParams::new(payment, None, cash, CFKind::Notional, 0.0, None)
            .with_principal(cash.checked_neg(), payment)
            .build()
            .expect("valid cashflow")
    };
    assert!(!is_terminal_redemption(&draw, Some(payment)));
    assert!(is_terminal_redemption(&redemption, Some(payment)));
    assert_eq!(static_balance_delta(&draw, false), Some(25.0));
    assert_eq!(
        scheduled_outstanding_after(&bond, &[draw.clone(), redemption], effective, Some(payment))
            .expect("balance"),
        125.0
    );
    let issue_draw = CashFlowParams {
        date: issue,
        principal_date: Some(issue),
        ..CashFlowParams::from(&draw)
    }
    .build()
    .expect("valid cashflow");
    assert_eq!(
        scheduled_outstanding_after(&bond, &[issue_draw], issue, Some(payment))
            .expect("issue draw"),
        125.0
    );
}

#[test]
fn stochastic_floating_pik_with_amortization_rejects_projected_balance_targets() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2026 - 01 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(366);
    let mut bond = term_pik_test_bond(as_of, maturity);
    bond.cashflow_spec = CashflowSpec::amortizing(
        bond.cashflow_spec,
        AmortizationSpec::StepRemaining {
            schedule: vec![(
                time::macros::date!(2025 - 07 - 01),
                Money::from((80_i64, Currency::USD)),
            )],
        },
    );
    let error = replay_template(&tree, &bond, &market, as_of)
        .err()
        .expect("unsupported dynamic target");
    assert!(
        error
            .to_string()
            .contains("stochastic floating PIK with amortization"),
        "{error}"
    );
}

#[test]
fn fixed_accrued_act365l_retains_the_full_coupon_leap_year_denominator() {
    let start = time::macros::date!(2023 - 12 - 01);
    let end = time::macros::date!(2024 - 03 - 01);
    let query = time::macros::date!(2023 - 12 - 15);
    let context = DayCountContext {
        frequency: Some(Tenor::quarterly()),
        coupon_period: Some((start, end)),
        ..DayCountContext::default()
    };
    let full = DayCount::Act365L
        .year_fraction(start, end, context)
        .expect("full coupon");
    let partial = DayCount::Act365L
        .year_fraction(start, query, context)
        .expect("partial coupon");
    assert!((full - 91.0 / 366.0).abs() < 1e-14);
    assert!((partial - 14.0 / 366.0).abs() < 1e-14);
    let mut template = synthetic_daily_template(1, false);
    template.static_accruals.push(AccrualClaim {
        start,
        end,
        payment: end,
        day_count: DayCount::Act365L,
        day_count_context: context,
        amount: 100.0 * 0.1 * full,
        pik: false,
    });
    let accrued = template
        .accrued_state(query, &[])
        .expect("fixed accrued claim");
    assert!((accrued.0 - 100.0 * 0.1 * 14.0 / 366.0).abs() < 1e-14);
    assert_eq!(accrued.1, 0.0);
}

fn stochastic_test_tree(days: usize) -> RatesCreditTree {
    let times = (0..=days).map(|day| day as f64 / 365.0).collect::<Vec<_>>();
    let discount_factors = times
        .iter()
        .map(|time| (-0.03 * time).exp())
        .collect::<Vec<_>>();
    let survival_probabilities = times
        .iter()
        .map(|time| (-0.02 * time).exp())
        .collect::<Vec<_>>();
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: days,
        rate_vol: 0.02,
        hazard_vol: 0.03,
        correlation: -0.25,
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times,
        discount_factors,
        survival_probabilities,
        recovery_rate: 0.4,
    })
    .expect("rates-credit calibration");
    tree
}

#[test]
fn quadratic_interaction_policy_recovers_surface() {
    let mut features = Vec::new();
    let mut responses = Vec::new();
    for left in -3..=3 {
        for right in -3..=3 {
            let x = left as f64 / 2.0;
            let y = right as f64 / 3.0;
            let mut row = [0.0; FEATURE_COUNT];
            row[0] = x;
            row[1] = y;
            features.push(row);
            responses.push(4.0 + 2.0 * x - 3.0 * y + 0.5 * x * x + 1.25 * x * y);
        }
    }
    let policy = fit_policy(&features, &responses).expect("quadratic policy");
    let mut probe = [0.0; FEATURE_COUNT];
    probe[0] = 0.7;
    probe[1] = -0.4;
    let expected = 4.0 + 2.0 * 0.7 - 3.0 * -0.4 + 0.5 * 0.7_f64.powi(2) + 1.25 * 0.7 * -0.4;
    let actual = policy.predict(&probe).expect("finite prediction");
    assert!((actual - expected).abs() < 1.0e-10);
}

#[test]
fn bond_policy_cubic_refinement_recovers_nonquadratic_continuation() {
    let mut features = Vec::new();
    let mut responses = Vec::new();
    for left in -3..=3 {
        for right in -3..=3 {
            let x = left as f64 / 2.0;
            let y = right as f64 / 2.5;
            let mut row = [0.0; FEATURE_COUNT];
            row[0] = x;
            row[1] = y;
            features.push(row);
            responses.push(10.0 + 0.7 * x.powi(3) - 0.4 * x * y.powi(2) + 0.2 * y);
        }
    }
    let quadratic = RegressionPolicy::fit(&features, &responses, PolynomialDegree::Quadratic)
        .expect("quadratic bond policy");
    let cubic = RegressionPolicy::fit(&features, &responses, PolynomialDegree::Cubic)
        .expect("cubic bond policy refinement");
    let mut quadratic_error = 0.0;
    let mut cubic_error = 0.0;
    for (x, y) in [
        (0.35_f64, -0.55_f64),
        (0.9, 0.45),
        (-1.1, 0.2),
        (0.15, 1.05),
    ] {
        let mut row = [0.0; FEATURE_COUNT];
        row[0] = x;
        row[1] = y;
        let expected = 10.0 + 0.7 * x.powi(3) - 0.4 * x * y.powi(2) + 0.2 * y;
        quadratic_error +=
            (quadratic.predict(&row).expect("quadratic prediction") - expected).powi(2);
        cubic_error += (cubic.predict(&row).expect("cubic prediction") - expected).powi(2);
    }
    assert!(cubic_error < 1.0e-20, "cubic error={cubic_error}");
    assert!(
        cubic_error < quadratic_error * 1.0e-8,
        "cubic refinement must improve the same bond continuation sample: cubic={cubic_error}, quadratic={quadratic_error}"
    );
}

#[test]
fn constant_features_drop_to_intercept_without_realized_fallback() {
    let features = vec![[1.0; FEATURE_COUNT]; 8];
    let responses = vec![2.0, 4.0, 3.0, 5.0, 1.0, 7.0, 6.0, 4.0];
    let policy = fit_policy(&features, &responses).expect("intercept policy");
    assert_eq!(policy.num_terms(), 1);
    assert!((policy.predict(&[1.0; FEATURE_COUNT]).expect("prediction") - 4.0).abs() < 1e-12);
}

#[test]
fn put_precedes_call_and_incompatible_barriers_are_rejected_upstream() {
    let snapshot = DecisionSnapshot {
        step: 1,
        features: [0.0; FEATURE_COUNT],
        current_cash: 5.0,
        hold_redemption: 0.0,
        call: Some(105.0),
        put: Some(100.0),
        friction: 0.0,
        a_to_next: 1.0,
        b_to_next: 0.0,
    };
    assert_eq!(snapshot.exercise_value(90.0, 90.0), 100.0);
    assert_eq!(snapshot.exercise_value(110.0, 110.0), 105.0);
    assert_eq!(snapshot.exercise_value(102.0, 102.0), 102.0);
}

#[test]
fn antithetic_budget_counts_independent_estimators() {
    assert_eq!(simulated_path_count(20_000, true).expect("count"), 40_000);
    assert_eq!(simulated_path_count(20_000, false).expect("count"), 20_000);
}

#[test]
fn default_daily_training_budget_is_time_blocked_without_path_truncation() {
    let template = synthetic_daily_template(3_650, true);
    let physical_paths = simulated_path_count(DEFAULT_BOND_LSMC_PATHS, true).expect("count");
    // ⌈√3650⌉ = 61 decisions per block.
    let block_len = training_block_len(3_650);
    let boundaries = training_boundaries(&template, physical_paths).expect("boundaries");
    assert_eq!(block_len, 61);
    assert_eq!(boundaries.len(), 3_650_usize.div_ceil(61) + 1);
    assert_eq!(boundaries.first(), Some(&0));
    assert_eq!(boundaries.last(), Some(&3_650));
    assert_eq!(physical_paths, 40_000);
}

#[test]
fn stochastic_option_ordering_is_reproducible_with_exact_stage_counts() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let exercise = time::macros::date!(2025 - 02 - 15);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let bullet = stochastic_test_bond(as_of, maturity);
    let mut callable = bullet.clone();
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 80.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let mut puttable = bullet.clone();
    puttable.call_put = Some(CallPutSchedule {
        calls: Vec::new(),
        puts: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 120.0,
            make_whole: None,
        }],
    });
    let config = BondLsmcConfig {
        paths: 128,
        antithetic: true,
        seed: 0x5eed_cafe,
        oas_bp: 17.0,
        target_ci_half_width: None,
    };
    let bullet_result = price_fixture(&tree, &bullet, &market, as_of, &config).expect("bullet");
    let call_result = price_fixture(&tree, &callable, &market, as_of, &config).expect("callable");
    let repeated_call =
        price_fixture(&tree, &callable, &market, as_of, &config).expect("repeated callable");
    let put_result = price_fixture(&tree, &puttable, &market, as_of, &config).expect("puttable");
    let bullet_value = bullet_result.estimate.mean.amount();
    let call_value = call_result.estimate.mean.amount();
    let put_value = put_result.estimate.mean.amount();
    assert!(
        call_value < bullet_value,
        "issuer call must lower value: call={call_value}, bullet={bullet_value}"
    );
    assert!(
        bullet_value < put_value,
        "holder put must raise value: bullet={bullet_value}, put={put_value}"
    );
    assert_eq!(
        call_value,
        repeated_call.estimate.mean.amount(),
        "fixed seed and grid must reproduce the fitted-policy estimate"
    );
    assert_eq!(bullet_result.training_paths, 0);
    assert_eq!(call_result.training_paths, 128);
    assert_eq!(call_result.training_simulated_paths, 256);
    assert_eq!(call_result.pricing_simulated_paths, 256);
    assert_eq!(put_result.training_paths, 128);
}

#[test]
fn captured_bond_redemption_distinguishes_proceeds_from_exercise_rights() {
    use finstack_quant_models::capture::CapturedPath;
    for (call, put, kind, proceeds, alternative) in [
        (None, None, "redemption", 100.0, None),
        (Some(110.), None, "redemption", 100.0, Some(110.)),
        (None, Some(95.), "redemption", 100.0, Some(95.)),
        (Some(110.), Some(95.), "redemption", 100.0, None),
        (Some(110.), Some(111.), "put", 111.0, Some(111.)),
        (Some(110.), Some(112.), "call", 110.0, Some(110.)),
    ] {
        let record = PathRecord {
            snapshots: vec![DecisionSnapshot {
                step: 1,
                features: [0.; FEATURE_COUNT],
                current_cash: 5.,
                hold_redemption: 100.,
                call,
                put,
                friction: 1.,
                a_to_next: 0.,
                b_to_next: 0.,
            }],
        };
        let mut decisions = Vec::new();
        let value = value_with_policy(&record, &[None], Some(&mut decisions)).unwrap();
        assert_eq!(value, proceeds + 5.);
        assert_eq!(value, value_with_policy(&record, &[None], None).unwrap());
        let mut path = CapturedPath::new(0);
        decisions[0].record_events(&mut path, 1., value);
        let action = path.events.last().unwrap();
        assert_eq!(action.kind, kind);
        assert_eq!(action.value, Some(value));
        assert_eq!(action.continuation, Some(100.));
        assert_eq!(action.exercise, alternative);
        let right = |kind: &str| path.events.iter().find(|event| event.kind == kind);
        assert_eq!(right("put_alternative").and_then(|e| e.exercise), put);
        let issuer = right("call_threshold");
        assert_eq!(issuer.and_then(|e| e.exercise), call);
        assert_eq!(issuer.and_then(|e| e.value), call.map(|price| price + 1.));
        assert_eq!(
            issuer.and_then(|e| e.continuation),
            call.map(|_| put.map_or(100., |price| price.max(100.)))
        );
    }
}

fn assert_captured_bond_pv(path: &finstack_quant_models::capture::CapturedPath) {
    let mut total = 0.;
    let mut recovery = 0.;
    for flow in &path.cashflows {
        let pv = flow.amount.amount() * flow.discount_factor.expect("applied discount");
        total += pv;
        if flow.component == "expected_recovery" {
            assert_eq!(flow.payment_date, None);
            assert_eq!(flow.payment_time, None);
            recovery += pv;
        }
    }
    assert!(recovery > 0.);
    assert!((path.outcomes["recovery_pv"] - recovery).abs() < 1e-10);
    assert!((total - path.pv).abs() < 1e-10, "{total} != {}", path.pv);
}

#[test]
fn captured_bond_pricing_legs_follow_the_frozen_policy_only() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, TreeWindow, with_capture};
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut bond = stochastic_test_bond(as_of, time::macros::date!(2025 - 04 - 01));
    let exercise = time::macros::date!(2025 - 02 - 15);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 80.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let config = BondLsmcConfig {
        paths: 128,
        antithetic: true,
        seed: 0x5eed_cafe,
        oas_bp: 17.0,
        target_ci_half_width: None,
    };
    let price = || price_fixture(&tree, &bond, &market, as_of, &config);
    let expected = price().expect("base");
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(5, 314).with_payoffs()),
        tree: Some(TreeWindow::default()),
    };
    let (actual, capture) = with_capture(Some(&request), price).expect("captured");
    assert_eq!(actual.estimate.mean, expected.estimate.mean);
    assert_eq!(actual.estimate.stderr, expected.estimate.stderr);
    let capture = capture.expect("requested");
    assert_eq!(capture.error, None);
    let topology = capture.tree.expect("lattice");
    assert_eq!(topology.total_steps, 90);
    assert_eq!(topology.nodes.len(), 55);
    assert_eq!(topology.edges.len(), 120);
    assert!(
        topology
            .nodes
            .iter()
            .all(|n| n.value.is_none() && n.decision.is_none())
    );
    let data = capture.paths.expect("held-out paths");
    assert_eq!(data.parameters["recovery_rate"], 0.4);
    assert_eq!(data.num_paths_total, actual.pricing_simulated_paths);
    assert_eq!(data.paths.len(), 5);
    for path in &data.paths {
        assert_captured_bond_pv(path);
        assert_eq!(path.partner, Some(path.path_id ^ 1));
        let event = path.events.last().expect("exercise");
        assert_eq!(event.kind, "call");
        assert_eq!(event.step, 45);
        assert_eq!(path.termination_step, Some(45));
        assert_eq!(path.dates[45], Some(exercise));
        assert_eq!(path.times.len(), 46);
        assert_eq!(path.times[45], event.time);
        assert_eq!(
            path.cashflows
                .last()
                .expect("exercise proceeds")
                .payment_date,
            Some(exercise)
        );
        assert_eq!(path.payoffs.last().copied().flatten(), path.settlement);
    }
}

#[test]
fn captured_bond_coupon_and_redemption_stay_separate_on_the_same_date() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = time::macros::date!(2025 - 01 - 15);
    let maturity = time::macros::date!(2026 - 01 - 15);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(365);
    let config = BondLsmcConfig {
        paths: 8,
        antithetic: false,
        seed: 902,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let request = CaptureRequest {
        paths: Some(PathRequest {
            states: false,
            ..PathRequest::all()
        }),
        tree: None,
    };
    let mut floater = term_pik_test_bond(as_of, maturity);
    if let CashflowSpec::Floating(spec) = &mut floater.cashflow_spec {
        spec.coupon_type = CouponType::Cash;
        spec.schedule.calendar_id = "weekends_only".into();
        spec.schedule.business_day_convention = BusinessDayConvention::Unadjusted;
    }
    for (bond, kind) in [
        (floater, "floating"),
        (stochastic_test_bond(as_of, maturity), "fixed"),
    ] {
        let price = || price_fixture(&tree, &bond, &market, as_of, &config);
        let expected = price().expect("base price");
        let (actual, capture) = with_capture(Some(&request), price).expect("captured");
        assert_eq!(actual.estimate.mean, expected.estimate.mean);
        let paths = capture
            .expect("capture requested")
            .paths
            .expect("full exports");
        assert!(paths.is_complete());
        for path in paths.paths {
            assert_captured_bond_pv(&path);
            assert_eq!(path.events.last().unwrap().exercise, None);
            assert!(path.states.is_empty());
            let due: Vec<_> = path
                .cashflows
                .iter()
                .filter(|flow| flow.payment_date == Some(maturity))
                .map(|flow| flow.component.as_str())
                .collect();
            assert_eq!(due, [kind, "redemption"]);
        }
    }
}

#[test]
fn issue_date_initial_exchange_does_not_double_replay_outstanding() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let bond = stochastic_test_bond(as_of, maturity);
    let template = replay_template(&tree, &bond, &market, as_of).expect("template");
    assert_eq!(template.initial_outstanding, 100.0);
    let config = BondLsmcConfig {
        paths: 1,
        antithetic: false,
        seed: 1,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let mut path = Vec::new();
    tree.sample_path_into(1, 0, false, &mut path)
        .expect("factor path");
    let replay = template
        .replay(
            &bond,
            &path,
            &config,
            None,
            &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("product replay");
    assert_eq!(replay.snapshots[0].features[2], 100.0);
}

#[test]
fn term_reset_base_forward_uses_discount_curve_date_axis() {
    let curve_base = time::macros::date!(2024 - 01 - 01);
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2026 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.02_f64).exp()),
            (2.0, (-0.08_f64).exp()),
            (3.0, (-0.17_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("shifted-base test discount curve");
    let term_forward = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, (-0.04_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("term forward curve");
    let market = MarketContext::new()
        .insert_series(term_reset_history(as_of))
        .insert(discount.clone())
        .expect("insert market curve")
        .insert(term_forward)
        .expect("insert market curve");
    let tree = stochastic_test_tree(366);
    let bond = term_pik_test_bond(as_of, maturity);
    let template = replay_template(&tree, &bond, &market, as_of).expect("template");
    let coupon = template
        .floating
        .iter()
        .find(|coupon| coupon.reset_step > 0)
        .expect("future term coupon");
    let FloatingRateModel::Term(ObservedRateSource::Conditional(rate)) = &coupon.rate_model else {
        panic!("future reset should carry a conditional rate");
    };
    // The June 27 fixing settles July 1 and quotes the three months to October 1.
    let effective = time::macros::date!(2025 - 07 - 01);
    let maturity = time::macros::date!(2025 - 10 - 01);
    let observation_end_step = exact_grid_step(&template.times, as_of, maturity).unwrap();
    let expected_df = discount.df_between_dates(effective, maturity).unwrap();
    let expected_alpha = (maturity - effective).whole_days() as f64 / 360.0;
    assert!((rate.accrual - expected_alpha).abs() < 1e-14);
    let expected_forward = (1.0 / expected_df - 1.0) / rate.accrual;
    assert!(
        (rate.base_discount_forward - expected_forward).abs() < 1.0e-14,
        "base forward must use discount-curve dates: actual={}, expected={expected_forward}",
        rate.base_discount_forward
    );

    let old_time_axis_df = discount
        .df(template.times[observation_end_step])
        .expect("df")
        / discount.df(template.times[coupon.reset_step]).expect("df");
    let old_time_axis_forward = (1.0 / old_time_axis_df - 1.0) / rate.accrual;
    assert!(
        (rate.base_discount_forward - old_time_axis_forward).abs() > 0.02,
        "fixture must distinguish curve-relative time from the valuation grid"
    );
}

#[test]
fn lagged_term_reset_uses_curve_tenor_and_captures_post_pik_start_balance() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2026 - 01 - 01);
    let market = stochastic_test_market(as_of);
    // New Year's Day adjusts the final payment to 2026-01-02, so the
    // calibrated daily grid must extend one day past contractual maturity.
    let tree = stochastic_test_tree(366);
    let bullet = term_pik_test_bond(as_of, maturity);
    let template = replay_template(&tree, &bullet, &market, as_of).expect("template");
    let (coupon_id, coupon) = template
        .floating
        .iter()
        .enumerate()
        .find(|(_, coupon)| coupon.accrual_start_step > 0)
        .expect("future term coupon");
    assert!(coupon.reset_step < coupon.accrual_start_step);
    let times = tree.time_grid().unwrap();
    let start = time::macros::date!(2025 - 07 - 01);
    let end = time::macros::date!(2025 - 10 - 01);
    let observation_start = exact_grid_step(times, as_of, start).unwrap();
    let observation_end = exact_grid_step(times, as_of, end).unwrap();
    assert!(observation_end < coupon.payment_step);
    let FloatingRateModel::Term(ObservedRateSource::Conditional(rate)) = &coupon.rate_model else {
        panic!("future reset should carry a conditional rate");
    };
    assert!((rate.accrual - (end - start).whole_days() as f64 / 360.0).abs() < 1e-14);
    let starts = tree
        .conditional_discount_factors(coupon.reset_step, observation_start)
        .unwrap();
    let ends = tree
        .conditional_discount_factors(coupon.reset_step, observation_end)
        .unwrap();
    let expected: Vec<_> = ends
        .iter()
        .zip(starts)
        .map(|(end, start)| end / start)
        .collect();
    assert_eq!(rate.conditional_discount_factors, expected);

    let schedule = bullet
        .full_cashflow_schedule(&market, as_of)
        .expect("deterministic schedule");
    let first_pik = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Pik)
        .min_by_key(|flow| flow.get_date())
        .expect("first PIK coupon")
        .get_principal_delta()
        .expect("PIK delta")
        .amount();
    let expected_start_balance = 100.0 + first_pik;
    let mut sampled = Vec::new();
    tree.sample_path_into(23, 0, false, &mut sampled)
        .expect("factor path");
    let config = BondLsmcConfig {
        paths: 64,
        antithetic: true,
        seed: 23,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=coupon.accrual_start_step {
        cursor
            .advance_step(&template, &bullet, &sampled, &config, step)
            .expect("forward replay");
    }
    let captured = cursor.floating[coupon_id]
        .notional()
        .expect("second coupon notional");
    assert!(
        (captured - expected_start_balance).abs() < 1.0e-10,
        "the prior PIK coupon must capitalize before the next coupon captures notional: captured={captured}, expected={expected_start_balance}"
    );

    let mut callable = bullet.clone();
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: time::macros::date!(2025 - 08 - 15),
            end: time::macros::date!(2025 - 08 - 15),
            price_pct_of_par: 80.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let bullet_value = price_fixture(&tree, &bullet, &market, as_of, &config)
        .expect("term PIK bullet")
        .estimate
        .mean
        .amount();
    let call_value = price_fixture(&tree, &callable, &market, as_of, &config)
        .expect("callable term PIK bond")
        .estimate
        .mean
        .amount();
    assert!(
        call_value < bullet_value,
        "mid-period call must reduce stochastic term PIK value: call={call_value}, bullet={bullet_value}"
    );
}

#[test]
fn overnight_pik_replays_daily_caps_and_mid_accrual_exercise_state() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 07 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(181);
    let capped = overnight_pik_test_bond(as_of, maturity);
    let mut uncapped = capped.clone();
    let CashflowSpec::Floating(uncapped_spec) = &mut uncapped.cashflow_spec else {
        unreachable!("expected floating coupon");
    };
    uncapped_spec.rate_spec.index_cap_bp = None;
    let config = BondLsmcConfig {
        paths: 64,
        antithetic: true,
        seed: 0x0a11_ce55,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let capped_template = replay_template(&tree, &capped, &market, as_of).expect("capped template");
    let uncapped_template =
        replay_template(&tree, &uncapped, &market, as_of).expect("uncapped template");
    let mut sampled = Vec::new();
    tree.sample_path_into(41, 0, false, &mut sampled)
        .expect("factor path");
    let capped_path = capped_template
        .replay(
            &capped,
            &sampled,
            &config,
            None,
            &ReplayTerms::new(&capped_template, &tree, &capped, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("capped overnight replay");
    let uncapped_path = uncapped_template
        .replay(
            &uncapped,
            &sampled,
            &config,
            None,
            &ReplayTerms::new(&uncapped_template, &tree, &uncapped, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("uncapped overnight replay");
    assert!(
        capped_path
            .snapshots
            .last()
            .expect("terminal")
            .hold_redemption
            < uncapped_path
                .snapshots
                .last()
                .expect("terminal")
                .hold_redemption,
        "daily index cap must reduce PIK capitalization on the same overnight path"
    );

    let mut callable = capped.clone();
    let exercise = time::macros::date!(2025 - 02 - 14);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 90.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let callable_template =
        replay_template(&tree, &callable, &market, as_of).expect("callable template");
    let callable_path = callable_template
        .replay(
            &callable,
            &sampled,
            &config,
            None,
            &ReplayTerms::new(&callable_template, &tree, &callable, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("callable overnight replay");
    let exercise_step =
        exact_grid_step(tree.time_grid().expect("times"), as_of, exercise).expect("exercise step");
    let exercise_snapshot = callable_path
        .snapshots
        .iter()
        .find(|snapshot| snapshot.step == exercise_step)
        .expect("mid-accrual snapshot");
    assert!(
        exercise_snapshot.features[5] > 0.0,
        "overnight PIK must carry partial daily accrual into the exercise state"
    );
    let capped_value = price_fixture(&tree, &capped, &market, as_of, &config)
        .expect("overnight PIK bullet")
        .estimate
        .mean
        .amount();
    let call_value = price_fixture(&tree, &callable, &market, as_of, &config)
        .expect("callable overnight PIK")
        .estimate
        .mean
        .amount();
    assert!(
        call_value < capped_value,
        "mid-accrual call must reduce stochastic overnight PIK value: call={call_value}, bullet={capped_value}"
    );
}

#[test]
fn fixed_budget_rejects_unmet_final_confidence_target() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let bond = stochastic_test_bond(as_of, maturity);
    let config = BondLsmcConfig {
        paths: 32,
        antithetic: true,
        seed: 11,
        oas_bp: 0.0,
        target_ci_half_width: Some(f64::MIN_POSITIVE),
    };
    let error = price_fixture(&tree, &bond, &market, as_of, &config)
        .expect_err("a finite stochastic sample cannot satisfy a near-zero CI target");
    assert!(
        error.to_string().contains("exhausted its fixed budget"),
        "unexpected error: {error}"
    );
}

#[test]
fn state_dependent_right_on_nonfirst_path_still_requires_a_policy() {
    let snapshot = |step, call| DecisionSnapshot {
        step,
        features: [0.0; FEATURE_COUNT],
        current_cash: 0.0,
        hold_redemption: 0.0,
        call,
        put: None,
        friction: 0.0,
        a_to_next: 1.0,
        b_to_next: 0.0,
    };
    // Path-major layout: path 0 has no right at either local decision;
    // path 1 has a state-dependent call only at local decision 0.
    let snapshots = vec![
        snapshot(1, None),
        snapshot(2, None),
        snapshot(1, Some(95.0)),
        snapshot(2, None),
    ];
    assert!(
        block_requires_policy(&snapshots, 2, 2, 0).expect("policy scan"),
        "a right on any training path must trigger regression"
    );
    assert!(!block_requires_policy(&snapshots, 2, 2, 1).expect("policy scan"));
}

#[test]
fn stochastic_maturity_make_whole_uses_contractual_floor_without_training_target() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: maturity,
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: Some(crate::bond::MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-OIS"),
                spread_bp: 25.0,
            }),
        }],
        puts: Vec::new(),
    });
    let template = replay_template(&tree, &bond, &market, as_of).expect("template");
    assert!(
        template.make_whole_claims.is_empty(),
        "terminal make-whole has no later reference cashflows to regress"
    );
    let config = BondLsmcConfig {
        paths: 32,
        antithetic: true,
        seed: 91,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let result =
        price_fixture(&tree, &bond, &market, as_of, &config).expect("maturity make-whole price");
    assert!(result.estimate.mean.amount().is_finite());
    assert_eq!(result.make_whole_training_paths, 0);
}

#[test]
fn rolled_maturity_make_whole_retains_later_reference_cash() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    // Saturday contractual maturity rolls the holder payment to Monday.
    let maturity = time::macros::date!(2025 - 03 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(61);
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: maturity,
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: Some(crate::bond::MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-OIS"),
                spread_bp: 25.0,
            }),
        }],
        puts: Vec::new(),
    });
    let template = replay_template(&tree, &bond, &market, as_of).expect("template");
    assert_eq!(template.make_whole_claims.len(), 1);
    let redemption_step = template.redemption_step.expect("rolled redemption step");
    assert!(template.make_whole_claims[0].exercise_step < redemption_step);

    let config = BondLsmcConfig {
        paths: 16,
        antithetic: true,
        seed: 92,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let result = price_fixture(&tree, &bond, &market, as_of, &config)
        .expect("rolled-maturity make-whole price");
    assert!(result.estimate.mean.amount().is_finite());
    assert_eq!(result.make_whole_training_paths, 16);
    assert_eq!(result.make_whole_training_simulated_paths, 32);
}

#[test]
fn option_bearing_custom_cashflows_are_rejected_before_replay() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 04 - 01);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(90);
    let mut bond = stochastic_test_bond(as_of, maturity);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: time::macros::date!(2025 - 02 - 15),
            end: time::macros::date!(2025 - 02 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.custom_cashflows = Some(
        bond.full_cashflow_schedule(&market, as_of)
            .expect("canonical schedule"),
    );
    let config = BondLsmcConfig {
        paths: 8,
        antithetic: true,
        seed: 5,
        oas_bp: 0.0,
        target_ci_half_width: None,
    };
    let error = price_fixture(&tree, &bond, &market, as_of, &config)
        .expect_err("custom optional schedule must be rejected");
    assert!(
        error.to_string().contains("custom cashflows"),
        "unexpected error: {error}"
    );
}

#[test]
fn two_time_blocks_match_full_replay_at_cash_amortization_exercise_boundary() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 01 - 05);
    let bond = stochastic_test_bond(as_of, maturity);
    let tree = stochastic_test_tree(4);
    let mut template = synthetic_daily_template(4, false);
    template.step_dates = (0_i64..=4)
        .map(|offset| as_of.checked_add(Duration::days(offset)))
        .collect();
    template.decision_steps = vec![0, 2, 4];
    template.static_cash[2].push(CashEvent {
        kind: CFKind::Fixed,
        amount_at_step: 15.0,
        event_minus_step: 0.0,
    });
    template.static_cash[4].push(CashEvent {
        kind: CFKind::Fixed,
        amount_at_step: 4.0,
        event_minus_step: 0.0,
    });
    template.balance_events[2].push(BalanceEvent { delta: -10.0 });
    template.exercise[2].push(ExerciseDate {
        date: time::macros::date!(2025 - 01 - 03),
        calls: vec![ExerciseCall {
            price_pct_of_par: 90.0,
            make_whole: None,
        }],
        puts: Vec::new(),
        return_floor: false,
    });
    let config = BondLsmcConfig {
        paths: 1,
        antithetic: false,
        seed: 77,
        oas_bp: 125.0,
        target_ci_half_width: None,
    };
    let seed = 0x1234_5678;
    let mut full_path = Vec::new();
    tree.sample_path_into(seed, 0, false, &mut full_path)
        .expect("full factor path");
    let full = template
        .replay(
            &bond,
            &full_path,
            &config,
            None,
            &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("full product replay");

    let initial_cursor = ReplayCursor::new(&template).expect("initial cursor");
    let checkpoint_zero = TrainingCheckpoint {
        factor: RatesCreditPathCheckpoint::from(&full_path[0]),
        product: initial_cursor.checkpoint(),
    };
    let mut boundary_cursor = ReplayCursor::new(&template).expect("boundary cursor");
    for step in 0..2 {
        boundary_cursor
            .advance_step(&template, &bond, &full_path, &config, step)
            .expect("prefix replay");
    }
    let checkpoint_two = TrainingCheckpoint {
        factor: RatesCreditPathCheckpoint::from(&full_path[2]),
        product: boundary_cursor.checkpoint(),
    };
    let mut segment = Vec::new();
    let low = template
        .replay_block(
            TrainingRun {
                tree: &tree,
                bond: &bond,
                config: &config,
                seed,
                terms: &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
            },
            (0, false),
            &checkpoint_zero,
            (0, 1),
            None,
            &mut segment,
        )
        .expect("low block");
    let high = template
        .replay_block(
            TrainingRun {
                tree: &tree,
                bond: &bond,
                config: &config,
                seed,
                terms: &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
            },
            (0, false),
            &checkpoint_two,
            (1, 2),
            None,
            &mut segment,
        )
        .expect("high block");
    let low_snapshot = &low.snapshots[0];
    let boundary_snapshot = &high.snapshots[0];
    let terminal = high.terminal.as_ref().expect("terminal snapshot");
    for (blocked, complete) in [
        (low_snapshot, &full.snapshots[0]),
        (boundary_snapshot, &full.snapshots[1]),
        (terminal, &full.snapshots[2]),
    ] {
        assert!((blocked.current_cash - complete.current_cash).abs() < 1.0e-14);
        assert!((blocked.hold_redemption - complete.hold_redemption).abs() < 1.0e-14);
        assert!((blocked.a_to_next - complete.a_to_next).abs() < 1.0e-14);
        assert!((blocked.b_to_next - complete.b_to_next).abs() < 1.0e-14);
        assert_eq!(blocked.call, complete.call);
    }
    assert_eq!(boundary_snapshot.current_cash, 15.0);
    assert_eq!(boundary_snapshot.features[2], 90.0);
    assert_eq!(boundary_snapshot.call, Some(81.0));

    let policy = fit_policy(
        &[full.snapshots[1].features, full.snapshots[1].features],
        &[100.0, 100.0],
    )
    .expect("boundary policy");
    let full_value = value_with_policy(&full, &[None, Some(policy.clone()), None], None)
        .expect("full replay value");
    let mut blocked_value = terminal.current_cash
        + terminal.exercise_value(terminal.hold_redemption, terminal.hold_redemption);
    let boundary_continuation =
        boundary_snapshot.a_to_next * blocked_value + boundary_snapshot.b_to_next;
    blocked_value = boundary_snapshot.current_cash
        + boundary_snapshot.exercise_value(
            policy
                .predict(&boundary_snapshot.features)
                .expect("policy prediction"),
            boundary_continuation,
        );
    let low_continuation = low_snapshot.a_to_next * blocked_value + low_snapshot.b_to_next;
    blocked_value =
        low_snapshot.current_cash + low_snapshot.exercise_value(low_continuation, low_continuation);
    assert!(
        (blocked_value - full_value).abs() < 1.0e-12,
        "blocked={blocked_value}, full={full_value}"
    );
}

#[test]
fn return_floor_subtracts_partial_accrual_before_adding_it_once() {
    let floor = ReturnFloorTemplate {
        kind: ReturnFloorKind::Moic(2.0),
        issue_price: 100.0,
        issue_date: time::macros::date!(2025 - 01 - 01),
        day_count: DayCount::Act365F,
    };
    let clean = floor
        .redemption(time::macros::date!(2025 - 07 - 01), 100.0, 50.0, 0.0, 10.0)
        .expect("floor redemption");
    assert_eq!(clean, 140.0);
    assert_eq!(clean + 10.0, 150.0);
}

#[test]
fn make_whole_reference_target_uses_rates_but_not_hazard_or_oas() {
    use time::macros::date;

    let as_of = date!(2025 - 01 - 01);
    let coupons = CashflowSpec::step_up(
        0.10,
        vec![(date!(2026 - 01 - 01), 0.0)],
        Tenor::annual(),
        DayCount::Act365F,
    )
    .expect("step-down coupon");
    let exercise = CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: Some(crate::bond::MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-OIS"),
                spread_bp: 0.0,
            }),
        }],
        puts: Vec::new(),
    };
    let bond = Bond::builder()
        .id("MAKE-WHOLE-REFERENCE".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(date!(2027 - 01 - 01))
        .cashflow_spec(coupons)
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .call_put(exercise)
        .attributes(Attributes::new())
        .build()
        .expect("make-whole bond");

    // Hand-valued USD reference cash before the contractual call floor.
    // The 10 coupon and 100 redemption contribute 9 and 72 at the base
    // discounts, and 9.50 and 85.50 at the lower rates. Each antithetic
    // pair visits both equally likely year-one rate nodes, so the tolerance
    // covers floating-point roundoff in calibration and the intercept fit.
    for (df1, df2, survival, oas_bp, expected) in [
        (0.90, 0.72, [1.0, 0.99, 0.98], 0.0, 81.0),
        (0.90, 0.72, [1.0, 0.60, 0.36], 0.0, 81.0),
        (0.90, 0.72, [1.0, 0.99, 0.98], 300.0, 81.0),
        (0.95, 0.855, [1.0, 0.99, 0.98], 0.0, 95.0),
    ] {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, df1), (2.0, df2)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("reference curve");
        let market = MarketContext::new().insert(discount).expect("market");
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 2,
            rate_vol: 0.02,
            ..Default::default()
        });
        tree.calibrate(&RatesCreditCalibrationTargets {
            times: vec![0.0, 1.0, 2.0],
            discount_factors: vec![1.0, df1, df2],
            survival_probabilities: survival.to_vec(),
            recovery_rate: 0.4,
        })
        .expect("rates-credit calibration");
        let template = replay_template(&tree, &bond, &market, as_of).expect("template");
        let config = BondLsmcConfig {
            paths: 4,
            antithetic: true,
            seed: 77,
            oas_bp,
            target_ci_half_width: None,
        };
        let run = TrainingRun {
            tree: &tree,
            bond: &bond,
            config: &config,
            seed: config.seed,
            terms: &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
        };
        let paths = simulated_path_count(config.paths, config.antithetic).expect("paths");
        let policies = fit_make_whole_policies(run, &template, paths).expect("policies");
        assert_eq!(policies.len(), 1);
        let rate = tree.rate_at_node(0, 0).expect("initial rate");
        let actual = policies[0]
            .predict(&[rate, 0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0])
            .expect("reference value");
        assert!(
            (actual - expected).abs() < 1.0e-12,
            "discounts={df1},{df2}, survival={survival:?}, oas_bp={oas_bp}: {actual} vs {expected}"
        );
    }
}

#[test]
fn same_day_terminal_claim_has_no_next_day_credit_or_rate_exposure() {
    let origin = time::macros::date!(2025 - 01 - 15);
    assert_eq!(
        exact_grid_step(&[0.0, 1.0 / 365.0], origin, origin).expect("same-day grid step"),
        0
    );
    let path = PathRecord {
        snapshots: vec![
            DecisionSnapshot {
                step: 0,
                features: [0.0; FEATURE_COUNT],
                current_cash: 5.0,
                hold_redemption: 100.0,
                call: None,
                put: None,
                friction: 0.0,
                a_to_next: 0.01,
                b_to_next: 1_000.0,
            },
            DecisionSnapshot {
                step: 1,
                features: [0.0; FEATURE_COUNT],
                current_cash: 0.0,
                hold_redemption: 0.0,
                call: None,
                put: None,
                friction: 0.0,
                a_to_next: 0.0,
                b_to_next: 0.0,
            },
        ],
    };
    let value = value_with_policy(&path, &[None, None], None).expect("same-day terminal value");
    assert_eq!(value, 105.0);

    let terminal = &path.snapshots[0];
    let holder_put = DecisionSnapshot {
        put: Some(110.0),
        ..terminal.clone()
    };
    assert_eq!(holder_put.exercise_value(-999.0, 999.0), 110.0);
    let issuer_call = DecisionSnapshot {
        call: Some(90.0),
        ..terminal.clone()
    };
    assert_eq!(issuer_call.exercise_value(-999.0, 999.0), 90.0);
}

#[test]
fn few_exercise_dates_train_in_one_block_without_a_checkpoint_pass() {
    let mut template = synthetic_daily_template(1_000, false);
    template.decision_steps = vec![0, 400, 700, 1_000];
    let physical_paths = simulated_path_count(DEFAULT_BOND_LSMC_PATHS, true).expect("count");
    assert_eq!(
        training_boundaries(&template, physical_paths).expect("boundaries"),
        vec![0, 3]
    );
}

/// The tables are an optimization: replaying through them must give the same
/// bits as the path-dependent arithmetic they stand in for, on every node a path
/// reaches, in or out of the tabulated band.
#[test]
fn replay_terms_tables_preserve_replay_bits() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 01 - 05);
    let bond = stochastic_test_bond(as_of, maturity);
    let tree = stochastic_test_tree(4);
    let mut template = synthetic_daily_template(4, false);
    template.step_dates = (0_i64..=4)
        .map(|offset| as_of.checked_add(Duration::days(offset)))
        .collect();
    template.decision_steps = vec![0, 2, 4];
    template.static_cash[2].push(CashEvent {
        kind: CFKind::Fixed,
        amount_at_step: 15.0,
        event_minus_step: 0.0,
    });
    template.balance_events[2].push(BalanceEvent { delta: -10.0 });
    let config = BondLsmcConfig {
        paths: 1,
        antithetic: false,
        seed: 77,
        oas_bp: 125.0,
        target_ci_half_width: None,
    };
    let tabled = ReplayTerms::new(&template, &tree, &bond, &config).expect("terms");
    let direct = ReplayTerms::new(&template, &tree, &bond, &config)
        .expect("terms")
        .without_tables();
    let mut path = Vec::new();
    for path_index in 0..64 {
        tree.sample_path_into(9, path_index, false, &mut path)
            .expect("factor path");
        let replay = |terms: &ReplayTerms| {
            template
                .replay(
                    &bond,
                    &path,
                    &config,
                    None,
                    terms,
                    &mut ReplayBuffers::default(),
                )
                .expect("replay")
        };
        let (tabled, direct) = (replay(&tabled), replay(&direct));
        for (tabled, direct) in tabled.snapshots.iter().zip(&direct.snapshots) {
            assert_eq!(tabled.a_to_next.to_bits(), direct.a_to_next.to_bits());
            assert_eq!(tabled.b_to_next.to_bits(), direct.b_to_next.to_bits());
            assert_eq!(tabled.current_cash.to_bits(), direct.current_cash.to_bits());
            assert_eq!(
                tabled.features.map(f64::to_bits),
                direct.features.map(f64::to_bits)
            );
        }
    }
}
