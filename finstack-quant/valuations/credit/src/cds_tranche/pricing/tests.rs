//! Unit tests for the CDS tranche pricing engine.

use super::pricer::{
    CORR_BOUNDARY_WIDTH, DiscountAt, MAX_CORRELATION, MIN_CORRELATION, PoolExposure,
};
use super::*;
use crate::cds_tranche::CdsTranche;
use crate::cds_tranche::parameters::CdsTrancheParams;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
use finstack_quant_core::money::Money;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_core::instruments::PayReceive;
use std::sync::Arc;
use time::Month;

fn sample_market_context() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    // Create discount curve
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Curve builder should succeed with valid test data");

    // Create index hazard curve
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base_date)
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("Curve builder should succeed with valid test data");

    // Create base correlation curve.
    //
    // The slope must be gentle enough to stay arbitrage-free at the
    // tranchelet level: a steeply rising base correlation pushes the
    // equity-tranche EL *down*, so an over-steep curve produces
    // `EL(0,D) < EL(0,A)` at short horizons (low PD). The shape below
    // was verified to keep `EL(0,D) ≥ EL(0,A)` across all payment-date
    // PDs for this index — see `arbitrage_market_context` for the
    // converse (deliberately non-arbitrage-free) fixture.
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),  // 0-3% equity
            (7.0, 0.30),  // 0-7% junior mezzanine
            (10.0, 0.34), // 0-10% senior mezzanine
            (15.0, 0.40), // 0-15% senior
            (30.0, 0.50), // 0-30% super senior
        ])
        .build()
        .expect("Curve builder should succeed with valid test data");

    // Create credit index data
    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .build()
        .expect("Curve builder should succeed with valid test data");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered")
}

fn sample_tranche() -> CdsTranche {
    let _issue_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    {
        let tranche_params = CdsTrancheParams::gaussian(
            "CDX.NA.IG.42",                               // index_name
            42,                                           // series
            3.0,                                          // attach_pct (3%)
            7.0,                                          // detach_pct (7%)
            Money::from((10_000_000_i64, Currency::USD)), // $10MM notional
            maturity,                                     // maturity
            500.0,                                        // coupon_bp (5%)
        )
        .expect("valid tranche parameters");
        let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
        let mut tranche = CdsTranche::new(
            "CDX_IG42_3_7_5Y",
            &tranche_params,
            &schedule_params,
            crate::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters");
        tranche.date_regime = crate::CdsDateRegime::Standard;
        tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;
        tranche
    }
}

#[test]
fn test_model_creation() {
    let model = CdsTranchePricer::new();
    assert_eq!(model.copula_spec, CopulaSpec::Gaussian);
}

#[test]
fn with_copula_rejects_invalid_student_t_degrees_of_freedom() {
    let error = CdsTranchePricer::with_copula(CopulaSpec::StudentT {
        degrees_of_freedom: 2.0,
    })
    .err()
    .expect("invalid Student-t df must fail");
    assert!(error.to_string().contains("degrees of freedom"));
}

#[test]
fn upfront_uses_protection_side_and_survives_wipeout() {
    let market = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let upfront = Money::from((125000_i64, Currency::USD));
    let pricer = CdsTranchePricer::new();

    let mut seller = sample_tranche();
    let seller_base = pricer
        .price_tranche(&seller, &market, as_of)
        .expect("seller base");
    seller.upfront = Some((as_of, upfront));
    let seller_with = pricer
        .price_tranche(&seller, &market, as_of)
        .expect("seller upfront");
    assert!((seller_with.amount() - seller_base.amount() - upfront.amount()).abs() < 1e-9);

    let mut buyer = seller;
    buyer.side = PayReceive::Pay;
    buyer.upfront = None;
    let buyer_base = pricer
        .price_tranche(&buyer, &market, as_of)
        .expect("buyer base");
    buyer.upfront = Some((as_of, upfront));
    let buyer_with = pricer
        .price_tranche(&buyer, &market, as_of)
        .expect("buyer upfront");
    assert!((buyer_with.amount() - buyer_base.amount() + upfront.amount()).abs() < 1e-9);

    buyer.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: buyer.detach_pct / 100.0,
        recovered: 0.0,
    }];
    assert_eq!(
        pricer
            .price_tranche(&buyer, &market, as_of)
            .expect("wiped-out upfront")
            .amount(),
        -upfront.amount()
    );
}

#[test]
fn projected_schedule_contains_premium_and_default_rows() {
    let tranche = sample_tranche();
    let market = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let schedule = CdsTranchePricer::new()
        .build_projected_schedule(&tranche, &market, as_of)
        .expect("projected tranche schedule");

    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Fixed)
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::ProtectionPayment)
    );
}

/// The projected schedule carries exactly the discountable rows' cashflows and
/// reports the contractual start at the valuation close.
#[test]
fn projected_schedule_matches_rows_and_contractual_issue_date() {
    let tranche = sample_tranche();
    let market = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let pricer = CdsTranchePricer::new();

    let schedule = pricer
        .build_projected_schedule(&tranche, &market, as_of)
        .expect("projected tranche schedule");

    let expected_flows: Vec<_> = pricer
        .project_discountable_rows(&tranche, &market, as_of)
        .expect("projected rows")
        .into_iter()
        .map(|row| row.cashflow)
        .collect();

    assert_eq!(
        serde_json::to_value(schedule.get_flows()).expect("flows serialize"),
        serde_json::to_value(&expected_flows).expect("flows serialize")
    );
    let schedule_json = serde_json::to_value(&schedule).expect("schedule serializes");
    assert_eq!(
        schedule_json["meta"]["issue_date"],
        serde_json::to_value(tranche.contractual_start_date(as_of)).expect("date serializes")
    );
}

#[test]
fn price_matches_discounted_projected_rows() {
    let tranche = sample_tranche();
    let market = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let pricer = CdsTranchePricer::new();
    let discount = market
        .get_discount(tranche.discount_curve_id.as_ref())
        .expect("discount curve");
    let projected_rows = pricer
        .project_discountable_rows(&tranche, &market, as_of)
        .expect("projected tranche rows");
    let discounted_total = pricer
        .discount_projected_rows(&projected_rows, discount.as_ref(), as_of)
        .expect("discounted projected rows should sum");
    let pv = pricer
        .price_tranche(&tranche, &market, as_of)
        .expect("tranche pv");

    assert!((pv.amount() - discounted_total).abs() < 1e-8);
}

#[test]
fn direct_dv01_reuses_one_loss_projection_for_all_discount_shocks() {
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    let mut tranche = sample_tranche();
    tranche.attach_pct = 0.0;
    tranche.detach_pct = 3.0;
    let market = sample_market_context();
    let as_of = time::macros::date!(2025 - 01 - 01);
    let run = |metrics: &[MetricId]| {
        super::sensitivities::take_pmf_evaluations();
        let result = tranche
            .price_with_metrics(&market, as_of, metrics, Default::default())
            .expect("canonical tranche pricing");
        (result, super::sensitivities::take_pmf_evaluations())
    };
    let (base, pv_work) = run(&[]);
    let (parallel, parallel_work) = run(&[MetricId::Dv01]);
    let (combined, combined_work) = run(&[MetricId::Dv01, MetricId::BucketedDv01]);
    assert_eq!(base.value, parallel.value);
    assert_eq!(base.value, combined.value);
    let dv01 = parallel
        .metric(MetricId::Dv01)
        .expect("parallel sensitivity");
    assert!(dv01.abs() > 0.01);
    assert_eq!(combined.metric(MetricId::Dv01), Some(dv01));
    assert!(pv_work > 0);
    assert_eq!(
        (parallel_work, combined_work),
        (pv_work, pv_work),
        "a discount change must not repeat the loss distribution"
    );
}

#[test]
fn direct_dv01_matches_full_valuation_for_every_discount_bucket() {
    let mut tranche = sample_tranche();
    let as_of = time::macros::date!(2025 - 01 - 01);
    tranche.upfront = Some((
        time::macros::date!(2025 - 01 - 08),
        Money::from((125_000_i64, Currency::USD)),
    ));
    tranche.side = PayReceive::Pay;
    tranche.scenario_pricing_overrides = tranche
        .scenario_pricing_overrides
        .with_scenario_price_shock_decimal(-0.05);
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        date: time::macros::date!(2024 - 12 - 20),
        exited_issuers: Vec::new(),
        loss: 0.60 / 125.0,
        recovered: 0.40 / 125.0,
    }];
    let discount = DiscountCurve::flat(
        "USD-OIS",
        time::macros::date!(2024 - 12 - 30),
        0.05,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("different discount clock");
    let market = sample_market_context()
        .insert(discount)
        .expect("update discount curve");
    assert!(check_discount_risk(&tranche, &market, as_of).abs() > 0.01);
    tranche.attach_pct = 0.0;
    tranche.detach_pct = 3.0;
    tranche.credit_events.clear();
    assert!(check_discount_risk(&tranche, &market, as_of).abs() > 0.01);
}

fn check_discount_risk(tranche: &CdsTranche, market: &MarketContext, as_of: Date) -> f64 {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{
        MetricId, STANDARD_BUCKET_LABELS, STANDARD_BUCKETS_YEARS,
    };
    let pricer = CdsTranchePricer::for_tranche(tranche, market).expect("contract model");
    let (_, rows) = pricer
        .price_with_rows(tranche, market, as_of)
        .expect("base rows");
    let projection = BaseProjection(rows.into());
    let price = |source: &MarketContext, spec| {
        let bumped = source
            .bump([MarketBump::DiscountCurve {
                id: tranche.discount_curve_id.clone(),
                spec,
            }])
            .expect("independent shock");
        let independent = tranche.value_raw(&bumped, as_of).expect("full repricing");
        assert_eq!(
            projection
                .reprice(&pricer, tranche, &bumped, as_of)
                .expect("rediscount"),
            independent
        );
        independent
    };
    let result = tranche
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::BucketedDv01, MetricId::Dv01],
            Default::default(),
        )
        .expect("discount risk");
    assert_eq!(
        result.value,
        tranche.value(market, as_of).expect("independent mark")
    );
    let expected = (price(market, BumpSpec::parallel_bp(1.0))
        - price(market, BumpSpec::parallel_bp(-1.0)))
        / 2.0;
    assert_eq!(result.metric(MetricId::Dv01), Some(expected));
    let grid = STANDARD_BUCKETS_YEARS;
    let conditioned = market.condition(as_of).expect("rebase discount clock");
    for (i, &label) in STANDARD_BUCKET_LABELS.iter().enumerate() {
        let shift = |bp| {
            BumpSpec::triangular_key_rate_bucket_bp(
                grid[..i].last().copied(),
                grid[i],
                grid.get(i + 1).copied(),
                bp,
            )
        };
        let expected = (price(&conditioned, shift(1.0)) - price(&conditioned, shift(-1.0))) / 2.0;
        let key = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", label]);
        assert_eq!(result.metric(key), Some(expected), "{label}");
    }
    expected
}

#[test]
fn direct_dv01_bucket_state_is_pristine_after_success_and_error() {
    use crate::cds::metrics::dv01::{DiscountShock, rate_bumped_market_with_hazard_replay};
    use finstack_quant_core::market_data::bumps::BumpSpec;
    use finstack_quant_valuations_core::metrics::MetricContext;

    let as_of = time::macros::date!(2025 - 01 - 01);
    let tranche = sample_tranche();
    let id = tranche.discount_curve_id.clone();
    let ctx = MetricContext::new(
        Arc::new(tranche),
        Arc::new(sample_market_context()),
        as_of,
        Money::from((0_i64, Currency::USD)),
        Default::default(),
    );
    let conditioned = ctx.curves.condition(as_of).expect("conditioned market");
    let mark = |market: &MarketContext| {
        market
            .get_discount(&id)
            .expect("discount")
            .df(5.0)
            .expect("5y df")
    };
    let base = mark(&conditioned);
    let shock = |bp| {
        rate_bumped_market_with_hazard_replay(
            &ctx,
            &id,
            DiscountShock::Direct(
                &conditioned,
                BumpSpec::triangular_key_rate_bucket_bp(Some(3.0), 5.0, Some(7.0), bp),
            ),
            [],
        )
    };
    let up = mark(&shock(1.0).expect("up shock"));
    assert!(up < base);
    assert_eq!(mark(&conditioned), base);
    assert!(shock(f64::NAN).is_err());
    assert_eq!(mark(&conditioned), base);
    assert_eq!(mark(&ctx.curves), base);
    assert_eq!(mark(&shock(1.0).expect("repeat shock")), up);
}

#[test]
fn direct_dv01_preserves_pool_copula_and_residual_cashflows() {
    use time::macros::date;

    let mut tranche = sample_tranche();
    let as_of = date!(2025 - 01 - 01);
    tranche.maturity = date!(2025 - 03 - 20);
    let market = sample_market_context();
    let index = concentration_test_index(2, 0.90);
    let named = market
        .clone()
        .insert(Arc::clone(index.index_credit_curve()))
        .expect("issuer curve")
        .insert(Arc::clone(index.base_correlation_curve()))
        .expect("correlation")
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("concentrated pool");
    assert_ne!(check_discount_risk(&tranche, &named, as_of), 0.0);

    let small_index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("index")
        .to_builder()
        .num_constituents(4)
        .build()
        .expect("small pool");
    let small = market
        .clone()
        .insert_credit_index("CDX.NA.IG.42", small_index)
        .expect("small market");
    tranche.copula = crate::cds_tranche::TrancheCopula::Explicit {
        spec: CopulaSpec::StudentT {
            degrees_of_freedom: 48.0,
        },
    };
    assert_ne!(check_discount_risk(&tranche, &small, as_of), 0.0);

    tranche.copula = crate::cds_tranche::TrancheCopula::gaussian();
    tranche.upfront = Some((
        date!(2025 - 03 - 27),
        Money::from((125_000_i64, Currency::USD)),
    ));
    assert_ne!(
        check_discount_risk(&tranche, &market, date!(2025 - 03 - 21)),
        0.0
    );
    assert_eq!(
        check_discount_risk(&tranche, &market, date!(2025 - 03 - 31)),
        0.0
    );
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        date: date!(2024 - 12 - 27),
        exited_issuers: Vec::new(),
        loss: 0.08,
        recovered: 0.0,
    }];
    let residual = MarketContext::new()
        .insert(market.get_discount("USD-OIS").expect("residual discount"))
        .expect("discount-only market");
    assert_ne!(check_discount_risk(&tranche, &residual, as_of), 0.0);
}

