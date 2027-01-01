use super::build::*;
use super::engine::*;
use super::policy::*;
use super::state::*;
use crate::bond::{Bond, CallPut, CashflowSpec, ReturnFloorKind};
use crate::rates_credit::CreditFactor;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{BuildPeriodsParams, TermObservation, build_single_period};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_models::monte_carlo::pricer::polynomial::PolynomialDegree;
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree;
use time::Duration;

use crate::bond::CallPutSchedule;
use finstack_quant_core::cashflow::{CashFlowAccrual, CashFlowParams};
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
                oas: LatticeSpread::continuous(0.0),
                credit_factor: CreditFactor::Default,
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

fn daily_replay_inputs(days: usize, horizon: f64, with_daily_make_whole: bool) -> ReplayTemplate {
    let grid =
        finstack_quant_core::math::time_grid::TimeGrid::uniform(horizon, days).expect("daily grid");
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
        times: grid.get_times().to_vec(),
        step_dates: vec![None; states],
        static_cash: vec![Vec::new(); states],
        balance_events: vec![Vec::new(); states],
        recovery_lag_adjustment: vec![0.0; states],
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
        initial_outstanding: Money::from((100_i64, Currency::USD)),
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
            (1.0, 0.9704455335485082),
            (2.0, 0.9417645335842487),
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
        .knots([(0.0, 1.0), (1.0, 0.9607894391523232)])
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
    spec.rate_spec.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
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
    let explicit = overnight_pik_test_bond(as_of, maturity);
    // SOFR keeps its own ACT/360 basis on an ACT/365F coupon.
    let mut registered = explicit.clone();
    let CashflowSpec::Floating(spec) = &mut registered.cashflow_spec else {
        unreachable!("floating test bond");
    };
    spec.schedule
        .update(|input| input.day_count = DayCount::Act365F)
        .expect("valid schedule update");
    spec.rate_spec.overnight_basis = None;
    for (bond, day_count, curve_rate) in [
        (&explicit, DayCount::Act360, 0.039997777942395354),
        (&explicit, DayCount::Act365F, 0.040553302636039734),
        (&registered, DayCount::Act360, 0.039997777942395354),
    ] {
        let forward = ForwardCurve::flat("USD-SOFR", as_of, curve_rate, day_count)
            .expect("equivalent forward curve");
        let market = stochastic_test_market(as_of)
            .insert(forward)
            .expect("insert market curve");
        let template =
            replay_template(&tree, bond, &market, as_of).expect("overnight replay template");
        let FloatingRateModel::Overnight(model) = &template.floating[0].rate_model else {
            unreachable!("overnight coupon");
        };
        // All 21 March weekdays on the weekends-only fixing calendar.
        // Friday observations cover three calendar days at 4% ACT/360.
        assert_eq!(model.sources.len(), 21);
        for (dates, expected) in [
            (&[1, 8, 15, 22, 29][..], 0.04000444460907637),
            (
                &[4, 5, 6, 7, 11, 12, 13, 14, 18, 19, 20, 21, 25, 26, 27, 28][..],
                0.04,
            ),
        ] {
            for &day in dates {
                let date = Date::from_calendar_date(2024, time::Month::March, day).unwrap();
                let ObservedRateSource::Conditional(source) = &model.sources[&date] else {
                    panic!("expected projection on {date}");
                };
                assert!(
                    (source.base_index_rate - expected).abs() < 1e-12,
                    "{day_count:?} on {date}"
                );
            }
        }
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
            &spec
                .rate_spec
                .overnight_fixings(friday, monday, snapshot, monday)?
                .rows,
            discount.as_ref(),
            monday,
            tree.time_grid().unwrap(),
            &finstack_quant_cashflows::builder::OvernightObservationSchedule::compile(
                friday,
                monday,
                spec.rate_spec.compounding,
                finstack_quant_core::dates::calendar_by_id_strict(
                    spec.rate_spec.get_fixing_calendar_id().unwrap(),
                )
                .unwrap(),
            )
            .unwrap(),
            spec,
        )
    };
    let rate = |snapshot: &MarketContext| {
        let model = replay(snapshot).unwrap();
        let ObservedRateSource::Fixed(rate) = model.sources[&friday] else {
            panic!("the completed Friday–Monday value interval has no future model state");
        };
        rate
    };
    assert!((rate(&pending) - 0.06001500250031254).abs() < 1e-12);
    let released = pending
        .with_published_fixings(monday, vec!["USD-SOFR".into()])
        .unwrap();
    assert_eq!(rate(&released), 0.03);
    let missing = market
        .with_published_fixings(monday, vec!["USD-SOFR".into()])
        .unwrap();
    assert!(replay(&missing).is_err());
}