#[test]
fn direct_dv01_does_not_bypass_custom_model_dispatch() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::{
        InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingError,
    };
    use finstack_quant_valuations_core::results::ValuationResult;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CustomMark(Arc<AtomicUsize>);
    impl Pricer for CustomMark {
        fn key(&self) -> PricerKey {
            PricerKey::new(InstrumentType::CdsTranche, ModelKey::HazardRate)
        }

        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            _: &MarketContext,
            as_of: Date,
        ) -> std::result::Result<ValuationResult, PricingError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(ValuationResult::stamped(
                instrument.id(),
                as_of,
                Money::from((123_i64, Currency::USD)),
            ))
        }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = PricerRegistry::default();
    registry
        .register(CustomMark(Arc::clone(&calls)))
        .expect("custom tranche pricer");
    let result = sample_tranche()
        .price_with_metrics(
            &sample_market_context(),
            time::macros::date!(2025 - 01 - 01),
            &[MetricId::Dv01, MetricId::BucketedDv01],
            PricingOptions::default().with_registry(Arc::new(registry)),
        )
        .expect("replacement pricer valuation");
    assert_eq!(result.value.amount(), 123.0);
    assert_eq!(result.metric(MetricId::Dv01), Some(0.0));
    assert_eq!(result.metric(MetricId::BucketedDv01), Some(0.0));
    assert_eq!(calls.load(Ordering::Relaxed), 25);
}

#[test]
fn test_conditional_default_probability() {
    let model = CdsTranchePricer::new();
    let correlation = 0.30;
    let default_threshold = model
        .copula_spec
        .prepare_marginal(0.05)
        .expect("valid probability"); // 5% default probability

    let conditional = |factor: f64| {
        model
            .copula()
            .conditional_default_prob_prepared(default_threshold, &[factor], correlation)
            .expect("valid copula inputs")
    };

    // Test with market factor = 0 (should be reasonable value close to original default prob)
    let cond_prob = conditional(0.0);
    assert!(
        cond_prob > 0.01 && cond_prob < 0.1,
        "Expected reasonable default prob, got {}",
        cond_prob
    );

    // Test with negative market factor (should increase default prob)
    let cond_prob_neg = conditional(-1.0);
    assert!(cond_prob_neg > 0.05);

    // Test with positive market factor (should decrease default prob)
    let cond_prob_pos = conditional(1.0);
    assert!(cond_prob_pos < 0.05);
}

#[test]
fn test_tranche_pricing_integration() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    // Test that pricing doesn't panic and returns a reasonable result
    let result = model.price_tranche(&tranche, &market_ctx, as_of);
    assert!(result.is_ok());

    let pv = result.expect("Tranche pricing should succeed in test");
    assert_eq!(pv.currency(), Currency::USD);
    // PV should be finite (could be positive or negative)
    assert!(pv.amount().is_finite());
}

#[test]
fn test_equity_helper_matches_explicit_params_pv() {
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();

    let helper_params = CdsTrancheParams::gaussian_equity_tranche(
        "CDX.NA.IG.42",
        42,
        Money::from((10_000_000_i64, Currency::USD)),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");
    let mut helper_tranche = CdsTranche::new(
        "CDX_IG42_0_3_HELPER",
        &helper_params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if helper_tranche.start_date.is_none()
        && helper_tranche.date_regime != crate::CdsDateRegime::Standard
    {
        helper_tranche.start_date = Some(as_of);
    }

    let explicit_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        0.0,
        3.0,
        Money::from((10_000_000_i64, Currency::USD)),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");
    let mut explicit_tranche = CdsTranche::new(
        "CDX_IG42_0_3_EXPLICIT",
        &explicit_params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if explicit_tranche.start_date.is_none()
        && explicit_tranche.date_regime != crate::CdsDateRegime::Standard
    {
        explicit_tranche.start_date = Some(as_of);
    }

    let pv_helper = model
        .price_tranche(&helper_tranche, &market_ctx, as_of)
        .expect("Tranche pricing should succeed in test")
        .amount();
    let pv_explicit = model
        .price_tranche(&explicit_tranche, &market_ctx, as_of)
        .expect("Tranche pricing should succeed in test")
        .amount();

    let diff = (pv_helper - pv_explicit).abs();
    let scale = pv_explicit.abs().max(1.0);
    assert!(diff < 1e-8 * scale);
}

#[test]
fn test_hetero_matches_homogeneous_when_issuers_equal() {
    let ctx_base = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let mut tranche = sample_tranche();
    tranche.coupon_bp = 0.0; // isolate protection leg

    // Build a context with issuer curves identical to index curve
    let index_data = ctx_base
        .get_credit_index("CDX.NA.IG.42")
        .expect("Credit index should exist in test context");
    let mut issuer_curves = finstack_quant_core::FxHashMap::default();
    for i in 0..10 {
        let id = format!("ISSUER-{:03}", i + 1);
        issuer_curves.insert(id, std::sync::Arc::clone(index_data.index_credit_curve()));
    }
    let hetero_index = CreditIndexData::builder()
        .num_constituents(10)
        .recovery_rate(index_data.recovery_rate())
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .issuer_curves(issuer_curves)
        .build()
        .expect("Curve builder should succeed with valid test data");
    let ctx = ctx_base
        .clone()
        .insert_credit_index("CDX.NA.IG.42", hetero_index)
        .expect("Credit index dependencies should be registered");
    // Same ten-name pool without issuer curves: the homogeneous path.
    let homo_index = CreditIndexData::builder()
        .num_constituents(10)
        .recovery_rate(index_data.recovery_rate())
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .build()
        .expect("Curve builder should succeed with valid test data");
    let ctx_homo = ctx_base
        .insert_credit_index("CDX.NA.IG.42", homo_index)
        .expect("Credit index dependencies should be registered");

    let pricer = CdsTranchePricer::new();
    let pv_homo = pricer
        .price_tranche(&tranche, &ctx_homo, as_of)
        .expect("Tranche pricing should succeed in test")
        .amount();
    let pv_hetero = pricer
        .price_tranche(&tranche, &ctx, as_of)
        .expect("Tranche pricing should succeed in test")
        .amount();
    assert!((pv_homo - pv_hetero).abs() < 1e-2 * pv_homo.abs().max(1.0));
}

fn concentration_test_index(count: usize, first_weight: f64) -> CreditIndexData {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let hazard = Arc::new(
        HazardCurve::builder("CONCENTRATION")
            .base_date(base)
            .recovery_rate(0.4)
            .knots([(10.0, 0.05)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard"),
    );
    let correlation = Arc::new(
        BaseCorrelationCurve::builder("CONCENTRATION-CORR")
            .knots([(3.0, 0.3), (7.0, 0.3), (100.0, 0.3)])
            .build()
            .expect("correlation"),
    );
    let curves: Vec<_> = (0..count)
        .map(|i| (format!("NAME-{i}"), Arc::clone(&hazard)))
        .collect();
    let weights: Vec<_> = (0..count)
        .map(|i| {
            (
                format!("NAME-{i}"),
                if i == 0 {
                    first_weight
                } else {
                    (1.0 - first_weight) / (count - 1) as f64
                },
            )
        })
        .collect();
    CreditIndexData::builder()
        .num_constituents(count as u16)
        .recovery_rate(0.4)
        .index_credit_curve(hazard)
        .base_correlation_curve(correlation)
        .issuer_curves(curves)
        .issuer_weights(weights)
        .build()
        .expect("concentration index")
}

fn concentration_test_loss(pricer: &CdsTranchePricer, index: &CreditIndexData) -> f64 {
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date");
    let capped = |cap| {
        pricer
            .calculate_equity_tranche_capped(
                cap,
                0.3,
                index,
                maturity,
                super::pricer::PoolExposure::Loss,
            )
            .expect("capped loss")
    };
    (capped(7.0) - capped(3.0)) / 0.04
}

#[test]
fn heterogeneous_one_name_limit_ignores_zero_weight_constituents() {
    let one = concentration_test_index(1, 1.0);
    let padded = concentration_test_index(80, 1.0);
    let expected = 1.0 - (-0.05_f64).exp();
    let pricer = CdsTranchePricer::new();
    let actual = concentration_test_loss(&pricer, &padded);
    assert!((actual - expected).abs() < 1e-8, "{actual}");
    assert!((actual - concentration_test_loss(&pricer, &one)).abs() < 1e-12);
}

#[test]
fn heterogeneous_work_limit_preflights_large_pools() {
    // Creating 3,000 shared curve handles is cheap; evaluating their factor
    // integrals is deliberately avoided by the resource preflight.
    let index = concentration_test_index(3_000, 0.8);
    let pricer = CdsTranchePricer::new();
    let error = pricer
        .calculate_equity_tranche_capped(
            7.0,
            0.3,
            &index,
            Date::from_calendar_date(2026, Month::January, 1).expect("date"),
            super::pricer::PoolExposure::Loss,
        )
        .expect_err("preflight must reject excessive conditional work");
    assert!(error.to_string().contains("issuer-grid visits"));
}

/// Item 4: the homogeneity-detection thresholds for PD, LGD and weight must
/// be a single consistent tolerance. Previously PD used the 1e-12 probit
/// clamp while LGD/weight used 1e-9, so a pool uniform in LGD/weight but with
/// PD dispersion in the (1e-12, 1e-9) gap was routed inconsistently — a
/// discontinuous model-branch switch. This test prices a pool whose issuers
/// are identical (truly homogeneous) and one whose issuers carry a tiny
/// sub-tolerance perturbation; both must price as the homogeneous pool, with
/// no discontinuity between them.
#[test]
fn homogeneity_detection_uses_consistent_tolerance() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let as_of = base_date;

    let discount_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
    let index_curve =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("CDX.NA.IG.42")
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, 0.012),
                (3.0, 0.017),
                (5.0, 0.022),
                (10.0, 0.028),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("index curve");
    let base_corr =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder("BC")
            .knots(vec![(3.0, 0.25), (7.0, 0.30), (10.0, 0.34), (30.0, 0.50)])
            .build()
            .expect("base corr");

    // Build an index whose 20 issuer curves differ from the index curve by a
    // PD perturbation of `pd_shift` (applied as a hazard-knot bump). With
    // `pd_shift = 0` the pool is exactly homogeneous; with a sub-tolerance
    // shift it must still be classified homogeneous under the unified
    // tolerance.
    let build_ctx = |hazard_shift: f64| {
        let mut issuer_curves = finstack_quant_core::FxHashMap::default();
        for i in 0..20 {
            let id = format!("ISSUER-{:03}", i + 1);
            let hz = finstack_quant_core::market_data::term_structures::HazardCurve::builder(
                id.as_str(),
            )
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, 0.012 + hazard_shift),
                (3.0, 0.017 + hazard_shift),
                (5.0, 0.022 + hazard_shift),
                (10.0, 0.028 + hazard_shift),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("issuer curve");
            issuer_curves.insert(id, Arc::new(hz));
        }
        let index = CreditIndexData::builder()
            .num_constituents(20)
            .recovery_rate(0.40)
            .index_credit_curve(Arc::new(index_curve.clone()))
            .base_correlation_curve(Arc::new(base_corr.clone()))
            .issuer_curves(issuer_curves)
            .build()
            .expect("index data");
        let mut market = MarketContext::new()
            .insert(discount_curve.clone())
            .expect("insert market curve")
            .insert(Arc::clone(index.index_credit_curve()))
            .expect("insert market curve")
            .insert(Arc::clone(index.base_correlation_curve()))
            .expect("insert market curve");
        for curve in index
            .issuer_credit_curves()
            .expect("Issuer curves should exist")
            .values()
        {
            market
                .insert_mut(Arc::clone(curve))
                .expect("insert market curve");
        }
        market
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("Credit index dependencies should be registered")
    };

    let params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        0.0,
        3.0,
        Money::from((10000000_i64, Currency::USD)),
        as_of.add_months(60).expect("valid fixture date"),
        0.0,
    )
    .expect("valid tranche parameters");
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
    let mut tranche = CdsTranche::new(
        "CDX_IG42_0_3_5Y",
        &params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(as_of);
    }

    let pricer = CdsTranchePricer::new();

    // Exactly homogeneous (shift 0): all PD/LGD/weight identical.
    let pv_exact_homo = pricer
        .price_tranche(&tranche, &build_ctx(0.0), as_of)
        .expect("homogeneous pricing")
        .amount();
    // Sub-tolerance PD perturbation: hazard knots shifted by 1e-11, which
    // produces a PD dispersion well below the 1e-9 unified tolerance but
    // ABOVE the old 1e-12 PD threshold. Under the old inconsistent
    // thresholds this could flip to the heterogeneous branch and price
    // discontinuously; under the unified tolerance it must stay homogeneous.
    let pv_sub_tol = pricer
        .price_tranche(&tranche, &build_ctx(1e-11), as_of)
        .expect("near-homogeneous pricing")
        .amount();

    assert!(
        (pv_exact_homo - pv_sub_tol).abs() <= 1e-6 * pv_exact_homo.abs().max(1.0),
        "a sub-tolerance PD perturbation must not cause a discontinuous \
         model-branch switch: pv(shift=0)={pv_exact_homo}, pv(shift=1e-11)={pv_sub_tol}"
    );
}

#[test]
fn test_expected_loss_calculation() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();

    let expected_loss = model.calculate_expected_loss(&tranche, &market_ctx);
    assert!(expected_loss.is_ok());

    let loss = expected_loss.expect("Expected loss calculation should succeed in test");
    assert!(loss >= 0.0); // Expected loss should be non-negative
    assert!(loss.is_finite());
}