/// A replay may restart just before the last day a fixing covers. Five business
/// days back from a Friday block that ends on Monday is ten calendar days, under
/// a lookback and an observation shift alike.
#[test]
fn overnight_replay_keeps_rate_history_through_the_covered_days() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let as_of = time::macros::date!(2024 - 03 - 01);
    let tree = stochastic_test_tree(31);
    let february = [23, 26, 27, 28, 29].map(|day| {
        let date = Date::from_calendar_date(2024, time::Month::February, day).unwrap();
        (date, 0.04)
    });
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        february.to_vec(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("published fixings");
    let forward =
        ForwardCurve::flat("USD-SOFR", as_of, 0.04, DayCount::Act360).expect("forward curve");
    let market = stochastic_test_market(as_of)
        .insert(forward)
        .expect("insert market curve")
        .insert_series(fixings);
    for method in [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
    ] {
        let mut bond = overnight_pik_test_bond(as_of, time::macros::date!(2024 - 03 - 31));
        let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
            unreachable!("floating test bond");
        };
        spec.rate_spec.compounding = method;
        let template =
            replay_template(&tree, &bond, &market, as_of).expect("overnight replay template");
        assert_eq!(template.max_rate_history_steps, 10, "{method:?}");
    }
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
    spec.rate_spec.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 2,
        };
    spec.coupon_type = CouponType::Cash;
    spec.schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Preceding)
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.calendar_id = Some("weekends_only".into()))
        .expect("valid schedule update");
    let template = replay_template(&tree, &bond, &market, as_of).expect("early-payment template");
    let coupon = &template.floating[0];
    assert_eq!(
        coupon.compiled.get_period().get_payment_date(),
        time::macros::date!(2024 - 03 - 29)
    );
    assert!(
        coupon.compiled.get_period().get_payment_date()
            < coupon.compiled.get_period().get_accrual_end()
    );
    let mut path = Vec::new();
    tree.sample_path_into(41, 0, false, &mut path)
        .expect("path");
    // Each daily index is capped at 3% before compounding the 16 single
    // days, four weekends and final two-day slice. Add 200 bp simple spread.
    let expected = 0.41695993668413206;
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    cursor.floating_cash = Some(Vec::new());
    for step in 0..=coupon.payment_step {
        cursor
            .advance_step(&template, &bond, &path, step)
            .expect("coupon replay");
    }
    let payments = cursor.floating_cash.expect("floating payments");
    assert_eq!(payments.len(), 1);
    assert!((payments[0] - expected).abs() < 1e-10, "{payments:?}");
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
    spec.schedule
        .update(|input| input.calendar_id = Some("target2".into()))
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Preceding)
        .expect("valid schedule update");
    spec.coupon_type = CouponType::split(Decimal::new(4, 1)).expect("cash share");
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
    spec.schedule
        .update(|input| input.calendar_id = Some("target2".into()))
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Preceding)
        .expect("valid schedule update");
    spec.coupon_type = CouponType::split(Decimal::new(4, 1)).expect("cash share");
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
    spec.schedule
        .update(|input| input.calendar_id = Some("weekends_only".into()))
        .expect("valid schedule update");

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
    let mut sampled = Vec::new();
    tree.sample_path_into(23, 0, false, &mut sampled)
        .expect("factor path");
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=coupon.effective_end_step {
        cursor
            .advance_step(&template, &bond, &sampled, step)
            .expect("replay through capitalization");
    }
    // Sixteen one-day weekday weights, four full Friday weekends, and the
    // last Friday's two-day carry, daily capped at 3%, plus a 2% spread.
    assert!((cursor.outstanding.amount() - 100.41695993668417).abs() < 1e-10);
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
    bond.cashflow_spec
        .try_schedule_mut()
        .expect("floating schedule")
        .update(|input| input.stub = finstack_quant_core::dates::StubKind::LongBack)
        .unwrap();
    let template = replay_template(&tree, &bond, &market, as_of).expect("long stub replay");
    assert_eq!(template.floating.len(), 1);
    let compiled = &template.floating[0].compiled;
    let mut state = compiled.new_state();
    let obs = TermObservation::from_model(
        compiled.get_rate_spec(),
        Currency::USD,
        compiled.get_period(),
        as_of,
        0.06,
    )
    .unwrap();
    compiled.observe_term(&mut state, obs).unwrap();
    compiled
        .capture_notional(&mut state, Money::from((100_i64, Currency::USD)))
        .unwrap();
    let accrued = template
        .accrued_state(time::macros::date!(2025 - 02 - 22), &[state])
        .unwrap()
        .0;
    assert!((accrued - 0.625).abs() < 1e-12);
}