#[test]
fn test_payment_schedule_generation() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let schedule = model.generate_payment_schedule(&tranche, as_of);
    assert!(schedule.is_ok());

    let dates = schedule.expect("Schedule generation should succeed in test");
    assert!(!dates.is_empty());
    assert!(dates[0] > as_of); // First payment should be after as_of
    assert!(*dates.last().expect("Schedule should not be empty") <= tranche.maturity); // Last payment should not exceed maturity

    // Check dates are in ascending order
    for window in dates.windows(2) {
        assert!(window[0] < window[1]);
    }
}

#[test]
fn test_payment_schedule_imm_vs_non_imm() {
    let model = CdsTranchePricer::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let mut imm_tranche = sample_tranche();
    imm_tranche.date_regime = crate::CdsDateRegime::Standard;
    imm_tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;
    imm_tranche.start_date =
        Some(Date::from_calendar_date(2025, Month::March, 20).expect("cds date"));
    imm_tranche.maturity = Date::from_calendar_date(2030, Month::March, 20).expect("cds date");
    let imm_dates = model
        .generate_payment_schedule(&imm_tranche, as_of)
        .expect("IMM schedule should succeed");
    assert!(!imm_dates.is_empty());
    // The IMM schedule is built from CDS roll dates and then business-day
    // adjusted with the tranche's calendar (`weekends_only`) under the
    // tranche's convention, so a 20th falling on a weekend legitimately moves.
    // Assert the roll-date origin survives the adjustment rather than that
    // every payment date is itself a 20th.
    for date in &imm_dates {
        assert!(
            !matches!(
                date.weekday(),
                time::Weekday::Saturday | time::Weekday::Sunday
            ),
            "adjusted IMM payment {date} must fall on a business day"
        );
        let derives_from_roll_date = (0..4).any(|back| {
            date.checked_sub(time::Duration::days(back))
                .is_some_and(finstack_quant_core::dates::is_cds_date)
        });
        assert!(
            derives_from_roll_date,
            "adjusted IMM payment {date} must derive from a CDS roll date"
        );
    }

    let mut non_imm_tranche = sample_tranche();
    non_imm_tranche.date_regime = crate::CdsDateRegime::Bespoke;
    non_imm_tranche.start_date =
        Some(Date::from_calendar_date(2025, Month::January, 15).expect("valid date"));
    non_imm_tranche.maturity =
        Date::from_calendar_date(2026, Month::January, 15).expect("valid date");
    let non_imm_dates = model
        .generate_payment_schedule(&non_imm_tranche, as_of)
        .expect("non-IMM schedule should succeed");
    assert!(!non_imm_dates.is_empty());
    assert!(
        non_imm_dates
            .iter()
            .any(|d| !finstack_quant_core::dates::is_cds_date(*d)),
        "Non-IMM schedule should include non-CDS dates"
    );
}

#[test]
fn new_honors_monthly_schedule_params() {
    let model = CdsTranchePricer::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");
    let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("Valid test date");
    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        3.0,
        7.0,
        Money::from((10000000_i64, Currency::USD)),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");
    let mut schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
    schedule_params.frequency = finstack_quant_core::dates::Tenor::monthly();
    let mut tranche = CdsTranche::new(
        "CDX_MONTHLY",
        &tranche_params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(as_of);
    }

    assert!(
        tranche.date_regime != crate::CdsDateRegime::Standard,
        "CdsTranche::new must honor ScheduleParams rather than implicit IMM"
    );
    assert_eq!(
        tranche.frequency,
        finstack_quant_core::dates::Tenor::monthly()
    );
    assert_eq!(tranche.calendar_id.as_deref(), Some("weekends_only"));

    let dates = model
        .generate_full_payment_schedule(&tranche, as_of)
        .expect("monthly non-IMM schedule");
    assert!(
        dates
            .iter()
            .any(|d| !finstack_quant_core::dates::is_cds_date(*d)),
        "monthly new() schedule must use the frequency branch, not next_cds_date"
    );
    // Short-front monthly from 15 Jan 2025 to 15 Jan 2026 is 12 coupons plus the start date.
    assert_eq!(
        dates.len(),
        13,
        "monthly frequency should produce 12 payment dates plus the start, got {dates:?}"
    );
}

#[test]
fn standard_constructor_uses_imm_cds_dates() {
    let model = CdsTranchePricer::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::March, 20).expect("cds date");
    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        3.0,
        7.0,
        Money::from((10000000_i64, Currency::USD)),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");
    let tranche = CdsTranche::standard(
        "CDX_STANDARD",
        &tranche_params,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");

    assert_eq!(tranche.date_regime, crate::CdsDateRegime::Standard);
    assert!(tranche.calendar_id.is_none());

    let periods = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("IMM periods");
    assert!(
        periods
            .iter()
            .all(|p| finstack_quant_core::dates::is_cds_date(p.accrual_end)),
        "contractual accrual boundaries must stay on CDS roll dates"
    );
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict("weekends_only").expect("calendar");
    for period in periods {
        assert_eq!(
            period.payment_date,
            finstack_quant_core::dates::adjust(
                period.accrual_end,
                tranche.business_day_convention,
                calendar
            )
            .expect("payment")
        );
    }
}

#[test]
fn test_el_curve_monotonicity() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let schedule = model
        .generate_payment_schedule(&tranche, as_of)
        .expect("Schedule generation should succeed in test");
    let index_data_arc = market_ctx
        .get_credit_index(&tranche.credit_index_id)
        .expect("Credit index should exist in test context");
    let el_curve = model.build_el_wd_curve(&tranche, &index_data_arc, &schedule);

    assert!(el_curve.is_ok());
    let curve: Vec<f64> = el_curve
        .expect("EL curve building should succeed in test")
        .iter()
        .map(|point| point.el_fraction)
        .collect();

    // EL should be non-decreasing and bounded [0,1]
    // Allow for small numerical deviations due to base correlation model limitations
    // The base correlation model can have inconsistencies at knot points
    const NUMERICAL_TOLERANCE: f64 = 0.01; // Allow up to 1% EL fraction decrease

    for (i, &el_fraction) in curve.iter().enumerate() {
        assert!(
            (0.0..=1.0).contains(&el_fraction),
            "EL fraction {} at index {} out of bounds",
            el_fraction,
            i
        );

        if i > 0 {
            let decrease = curve[i - 1] - el_fraction;
            assert!(
                decrease <= NUMERICAL_TOLERANCE,
                "EL fraction decreased significantly from {} to {} (decrease: {})",
                curve[i - 1],
                el_fraction,
                decrease
            );
        }
    }
}

#[test]
fn test_correlation_delta_calculation() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let corr_delta = model.calculate_correlation_delta(&tranche, &market_ctx, as_of);
    assert!(corr_delta.is_ok());

    let sensitivity = corr_delta.expect("Correlation delta calculation should succeed in test");
    assert!(sensitivity.is_finite());
    // Correlation sensitivity should be finite and reasonable in magnitude
}

#[test]
fn test_jump_to_default_calculation() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let jtd = model.calculate_jump_to_default(&tranche, &market_ctx, as_of);
    assert!(jtd.is_ok());

    let impact = jtd.expect("Jump to default calculation should succeed in test");
    assert!(impact >= 0.0); // Impact should be non-negative
    assert!(impact.is_finite());
}

#[test]
fn test_pv_decomposition_consistency() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let discount_curve = market_ctx
        .get_discount(tranche.discount_curve_id.as_ref())
        .expect("Discount curve should exist in test context");
    let projected_rows = model
        .project_discountable_rows(&tranche, &market_ctx, as_of)
        .expect("Projected rows should build in test");
    let premium = model
        .discount_projected_rows(
            &projected_rows
                .iter()
                .filter(|row| row.cashflow.get_kind() == CFKind::Fixed)
                .cloned()
                .collect::<Vec<_>>(),
            discount_curve.as_ref(),
            as_of,
        )
        .expect("Premium PV calculation should succeed in test");
    let protection = model
        .discount_projected_rows(
            &projected_rows
                .iter()
                .filter(|row| row.cashflow.get_kind() == CFKind::ProtectionPayment)
                .cloned()
                .collect::<Vec<_>>(),
            discount_curve.as_ref(),
            as_of,
        )
        .expect("Protection PV calculation should succeed in test");

    assert!(premium.is_finite());
    assert!(protection.is_finite());
    match tranche.side {
        PayReceive::Receive => {
            assert!(premium >= 0.0);
            assert!(protection <= 0.0);
        }
        PayReceive::Pay => {
            assert!(premium <= 0.0);
            assert!(protection >= 0.0);
        }
    }
}

#[test]
fn test_extreme_correlation_numerical_stability() {
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let _as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let index_data_arc = market_ctx
        .get_credit_index("CDX.NA.IG.42")
        .expect("Credit index should exist in test context");

    // Test extreme correlation values that are challenging for numerical stability
    let extreme_correlations = [1e-10, 1e-6, 0.001, 0.999, 1.0 - 1e-6, 1.0 - 1e-10];

    for &test_correlation in &extreme_correlations {
        // Create a correlation curve with extreme values
        let extreme_corr_curve =
            finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder(
                "TEST_EXTREME",
            )
            .knots(vec![
                (3.0, test_correlation),
                (7.0, test_correlation),
                (10.0, test_correlation),
                (15.0, test_correlation),
                (30.0, test_correlation),
            ])
            .build()
            .expect("BaseCorrelationCurve builder should succeed with valid test data");

        // Create index data with extreme correlation
        let extreme_index_data = CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.40)
            .index_credit_curve(std::sync::Arc::clone(index_data_arc.index_credit_curve()))
            .base_correlation_curve(std::sync::Arc::new(extreme_corr_curve))
            .build()
            .expect("BaseCorrelationCurve builder should succeed with valid test data");

        // Test equity tranche loss calculation
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");
        let result = model.calculate_equity_tranche_capped(
            7.0, // 7% detachment
            test_correlation,
            &extreme_index_data,
            maturity,
            PoolExposure::Loss,
        );

        assert!(
            result.is_ok(),
            "Equity tranche loss calculation failed for correlation={}",
            test_correlation
        );

        let expected_loss = result.expect("Equity tranche loss calculation should succeed in test");
        assert!(
            expected_loss.is_finite(),
            "Expected loss should be finite for correlation={}, got {}",
            test_correlation,
            expected_loss
        );
        assert!(
            (0.0..=1.0).contains(&expected_loss),
            "Expected loss should be in [0,1] for correlation={}, got {}",
            test_correlation,
            expected_loss
        );
    }
}

#[test]
fn test_smooth_correlation_boundary_transitions() {
    let model = CdsTranchePricer::new();

    // Test that smooth boundary transitions work correctly
    let test_values = [
        0.005, 0.009, 0.011, 0.015, // Near min boundary (0.01)
        0.985, 0.989, 0.991, 0.995, // Near max boundary (0.99)
    ];

    for &test_corr in &test_values {
        let smoothed = model.smooth_correlation_boundary(test_corr);

        // Should be finite and within expanded bounds
        assert!(
            smoothed.is_finite(),
            "Smoothed correlation should be finite for input={}",
            test_corr
        );
        assert!(
            (0.005..=0.995).contains(&smoothed),
            "Smoothed correlation {} should be in reasonable bounds for input={}",
            smoothed,
            test_corr
        );

        // Should be continuous (no big jumps)
        let nearby = test_corr + 0.001;
        let smoothed_nearby = model.smooth_correlation_boundary(nearby);
        let transition_smoothness = (smoothed_nearby - smoothed).abs();

        assert!(
            transition_smoothness < 0.01,
            "Boundary transition should be smooth: jump of {} between {} and {}",
            transition_smoothness,
            test_corr,
            nearby
        );
    }
}

/// The soft clamp must be value- and slope-continuous (C¹) at both seams:
/// exactly the identity at `min+w` / `max−w`, with unit one-sided slope.
/// The previous tanh construction jumped by ≈ 0.12·w at each seam, which
/// correlation finite differences straddling the seam picked up as a
/// spurious sensitivity.
#[test]
fn test_smooth_correlation_boundary_c1_at_seams() {
    let model = CdsTranchePricer::new();
    let (min_c, max_c, w) = (MIN_CORRELATION, MAX_CORRELATION, CORR_BOUNDARY_WIDTH);

    for seam in [min_c + w, max_c - w] {
        // Value continuity: at the seam the map must equal the identity.
        let at_seam = model.smooth_correlation_boundary(seam);
        assert!(
            (at_seam - seam).abs() < 1e-12,
            "seam {seam}: smoothing must equal identity, got {at_seam}"
        );

        // C¹: one-sided difference quotients on both sides must both be ~1.
        let h = 1e-7;
        let slope_out = (model.smooth_correlation_boundary(seam)
            - model.smooth_correlation_boundary(seam - h))
            / h;
        let slope_in = (model.smooth_correlation_boundary(seam + h)
            - model.smooth_correlation_boundary(seam))
            / h;
        assert!(
            (slope_out - 1.0).abs() < 1e-4 && (slope_in - 1.0).abs() < 1e-4,
            "seam {seam}: one-sided slopes must both be ~1 (got {slope_out}, {slope_in})"
        );
    }

    // Wings decay toward the bounds and never overshoot them. Far in the
    // wing the exponential underflows to exactly the bound in f64, so the
    // mathematical strict inequality is asserted only near the seam.
    assert!(model.smooth_correlation_boundary(min_c) > min_c);
    assert!(model.smooth_correlation_boundary(max_c) < max_c);
    assert!(model.smooth_correlation_boundary(-0.5) >= min_c);
    assert!(model.smooth_correlation_boundary(0.999_9) <= max_c);
    assert!(model.smooth_correlation_boundary(1.5) <= max_c);
}

#[test]
fn test_conditional_default_probability_is_bounded_at_smoothed_correlations() {
    let model = CdsTranchePricer::new();
    let default_threshold = model
        .copula_spec
        .prepare_marginal(0.05)
        .expect("valid probability"); // 5% unconditional default prob

    // Pricing passes every base correlation through the smooth boundary
    // before the copula conditional, including degenerate inputs.
    let correlations = [1e-8, 0.01, 0.3, 0.7, 0.99, 1.0 - 1e-8];
    let market_factors = [-4.0, -2.0, -1.0, 0.0, 1.0, 2.0, 4.0];

    for &correlation in &correlations {
        let smoothed = model.smooth_correlation_boundary(correlation);
        for &market_factor in &market_factors {
            let prob = model
                .copula()
                .conditional_default_prob_prepared(default_threshold, &[market_factor], smoothed)
                .expect("valid copula inputs");
            assert!(
                (0.0..=1.0).contains(&prob),
                "conditional prob should be finite in [0,1]: got {} for ρ={}, Z={}",
                prob,
                correlation,
                market_factor
            );
        }
    }
}

#[test]
fn test_realized_loss_impact() {
    let model = CdsTranchePricer::new();
    let mut tranche = sample_tranche();
    // 0-3% tranche
    tranche.attach_pct = 0.0;
    tranche.detach_pct = 3.0;
    tranche.series = 42;
    tranche.credit_events.clear();
    tranche.date_regime = crate::CdsDateRegime::Standard;
    tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;

    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    // 1. Price with no prior loss
    let pv_clean = model
        .price_tranche(&tranche, &market_ctx, as_of)
        .expect("Pricing clean tranche")
        .amount();

    // 2. Price with 1% realized loss (portfolio lost 1%, so tranche is 1/3 wiped out)
    // Remaining tranche is effectively [0, (3-1)/(1-0.01)] = [0, 2.02%] on surviving portfolio
    // Outstanding notional starts at 2/3 of original
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.01,
        recovered: 0.006,
    }];
    let pv_loss = model
        .price_tranche(&tranche, &market_ctx, as_of)
        .expect("Pricing tranche with loss")
        .amount();

    // The PV should be different
    assert!(pv_loss != pv_clean, "Realized loss should impact PV");

    // 3. Price with 4% realized loss (tranche wiped out)
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.04,
        recovered: 0.0,
    }];
    let pv_wiped = model
        .price_tranche(&tranche, &market_ctx, as_of)
        .expect("Pricing wiped tranche")
        .amount();

    assert_eq!(pv_wiped, 0.0, "Wiped out tranche should have 0 PV");
}

// ========================= EDGE CASE TESTS =========================

#[test]
fn subpercent_contracts_use_percentage_points_without_a_minimum_width() {
    let market = sample_market_context();
    let pricer = CdsTranchePricer::new();
    let as_of = time::macros::date!(2025 - 01 - 01);
    // One of 125 names at 60% LGD loses 0.48 percentage points.
    for (detach, expected_share) in [(0.5, 0.96), (1.0, 0.48)] {
        let tranche = super_senior_tranche(0.0, detach);
        let jump = pricer
            .calculate_jump_to_default(&tranche, &market, as_of)
            .expect("jump");
        assert!((jump / tranche.notional.amount() - expected_share).abs() < 1e-12);
    }

    // All three bands exhaust on exactly the first default. Even the raised
    // one must retain the full payoff, without subtracting near-equal caps.
    let first_default = pricer
        .calculate_expected_loss(&super_senior_tranche(0.0, 0.25), &market)
        .expect("first-default loss");
    assert!(first_default > 0.0);
    let width = 100.0 * 2.0_f64.powi(-44);
    for attach in [0.0, 0.390625] {
        let tranche = super_senior_tranche(attach, attach + width);
        let loss = pricer
            .calculate_expected_loss(&tranche, &market)
            .expect("thin loss");
        assert!((loss - first_default).abs() < 1e-6 * first_default);
        let jump = pricer
            .calculate_jump_to_default(&tranche, &market, as_of)
            .expect("thin jump");
        assert!((jump / tranche.notional.amount() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn thin_bands_on_a_concentrated_pool_use_the_issuer_default_probability() {
    // The larger name loses 54% and recovers 36% on default. The smaller
    // name alone cannot touch either band, regardless of the copula.
    let index = concentration_test_index(2, 0.9);
    let pricer = CdsTranchePricer::new();
    let date = time::macros::date!(2026 - 01 - 01);
    let expected = 1.0 - (-0.05_f64).exp();
    for (attach, expected_loss, expected_wd) in [(20.0, expected, 0.0), (75.0, 0.0, expected)] {
        let tranche = super_senior_tranche(attach, attach + 1e-10);
        let points = pricer
            .build_el_wd_curve(&tranche, &index, &[date])
            .expect("resolved band");
        assert!((points[0].el_fraction - expected_loss).abs() < 1e-8);
        assert!((points[0].wd_fraction - expected_wd).abs() < 1e-8);
    }
}

#[test]
fn recovery_does_not_hit_a_lower_band_when_complementary_strikes_round_together() {
    let market = recovery_market_context(0.97, 1.0);
    let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
    let index = index
        .to_builder()
        .num_constituents(1)
        .build()
        .expect("one name");
    let tranche = super_senior_tranche(3.0, 3.0_f64.next_up());
    let pricer = CdsTranchePricer::new();
    let point = pricer
        .build_el_wd_curve(&tranche, &index, &[tranche.maturity])
        .expect("thin band")[0];
    assert!(point.el_fraction > 0.0);
    assert_eq!(point.wd_fraction, 0.0);
}

#[test]
fn ulp_wide_band_uses_the_same_quoted_width_for_loss_and_jump() {
    let recovery = 0.5_f64.next_down().next_down();
    let market = recovery_market_context(recovery, 1.0);
    let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
    let one = index
        .to_builder()
        .num_constituents(1)
        .build()
        .expect("one name");
    let market = market
        .insert_credit_index("CDX.NA.IG.42", one)
        .expect("single-name index");
    let mut tranche = super_senior_tranche(50.0, 50.0_f64.next_up().next_up());
    let pricer = CdsTranchePricer::new();
    let as_of = time::macros::date!(2025 - 01 - 01);
    let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
    let pd = pricer
        .get_default_probability(
            &index,
            pricer
                .years_from_base(&index, tranche.maturity)
                .expect("time"),
        )
        .expect("PD");
    // The name hits 2^-53 of the pool against 2^-46 percentage points of face.
    let share = 100.0 / 128.0;
    let jump = pricer
        .calculate_jump_to_default(&tranche, &market, as_of)
        .expect("jump");
    assert!((jump / tranche.notional.amount() - share).abs() < 1e-12);
    let projected = pricer
        .build_el_wd_curve(&tranche, &index, &[tranche.maturity])
        .expect("projection")[0];
    assert!((projected.el_fraction - pd * share).abs() < 1e-12);
    assert!((projected.wd_fraction - pd * (1.0 - share)).abs() < 1e-12);
    tranche
        .credit_events
        .push(crate::cds_tranche::TrancheCreditEvent {
            date: as_of,
            exited_issuers: Vec::new(),
            loss: 1.0 - recovery,
            recovered: recovery,
        });
    let realized = tranche.erosion().expect("realized erosion");
    assert!((realized.prior_loss - share).abs() < 1e-12);
    assert!((realized.prior_wd - (1.0 - share)).abs() < 1e-12);
}

#[test]
fn unresolved_live_strikes_and_different_correlations_are_errors() {
    let market = sample_market_context();
    let pricer = CdsTranchePricer::new();
    let tranche = super_senior_tranche(4.0, 4.0 + 1e-10);
    let error = pricer
        .calculate_expected_loss(&tranche, &market)
        .expect_err("unresolved skew");
    assert!(
        error
            .to_string()
            .contains("separate base-correlation integrals")
    );

    // These distinct fractional strikes round to the same surviving-pool
    // strike after 47 of the 125 equal-weight names exit at par.
    let mut tranche = super_senior_tranche(4.0, 4.0_f64.next_up());
    tranche
        .credit_events
        .push(crate::cds_tranche::TrancheCreditEvent {
            date: time::macros::date!(2024 - 12 - 20),
            exited_issuers: Vec::new(),
            loss: 0.0,
            recovered: 0.376,
        });
    let error = pricer
        .calculate_expected_loss(&tranche, &market)
        .expect_err("collapsed strikes");
    assert!(
        error
            .to_string()
            .contains("cannot be resolved after loss and recovery")
    );

    // Addition rounds the gross exit to one, but the remaining 2^-54 of
    // principal is positive and cannot represent a whole surviving name.
    tranche.attach_pct = 50.0;
    tranche.detach_pct = 50.0_f64.next_up();
    tranche.credit_events[0].loss = 0.5;
    tranche.credit_events[0].recovered = 0.5_f64.next_down();
    assert!(pricer.calculate_expected_loss(&tranche, &market).is_err());
    assert!(
        pricer
            .calculate_jump_to_default(&tranche, &market, time::macros::date!(2025 - 01 - 01))
            .is_err()
    );
}

#[test]
fn thin_tranche_erosion_applies_from_both_ends_on_the_event_date() {
    let width = 2.0_f64.powi(-40);
    let start = time::macros::date!(2025 - 01 - 01);
    let end = time::macros::date!(2025 - 01 - 21);
    for (attach, detach, loss, recovered) in [
        (0.0, 100.0 * width, width / 2.0, 0.0),
        (100.0 - 100.0 * width, 100.0, 0.0, width / 2.0),
    ] {
        let mut tranche = super_senior_tranche(attach, detach);
        tranche
            .credit_events
            .push(crate::cds_tranche::TrancheCreditEvent {
                date: time::macros::date!(2025 - 01 - 10),
                exited_issuers: Vec::new(),
                loss,
                recovered,
            });
        let state = tranche.erosion().expect("half eroded");
        assert!((state.prior_loss - loss / width).abs() < 1e-12);
        assert!((state.prior_wd - recovered / width).abs() < 1e-12);
        let accrued = tranche.historical_accrual(start, end).expect("accrued");
        assert!((accrued - 15.0 / 360.0).abs() < 1e-12);
        tranche.credit_events[0].loss *= 2.0;
        tranche.credit_events[0].recovered *= 2.0;
        assert!(tranche.erosion().expect("eroded").exhausted());
    }
}

#[test]
fn unrepresentable_positive_tranche_is_an_error_instead_of_a_wipeout() {
    let mut tranche = sample_tranche();
    tranche.attach_pct = 0.0;
    tranche.detach_pct = f64::from_bits(1);
    let as_of = time::macros::date!(2025 - 01 - 01);
    let market = sample_market_context();
    let pricer = CdsTranchePricer::new();
    assert!(tranche.validate().is_err());
    assert!(tranche.clean_quote_accrual(as_of).is_err());
    assert!(pricer.calculate_expected_loss(&tranche, &market).is_err());
    assert!(
        pricer
            .calculate_jump_to_default(&tranche, &market, as_of)
            .is_err()
    );
}

#[test]
fn test_thin_tranche_stability() {
    // Test very thin tranches (width < 1%) for numerical stability
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    // Create a very thin tranche (0.5% width)
    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        3.0, // attach at 3%
        3.5, // detach at 3.5% (0.5% width)
        Money::from((1_000_000_i64, Currency::USD)),
        maturity,
        500.0,
    )
    .expect("valid tranche parameters");
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
    let mut tranche = CdsTranche::new(
        "THIN_TRANCHE",
        &tranche_params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(as_of);
    }

    // Should price without panicking
    let pv = model.price_tranche(&tranche, &market_ctx, as_of);
    assert!(pv.is_ok(), "Thin tranche should price successfully");
    assert!(
        pv.expect("PV should be Ok").amount().is_finite(),
        "Thin tranche PV should be finite"
    );
}

#[test]
fn test_super_senior_tranche() {
    // Test super senior tranche (30-100%)
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let tranche_params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        30.0,  // super senior attachment
        100.0, // full portfolio detachment
        Money::from((10_000_000_i64, Currency::USD)),
        maturity,
        25.0, // Very low spread for super senior
    )
    .expect("valid tranche parameters");
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
    let mut tranche = CdsTranche::new(
        "SUPER_SENIOR",
        &tranche_params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters");
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(as_of);
    }

    let pv = model.price_tranche(&tranche, &market_ctx, as_of);
    assert!(pv.is_ok(), "Super senior tranche should price successfully");
    // Super senior should have very low expected loss
    let el = model.calculate_expected_loss(&tranche, &market_ctx);
    assert!(el.is_ok());
    assert!(
        el.expect("Expected loss should be Ok") >= 0.0,
        "Expected loss should be non-negative"
    );
}

#[test]
fn test_nearly_wiped_tranche() {
    // Test tranche that is nearly (but not fully) wiped out
    let model = CdsTranchePricer::new();
    let mut tranche = sample_tranche();
    tranche.attach_pct = 0.0;
    tranche.detach_pct = 3.0;
    // 2.99% loss means only 0.01% remaining (99.67% wiped)
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.0299,
        recovered: 0.0021,
    }];

    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let pv = model.price_tranche(&tranche, &market_ctx, as_of);
    assert!(pv.is_ok(), "Nearly wiped tranche should price");
    let pv_amount = pv.expect("PV should be Ok").amount();
    assert!(pv_amount.is_finite(), "PV should be finite");
    // Should be much smaller than full notional tranche
}

#[test]
fn correlation01_rejects_an_unrepresentable_two_sided_shock() {
    let curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots([(3.0, 0.995), (7.0, 0.995)])
        .build()
        .expect("valid source");
    let market = sample_market_context()
        .insert(curve)
        .expect("replace correlation");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let error = CdsTranchePricer::new()
        .calculate_correlation_delta(&sample_tranche(), &market, as_of)
        .expect_err("up-shock would exceed one");
    assert!(error.to_string().contains("in [0, 1]"));
}

#[test]
fn test_correlation_bump_is_a_pure_parallel_shift() {
    // A parallel shift of a monotone base-correlation curve is itself
    // monotone — the bump preserves the ordering without any repair loop.
    let market_ctx = sample_market_context();
    let index_data = market_ctx
        .get_credit_index("CDX.NA.IG.42")
        .expect("Index should exist");
    let original = index_data.base_correlation_curve();

    // A large negative bump still parallel-shifts every knot by the same
    // amount; monotonicity is preserved by construction.
    let bump = -0.2;
    let bumped = original
        .apply_bucket_bump(None, bump)
        .expect("Bumping should succeed");

    // Every admissible knot receives the same absolute change.
    for (i, (&orig, &shifted)) in original
        .correlations()
        .iter()
        .zip(bumped.correlations().iter())
        .enumerate()
    {
        let expected = orig + bump;
        assert!(
            (shifted - expected).abs() < 1e-12,
            "knot {i}: bumped correlation {shifted} must equal pure shift {expected}"
        );
    }
    // The shifted curve remains monotone (parallel shift preserves order).
    for i in 1..bumped.correlations().len() {
        assert!(
            bumped.correlations()[i] >= bumped.correlations()[i - 1] - 1e-12,
            "parallel-shifted correlations stay monotone"
        );
    }
}