#[test]
fn term_act365l_preserves_the_parent_denominator_and_rejects_segment_replay() {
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
    let period = build_single_period(BuildPeriodsParams::from_schedule(
        bond.cashflow_spec
            .try_schedule()
            .expect("floating schedule"),
        as_of,
        maturity,
        None,
        None,
        Some(true),
    ))
    .unwrap();
    let boundary = time::macros::date!(2023 - 12 - 15);
    let first = period.slice(as_of, boundary).unwrap();
    let second = period.slice(boundary, maturity).unwrap();
    assert!((first.get_accrual_year_fraction() - 0.03825136612021858).abs() < 1e-12);
    assert!((second.get_accrual_year_fraction() - 0.2103825136612022).abs() < 1e-12);
    // Both slices share a single reset and parent. Bond replay admits constant
    // principal only, so these may not be compiled as two independent contracts.
    let error = replay_template(&tree, &bond, &market, as_of)
        .err()
        .expect("unsupported balance change");
    assert!(error.to_string().contains("constant-principal"));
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
        spec.rate_spec.overnight_index_constraints = Some(application);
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
        spec.coupon_type = CouponType::split(Decimal::new(4, 1)).expect("cash share");
        spec.schedule
            .update(|input| input.frequency = frequency)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.calendar_id = Some("weekends_only".into()))
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.business_day_convention = convention)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.adjust_accrual_dates = false)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.payment_lag_days = payment_lag_days)
            .expect("valid schedule update");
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
                        == first.compiled.get_period().get_accrual_end()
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
                    && flow.get_date() == first.compiled.get_period().get_payment_date()
            })
            .expect("first cash coupon")
            .get_amount()
            .amount();
        let mut path = Vec::new();
        tree.sample_path_into(57, 0, false, &mut path)
            .expect("path");
        let mut cursor = ReplayCursor::new(&template).expect("cursor");
        for step in 0..=first.effective_end_step {
            let state = cursor
                .advance_step(&template, &bond, &path, step)
                .expect("replay");
            if step == first.payment_step {
                assert!((state.current_cash - first_cash).abs() < 1e-10);
            }
            if step < first.effective_end_step {
                assert!((cursor.outstanding.amount() - 100.0).abs() < 1e-10);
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
        let captured = cursor.floating[1].get_notional().expect("capture").amount();
        assert!((captured - 100.0 - first_pik).abs() < 1e-10);
        assert_eq!(
            template
                .accrued_state(
                    first.compiled.get_period().get_accrual_end(),
                    &cursor.floating
                )
                .expect("capitalized PIK")
                .1,
            0.0
        );
        if first.payment_step > first.effective_end_step {
            let accrued = template
                .accrued_state(
                    first.compiled.get_period().get_accrual_end(),
                    &cursor.floating,
                )
                .expect("cash pending after PIK capitalization");
            assert!((accrued.0 - first_cash).abs() < 1e-10);
            for step in first.effective_end_step + 1..=first.payment_step {
                let state = cursor
                    .advance_step(&template, &bond, &path, step)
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
                    .advance_step(&template, &bond, &path, step)
                    .expect("replay");
            }
            let last_id = template.floating.len() - 1;
            let last = &template.floating[last_id];
            assert!(redemption_step < last.effective_end_step);
            let pending = last
                .compiled
                .get_settlement(&cursor.floating[last_id])
                .expect("locked PIK")
                .pik_delta
                .amount();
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
            assert!(
                (snapshot.hold_redemption - cursor.outstanding.amount() - pending).abs() < 1e-10
            );
            assert_eq!(
                template
                    .accrued_state(
                        last.compiled.get_period().get_payment_date(),
                        &cursor.floating
                    )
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
    spec.schedule
        .update(|input| input.calendar_id = Some("weekends_only".into()))
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.adjust_accrual_dates = false)
        .expect("valid schedule update");
    spec.schedule
        .update(|input| input.payment_lag_days = 2)
        .expect("valid schedule update");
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
    assert_eq!(
        template.balance_events[effective_step][0].delta.amount(),
        -25.0
    );
    assert!(template.balance_events[cash_step].is_empty());
    let mut path = Vec::new();
    tree.sample_path_into(59, 0, false, &mut path)
        .expect("path");
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=effective_step {
        cursor
            .advance_step(&template, &bond, &path, step)
            .expect("replay");
    }
    assert_eq!(cursor.outstanding.amount(), 75.0);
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
    assert_eq!(
        static_balance_delta(&draw, false),
        Some(Money::from((25_i64, Currency::USD)))
    );
    assert_eq!(
        scheduled_outstanding_after(&bond, &[draw.clone(), redemption], effective, Some(payment))
            .expect("balance")
            .amount(),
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
            .expect("issue draw")
            .amount(),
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
fn record_015_authored_par_installment_before_premium_redemption_stays_static() {
    use time::macros::date;
    let issue = date!(2025 - 01 - 01);
    let first = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 03);
    let mut bond = stochastic_test_bond(issue, end);
    let installment = CashFlowParams::new(
        first,
        None,
        Money::from((20_i64, Currency::USD)),
        CFKind::Notional,
        0.0,
        None,
    )
    .with_principal(Money::from((-20_i64, Currency::USD)), first)
    .build()
    .unwrap();
    let redemption = CashFlowParams::new(
        end,
        None,
        Money::from((82_i64, Currency::USD)),
        CFKind::Notional,
        0.0,
        None,
    )
    .with_principal(Money::from((-80_i64, Currency::USD)), end)
    .build()
    .unwrap();
    bond.cashflow_spec = CashflowSpec::custom(
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![installment, redemption],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: issue,
                balance: bond.notional,
                through_date: end,
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
        .unwrap(),
    );
    let template = replay_template(
        &stochastic_test_tree(3),
        &bond,
        &stochastic_test_market(issue),
        issue,
    )
    .unwrap();
    // The first installment cannot trigger a second repayment of the full balance.
    assert_eq!(template.redemption_step, None);
    assert_eq!(template.static_cash[1][0].amount_at_step, 20.0);
    assert_eq!(template.balance_events[1][0].delta.amount(), -20.0);
    assert_eq!(template.static_cash[2][0].amount_at_step, 82.0);
    assert_eq!(template.balance_events[2][0].delta.amount(), -80.0);
}

#[test]
fn record_015_static_icma_long_coupon_retains_both_nominal_periods() {
    use finstack_quant_core::dates::DayCountContextState;
    use time::macros::date;
    let start = date!(2024 - 01 - 01);
    let middle = date!(2024 - 07 - 01);
    let end = date!(2025 - 01 - 01);
    let accrual = CashFlowAccrual::from_nominal_dates(
        start,
        end,
        DayCount::ActActIsma,
        None,
        DayCountContextState::new(None, Some(Tenor::semi_annual()), None, None, None).unwrap(),
        vec![start, middle, end],
    )
    .unwrap();
    let mut template = daily_replay_inputs(1, 0.0027397260273972603, false);
    template.static_accruals.push(AccrualClaim {
        accrual,
        payment: end,
        amount: 10.0,
        pik: false,
    });
    // Each regular ICMA half contributes exactly half despite unequal day counts.
    assert_eq!(template.accrued_state(middle, &[]).unwrap(), (5.0, 0.0));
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
    assert!((full - 0.24863387978142076).abs() < 1e-14);
    assert!((partial - 0.03825136612021858).abs() < 1e-14);
    let mut template = daily_replay_inputs(1, 0.0027397260273972603, false);
    template.static_accruals.push(AccrualClaim {
        accrual: CashFlowAccrual::new(
            start,
            end,
            DayCount::Act365L,
            None,
            context.try_into().unwrap(),
        )
        .unwrap(),
        payment: end,
        amount: 2.4863387978142075,
        pik: false,
    });
    let accrued = template
        .accrued_state(query, &[])
        .expect("fixed accrued claim");
    assert!((accrued.0 - 0.3825136612021858).abs() < 1e-14);
    assert_eq!(accrued.1, 0.0);
}

fn stochastic_test_tree(days: usize) -> RatesCreditTree {
    let origin = time::macros::date!(2025 - 01 - 01);
    let discount = DiscountCurve::flat("USD-OIS", origin, 0.03, DayCount::Act365F).unwrap();
    let hazard = HazardCurve::flat("ACME-HZD", origin, 0.02, 0.4, DayCount::Act365F).unwrap();
    let targets = crate::rates_credit::build_daily_bond_rates_credit_targets(
        &discount,
        &hazard,
        origin,
        origin + Duration::days(days as i64),
        1,
    )
    .unwrap();
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: days,
        rate_vol: 0.02,
        hazard_vol: 0.03,
        correlation: Some(-0.25),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
        ..Default::default()
    });
    tree.calibrate(&targets).expect("rates-credit calibration");
    tree
}

// Fixed polynomial observations prepared separately from the regression.
fn regression_samples(name: &str) -> (Vec<[f64; FEATURE_COUNT]>, Vec<f64>) {
    let samples: std::collections::BTreeMap<String, Vec<[f64; 3]>> =
        serde_json::from_str(include_str!("regression_samples.json")).unwrap();
    samples[name]
        .iter()
        .map(|&[x, y, value]| {
            let mut row = [0.0; FEATURE_COUNT];
            row[0] = x;
            row[1] = y;
            (row, value)
        })
        .unzip()
}

#[test]
fn quadratic_interaction_policy_recovers_surface() {
    let (features, responses) = regression_samples("quadratic");
    let policy =
        fit_policy(&[0, 1], features.len(), &features, &responses).expect("quadratic policy");
    let mut probe = [0.0; FEATURE_COUNT];
    probe[0] = 0.7;
    probe[1] = -0.4;
    let expected = 6.495;
    let actual = policy.predict(&probe).expect("finite prediction");
    assert!((actual - expected).abs() < 1.0e-10);
}

#[test]
fn bond_policy_cubic_refinement_recovers_nonquadratic_continuation() {
    let (features, responses) = regression_samples("cubic");
    let quadratic = RegressionPolicy::fit(
        &features,
        &responses,
        &[0, 1],
        PolynomialDegree::Quadratic,
        1e-10,
        100,
    )
    .expect("quadratic bond policy");
    let cubic = RegressionPolicy::fit(
        &features,
        &responses,
        &[0, 1],
        PolynomialDegree::Cubic,
        1e-10,
        100,
    )
    .expect("cubic bond policy refinement");
    for (x, y, expected) in [
        (0.35, -0.55, 9.8776625),
        (0.9, 0.45, 10.5274),
        (-1.1, 0.2, 9.1259),
        (0.15, 1.05, 10.1462125),
    ] {
        let mut row = [0.0; FEATURE_COUNT];
        row[0] = x;
        row[1] = y;
        assert!((cubic.predict(&row).unwrap() - expected).abs() < 1e-10);
        assert!((quadratic.predict(&row).unwrap() - expected).abs() > 1e-4);
    }
}

#[test]
fn intercept_is_selected_only_for_an_explicit_common_state() {
    let features = vec![[1.0; FEATURE_COUNT]; 8];
    let responses = vec![2.0, 4.0, 3.0, 5.0, 1.0, 7.0, 6.0, 4.0];
    assert!(fit_policy(&[0, 1], 8, &features, &responses).is_err());
    let policy = fit_policy(&[], 8, &features, &responses).expect("intercept policy");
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
    let template = daily_replay_inputs(3_650, 10.0, true);
    let physical_paths = simulated_path_count(20_000, true).expect("count");
    // ⌈√3650⌉ = 61 decisions per block.
    let block_len = training_block_len(3_650);
    let boundaries = training_boundaries(&template, physical_paths).expect("boundaries");
    assert_eq!(block_len, 61);
    assert_eq!(boundaries.len(), 61);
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
        oas: LatticeSpread::continuous(17.0),
        credit_factor: CreditFactor::Default,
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
    for (call, put, kind, net, alternative, threshold, continuation) in [
        (None, None, "redemption", 105., None, None, None),
        (
            Some(110.),
            None,
            "redemption",
            105.,
            Some(110.),
            Some(111.),
            Some(100.),
        ),
        (None, Some(95.), "redemption", 105., Some(95.), None, None),
        (
            Some(110.),
            Some(95.),
            "redemption",
            105.,
            None,
            Some(111.),
            Some(100.),
        ),
        (
            Some(110.),
            Some(111.),
            "put",
            116.,
            Some(111.),
            Some(111.),
            Some(111.),
        ),
        (
            Some(110.),
            Some(112.),
            "call",
            115.,
            Some(110.),
            Some(111.),
            Some(112.),
        ),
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
        assert_eq!(value, net);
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
        assert_eq!(issuer.and_then(|e| e.value), threshold);
        assert_eq!(issuer.and_then(|e| e.continuation), continuation);
    }
}

// Independent 54-digit Decimal worksheet. Each daily axis uses the exact OU
// deviation and conditional mean, with state-price recursions fitting flat
// 3% discounts and 2% hazard (solve the active set at the intensity floor).
// NumPy Philox4x32-10 replay uses the bond pricing address and -25% Pearson
// joint draws. Recovery weights integrate daily default at the short rate
// plus OAS. The day-177 reset projects the 92-day market gross by the ratio
// of conditional to fitted origin discount ratios, then applies the
// floor, margin and cap.
// Use the tighter USD 1e-10 reconciliation limit for both captured totals.
// A 1e-15 absolute weight budget contributes under USD 1.5e-11 over 365
// intervals with USD 40 recovery, allowing binary64 calibration roundoff.
#[derive(serde::Deserialize)]
struct PathReference(f64, f64, usize, Vec<(usize, f64, f64)>, Vec<f64>);

fn assert_captured_bond_pv(path: &finstack_quant_models::capture::CapturedPath, kind: &str) {
    use std::collections::BTreeMap;
    let rows: BTreeMap<String, BTreeMap<String, PathReference>> =
        serde_json::from_str(include_str!("cashflow_references.json")).unwrap();
    let PathReference(pv, recovery_pv, count, payments, weights) =
        &rows[kind][&path.path_id.to_string()];
    assert!(
        (path.pv - pv).abs() < 1e-10,
        "{kind} {} PV {}, expected {pv}",
        path.path_id,
        path.pv
    );
    assert!(
        (path.outcomes["recovery_pv"] - recovery_pv).abs() < 1e-10,
        "{kind} {} recovery {:?}",
        path.path_id,
        path.outcomes
    );
    let mut expected = payments.iter();
    let mut recoveries = 0;
    let mut daily = weights
        .iter()
        .enumerate()
        .filter(|(_, weight)| **weight > 0.0);
    for flow in &path.cashflows {
        let df = flow.discount_factor.expect("discount factor");
        if flow.component == "expected_recovery" {
            recoveries += 1;
            let (step, weight) = daily.next().expect("unexpected recovery");
            assert_eq!(flow.step, step);
            assert!(
                (df - weight).abs() < 1e-15,
                "{kind} {} day {step} {df} vs {weight}",
                path.path_id
            );
            assert_eq!(flow.payment_date, None);
            assert_eq!(flow.payment_time, None);
            assert_eq!(flow.amount.amount(), 40.0);
            assert!(df.is_finite() && df > 0.0);
        } else {
            let &(step, cash, factor) = expected.next().expect("unexpected payment");
            assert_eq!(flow.step, step);
            assert!(
                (flow.amount.amount() - cash).abs() < 1e-10,
                "{kind} {step} {:?}",
                flow.amount
            );
            assert!((df - factor).abs() < 1e-10, "{kind} {step} {df}");
        }
    }
    assert!(daily.next().is_none());
    assert_eq!(recoveries, *count);
    assert!(expected.next().is_none());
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
        oas: LatticeSpread::continuous(17.0),
        credit_factor: CreditFactor::Default,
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
    data.validate().expect("valid captured path data");
    assert_eq!(data.parameters["recovery_rate"], 0.4);
    assert_eq!(data.num_paths_total, actual.pricing_simulated_paths);
    assert_eq!(data.paths.len(), 5);
    for path in &data.paths {
        assert_captured_bond_pv(path, "call");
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
        assert_eq!(
            path.payoffs.last().copied().flatten(),
            path.settlement.map(|v| v.amount())
        );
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
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
        spec.schedule
            .update(|input| input.calendar_id = Some("weekends_only".into()))
            .expect("valid schedule update");
        spec.schedule
            .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
            .expect("valid schedule update");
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
        paths.validate().expect("valid captured path data");
        assert!(paths.is_complete());
        for path in paths.paths {
            assert_captured_bond_pv(&path, kind);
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
    assert_eq!(template.initial_outstanding.amount(), 100.0);
    let config = BondLsmcConfig {
        paths: 2,
        antithetic: false,
        seed: 1,
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
        target_ci_half_width: None,
    };
    config.validate().expect("valid replay settings");
    let mut path = Vec::new();
    tree.sample_path_into(config.seed, 0, false, &mut path)
        .expect("factor path");
    let replay = template
        .replay(
            &bond,
            &path,
            None,
            &ReplayTerms::new(&template, &tree, &bond, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("product replay");
    assert_eq!(replay.snapshots[0].features[2], 100.0);
}

#[test]
fn term_reset_uses_quoted_index_gross_despite_shifted_discount_curve_axis() {
    let curve_base = time::macros::date!(2024 - 01 - 01);
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2026 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9801986733067553),
            (2.0, 0.9231163463866358),
            (3.0, 0.8436648165963837),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("shifted-base test discount curve");
    let term_forward = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, 0.9607894391523232)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("term forward curve");
    let market = MarketContext::new()
        .insert_series(term_reset_history(as_of))
        .insert(discount)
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
    // ACT/360 quote from a 4% ACT/365F index curve for 92 days. The
    // independent market discount curve does not set the index quote.
    assert!((rate.accrual - 0.25555555555555554).abs() < 1e-14);
    assert!((rate.base_index_rate - 0.03965160646136726).abs() < 1e-14);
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
    assert!((rate.accrual - 0.25555555555555554).abs() < 1e-14);
    assert_eq!(
        (coupon.reset_step, observation_start, observation_end),
        (177, 181, 273)
    );
    // Independent 54-digit Decimal OU rollback from nodes 181 and 273 to
    // fixing 177. Flat 3% discounting, 2% volatility, 5% mean reversion.
    // Each rate uses the node gross relative to the initial 3% gross and
    // the 4% ACT/365F index projection over the same 92 days.
    let factors: Vec<f64> = serde_json::from_str(include_str!("term_rates.json")).unwrap();
    assert_eq!(rate.rates.len(), factors.len());
    for (actual, expected) in rate.rates.iter().zip(factors) {
        assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
    }
    // First floating PIK period is 181 days at the 4% fixing plus 200 bp.
    let expected_start_balance = 103.01666666666667;
    let mut sampled = Vec::new();
    tree.sample_path_into(23, 0, false, &mut sampled)
        .expect("factor path");
    let config = BondLsmcConfig {
        paths: 64,
        antithetic: true,
        seed: 23,
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
        target_ci_half_width: None,
    };
    let mut cursor = ReplayCursor::new(&template).expect("cursor");
    for step in 0..=coupon.accrual_start_step {
        cursor
            .advance_step(&template, &bullet, &sampled, step)
            .expect("forward replay");
    }
    let captured = cursor.floating[coupon_id]
        .get_notional()
        .expect("second coupon notional")
        .amount();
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
fn overnight_pik_replays_daily_caps_and_rejects_unresolved_mid_accrual_exercise() {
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
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
            None,
            &ReplayTerms::new(&capped_template, &tree, &capped, &config).expect("terms"),
            &mut ReplayBuffers::default(),
        )
        .expect("capped overnight replay");
    let uncapped_path = uncapped_template
        .replay(
            &uncapped,
            &sampled,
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

    let mut callable = capped;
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
    // Bond decision 06 requires the actual termination amount at exercise.
    // A prefix cannot determine the final adjustment for this overnight parent.
    let error = price_fixture(&tree, &callable, &market, as_of, &config)
        .expect_err("unresolved overnight termination amount");
    assert!(error.to_string().contains("overnight prefix"));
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
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
    bond.cashflow_spec = CashflowSpec::custom(
        bond.full_cashflow_schedule(&market, as_of)
            .expect("canonical schedule"),
    );
    let config = BondLsmcConfig {
        paths: 8,
        antithetic: true,
        seed: 5,
        oas: LatticeSpread::continuous(0.0),
        credit_factor: CreditFactor::Default,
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
    let mut template = daily_replay_inputs(4, 0.010958904109589041, false);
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
    template.balance_events[2].push(BalanceEvent {
        delta: Money::from((-10_i64, Currency::USD)),
    });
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
        paths: 256,
        antithetic: false,
        seed: 77,
        oas: LatticeSpread::continuous(125.0),
        credit_factor: CreditFactor::Default,
        target_ci_half_width: None,
    };
    config.validate().expect("valid independent groups");
    let [training_seed, _, seed] = config.stage_seeds(&bond).expect("independent domains");
    let terms = ReplayTerms::new(&template, &tree, &bond, &config).expect("terms");
    let replay = TrainingRun {
        tree: &tree,
        bond: &bond,
        config: &config,
        seed,
        terms: &terms,
    };
    let policies = fit_policies(
        TrainingRun {
            seed: training_seed,
            ..replay
        },
        &template,
        simulated_path_count(config.paths, config.antithetic).expect("paths"),
        &[],
    )
    .expect("fit the boundary from independent training paths");
    // At step two both stochastic axes are live. The quadratic has
    // an intercept, two linear terms, two squares and the cross term.
    assert_eq!(
        policies[1].as_ref().expect("exercise policy").num_terms(),
        6
    );
    let mut full_path = Vec::new();
    tree.sample_path_into(seed, 0, false, &mut full_path)
        .expect("full factor path");
    let full = template
        .replay(
            &bond,
            &full_path,
            None,
            &terms,
            &mut ReplayBuffers::default(),
        )
        .expect("full product replay");

    let initial_cursor = ReplayCursor::new(&template).expect("initial cursor");
    let checkpoint_zero = TrainingCheckpoint {
        factor: full_path[0].checkpoint().expect("sampled checkpoint"),
        product: initial_cursor.checkpoint(),
    };
    let mut boundary_cursor = ReplayCursor::new(&template).expect("boundary cursor");
    for step in 0..2 {
        boundary_cursor
            .advance_step(&template, &bond, &full_path, step)
            .expect("prefix replay");
    }
    let checkpoint_two = TrainingCheckpoint {
        factor: full_path[2].checkpoint().expect("sampled checkpoint"),
        product: boundary_cursor.checkpoint(),
    };
    let mut segment = Vec::new();
    let low = template
        .replay_block(
            replay,
            (0, false),
            &checkpoint_zero,
            (0, 1),
            None,
            &mut segment,
        )
        .expect("low block");
    let high = template
        .replay_block(
            replay,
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

    let mut observations = Vec::new();
    let full_value =
        value_with_policy(&full, &policies, Some(&mut observations)).expect("full replay value");
    // Calling at 90% on the USD 90 remaining after amortization costs
    // USD 81. The scheduled USD 15 is due independently of the decision.
    let call = &observations[0];
    assert_eq!((call.step, call.kind, call.amount), (2, "call", 81.0));
    let blocked = PathRecord {
        snapshots: vec![
            low_snapshot.clone(),
            boundary_snapshot.clone(),
            terminal.clone(),
        ],
    };
    let blocked_value = value_with_policy(&blocked, &policies, None).expect("blocked replay value");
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
        .redemption(time::macros::date!(2025 - 07 - 01), 50.0, 0.0, 10.0)
        .expect("floor redemption");
    assert_eq!(clean, 140.0);
    let without_accrual = floor
        .redemption(time::macros::date!(2025 - 07 - 01), 50.0, 0.0, 0.0)
        .unwrap();
    assert_eq!(without_accrual, 150.0);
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
    let low_hazard = [0.010_050_335_853_501_442, 0.010_152_371_464_018_007];
    let high_hazard = [0.510_825_623_765_990_7; 2];
    for (df1, df2, integrated_hazards, oas_bp, expected) in [
        (0.90, 0.72, low_hazard, 0.0, 81.0),
        (0.90, 0.72, high_hazard, 0.0, 81.0),
        (0.90, 0.72, low_hazard, 300.0, 81.0),
        (0.95, 0.855, low_hazard, 0.0, 95.0),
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
            integrated_hazards: integrated_hazards.to_vec(),
            recovery_rate: 0.4,
        })
        .expect("rates-credit calibration");
        let template = replay_template(&tree, &bond, &market, as_of).expect("template");
        let config = BondLsmcConfig {
            paths: 4,
            antithetic: true,
            seed: 77,
            oas: LatticeSpread::continuous(oas_bp),
            credit_factor: CreditFactor::Default,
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
            "discounts={df1},{df2}, integrated_hazards={integrated_hazards:?}, oas_bp={oas_bp}: {actual} vs {expected}"
        );
    }
}

#[test]
fn same_day_terminal_claim_has_no_next_day_credit_or_rate_exposure() {
    let origin = time::macros::date!(2025 - 01 - 15);
    assert_eq!(
        exact_grid_step(&[0.0, 0.0027397260273972603], origin, origin).expect("same-day grid step"),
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
    let mut template = daily_replay_inputs(1_000, 2.73972602739726, false);
    template.decision_steps = vec![0, 400, 700, 1_000];
    let physical_paths = simulated_path_count(20_000, true).expect("count");
    assert_eq!(
        training_boundaries(&template, physical_paths).expect("boundaries"),
        vec![0, 3]
    );
}

/// Fixed two-day risk and recovery factors for all reachable rate and
/// hazard branches. The same offline OU worksheet integrates the 3% and
/// 2% calibrated daily levels with 125 bp OAS and 40% recovery on USD 100
/// then USD 90. The 1e-12 allowance covers binary64 exponentiation and fit.
#[test]
fn replay_terms_match_calibrated_interval_references() {
    let intervals: Vec<([usize; 5], f64, f64)> =
        serde_json::from_str(include_str!("replay_intervals.json")).unwrap();
    let as_of = time::macros::date!(2025 - 01 - 01);
    let maturity = time::macros::date!(2025 - 01 - 05);
    let bond = stochastic_test_bond(as_of, maturity);
    let tree = stochastic_test_tree(4);
    let mut template = daily_replay_inputs(4, 0.010958904109589041, false);
    template.step_dates = (0_i64..=4)
        .map(|offset| as_of.checked_add(Duration::days(offset)))
        .collect();
    template.decision_steps = vec![0, 2, 4];
    template.static_cash[2].push(CashEvent {
        kind: CFKind::Fixed,
        amount_at_step: 15.0,
        event_minus_step: 0.0,
    });
    template.balance_events[2].push(BalanceEvent {
        delta: Money::from((-10_i64, Currency::USD)),
    });
    let config = BondLsmcConfig {
        paths: 64,
        antithetic: false,
        seed: 9,
        oas: LatticeSpread::continuous(125.0),
        credit_factor: CreditFactor::Default,
        target_ci_half_width: None,
    };
    config.validate().expect("valid replay settings");
    let tabled = ReplayTerms::new(&template, &tree, &bond, &config).expect("terms");
    let mut path = Vec::new();
    for path_index in 0..config.paths {
        tree.sample_path_into(config.seed, path_index as u64, false, &mut path)
            .expect("factor path");
        let result = template
            .replay(&bond, &path, None, &tabled, &mut ReplayBuffers::default())
            .expect("replay");
        assert_eq!(result.snapshots.len(), 3);
        for (snapshot, step, cash, balance) in [
            (&result.snapshots[0], 0, 0.0, 100.0),
            (&result.snapshots[1], 2, 15.0, 90.0),
            (&result.snapshots[2], 4, 0.0, 90.0),
        ] {
            assert_eq!(snapshot.step, step);
            assert_eq!(snapshot.current_cash, cash);
            assert_eq!(
                snapshot.features,
                [
                    path[step].rate_factor,
                    path[step].hazard_factor,
                    balance,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0
                ]
            );
        }
        assert_eq!(result.snapshots[2].a_to_next, 0.0);
        assert_eq!(result.snapshots[2].b_to_next, 0.0);
        for (step, next, snapshot) in [(0, 1, &result.snapshots[0]), (2, 3, &result.snapshots[1])] {
            let key = [
                step,
                path[step].rate_node,
                path[step].hazard_node,
                path[next].rate_node,
                path[next].hazard_node,
            ];
            let &(_, factor, recovery) = intervals
                .iter()
                .find(|r| r.0 == key)
                .expect("two-day branch");
            assert!(
                (snapshot.a_to_next - factor).abs() < 1e-12,
                "{key:?} {}",
                snapshot.a_to_next
            );
            assert!(
                (snapshot.b_to_next - recovery).abs() < 1e-12,
                "{key:?} {}",
                snapshot.b_to_next
            );
        }
    }
}

#[test]
fn floating_ex_coupon_detaches_dynamic_coupon_in_replay_template() {
    use crate::bond::BondSettlementConvention;

    let as_of = time::macros::date!(2025 - 01 - 15);
    let maturity = time::macros::date!(2026 - 01 - 15);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(370);
    let mut bond = term_pik_test_bond(as_of, maturity);
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!("floating coupon");
    };
    spec.coupon_type = CouponType::Cash;
    // Detach only the first semi-annual coupon (~181 days out) while keeping
    // the second (~365 days out) entitled to the buyer.
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 200,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: Some("weekends_only".into()),
    });

    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let template = ReplayTemplate::new(&tree, &bond, &market, as_of, &schedule).expect("template");

    assert_eq!(
        template.floating.len(),
        1,
        "detached first floating coupon must be excluded from dynamic replay"
    );
    assert_eq!(
        template.floating[0]
            .compiled
            .get_period()
            .get_payment_date(),
        maturity
    );
    assert!(
        template
            .static_cash
            .iter()
            .flatten()
            .all(|ev| ev.kind != CFKind::Floating),
        "detached floating coupon must not fall back into static cash"
    );
}

#[test]
fn lagged_principal_recovery_matches_settlement_path() {
    use finstack_quant_cashflows::builder::AmortizationSpec;

    let as_of = time::macros::date!(2025 - 01 - 15);
    let maturity = time::macros::date!(2026 - 01 - 15);
    let market = stochastic_test_market(as_of);
    let tree = stochastic_test_tree(375);
    let mut bond = stochastic_test_bond(as_of, maturity);
    let mut fixed =
        CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F).expect("fixed spec");
    if let CashflowSpec::Fixed(spec) = &mut fixed {
        spec.schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.calendar_id = Some("weekends_only".into());
                input.payment_lag_days = 5;
            })
            .expect("schedule update");
    }
    bond.cashflow_spec = CashflowSpec::amortizing(
        fixed,
        AmortizationSpec::LinearTo {
            final_notional: Money::from((0_i64, Currency::USD)),
        },
    );

    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let template = ReplayTemplate::new(&tree, &bond, &market, as_of, &schedule).expect("template");
    let expected_recovery_path =
        crate::bond::pricing::settlement::recovery_principal_path(&schedule)
            .expect("recovery path");

    // Check every step where a lagged amortization sits between balance_date and payment_date.
    let mut lagged_count = 0usize;
    for flow in schedule.get_flows() {
        if flow.get_kind() == CFKind::Amortization
            && let Some(balance_date) = flow.get_balance_date()
            && flow.get_date() > balance_date
        {
            lagged_count += 1;
            let balance_step = (balance_date - as_of).whole_days() as usize;
            let cash_step = (flow.get_date() - as_of).whole_days() as usize;
            assert!(cash_step > balance_step);
            // Economic balance + recovery lag adjustment must equal recovery_principal_path.
            let econ_before: f64 = template.balance_events[..=balance_step]
                .iter()
                .flatten()
                .map(|ev| ev.delta.amount())
                .sum();
            let econ = template.initial_outstanding.amount() + econ_before;
            let rec_notional = econ + template.recovery_lag_adjustment[balance_step];
            let expected = expected_recovery_path
                .iter()
                .filter(|(d, _)| *d <= balance_date)
                .map(|(_, m)| m.amount())
                .next_back()
                .expect("recovery balance");
            assert!(
                (rec_notional - expected).abs() < 1e-10,
                "at balance_date {balance_date}: rec_notional={rec_notional}, expected={expected}"
            );
        }
    }
    assert!(lagged_count > 0, "fixture must contain lagged amortization");
}

#[test]
fn paired_difference_computes_exact_student_t_ci_and_enforces_target() {
    // Offline Python reference for d = [1, 2, 3, 6]:
    // mean = 3.0, se = sqrt(7/6) = 1.0801234497346435,
    // t_{0.975, df=3} * se = 3.437434881858908.
    let up = [11.0, 12.0, 13.0, 16.0];
    let down = [10.0, 10.0, 10.0, 10.0];
    let diff = super::paired_difference(&up, &down, 1.0, Some(4.0), "paired_test")
        .expect("within target CI");
    assert!((diff.mean - 3.0).abs() < 1e-12, "mean={}", diff.mean);
    assert!(
        (diff.ci_half_width - 3.437_434_881_858_908).abs() < 1e-10,
        "ci={}",
        diff.ci_half_width
    );

    let err = super::paired_difference(&up, &down, 1.0, Some(3.0), "paired_test")
        .expect_err("CI above target must fail");
    assert!(
        err.to_string()
            .contains("paired LSMC 95% Student-t CI half-width"),
        "unexpected error: {err}"
    );
}