/// Item 7: the up- and down-bumped base-correlation curves must be exact
/// mirror images so the central-difference Correlation01 is a symmetric
/// perturbation. The previous monotonicity-repair loop adjusted the two
/// sides differently near curve kinks, biasing the derivative.
#[test]
fn correlation_bump_up_and_down_are_symmetric() {
    let market_ctx = sample_market_context();
    let index_data = market_ctx
        .get_credit_index("CDX.NA.IG.42")
        .expect("Index should exist");
    let original = index_data.base_correlation_curve();

    let h = 0.01;
    let up = original.apply_bucket_bump(None, h).expect("up bump");
    let down = original.apply_bucket_bump(None, -h).expect("down bump");

    // For every knot, (up - orig) must equal -(down - orig): the two bumps
    // are exact mirror images. A surviving monotonicity-repair loop would
    // break this at compressed-spacing knots.
    for (i, ((&orig, &u), &d)) in original
        .correlations()
        .iter()
        .zip(up.correlations().iter())
        .zip(down.correlations().iter())
        .enumerate()
    {
        let up_delta = u - orig;
        let down_delta = orig - d;
        assert!(
            (up_delta - down_delta).abs() < 1e-12,
            "knot {i}: up/down correlation bumps must be symmetric — \
             up_delta={up_delta}, down_delta={down_delta}, orig={orig}"
        );
        // And each side is the pure shift `h`.
        assert!(
            (up_delta - h).abs() < 1e-12 && (down_delta - h).abs() < 1e-12,
            "knot {i}: each bump must be the pure shift h={h}"
        );
    }

    // The resulting Correlation01 must be finite and well-defined.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let corr01 = CdsTranchePricer::new()
        .calculate_correlation_delta(&sample_tranche(), &market_ctx, as_of)
        .expect("correlation delta");
    assert!(corr01.is_finite(), "Correlation01 must be finite");
}

#[test]
fn test_par_spread_solver_convergence() {
    // Test that par spread solver converges correctly
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let par_spread = model.calculate_par_spread(&tranche, &market_ctx, as_of);
    assert!(par_spread.is_ok(), "Par spread should calculate");

    let spread = par_spread.expect("Par spread should be Ok");
    assert!(spread >= 0.0, "Par spread should be non-negative");
    assert!(spread.is_finite(), "Par spread should be finite");

    // Verify: pricing at par spread should give near-zero NPV
    let mut test_tranche = tranche;
    test_tranche.coupon_bp = spread;
    let npv = model.price_tranche(&test_tranche, &market_ctx, as_of);
    assert!(npv.is_ok());
    let npv_amount = npv.expect("NPV should be Ok").amount().abs();
    // Should be close to zero (within tolerance * notional)
    assert!(
        npv_amount < 100.0, // Allow $100 residual on $10M notional
        "NPV at par spread should be near zero, got {}",
        npv_amount
    );
}

/// Item 9: `calculate_par_spread` must never silently return a non-converged
/// iterate. When it returns `Ok`, the spread must genuinely zero the tranche
/// NPV (to the solver tolerance); a non-convergence is reported as an error.
/// This pins that a successful result is always a true par spread.
#[test]
fn par_spread_ok_result_is_always_a_true_par() {
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    // Exercise both protection sides and a range of strikes.
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("date");
    for side in [PayReceive::Pay, PayReceive::Receive] {
        for &(attach, detach) in &[(0.0_f64, 3.0_f64), (3.0, 7.0), (10.0, 15.0)] {
            let params = CdsTrancheParams::gaussian(
                "CDX.NA.IG.42",
                42,
                attach,
                detach,
                Money::from((10000000_i64, Currency::USD)),
                maturity,
                500.0,
            )
            .expect("valid tranche parameters");
            let schedule_params =
                finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
            let mut tranche = CdsTranche::new(
                "PAR_SPREAD_TEST",
                &params,
                &schedule_params,
                crate::CdsDateRegime::Bespoke,
                finstack_quant_core::types::CurveId::from("USD-OIS"),
                finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
                side,
            )
            .expect("Valid tranche parameters");
            // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
            if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard
            {
                tranche.start_date = Some(as_of);
            }

            match model.calculate_par_spread(&tranche, &market_ctx, as_of) {
                Ok(spread) => {
                    // A successful result MUST zero the NPV — i.e. it is a
                    // genuine par spread, not a silent last iterate.
                    assert!(spread.is_finite() && spread >= 0.0);
                    let mut at_par = tranche.clone();
                    at_par.coupon_bp = spread;
                    let npv = model
                        .price_tranche(&at_par, &market_ctx, as_of)
                        .expect("pricing at par")
                        .amount()
                        .abs();
                    assert!(
                        npv < 1e-6 * tranche.notional.amount(),
                        "Ok par spread {spread} for {side:?} [{attach}%,{detach}%] must \
                         zero NPV, got residual {npv}"
                    );
                }
                Err(e) => {
                    // A non-convergence must carry an explanatory message.
                    let msg = format!("{e}");
                    assert!(
                        msg.contains("par-spread"),
                        "non-convergence error must explain the par-spread failure: {msg}"
                    );
                }
            }
        }
    }
}

#[test]
fn named_index_roll_does_not_move_the_coupon_anchor_to_upfront_settlement() {
    let as_of = time::macros::date!(2025 - 03 - 19);
    let mut tranche = sample_tranche();
    tranche.upfront = Some((
        time::macros::date!(2025 - 03 - 24),
        Money::zero(Currency::USD),
    ));
    for name in ["CDX.NA.IG.42", "BESPOKE LABEL"] {
        tranche.index_name = name.into();
        let periods = CdsTranchePricer::new()
            .generate_coupon_periods(&tranche, as_of)
            .expect("schedule");
        assert_eq!(
            periods[0].accrual_start,
            time::macros::date!(2024 - 12 - 20)
        );
        assert_eq!(periods[0].accrual_end, time::macros::date!(2025 - 03 - 20));
    }
}

#[test]
fn test_par_spread_missing_credit_index_errors() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let market_ctx = MarketContext::new()
        .insert(
            sample_market_context()
                .get_discount("USD-OIS")
                .expect("sample discount curve")
                .as_ref()
                .clone(),
        )
        .expect("insert market curve");

    let err = model
        .calculate_par_spread(&tranche, &market_ctx, as_of)
        .expect_err("missing credit index must surface as an error");
    assert!(
        err.to_string().contains("CDX.NA.IG.42"),
        "expected missing credit index context, got: {err}"
    );
}

/// Build a market context whose base-correlation curve is monotonically
/// increasing but so steep between the equity attachment and detachment that
/// the equity tranchelet decomposition `EL(0,D) − EL(0,A)` goes *negative*
/// (genuine base-correlation arbitrage: a higher base correlation pushes the
/// equity-tranche EL down, so `EL(0,D)` evaluated at a much larger ρ falls
/// below `EL(0,A)`).
fn arbitrage_market_context() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Curve builder should succeed");

    // High-hazard index so equity-tranche EL is materially sensitive to ρ.
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base_date)
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.05), (3.0, 0.06), (5.0, 0.07), (10.0, 0.08)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("Curve builder should succeed");

    // Monotonically *increasing* (so it builds without `allow_non_monotonic`)
    // but extremely steep at the [3%, 7%] strikes: ρ jumps from the lower
    // clamp toward the upper clamp over a tiny detachment span. Increasing
    // base correlation is necessary, not sufficient, for arbitrage-free EL.
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.05),
            (7.0, 0.95),
            (10.0, 0.96),
            (15.0, 0.97),
            (30.0, 0.98),
        ])
        .build()
        .expect("Curve builder should succeed (monotonically increasing)");

    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .build()
        .expect("Index builder should succeed");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered")
}

/// Item 2: base-correlation arbitrage (`EL(0,D) < EL(0,A)`) must always
/// surface as an explicit error, never a silent zero-protection clamp.
#[test]
fn base_correlation_arbitrage_surfaces_as_error() {
    let market_ctx = arbitrage_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let tranche = sample_tranche(); // [3%, 7%] equity-ish tranche

    let pricer = CdsTranchePricer::new();

    let result = pricer.price_tranche(&tranche, &market_ctx, as_of);
    assert!(
        result.is_err(),
        "base-correlation arbitrage must produce an explicit error, not a silent \
         zero-protection clamp; got {result:?}"
    );
    let msg = format!("{}", result.unwrap_err());
    assert!(
        msg.contains("base-correlation arbitrage"),
        "error must name the base-correlation arbitrage condition, got: {msg}"
    );
}

/// Item 2: a well-formed (arbitrage-free) base-correlation curve must price
/// cleanly under the default validating configuration — the new diagnostic
/// must not produce false positives on benign quadrature noise. Covers the
/// equity, mezzanine and senior strike ranges of the standard fixture so a
/// regression in any tranchelet pair is caught.
#[test]
fn well_formed_base_correlation_prices_without_arbitrage_error() {
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");
    let pricer = CdsTranchePricer::new();

    for &(attach, detach, coupon) in &[
        (0.0_f64, 3.0_f64, 1000.0_f64), // equity
        (3.0, 7.0, 500.0),              // junior mezzanine
        (7.0, 10.0, 300.0),             // senior mezzanine
        (10.0, 15.0, 100.0),            // senior
        (15.0, 30.0, 50.0),             // super senior
    ] {
        let params = CdsTrancheParams::gaussian(
            "CDX.NA.IG.42",
            42,
            attach,
            detach,
            Money::from((10000000_i64, Currency::USD)),
            maturity,
            coupon,
        )
        .expect("valid tranche parameters");
        let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
        let mut tranche = CdsTranche::new(
            "ARB_FREE_TEST",
            &params,
            &schedule_params,
            crate::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters");
        // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
        if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
            tranche.start_date = Some(as_of);
        }

        let pv = pricer
            .price_tranche(&tranche, &market_ctx, as_of)
            .unwrap_or_else(|e| {
                panic!(
                    "arbitrage-free base correlation must price [{attach}%, {detach}%] \
                     without error, got: {e:?}"
                )
            });
        assert!(
            pv.amount().is_finite(),
            "[{attach}%, {detach}%] PV must be finite"
        );
    }
}

/// A market-realistic base-correlation skew (CDX IG 2007 shape) is
/// arbitrage-free at the tranche maturity it is quoted for, yet its tranchelet
/// loss `EL(0,D) − EL(0,A)` dips a few 1e-6 below zero at the first coupon
/// dates, where default probabilities are tiny. Those interim dips are a
/// time-interpolation artefact, not arbitrage, and must not stop the
/// mezzanine and senior tranches from pricing.
#[test]
fn realistic_base_correlation_skew_prices_every_tranche() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base_date)
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.18),
            (7.0, 0.30),
            (10.0, 0.37),
            (15.0, 0.48),
            (30.0, 0.72),
        ])
        .build()
        .expect("base correlation curve");
    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .build()
        .expect("index data");
    let market_ctx = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered");
    let pricer = CdsTranchePricer::new();

    for &(attach, detach, coupon) in &[
        (3.0_f64, 7.0_f64, 500.0_f64),
        (7.0, 10.0, 300.0),
        (7.0, 15.0, 100.0),
        (10.0, 15.0, 100.0),
        (15.0, 30.0, 50.0),
    ] {
        let params = CdsTrancheParams::gaussian(
            "CDX.NA.IG.42",
            42,
            attach,
            detach,
            Money::from((10000000_i64, Currency::USD)),
            maturity,
            coupon,
        )
        .expect("valid tranche parameters");
        let mut tranche = CdsTranche::new(
            "SKEW_TEST",
            &params,
            &finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360(),
            crate::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters");
        // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
        if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
            tranche.start_date = Some(base_date);
        }

        let pv = pricer
            .price_tranche(&tranche, &market_ctx, base_date)
            .unwrap_or_else(|e| {
                panic!("realistic skew must price [{attach}%, {detach}%], got: {e:?}")
            });
        assert!(pv.amount().is_finite());

        // The maturity loss is strictly positive: the curve is arbitrage-free
        // where it is quoted, so protection has value.
        let terminal_loss = pricer
            .calculate_expected_loss(&tranche, &market_ctx)
            .expect("maturity loss");
        assert!(
            terminal_loss > 0.0,
            "[{attach}%, {detach}%] maturity expected loss must be positive, got {terminal_loss}"
        );
    }
}

/// The checked probit rejects invalid probabilities. The homogeneous Gaussian
/// pricer must still handle an exact boundary probability at the curve base date.
#[test]
fn homogeneous_path_returns_finite_loss_at_zero_default_probability() {
    let pricer = CdsTranchePricer::new();
    for invalid in [-1e-15, f64::NAN, 1.01] {
        assert!(pricer.copula_spec.prepare_marginal(invalid).is_err());
    }
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    let index_curve =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("CDX.NA.IG.42")
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![(1.0, 0.01), (5.0, 0.02), (10.0, 0.025)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");

    let base_corr =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder("BC")
            .knots(vec![(3.0, 0.25), (7.0, 0.30), (30.0, 0.50)])
            .build()
            .expect("base corr");

    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr))
        .build()
        .expect("index data");

    let expected_loss = pricer
        .calculate_equity_tranche_capped(7.0, 0.30, &index_data, base_date, PoolExposure::Loss)
        .expect("zero default probability at the curve base date");
    assert!((0.0..=1.0).contains(&expected_loss));
}

/// Items 5 & 6: the within-period default fraction must be survival-weighted,
/// not a flat `0.5`. It must equal `0.5` only in the zero-hazard limit, be
/// strictly less than `0.5` for a positive hazard (defaults front-load toward
/// the period start as survival decays), and stay in `(0, 0.5]` always.
#[test]
fn within_period_default_fraction_is_survival_weighted() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let pricer = CdsTranchePricer::new();

    // High-hazard index: positive λ ⇒ fraction must be < 0.5.
    let high_hazard =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("HIGH")
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![(1.0, 0.15), (5.0, 0.15), (10.0, 0.15)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");
    let base_corr =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder("BC")
            .knots(vec![(3.0, 0.25), (7.0, 0.30), (30.0, 0.50)])
            .build()
            .expect("base corr");
    let high_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(high_hazard))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .expect("index data");

    // A one-year period [1.0, 2.0] under λ≈0.15.
    let frac = pricer.within_period_default_fraction(&high_index, 1.0, 2.0);
    assert!(
        frac > 0.0 && frac < 0.5,
        "survival-weighted default fraction must be in (0, 0.5) for positive hazard, got {frac}"
    );

    // Near-zero-hazard index: fraction must tend to the 0.5 uniform limit.
    let tiny_hazard =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("TINY")
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![(1.0, 1e-7), (5.0, 1e-7), (10.0, 1e-7)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");
    let tiny_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(tiny_hazard))
        .base_correlation_curve(Arc::new(base_corr))
        .build()
        .expect("index data");
    let frac_tiny = pricer.within_period_default_fraction(&tiny_index, 1.0, 2.0);
    assert!(
        (frac_tiny - 0.5).abs() < 1e-3,
        "near-zero-hazard default fraction must approach the 0.5 uniform limit, got {frac_tiny}"
    );

    // Degenerate period (t_end <= t_start) must fall back to 0.5, never NaN.
    let frac_degenerate = pricer.within_period_default_fraction(&high_index, 2.0, 2.0);
    assert!(
        (frac_degenerate - 0.5).abs() < 1e-12,
        "degenerate period must fall back to 0.5, got {frac_degenerate}"
    );
}

/// discounting must be RELATIVE to `as_of` on the discount
/// curve's own time axis, never an absolute `df(t)` with `t` measured on the
/// hazard curve's axis. Pins this via re-basing invariance: two discount
/// curves describing the SAME flat continuously-compounded rate but with
/// base dates one year apart must produce identical tranche PVs. Under the
/// old absolute-DF lookup the early-based curve's stale year of discounting
/// leaked into every cashflow.
#[test]
fn discounting_is_invariant_under_curve_rebasing() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let early_base = Date::from_calendar_date(2024, Month::January, 1).expect("date");
    let rate = 0.04_f64;

    // Flat-rate curve as exp(-r t) knots on each curve's own axis.
    let make_disc = |base: Date| {
        let knots: Vec<(f64, f64)> = (0..=12)
            .map(|y| (y as f64, (-rate * y as f64).exp()))
            .collect();
        DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .knots(knots)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };

    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(as_of)
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),
            (7.0, 0.30),
            (10.0, 0.34),
            (15.0, 0.40),
            (30.0, 0.50),
        ])
        .build()
        .expect("base corr");
    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .build()
        .expect("index data");

    let make_ctx = |base: Date| {
        MarketContext::new()
            .insert(make_disc(base))
            .expect("insert market curve")
            .insert(Arc::clone(index_data.index_credit_curve()))
            .expect("insert market curve")
            .insert(Arc::clone(index_data.base_correlation_curve()))
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", index_data.clone())
            .expect("Credit index dependencies should be registered")
    };

    let pricer = CdsTranchePricer::new();
    let tranche = sample_tranche();

    let pv_asof_based = pricer
        .price_tranche(&tranche, &make_ctx(as_of), as_of)
        .expect("pricing with as_of-based curve")
        .amount();
    let pv_early_based = pricer
        .price_tranche(&tranche, &make_ctx(early_base), as_of)
        .expect("pricing with early-based curve")
        .amount();

    let tol = 1e-9 * pv_asof_based.abs().max(1.0);
    assert!(
        (pv_asof_based - pv_early_based).abs() < tol,
        "tranche PV must be invariant under discount-curve re-basing: \
         as_of-based={pv_asof_based}, early-based={pv_early_based}"
    );
}

/// Premium leg PV (sell-protection sign: positive) for a given pricer config.
fn premium_leg_pv(pricer: &CdsTranchePricer, tranche: &CdsTranche, ctx: &MarketContext) -> f64 {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let discount = ctx
        .get_discount(tranche.discount_curve_id.as_ref())
        .expect("discount curve");
    let rows = pricer
        .project_discountable_rows(tranche, ctx, as_of)
        .expect("projected rows");
    pricer
        .discount_projected_rows(
            &rows
                .iter()
                .filter(|row| row.cashflow.get_kind() == CFKind::Fixed)
                .cloned()
                .collect::<Vec<_>>(),
            discount.as_ref(),
            as_of,
        )
        .expect("premium PV")
}

/// rising index hazard must LOWER the premium-leg PV — more
/// defaults mean less premium notional. Before the fix the complement-swapped
/// adjustment under-reduced (AoD on) or never reduced (AoD off) the premium,
/// muting this direction.
#[test]
fn rising_hazard_lowers_premium_leg_pv() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let tranche = sample_tranche();

    let build_ctx = |hazard_scale: f64| {
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let index_curve = HazardCurve::builder("CDX.NA.IG.42")
            .base_date(base_date)
            .recovery_rate(0.40)
            .knots(vec![
                (1.0, 0.01 * hazard_scale),
                (3.0, 0.015 * hazard_scale),
                (5.0, 0.02 * hazard_scale),
                (10.0, 0.025 * hazard_scale),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");
        let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
            .knots(vec![
                (3.0, 0.25),
                (7.0, 0.30),
                (10.0, 0.34),
                (15.0, 0.40),
                (30.0, 0.50),
            ])
            .build()
            .expect("base corr");
        let index_data = CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.40)
            .index_credit_curve(Arc::new(index_curve))
            .base_correlation_curve(Arc::new(base_corr_curve))
            .build()
            .expect("index data");
        MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
            .insert(Arc::clone(index_data.index_credit_curve()))
            .expect("insert market curve")
            .insert(Arc::clone(index_data.base_correlation_curve()))
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", index_data)
            .expect("Credit index dependencies should be registered")
    };

    let pricer = CdsTranchePricer::new();
    let pv_low = premium_leg_pv(&pricer, &tranche, &build_ctx(1.0));
    let pv_high = premium_leg_pv(&pricer, &tranche, &build_ctx(3.0));
    assert!(
        pv_high < pv_low,
        "rising hazard must lower premium PV: low-hazard={pv_low}, high-hazard={pv_high}"
    );
}

/// Helper: market context with configurable index recovery
/// and hazard scale.
fn recovery_market_context(recovery: f64, hazard_scale: f64) -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let index_curve = HazardCurve::builder("CDX.NA.IG.42")
        .base_date(base_date)
        .recovery_rate(recovery)
        .knots(vec![
            (1.0, 0.01 * hazard_scale),
            (3.0, 0.015 * hazard_scale),
            (5.0, 0.02 * hazard_scale),
            (10.0, 0.025 * hazard_scale),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let base_corr_curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),
            (7.0, 0.30),
            (10.0, 0.34),
            (15.0, 0.40),
            (30.0, 0.50),
        ])
        .build()
        .expect("base corr");
    let index_data = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(recovery)
        .index_credit_curve(Arc::new(index_curve))
        .base_correlation_curve(Arc::new(base_corr_curve))
        .build()
        .expect("index data");
    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(Arc::clone(index_data.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(index_data.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index_data)
        .expect("Credit index dependencies should be registered")
}

fn super_senior_tranche(attach: f64, detach: f64) -> CdsTranche {
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("date");
    let params = CdsTrancheParams::gaussian(
        "CDX.NA.IG.42",
        42,
        attach,
        detach,
        Money::from((10000000_i64, Currency::USD)),
        maturity,
        25.0,
    )
    .expect("valid tranche parameters");
    let schedule_params = finstack_quant_cashflows::builder::ScheduleParams::quarterly_act360();
    CdsTranche::new(
        "SS_TEST",
        &params,
        &schedule_params,
        crate::CdsDateRegime::Bespoke,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters")
}

/// At zero recovery there is no recovered notional: senior writedown is zero
/// and the defaulted fraction equals the loss (`X = L`).
#[test]
fn zero_recovery_has_no_senior_writedown() {
    let ctx = recovery_market_context(0.0, 1.0);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let pricer = CdsTranchePricer::new();
    let mut tranche = super_senior_tranche(60.0, 100.0);
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(as_of);
    }

    let index_data = ctx.get_credit_index("CDX.NA.IG.42").expect("credit index");
    let dates = pricer
        .generate_payment_schedule(&tranche, as_of)
        .expect("schedule");
    let curve = pricer
        .build_el_wd_curve(&tranche, &index_data, &dates)
        .expect("EL/WD curve");
    for (index, p) in curve.iter().enumerate() {
        assert!(
            p.wd_fraction.abs() < 1e-15,
            "R=0 must produce zero senior writedown, got {} at period {index}",
            p.wd_fraction
        );
    }

    // Realized state: X = L when R = 0.
    let mut seasoned = tranche;
    seasoned.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.05,
        recovered: 0.0,
    }];
    let state = seasoned.erosion().expect("zero recovery");
    let defaulted = 1.0 - state.pool_factor;
    let recovered = state.prior_wd;
    assert!((defaulted - 0.05).abs() < 1e-12, "X must equal L at R=0");
    assert!(recovered.abs() < 1e-15, "G must be zero at R=0");
}

/// Regression: a super-senior tranche has near-zero
/// expected LOSS, but rising hazard amortizes its notional from the top via
/// recoveries — so its premium leg must FALL as hazard rises. Before the fix
/// the detachment was never written down and the super-senior kept paying
/// full premium after defaults.
#[test]
fn super_senior_premium_falls_as_hazard_rises() {
    let mut tranche = super_senior_tranche(60.0, 100.0);
    // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
    if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
        tranche.start_date = Some(Date::from_calendar_date(2025, Month::January, 1).expect("date"));
    }
    let pricer = CdsTranchePricer::new();

    let pv_low = premium_leg_pv(&pricer, &tranche, &recovery_market_context(0.40, 1.0));
    let pv_high = premium_leg_pv(&pricer, &tranche, &recovery_market_context(0.40, 5.0));

    assert!(
        pv_low > 0.0 && pv_high > 0.0,
        "super-senior premium legs must be positive: low={pv_low}, high={pv_high}"
    );
    assert!(
        pv_high < pv_low,
        "rising hazard must erode super-senior premium notional via recovery \
         writedown: low-hazard={pv_low}, high-hazard={pv_high}"
    );

    // The writedown curve itself must be positive and monotone for R > 0.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let ctx = recovery_market_context(0.40, 5.0);
    let index_data = ctx.get_credit_index("CDX.NA.IG.42").expect("index");
    let dates = pricer
        .generate_payment_schedule(&tranche, as_of)
        .expect("schedule");
    let curve = pricer
        .build_el_wd_curve(&tranche, &index_data, &dates)
        .expect("EL/WD curve");
    let final_point = curve.last().expect("non-empty curve");
    assert!(
        final_point.wd_fraction > 0.0,
        "super-senior writedown at maturity must be positive for R>0, got {}",
        final_point.wd_fraction
    );
    for w in curve.windows(2) {
        assert!(
            w[1].wd_fraction >= w[0].wd_fraction - 1e-12,
            "writedown curve must be monotone"
        );
        assert!(
            w[1].el_fraction + w[1].wd_fraction <= 1.0 + 1e-12,
            "el + wd must never exceed 1"
        );
    }
}

/// A pool with 6% realized loss and 4% realized recovery has a 90% surviving
/// pool factor. A `[95%, 100%]` super-senior is
/// written down from the top by `G = 4%` of the pool = 80% of its 5% width;
/// effective detach erodes to `1 − G`.
#[test]
fn seasoned_recovery_writedown_matches_hand_computation() {
    let mut tranche = super_senior_tranche(95.0, 100.0);
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.06,
        recovered: 0.04,
    }];
    let eff = tranche.erosion().expect("seasoned structure");
    let defaulted = 1.0 - eff.pool_factor;
    let recovered = defaulted - tranche.recognized_loss();
    assert!((defaulted - 0.10).abs() < 1e-12, "loss + recovery = 10%");
    assert!((recovered - 0.04).abs() < 1e-12, "realized recovery = 4%");

    let prior_wd = eff.prior_wd;
    assert!(
        (prior_wd - 0.80).abs() < 1e-12,
        "writedown fraction must be (0.04 − 0)/0.05 = 0.80, got {prior_wd}"
    );
    // No loss reaches a 95% attachment at L = 6%.
    assert!(eff.prior_loss.abs() < 1e-15);

    assert!((eff.pool_factor - 0.90).abs() < 1e-12, "pool factor 1 − X");
    let expected_detach = ((1.0 - recovered).min(1.0) - 0.06) / 0.90;
    assert!(
        (eff.eff_detach - expected_detach).abs() < 1e-12,
        "effective detach must erode by recovered notional: got {}, want {}",
        eff.eff_detach,
        expected_detach
    );
}

#[test]
fn seasoned_first_period_default_timing_starts_at_valuation_date() {
    let market_ctx = sample_market_context();
    let index_data = market_ctx
        .get_credit_index("CDX.NA.IG.42")
        .expect("test index data");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let start_date = Date::from_calendar_date(2024, Month::December, 20).expect("date");
    let mut tranche = sample_tranche();
    tranche.start_date = Some(start_date);
    tranche.date_regime = crate::CdsDateRegime::Bespoke;
    tranche.coupon_bp = 0.0;

    let pricer = CdsTranchePricer::new();
    let rows = pricer
        .project_discountable_rows(&tranche, &market_ctx, as_of)
        .expect("projected rows");
    let default_row = rows
        .iter()
        .find(|row| row.cashflow.get_kind() == CFKind::ProtectionPayment)
        .expect("default row");

    let DiscountAt::WithinPeriod {
        start, fraction, ..
    } = default_row.discount_at
    else {
        panic!("mid-period protection should discount default row within period");
    };
    assert_eq!(start, as_of);

    let t_start = pricer
        .years_from_base(&index_data, as_of)
        .expect("valuation-date time");
    let t_end = pricer
        .years_from_base(&index_data, default_row.cashflow.get_date())
        .expect("payment-date time");
    let expected = pricer.within_period_default_fraction(&index_data, t_start, t_end);
    assert!(
        (fraction - expected).abs() < 1e-12,
        "seasoned first-period default fraction must start from valuation date: \
         got={fraction}, expected={expected}"
    );
}

mod production_credit_audit {
    use super::*;

    /// Every homogeneous pool uses the exact finite-n conditional binomial, so
    /// the independent SciPy binomial-CDF pins apply at all fixture pool
    /// sizes, including index-sized (125-name) pools.
    #[test]
    fn finite_pool_loss_matches_independent_adaptive_reference() {
        let reference: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/production_tranche_loss_reference.json"
        ))
        .expect("reference");
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("date");
        let pricer = CdsTranchePricer::new();
        let mut compared = 0_usize;
        for row in reference["cases"].as_array().expect("cases") {
            let n = row["n"].as_u64().expect("N") as u16;
            let pd = row["pd"].as_f64().expect("PD");
            let rho = row["correlation"].as_f64().expect("rho");
            // The soft correlation clamp is the identity only inside
            // `[MIN + width, MAX - width]`; rows outside it are not priced at
            // the fixture's exact correlation and are skipped.
            let identity_band =
                (MIN_CORRELATION + CORR_BOUNDARY_WIDTH)..=(MAX_CORRELATION - CORR_BOUNDARY_WIDTH);
            if !identity_band.contains(&rho) {
                continue;
            }
            let cap = row["cap"].as_f64().expect("cap");
            let expected = row["expected_loss"].as_f64().expect("EL");
            let hazard = HazardCurve::builder("HZ")
                .base_date(base)
                .recovery_rate(0.4)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(1.0, -(1.0 - pd).ln())])
                .build()
                .expect("hazard");
            let correlation = BaseCorrelationCurve::builder("BC")
                .knots([(3.0, rho), (100.0, rho)])
                .build()
                .expect("correlation");
            let index = CreditIndexData::builder()
                .num_constituents(n)
                .recovery_rate(0.4)
                .index_credit_curve(Arc::new(hazard))
                .base_correlation_curve(Arc::new(correlation))
                .build()
                .expect("index");
            let actual = pricer
                .calculate_equity_tranche_capped(
                    cap * 100.0,
                    rho,
                    &index,
                    maturity,
                    PoolExposure::Loss,
                )
                .expect("loss");
            assert!(
                (actual - expected).abs() < 2e-10,
                "N={}, PD={pd}, rho={rho}, cap={cap}: {actual:.15} vs {expected:.15}",
                index.num_constituents()
            );
            compared += 1;
        }
        assert!(
            compared > 0,
            "fixture must include at least one finite-n binomial case"
        );
    }
}

#[test]
fn expired_protection_keeps_rolled_coupon_and_later_upfront() {
    use time::macros::date;
    let market = sample_market_context();
    let mut tranche = sample_tranche();
    tranche.start_date = Some(date!(2025 - 03 - 29));
    tranche.maturity = date!(2025 - 06 - 29);
    tranche.date_regime = crate::CdsDateRegime::Bespoke;
    tranche.business_day_convention = finstack_quant_core::dates::BusinessDayConvention::Following;
    tranche.calendar_id = Some("weekends_only".into());
    tranche.upfront = Some((
        date!(2025 - 07 - 02),
        Money::from((1000_i64, Currency::USD)),
    ));
    let pricer = CdsTranchePricer::new();
    let rows = pricer
        .project_discountable_rows(&tranche, &market, tranche.maturity)
        .expect("pending rows");
    assert_eq!(rows.len(), 2);
    let coupon = rows
        .iter()
        .find(|r| r.cashflow.get_kind() == CFKind::Fixed)
        .expect("coupon");
    assert_eq!(coupon.cashflow.get_date(), date!(2025 - 06 - 30));
    let expected = tranche.notional.amount() * 0.05 * 92.0 / 360.0;
    assert!((coupon.cashflow.get_amount().amount() - expected).abs() < 1e-6);
    assert_eq!(
        pricer
            .project_discountable_rows(&tranche, &market, date!(2025 - 06 - 30))
            .expect("on pay")
            .len(),
        2
    );
    let after_coupon = pricer
        .project_discountable_rows(&tranche, &market, date!(2025 - 07 - 01))
        .expect("upfront only");
    assert_eq!(after_coupon.len(), 1);
    assert_eq!(after_coupon[0].cashflow.get_kind(), CFKind::Fee);
    assert!(
        pricer
            .project_discountable_rows(&tranche, &market, date!(2025 - 07 - 03))
            .expect("settled")
            .is_empty()
    );
}

#[test]
fn seasoned_aod_reduces_only_the_remaining_day_of_accrual() {
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let market = sample_market_context();
    let index = market
        .get_credit_index("CDX.NA.IG.42")
        .expect("index")
        .to_builder()
        .index_credit_curve(Arc::new(
            HazardCurve::builder("CDX.NA.IG.42")
                .base_date(as_of)
                .recovery_rate(0.4)
                .knots([(1.0, 36.5), (10.0, 36.5)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        ))
        .build()
        .expect("rebuilt index");
    let market = market
        .insert(Arc::clone(index.index_credit_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("index");
    let mut tranche = sample_tranche();
    tranche.start_date = Some(date!(2024 - 10 - 04));
    tranche.maturity = date!(2025 - 01 - 02);
    tranche.date_regime = crate::CdsDateRegime::Bespoke;
    tranche.attach_pct = 0.0;
    tranche.detach_pct = 100.0;
    let rows = CdsTranchePricer::new()
        .project_discountable_rows(&tranche, &market, as_of)
        .expect("rows");
    let coupon = rows
        .iter()
        .find(|r| r.cashflow.get_kind() == CFKind::Fixed)
        .expect("coupon");
    // 89 known accrual days plus the survival integral over the remaining day.
    let expected = tranche.notional.amount() * 0.05 / 360.0 * (89.0 - (-0.1_f64).exp_m1() / 0.1);
    assert!(
        (coupon.cashflow.get_amount().amount() - expected).abs() < 1e-5,
        "{} vs {expected}",
        coupon.cashflow.get_amount()
    );
    let loss = rows
        .iter()
        .find(|r| r.cashflow.get_kind() == CFKind::ProtectionPayment)
        .expect("loss");
    assert!(
        matches!(loss.discount_at, DiscountAt::WithinPeriod { start, end, .. }
        if start == as_of && end == tranche.maturity)
    );
}

#[test]
fn heterogeneous_tail_loss_matches_independent_state_enumeration_and_factor_grids() {
    use finstack_quant_core::math::special_functions::norm_cdf;
    use time::macros::date;
    let base = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let pds = [0.01_f64, 0.04, 0.12, 0.25];
    let weights = [0.1_f64, 0.2, 0.3, 0.4];
    let recoveries = [0.39863_f64, 0.59731, 0.19619, 0.49579];
    let curves: Vec<_> = pds
        .iter()
        .enumerate()
        .map(|(i, pd)| {
            (
                format!("NAME-{i}"),
                Arc::new(
                    HazardCurve::builder(format!("HZ-{i}"))
                        .base_date(base)
                        .recovery_rate(recoveries[i])
                        .knots([(1.0, -(1.0 - pd).ln())])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .build()
                        .unwrap(),
                ),
            )
        })
        .collect();
    let index = CreditIndexData::builder()
        .num_constituents(4)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&curves[0].1))
        .base_correlation_curve(Arc::new(
            BaseCorrelationCurve::builder("BC")
                .knots([(3.0, 0.3), (100.0, 0.3)])
                .build()
                .unwrap(),
        ))
        .issuer_curves(curves)
        .issuer_weights(
            weights
                .iter()
                .enumerate()
                .map(|(i, w)| (format!("NAME-{i}"), *w)),
        )
        .issuer_recovery_rates(
            recoveries
                .iter()
                .enumerate()
                .map(|(i, r)| (format!("NAME-{i}"), *r)),
        )
        .build()
        .unwrap();
    let thresholds: Vec<_> = pds
        .iter()
        .map(|pd| standard_normal_inv_cdf(*pd).expect("valid probability"))
        .collect();
    let pricer = CdsTranchePricer::new();
    for rho in [0.05_f64, 0.3, 0.8] {
        for cap in [
            0.03_f64,
            weights[1] * (1.0 - recoveries[1]),
            0.15,
            0.35,
            0.58,
        ] {
            let actual = pricer
                .calculate_equity_tranche_capped(
                    cap * 100.0,
                    rho,
                    &index,
                    maturity,
                    super::pricer::PoolExposure::Loss,
                )
                .unwrap();
            let budget = cap * 1e-5;
            let mut references = Vec::new();
            for steps in [512, 1024, 2048] {
                let h = 20.0 / steps as f64;
                let mut reference = 0.0;
                for j in 0..=steps {
                    let z = -10.0 + j as f64 * h;
                    let conditional: Vec<_> = thresholds
                        .iter()
                        .map(|x| {
                            norm_cdf((x - rho.sqrt() * z) / (1.0 - rho).sqrt())
                                .expect("valid normal variate")
                        })
                        .collect();
                    let conditional_loss: f64 = (0..16)
                        .map(|state| {
                            let mut probability = 1.0;
                            let mut loss = 0.0;
                            for i in 0..4 {
                                if state & (1 << i) == 0 {
                                    probability *= 1.0 - conditional[i];
                                } else {
                                    probability *= conditional[i];
                                    loss += weights[i] * (1.0 - recoveries[i]);
                                }
                            }
                            probability * loss.min(cap)
                        })
                        .sum();
                    let weight = if j == 0 || j == steps {
                        1.0
                    } else if j % 2 == 0 {
                        2.0
                    } else {
                        4.0
                    };
                    reference += h / 3.0 * weight * conditional_loss * (-0.5 * z * z).exp()
                        / std::f64::consts::TAU.sqrt();
                }
                assert!(
                    (actual - reference).abs() < budget,
                    "rho={rho}, cap={cap}, grid={steps}: production={actual}, exact-state reference={reference}, budget={budget}"
                );
                references.push(reference);
            }
            assert!(
                references
                    .windows(2)
                    .all(|pair| (pair[0] - pair[1]).abs() < budget)
            );
        }
    }
}

/// Original-engine snapshots supplement the independent SciPy reference.
/// The pool budget is 1e-10 per cap. A difference of two engines and two
/// caps is bounded by 4e-10 / tranche width. Monotonicity repair is nonexpansive.
/// For PV, add protection variation over all periods and coupon exposure;
/// all fixture discount factors are <= 1 and coupons are 5% per year.
#[test]
fn credit_performance_numerical_baseline() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let mut records = Vec::new();
    for (name, attach, detach, years, rho, hazard, realized) in [
        ("equity", 0.0, 3.0, 5, 0.25, 0.02, 0.0),
        ("thin", 6.0, 6.1, 5, 0.25, 0.02, 0.0),
        ("high", 60.0, 100.0, 10, 0.75, 0.10, 0.0),
        ("distressed", 15.0, 30.0, 5, 0.25, 0.25, 0.0),
        ("boundary", 3.0, 7.0, 5, 0.999, 0.02, 0.0),
        ("seasoned", 7.0, 15.0, 5, 0.25, 0.02, 0.02),
        ("noncontiguous", 4.0, 9.0, 5, 0.25, 0.02, 0.0),
    ] {
        let index_curve = HazardCurve::builder("CDX.NA.IG.42")
            .base_date(as_of)
            .recovery_rate(0.4)
            .knots([(1.0, hazard), (10.0, hazard)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard");
        let correlation = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
            .knots([(3.0, rho), (100.0, rho)])
            .build()
            .expect("correlation");
        let index = CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.4)
            .index_credit_curve(Arc::new(index_curve.clone()))
            .base_correlation_curve(Arc::new(correlation.clone()))
            .build()
            .expect("index");
        let market = sample_market_context()
            .insert(index_curve)
            .expect("insert market curve")
            .insert(correlation)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", index.clone())
            .expect("market");
        let mut tranche = sample_tranche();
        // No as_of fallback for the accrual start (record CORE-CONVENTIONS-008).
        if tranche.start_date.is_none() && tranche.date_regime != crate::CdsDateRegime::Standard {
            tranche.start_date = Some(as_of);
        }
        tranche.attach_pct = attach;
        tranche.detach_pct = detach;
        tranche.maturity =
            Date::from_calendar_date(2025 + years, Month::January, 1).expect("maturity");
        if realized > 0.0 {
            // Three original equal-weight exits, with 2% recognized principal loss.
            tranche
                .credit_events
                .push(crate::cds_tranche::TrancheCreditEvent {
                    exited_issuers: Vec::new(),
                    date: time::macros::date!(2000 - 01 - 01),
                    loss: realized,
                    recovered: 0.004,
                });
        }
        let pricer = CdsTranchePricer::new();
        let inputs = pricer
            .prepare_projection_inputs(&tranche, &market, as_of)
            .expect("projection");
        let periods = &inputs.periods;
        let curve = inputs
            .el_curve(&pricer, index.base_correlation_curve())
            .expect("erosion curve");
        let raw: Vec<_> = [attach, detach]
            .into_iter()
            .map(|cap| {
                [PoolExposure::Loss, PoolExposure::Recovery]
                    .into_iter()
                    .map(|exposure| {
                        let strike = match exposure {
                            PoolExposure::Loss => cap,
                            PoolExposure::Recovery => 100.0 - cap,
                        };
                        pricer
                            .calculate_equity_tranche_capped(
                                strike,
                                rho,
                                &index,
                                tranche.maturity,
                                exposure,
                            )
                            .expect("capped expectation")
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        super::sensitivities::take_pmf_evaluations();
        let pv = pricer
            .price_tranche(&tranche, &market, as_of)
            .expect("PV")
            .amount();
        let pmf_evaluations = super::sensitivities::take_pmf_evaluations();
        if realized > 0.0 {
            // Independent remaining contract: 122 surviving names have 97.6%
            // of pool principal. The recognized loss lies below this layer.
            let mut live_trade = tranche.clone();
            live_trade.credit_events.clear();
            live_trade.attach_pct = (attach - 2.0) / 0.976;
            live_trade.detach_pct = (detach - 2.0) / 0.976;
            let live_index = index
                .to_builder()
                .num_constituents(122)
                .build()
                .expect("live index");
            let live_market = market
                .clone()
                .insert_credit_index("CDX.NA.IG.42", live_index)
                .expect("live market");
            let equivalent = pricer
                .price_tranche(&live_trade, &live_market, as_of)
                .expect("renormalized surviving pool");
            assert!((pv - equivalent.amount()).abs() < 1e-6);
        }
        eprintln!("{name}: {pmf_evaluations} PMF evaluations per PV");
        let delta = pricer.calculate_correlation_delta(&tranche, &market, as_of);
        let delta = if name == "boundary" {
            // rho=0.999 plus the prescribed 0.01 shock exceeds one.
            assert!(
                matches!(delta, Err(finstack_quant_core::Error::Validation(ref msg)) if msg.contains("in [0, 1]"))
            );
            None
        } else {
            Some(delta.expect("admissible symmetric correlation shock"))
        };
        let width = (detach - attach) / 100.0;
        records.push(serde_json::json!({"name": name, "raw": raw, "curve": curve.iter().map(|p| [p.el_fraction, p.wd_fraction]).collect::<Vec<_>>(), "pv": pv, "delta": delta, "fraction_bound": 4e-10 / width, "pv_bound": tranche.notional.amount() * 4e-10 / width * (2.0 * periods.len() as f64 + 0.05 * (years as f64 + 1.0))}));
    }
    // Same-build preparation checks use bit strings: JSON float parsing itself
    // must not introduce a one-ULP difference into the comparison.
    fn bit_record(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Number(number) => serde_json::Value::String(format!(
                "{:016x}",
                number.as_f64().expect("numeric record").to_bits()
            )),
            serde_json::Value::Array(values) => {
                serde_json::Value::Array(values.iter().map(bit_record).collect())
            }
            serde_json::Value::Object(values) => serde_json::Value::Object(
                values
                    .iter()
                    .map(|(key, value)| (key.clone(), bit_record(value)))
                    .collect(),
            ),
            _ => value.clone(),
        }
    }
    let bit_snapshot = bit_record(&serde_json::json!(records));
    if let Ok(path) = std::env::var("FQ_CREDIT_SNAPSHOT") {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(
                &serde_json::json!({"values": records, "bits": bit_snapshot}),
            )
            .expect("snapshot JSON"),
        )
        .expect("save numerical snapshot");
    }
    if let Ok(path) = std::env::var("FQ_CREDIT_BITWISE_REFERENCE") {
        let reference: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("read same-build reference"))
                .expect("reference JSON");
        assert_eq!(
            bit_snapshot, reference["bits"],
            "preparation must preserve same-build arithmetic bit for bit"
        );
    }

    let baseline: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/credit_performance_baseline.json"
    ))
    .expect("original engine baseline");
    assert_eq!(records.len(), baseline.len());
    for (actual, expected) in records.iter().zip(&baseline) {
        assert_eq!(actual["name"], expected["name"]);
        let fraction_bound = expected["fraction_bound"].as_f64().expect("bound");
        for field in ["raw", "curve"] {
            let bound = if field == "raw" {
                2e-10
            } else {
                fraction_bound
            };
            let actual_rows = actual[field].as_array().expect("rows");
            let expected_rows = expected[field].as_array().expect("rows");
            assert_eq!(actual_rows.len(), expected_rows.len());
            for (a, e) in actual_rows.iter().zip(expected_rows) {
                for (a, e) in a
                    .as_array()
                    .expect("row")
                    .iter()
                    .zip(e.as_array().expect("row"))
                {
                    assert!(
                        (a.as_f64().expect("value") - e.as_f64().expect("value")).abs() <= bound,
                        "{} {field}: {a} vs {e}, bound={bound}",
                        actual["name"]
                    );
                }
            }
        }
        let pv_bound = expected["pv_bound"].as_f64().expect("PV bound");
        eprintln!(
            "{}: PV delta={:.12e}, bound={pv_bound:.12e}",
            actual["name"],
            actual["pv"].as_f64().expect("PV") - expected["pv"].as_f64().expect("PV")
        );
        assert!(
            (actual["pv"].as_f64().expect("PV") - expected["pv"].as_f64().expect("PV")).abs()
                <= pv_bound,
            "{} PV exceeds {pv_bound}",
            actual["name"]
        );
        // Correlation delta is a central difference per one percentage point;
        // each of its two PVs carries the same bound.
        match (actual["delta"].as_f64(), expected["delta"].as_f64()) {
            (Some(a), Some(b)) => assert!(
                (a - b).abs() <= 2.0 * pv_bound,
                "{} correlation delta",
                actual["name"]
            ),
            (None, None) => assert_eq!(actual["name"], "boundary"),
            _ => panic!(
                "correlation sensitivity admission changed for {}",
                actual["name"]
            ),
        }
    }
}

#[test]
fn prepared_tranche_snapshots_market_and_reuses_only_correlation_inputs() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let market = sample_market_context();
    let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
    let index = index
        .to_builder()
        .num_constituents(4)
        .build()
        .expect("small pool");
    let market = market
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("small index");
    let mut tranche = sample_tranche();
    tranche.maturity = Date::from_calendar_date(2025, Month::March, 20).expect("maturity");
    for spec in [
        CopulaSpec::Gaussian,
        CopulaSpec::StudentT {
            degrees_of_freedom: 48.0,
        },
    ] {
        let pricer = CdsTranchePricer::with_copula(spec).expect("copula");
        let prepared = pricer.prepare(&tranche, &market, as_of).expect("prepare");
        let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
        let original = prepared
            .price(index.base_correlation_curve())
            .expect("original");
        assert_eq!(
            original.amount().to_bits(),
            pricer
                .price_tranche(&tranche, &market, as_of)
                .expect("ordinary")
                .amount()
                .to_bits()
        );
        for rho in [0.25, 0.8, 0.02, 0.25] {
            let curve = Arc::new(
                BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
                    .knots([(3.0, rho), (100.0, rho)])
                    .build()
                    .expect("trial"),
            );
            let trial_index = index
                .to_builder()
                .base_correlation_curve(Arc::clone(&curve))
                .build()
                .expect("trial index");
            let trial_market = market
                .clone()
                .insert(Arc::clone(&curve))
                .expect("insert market curve")
                .insert_credit_index("CDX.NA.IG.42", trial_index)
                .expect("trial market");
            assert_eq!(
                prepared
                    .price(&curve)
                    .expect("prepared trial")
                    .amount()
                    .to_bits(),
                pricer
                    .price_tranche(&tranche, &trial_market, as_of)
                    .expect("ordinary trial")
                    .amount()
                    .to_bits()
            );
        }
        let hazard = Arc::new(
            HazardCurve::builder("CDX.NA.IG.42")
                .base_date(as_of)
                .recovery_rate(0.4)
                .knots([(1.0, 0.05), (10.0, 0.06)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("new hazard"),
        );
        let changed_index = index
            .to_builder()
            .index_credit_curve(Arc::clone(&hazard))
            .build()
            .expect("changed index");
        let changed_market = market
            .clone()
            .insert(hazard)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", changed_index)
            .expect("changed market");
        assert_eq!(
            prepared
                .price(index.base_correlation_curve())
                .expect("snapshot unchanged")
                .amount()
                .to_bits(),
            original.amount().to_bits()
        );
        assert!(
            (pricer
                .price_tranche(&tranche, &changed_market, as_of)
                .expect("changed valuation")
                .amount()
                - original.amount())
            .abs()
                > 100.0
        );
    }
}

#[test]
fn prepared_wiped_tranche_preserves_upfront_without_requiring_credit_index() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let mut tranche = sample_tranche();
    tranche.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.08,
        recovered: 0.0,
    }];
    tranche.upfront = Some((as_of, Money::from((1000_i64, Currency::USD))));
    let curve = BaseCorrelationCurve::builder("unused")
        .knots([(3.0, 0.3), (100.0, 0.3)])
        .build()
        .expect("curve");
    let pricer = CdsTranchePricer::new();
    let prepared = pricer
        .prepare(&tranche, &market, as_of)
        .expect("no credit index needed");
    assert_eq!(prepared.price(&curve).expect("upfront").amount(), 1000.0);
}

#[test]
fn prepared_attachment_cache_tracks_effective_interpolated_correlation() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let market = sample_market_context();
    let pricer = CdsTranchePricer::new();
    for attachment in [3.0, 4.0] {
        let mut tranche = sample_tranche();
        tranche.attach_pct = attachment;
        tranche.detach_pct = 7.0;
        let prepared = pricer.prepare(&tranche, &market, as_of).expect("prepare");
        // At 3% the attachment is fixed. At 4% it interpolates against the
        // trial 7% knot, so detachment trials must invalidate the raw cache.
        for rho in [0.25, 0.26, 0.25, 0.24, 0.24] {
            let curve = BaseCorrelationCurve::builder("trial")
                .knots([(3.0, 0.25), (7.0, rho), (100.0, rho)])
                .build()
                .expect("curve");
            let fresh = pricer.prepare(&tranche, &market, as_of).expect("uncached");
            let expected = fresh.price(&curve).expect("fresh");
            super::sensitivities::take_pmf_evaluations();
            let actual = prepared.price(&curve).expect("cached");
            let first_work = super::sensitivities::take_pmf_evaluations();
            assert_eq!(actual.amount().to_bits(), expected.amount().to_bits());
            let repeated = prepared.price(&curve).expect("repeat");
            let second_work = super::sensitivities::take_pmf_evaluations();
            assert_eq!(repeated.amount().to_bits(), expected.amount().to_bits());
            assert!(second_work <= first_work);
        }
        let curve = BaseCorrelationCurve::builder("fixed")
            .knots([(3.0, 0.25), (100.0, 0.25)])
            .build()
            .expect("curve");
        let fresh = pricer.prepare(&tranche, &market, as_of).expect("fresh");
        super::sensitivities::take_pmf_evaluations();
        fresh.price(&curve).expect("first");
        let first_work = super::sensitivities::take_pmf_evaluations();
        fresh.price(&curve).expect("second");
        let second_work = super::sensitivities::take_pmf_evaluations();
        assert!(
            second_work < first_work,
            "a fixed nonzero attachment must avoid PMFs: {second_work} vs {first_work}"
        );
        eprintln!("attachment {attachment}: first {first_work}, repeated {second_work} PMF calls");
    }
}

#[test]
fn prepared_attachment_cache_does_not_retain_failed_trials() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let market = arbitrage_market_context();
    let pricer = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let prepared = pricer.prepare(&tranche, &market, as_of).expect("prepare");
    let index = market.get_credit_index("CDX.NA.IG.42").expect("index");
    let bad = index.base_correlation_curve();
    super::sensitivities::take_pmf_evaluations();
    let first_error = prepared.price(bad).expect_err("arbitrage");
    let first_work = super::sensitivities::take_pmf_evaluations();
    let second_error = prepared.price(bad).expect_err("repeated arbitrage");
    let second_work = super::sensitivities::take_pmf_evaluations();
    assert_eq!(first_error.to_string(), second_error.to_string());
    assert_eq!(
        first_work, second_work,
        "a failed trial must not populate the cache"
    );
    let good = BaseCorrelationCurve::builder("flat")
        .knots([(3.0, 0.25), (100.0, 0.25)])
        .build()
        .expect("valid curve");
    let fresh = pricer.prepare(&tranche, &market, as_of).expect("fresh");
    assert_eq!(
        prepared.price(&good).expect("recovered").amount().to_bits(),
        fresh
            .price(&good)
            .expect("fresh valid price")
            .amount()
            .to_bits()
    );
    assert_eq!(
        prepared
            .price(bad)
            .expect_err("arbitrage remains an error")
            .to_string(),
        first_error.to_string()
    );
}

#[test]
fn wipeout_keeps_earned_coupon_in_cashflows_and_pv() {
    let market = sample_market_context();
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut tranche = sample_tranche();
    tranche
        .credit_events
        .push(crate::cds_tranche::TrancheCreditEvent {
            date: time::macros::date!(2024 - 12 - 24),
            exited_issuers: vec![],
            loss: 0.07,
            recovered: 0.01,
        });
    let pricer = CdsTranchePricer::new();
    let rows = pricer
        .project_discountable_rows(&tranche, &market, as_of)
        .expect("recognized flows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cashflow.get_kind(), CFKind::Fixed);
    // Coupon from Dec 20 through the date of recognition, inclusive.
    let coupon = tranche.notional.amount() * 0.05 * 5.0 / 360.0;
    assert!((rows[0].cashflow.get_amount().amount() - coupon).abs() < 1e-8);
    let df = market
        .get_discounting("USD-OIS")
        .expect("discount")
        .df_between_dates(as_of, rows[0].cashflow.get_date())
        .expect("discount factor");
    assert!(
        (pricer
            .price_tranche(&tranche, &market, as_of)
            .expect("PV")
            .amount()
            - coupon * df)
            .abs()
            < 1e-8
    );
}

#[test]
fn named_pool_removes_recognized_exits_and_reconciles_their_original_weights() {
    let pricer = CdsTranchePricer::new();
    let maturity = time::macros::date!(2026 - 01 - 01);
    let index = concentration_test_index(2, 0.9);
    let event = crate::cds_tranche::TrancheCreditEvent {
        date: time::macros::date!(2024 - 11 - 22),
        exited_issuers: vec!["NAME-0".into()],
        loss: 0.50,
        recovered: 0.40,
    };
    let pool = super::pool::PreparedPool::new(
        &pricer,
        &index,
        maturity,
        std::slice::from_ref(&event),
        0.1,
    )
    .expect("single surviving name");
    let loss = pool
        .expectation(
            &pricer,
            super::pool::PoolPayoff::Cap(1.0),
            0.3,
            PoolExposure::Loss,
        )
        .expect("live pool loss");
    assert!(
        (loss - (1.0 - (-0.05_f64).exp()) * 0.60).abs() < 1e-7,
        "{loss}"
    );
    let invalid = crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: vec!["NAME-1".into()],
        ..event
    };
    assert!(super::pool::PreparedPool::new(&pricer, &index, maturity, &[invalid], 0.1).is_err());
}
