//! Unit tests for the CDS tranche pricing engine.

use super::pricer::{DiscountAt, PoolExposure};
use super::*;
use crate::cds_tranche::CdsTranche;
use crate::cds_tranche::parameters::CdsTrancheParams;
use finstack_quant_cashflows::builder::{RollRule, ScheduleParams};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_core::instruments::PayReceive;
use std::sync::Arc;
use time::Month;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::ShortFront,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

fn sample_market_context() -> MarketContext {
    recovery_market_context(0.40, BASE_HAZARDS)
}

// Independent references below use the exact 125-name binomial expansion
// integrated by 256-point Gauss-Legendre on [-10,10] (192-point cross-check),
// ACT/360 accrual and log-linear discounting. Two 2e-10 pool cap errors
// over the 4% layer permit USD 0.20 per default increment on USD 10m.
// After discounting the 21 payments the PV allowance is USD 3.80.
const SAMPLE_PV: f64 = -498_922.705_947_781;
const PV_LIMIT: f64 = 3.80;

fn sample_tranche() -> CdsTranche {
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");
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
    let schedule_params = quarterly_act360();
    CdsTranche::new(
        "CDX_IG42_3_7_5Y",
        &tranche_params,
        &schedule_params,
        crate::CdsDateRegime::Standard,
        finstack_quant_core::types::CurveId::from("USD-OIS"),
        finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
        PayReceive::Receive,
    )
    .expect("Valid tranche parameters")
}

#[test]
fn test_model_creation() {
    let model = CdsTranchePricer::new();
    assert_eq!(model.copula_spec, CopulaSpec::Gaussian);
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
    assert!(
        (seller_base.amount() - SAMPLE_PV).abs() < PV_LIMIT,
        "{seller_base:?}"
    );
    assert!((seller_with.amount() + 373_922.705_947_781).abs() < PV_LIMIT);
    // The upfront is paid at the valuation date, so it moves the value by its
    // face amount exactly: USD 125,000 received by the protection seller.
    assert!((seller_with.amount() - seller_base.amount() - 125_000.0).abs() < 1e-9);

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
    assert!((buyer_base.amount() - 498_922.705_947_781).abs() < PV_LIMIT);
    assert!((buyer_with.amount() - 373_922.705_947_781).abs() < PV_LIMIT);
    // The protection buyer pays the same USD 125,000.
    assert!((buyer_with.amount() - buyer_base.amount() + 125_000.0).abs() < 1e-9);

    buyer.credit_events = vec![crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: Vec::new(),
        date: time::macros::date!(2000 - 01 - 01),
        loss: 0.07,
        recovered: 0.0,
    }];
    assert_eq!(
        pricer
            .price_tranche(&buyer, &market, as_of)
            .expect("wiped-out upfront")
            .amount(),
        -125_000.0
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

    assert_eq!(
        schedule.get_meta().issue_date,
        Some(time::macros::date!(2024 - 12 - 20))
    );
    assert_eq!(schedule.get_flows().len(), 42);
    // The schedule carries exactly the cashflows of the rows the price
    // discounts: same dates, kinds and amounts, in the same order.
    let row_flows: Vec<_> = pricer
        .project_discountable_rows(&tranche, &market, as_of)
        .expect("projected rows")
        .into_iter()
        .map(|row| row.cashflow)
        .collect();
    assert_eq!(
        serde_json::to_value(schedule.get_flows()).expect("flows serialize"),
        serde_json::to_value(&row_flows).expect("flows serialize")
    );
    let initial = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Fixed)
        .expect("first premium");
    assert_eq!(initial.get_date(), time::macros::date!(2025 - 03 - 20));
    assert!((initial.get_amount().amount() - 124_956.100_383_667_35).abs() < 0.01);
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

    assert!((pv.amount() - SAMPLE_PV).abs() < PV_LIMIT, "{pv:?}");
    assert!((discounted_total - SAMPLE_PV).abs() < PV_LIMIT);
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
        loss: 0.0048,
        recovered: 0.0032,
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
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{
        MetricCalculator, MetricContext, MetricId, STANDARD_BUCKET_LABELS,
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
    // The generic rate calculator performs full valuations and needs
    // only the discount curve, even on a wiped tranche with residual cash.
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    let mut full = MetricContext::new(
        Arc::new(tranche.clone()),
        Arc::new(market.clone()),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    assert!(full.ext::<BaseProjection>().is_none());
    let parallel = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_discount_only())
        .calculate(&mut full)
        .expect("full parallel risk");
    let bucketed = UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_discount_only())
        .calculate(&mut full)
        .expect("full key-rate risk");
    assert_eq!(result.metric(MetricId::Dv01), Some(parallel));
    assert_eq!(result.metric(MetricId::BucketedDv01), Some(bucketed));
    for label in STANDARD_BUCKET_LABELS {
        let key = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", label]);
        assert_eq!(
            result.metric(key.clone()),
            Some(full.computed[&key]),
            "{label}"
        );
    }
    parallel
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
    let index = concentration_test_index(2, 0.90, 0.10);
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
    use finstack_quant_core::{Error, InputError};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    use finstack_quant_valuations_core::pricer::{
        InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingDispatch, PricingError,
        PricingErrorContext, expect_inst,
    };
    use finstack_quant_valuations_core::results::ValuationResult;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingTranchePricer(Arc<AtomicUsize>);
    impl Pricer for CountingTranchePricer {
        fn key(&self) -> PricerKey {
            PricerKey::new(InstrumentType::CdsTranche, ModelKey::HazardRate)
        }

        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            market: &MarketContext,
            as_of: Date,
        ) -> std::result::Result<ValuationResult, PricingError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            let tranche = expect_inst::<CdsTranche>(instrument, InstrumentType::CdsTranche)?;
            let pv = CdsTranchePricer::for_tranche(tranche, market)
                .and_then(|pricer| pricer.price_tranche(tranche, market, as_of))
                .map_err(|e| {
                    PricingError::from_core(
                        e,
                        PricingErrorContext::from_instrument(tranche).model(ModelKey::HazardRate),
                    )
                })?;
            Ok(ValuationResult::stamped(tranche.id(), as_of, pv))
        }
    }

    let tranche = sample_tranche();
    let market = sample_market_context();
    let as_of = time::macros::date!(2025 - 01 - 01);

    // 1. Custom pricer via `price_with_metrics` without seeding `BaseProjection`:
    // every base and shocked mark must dispatch through the custom pricer
    // (1 base + 2 parallel Dv01 + 22 bucketed Dv01 = 25 calls) and match the
    // independent quadrature DV01/BucketedDv01 references.
    let calls = Arc::new(AtomicUsize::new(0));
    let mut custom_registry = PricerRegistry::new();
    custom_registry
        .register(CountingTranchePricer(Arc::clone(&calls)))
        .expect("custom tranche pricer");
    let custom_result = tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            PricingOptions::default().with_registry(Arc::new(custom_registry)),
        )
        .expect("custom pricer valuation with metrics");
    assert!((custom_result.value.amount() - SAMPLE_PV).abs() < PV_LIMIT);
    // Independent finite-pool quadrature described at SAMPLE_PV with
    // +/-1 bp continuous parallel and triangular key-rate shocks. USD/bp.
    let expected_dv01 = 285.368_267_071;
    let expected_bucketed_dv01 = 285.368_262_825;
    assert!(
        (custom_result.metric(MetricId::Dv01).expect("dv01") - expected_dv01).abs() < 1e-4,
        "unexpected custom dv01: {:?}",
        custom_result.get_measures()
    );
    assert!(
        (custom_result
            .metric(MetricId::BucketedDv01)
            .expect("bucketed_dv01")
            - expected_bucketed_dv01)
            .abs()
            < 1e-4,
        "unexpected custom bucketed_dv01: {:?}",
        custom_result.get_measures()
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        25,
        "custom pricer must handle base and all 24 shocked marks without BaseProjection bypass"
    );

    // 2. Unseeded `MetricContext` against an empty registry must fail clearly
    // rather than silently falling back.
    let tranche_arc: Arc<dyn Instrument> = Arc::new(tranche);
    let market_arc = Arc::new(market);
    for metric in [MetricId::Dv01, MetricId::BucketedDv01] {
        let mut ctx = MetricContext::new(
            Arc::clone(&tranche_arc),
            Arc::clone(&market_arc),
            as_of,
            custom_result.value,
            MetricContext::default_config(),
        );
        ctx.set_pricer_dispatch(PricingDispatch::registered(
            ModelKey::HazardRate,
            Arc::new(PricerRegistry::new()),
        ));
        let missing = tranche_arc
            .family()
            .metrics()
            .compute(std::slice::from_ref(&metric), &mut ctx)
            .expect_err("missing rate repricer");
        assert!(
            matches!(
                &missing,
                Error::MetricCalculationFailed { metric_id, cause }
                    if metric_id == metric.as_str()
                        && matches!(cause.as_ref(), Error::Input(InputError::NotFound { id })
                            if id == "pricer:cds_tranche:hazard_rate")
            ),
            "{missing:?}"
        );
    }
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
    let schedule_params = quarterly_act360();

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
    helper_tranche.start_date = Some(as_of);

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
    explicit_tranche.start_date = Some(as_of);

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

fn concentration_test_index(
    count: usize,
    first_weight: f64,
    remaining_weight: f64,
) -> CreditIndexData {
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
                    remaining_weight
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
    let tranche = super_senior_tranche(3.0, 7.0);
    pricer
        .build_el_wd_curve(&tranche, index, &[maturity])
        .expect("3–7% loss curve")[0]
        .el_fraction
}

#[test]
fn heterogeneous_one_name_limit_ignores_zero_weight_constituents() {
    let one = concentration_test_index(1, 1.0, 0.0);
    let padded = concentration_test_index(80, 1.0, 0.0);
    // One year of exponential survival at 5% annual intensity.
    let expected = 0.048_770_575_499_285_99;
    let pricer = CdsTranchePricer::new();
    let actual = concentration_test_loss(&pricer, &padded);
    assert!((actual - expected).abs() < 1e-8, "{actual}");
    assert!((actual - concentration_test_loss(&pricer, &one)).abs() < 1e-12);
}

#[test]
fn heterogeneous_work_limit_preflights_large_pools() {
    // Creating 3,000 shared curve handles is cheap; evaluating their factor
    // integrals is deliberately avoided by the resource preflight.
    let index = concentration_test_index(3_000, 0.8, 6.668_889_629_876_625e-5);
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
    let schedule_params = quarterly_act360();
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
    tranche.start_date = Some(as_of);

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

    let periods = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("coupon periods");
    assert_eq!(
        periods.first().expect("initial coupon").payment_date,
        time::macros::date!(2025 - 03 - 20)
    );
    assert_eq!(
        periods.last().expect("last coupon").payment_date,
        time::macros::date!(2030 - 01 - 01)
    );
    assert!(
        periods
            .windows(2)
            .all(|pair| pair[0].payment_date < pair[1].payment_date)
    );
}

#[test]
fn test_payment_schedule_imm_vs_non_imm() {
    use time::macros::date;
    let model = CdsTranchePricer::new();
    let as_of = date!(2025 - 01 - 01);

    let mut tranche = sample_tranche();
    tranche.start_date = Some(date!(2025 - 03 - 20));
    tranche.maturity = date!(2030 - 03 - 20);
    let periods = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("standard schedule");
    // Contractual roll dates, independently adjusted following on a weekends-only calendar.
    let payments: Vec<_> = periods.iter().map(|period| period.payment_date).collect();
    assert_eq!(periods[0].accrual_start, date!(2025 - 03 - 20));
    assert_eq!(
        payments,
        [
            date!(2025 - 06 - 20),
            date!(2025 - 09 - 22),
            date!(2025 - 12 - 22),
            date!(2026 - 03 - 20),
            date!(2026 - 06 - 22),
            date!(2026 - 09 - 21),
            date!(2026 - 12 - 21),
            date!(2027 - 03 - 22),
            date!(2027 - 06 - 21),
            date!(2027 - 09 - 20),
            date!(2027 - 12 - 20),
            date!(2028 - 03 - 20),
            date!(2028 - 06 - 20),
            date!(2028 - 09 - 20),
            date!(2028 - 12 - 20),
            date!(2029 - 03 - 20),
            date!(2029 - 06 - 20),
            date!(2029 - 09 - 20),
            date!(2029 - 12 - 20),
            date!(2030 - 03 - 20)
        ]
    );

    tranche.date_regime = crate::CdsDateRegime::Bespoke;
    tranche.start_date = Some(date!(2025 - 01 - 15));
    tranche.maturity = date!(2026 - 01 - 15);
    let periods = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("bespoke schedule");
    let payments: Vec<_> = periods.iter().map(|period| period.payment_date).collect();
    assert_eq!(periods[0].accrual_start, date!(2025 - 01 - 15));
    assert_eq!(
        payments,
        [
            date!(2025 - 04 - 15),
            date!(2025 - 07 - 15),
            date!(2025 - 10 - 15),
            date!(2026 - 01 - 15)
        ]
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
    let mut schedule_params = quarterly_act360();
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
    tranche.start_date = Some(as_of);

    assert!(
        tranche.date_regime != crate::CdsDateRegime::Standard,
        "CdsTranche::new must honor ScheduleParams rather than implicit IMM"
    );
    assert_eq!(
        tranche.frequency,
        finstack_quant_core::dates::Tenor::monthly()
    );
    assert_eq!(tranche.calendar_id.as_deref(), Some("weekends_only"));

    let periods = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("monthly schedule");
    assert_eq!(periods.len(), 12);
    assert_eq!(
        periods[0].accrual_start,
        time::macros::date!(2025 - 01 - 15)
    );
    assert_eq!(periods[0].payment_date, time::macros::date!(2025 - 02 - 17));
    assert_eq!(
        periods[11].payment_date,
        time::macros::date!(2026 - 01 - 15)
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

    let schedule: Vec<_> = model
        .generate_coupon_periods(&tranche, as_of)
        .expect("contractual coupon periods")
        .into_iter()
        .map(|period| period.payment_date)
        .collect();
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
fn test_pv_decomposition_consistency() {
    let model = CdsTranchePricer::new();
    let tranche = sample_tranche();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let (pv, rows) = model
        .price_with_rows(&tranche, &market_ctx, as_of)
        .expect("production PV and projection");
    assert!((pv.amount() - SAMPLE_PV).abs() < PV_LIMIT);
    let pv01 = model
        .calculate_premium_pv01(&tranche, &market_ctx, as_of)
        .expect("premium PV01");
    assert!((pv01 - 4_064.199_715_660_128).abs() < 0.001, "{pv01}");
    for (date, kind, amount, limit) in [
        (
            time::macros::date!(2025 - 03 - 20),
            CFKind::Fixed,
            124_956.100_383_667_35,
            0.01,
        ),
        (
            time::macros::date!(2025 - 03 - 20),
            CFKind::ProtectionPayment,
            -8_101.659_031_550_953,
            0.2,
        ),
        (
            time::macros::date!(2030 - 01 - 01),
            CFKind::Fixed,
            11_836.768_394_427_005,
            0.01,
        ),
        (
            time::macros::date!(2030 - 01 - 01),
            CFKind::ProtectionPayment,
            -26_591.064_802_427_012,
            0.2,
        ),
    ] {
        let row = rows
            .iter()
            .find(|r| r.cashflow.get_date() == date && r.cashflow.get_kind() == kind)
            .expect("quoted contractual row");
        assert!(
            (row.cashflow.get_amount().amount() - amount).abs() < limit,
            "{kind:?} {date} {:?}",
            row.cashflow.get_amount()
        );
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
    // Fixed seam and one-sided probes 1e-7 from each seam.
    // The exponential wing and identity have a common unit tangent.
    for (rho, expected) in [
        (0.014_999_9, 0.014_999_900_000_999_994),
        (0.015, 0.015),
        (0.015_000_1, 0.015_000_1),
        (0.984_999_9, 0.984_999_9),
        (0.985, 0.985),
        (0.985_000_1, 0.985_000_099_999_000_1),
    ] {
        let smoothed = model.smooth_correlation_boundary(rho);
        assert!((smoothed - expected).abs() < 1e-14, "{rho}: {smoothed}");
    }
    let (min_c, max_c) = (0.01, 0.99);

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
    // One of 125 names at 60% LGD loses 0.48 percentage points, paid by the
    // protection seller.
    for (detach, expected) in [(0.5, 9_600_000.0), (1.0, 4_800_000.0)] {
        let tranche = super_senior_tranche(0.0, detach);
        let payout = pricer
            .calculate_default_payout(&tranche, &market, as_of)
            .expect("payout");
        assert!((payout + expected).abs() < 1e-5);
    }

    // All three bands exhaust on exactly the first default. Even the raised
    // one must retain the full payoff, without subtracting near-equal caps.
    let first_default = pricer
        .calculate_expected_loss(&super_senior_tranche(0.0, 0.25), &market)
        .expect("first-default loss");
    // Offline 256-point Gauss-Legendre integral of the 125-name
    // no-default probability at the 25% equity correlation.
    let expected = 9_096_523.437_980_423;
    assert!((first_default - expected).abs() < 1.0, "{first_default}");
    for (attach, detach) in [
        (0.0, 5.684_341_886_080_801_5e-12),
        (0.390_625, 0.390_625_000_005_684_34),
    ] {
        let tranche = super_senior_tranche(attach, detach);
        let loss = pricer
            .calculate_expected_loss(&tranche, &market)
            .expect("thin loss");
        assert!((loss - expected).abs() < 1.0, "{loss}");
        let payout = pricer
            .calculate_default_payout(&tranche, &market, as_of)
            .expect("thin payout");
        assert!((payout + 10_000_000.0).abs() < 1e-5);
    }
}

#[test]
fn thin_bands_on_a_concentrated_pool_use_the_issuer_default_probability() {
    // The larger name loses 54% and recovers 36% on default. The smaller
    // name alone cannot touch either band, regardless of the copula.
    let index = concentration_test_index(2, 0.90, 0.10);
    let pricer = CdsTranchePricer::new();
    let date = time::macros::date!(2026 - 01 - 01);
    // One year of exponential survival at 5% annual intensity.
    let expected = 0.048_770_575_499_285_99;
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
    let market = recovery_market_context(0.97, BASE_HAZARDS);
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
fn ulp_wide_band_uses_the_same_quoted_width_for_loss_and_payout() {
    let recovery = 0.5_f64.next_down().next_down();
    let market = recovery_market_context(recovery, BASE_HAZARDS);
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
    // 2^-53 of the pool against 2^-46 percentage points of face. Over
    // 1,826 ACT/365F days the integrated hazard is 0.08006849315068493.
    // USD payout (by the seller) and loss/writedown fractions were evaluated
    // analytically.
    let payout = pricer
        .calculate_default_payout(&tranche, &market, as_of)
        .expect("payout");
    assert!((payout + 7_812_500.0).abs() < 1e-5);
    let projected = pricer
        .build_el_wd_curve(&tranche, &index, &[tranche.maturity])
        .expect("projection")[0];
    assert!((projected.el_fraction - 0.060_114_748_902_432_166).abs() < 1e-12);
    assert!((projected.wd_fraction - 0.016_832_129_692_681_008).abs() < 1e-12);
    tranche
        .credit_events
        .push(crate::cds_tranche::TrancheCreditEvent {
            date: as_of,
            exited_issuers: Vec::new(),
            loss: 1.0 - recovery,
            recovered: recovery,
        });
    let realized = tranche.erosion().expect("realized erosion");
    assert!((realized.prior_loss - 0.78125).abs() < 1e-12);
    assert!((realized.prior_wd - 0.21875).abs() < 1e-12);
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
    let start = time::macros::date!(2025 - 01 - 01);
    let end = time::macros::date!(2025 - 01 - 21);
    // Original-pool width 2^-40, with half-width and full-width events.
    for (attach, detach, loss, recovered, full_loss, full_recovery, prior_loss, prior_wd) in [
        (
            0.0,
            9.094_947_017_729_282e-11,
            4.547_473_508_864_641e-13,
            0.0,
            9.094_947_017_729_282e-13,
            0.0,
            0.5,
            0.0,
        ),
        (
            99.999_999_999_909_05,
            100.0,
            0.0,
            4.547_473_508_864_641e-13,
            0.0,
            9.094_947_017_729_282e-13,
            0.0,
            0.5,
        ),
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
        assert!((state.prior_loss - prior_loss).abs() < 1e-12);
        assert!((state.prior_wd - prior_wd).abs() < 1e-12);
        let accrued = tranche.historical_accrual(start, end).expect("accrued");
        assert!((accrued - 0.041_666_666_666_666_664).abs() < 1e-12);
        tranche.credit_events[0].loss = full_loss;
        tranche.credit_events[0].recovered = full_recovery;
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
    let schedule_params = quarterly_act360();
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
    tranche.start_date = Some(as_of);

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
    let schedule_params = quarterly_act360();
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
    tranche.start_date = Some(as_of);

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
    let shifted_knots = [0.05, 0.10, 0.14, 0.20, 0.30];
    assert_eq!(bumped.correlations().len(), shifted_knots.len());
    for (i, (&shifted, expected)) in bumped.correlations().iter().zip(shifted_knots).enumerate() {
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
    assert!((spread - 622.760_381_096_759_9).abs() < 0.002, "{spread}");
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

/// Each of the six valid tranche configurations must round-trip to par.
#[test]
fn par_spread_reprices_both_sides_to_zero() {
    let model = CdsTranchePricer::new();
    let market_ctx = sample_market_context();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    // Exercise both protection sides and a range of strikes.
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("date");
    for side in [PayReceive::Pay, PayReceive::Receive] {
        for (attach, detach, quote) in [
            (0.0, 3.0, 2_281.961_742_224_825_7),
            (3.0, 7.0, 627.855_366_846_042_6),
            (10.0, 15.0, 130.492_583_393_423_56),
        ] {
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
            let schedule_params = quarterly_act360();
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
            tranche.start_date = Some(as_of);

            let spread = model
                .calculate_par_spread(&tranche, &market_ctx, as_of)
                .expect("valid tranche has a par coupon");
            assert!(
                (spread - quote).abs() < 0.002,
                "{side:?} {attach}–{detach} quote {spread}"
            );
            tranche.coupon_bp = spread;
            let npv = model
                .price_tranche(&tranche, &market_ctx, as_of)
                .expect("price at par");
            // A par quote round trip has an independent zero-dollar target.
            // USD 10 is one part per million of the USD 10m contract.
            assert!(
                npv.amount().abs() < 10.0,
                "{side:?} [{attach}, {detach}] {npv:?}"
            );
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
        let schedule_params = quarterly_act360();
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
        tranche.start_date = Some(as_of);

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
            &quarterly_act360(),
            crate::CdsDateRegime::Bespoke,
            finstack_quant_core::types::CurveId::from("USD-OIS"),
            finstack_quant_core::types::CurveId::from("CDX.NA.IG.42"),
            PayReceive::Receive,
        )
        .expect("Valid tranche parameters");
        tranche.start_date = Some(base_date);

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
    // Conditional mean of the truncated exponential on [0, 1] at 15% intensity.
    assert!((frac - 0.487_504_684_990_251).abs() < 1e-12);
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

    let make_disc = |base: Date| {
        DiscountCurve::flat(
            "USD-OIS",
            base,
            rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("flat discount curve")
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

const BASE_HAZARDS: [f64; 4] = [0.01, 0.015, 0.02, 0.025];
const HIGH_HAZARDS: [f64; 4] = [0.05, 0.075, 0.10, 0.125];

#[test]
fn rising_hazard_lowers_premium_leg_pv() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let tranche = sample_tranche();
    let pricer = CdsTranchePricer::new();
    let low = sample_market_context();
    let high = recovery_market_context(0.40, [0.03, 0.045, 0.06, 0.075]);
    let pv_low = pricer
        .calculate_premium_pv01(&tranche, &low, as_of)
        .expect("base premium PV01");
    let pv_high = pricer
        .calculate_premium_pv01(&tranche, &high, as_of)
        .expect("high-hazard premium PV01");
    assert!((pv_low - 4_064.199_715_660_128).abs() < 0.001, "{pv_low}");
    assert!(
        (pv_high - 3_020.804_592_651_185_4).abs() < 0.001,
        "{pv_high}"
    );
    assert!(pv_high < pv_low);
}

fn recovery_market_context(recovery: f64, hazards: [f64; 4]) -> MarketContext {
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
            (1.0, hazards[0]),
            (3.0, hazards[1]),
            (5.0, hazards[2]),
            (10.0, hazards[3]),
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
    let schedule_params = quarterly_act360();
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
    let ctx = recovery_market_context(0.0, BASE_HAZARDS);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let pricer = CdsTranchePricer::new();
    let mut tranche = super_senior_tranche(60.0, 100.0);
    tranche.start_date = Some(as_of);

    let index_data = ctx.get_credit_index("CDX.NA.IG.42").expect("credit index");
    let dates: Vec<_> = pricer
        .generate_coupon_periods(&tranche, as_of)
        .expect("contractual coupon periods")
        .into_iter()
        .map(|period| period.payment_date)
        .collect();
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
    assert!((state.pool_factor - 0.95).abs() < 1e-12);
    assert!((seasoned.recognized_loss() - 0.05).abs() < 1e-12);
    assert!(state.prior_wd.abs() < 1e-15, "G must be zero at R=0");
}

/// Regression: a super-senior tranche has near-zero
/// expected LOSS, but rising hazard amortizes its notional from the top via
/// recoveries — so its premium leg must FALL as hazard rises. Before the fix
/// the detachment was never written down and the super-senior kept paying
/// full premium after defaults.
#[test]
fn super_senior_premium_falls_as_hazard_rises() {
    let mut tranche = super_senior_tranche(60.0, 100.0);
    let as_of = time::macros::date!(2025 - 01 - 01);
    tranche.start_date = Some(as_of);
    let pricer = CdsTranchePricer::new();
    let ctx = recovery_market_context(0.40, HIGH_HAZARDS);
    let pv_low = pricer
        .calculate_premium_pv01(&tranche, &sample_market_context(), as_of)
        .expect("low-hazard premium PV01");
    let pv_high = pricer
        .calculate_premium_pv01(&tranche, &ctx, as_of)
        .expect("high-hazard premium PV01");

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
    let index_data = ctx.get_credit_index("CDX.NA.IG.42").expect("index");
    let dates: Vec<_> = pricer
        .generate_coupon_periods(&tranche, as_of)
        .expect("contractual coupon periods")
        .into_iter()
        .map(|period| period.payment_date)
        .collect();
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
    assert!((tranche.recognized_loss() - 0.06).abs() < 1e-12);

    let prior_wd = eff.prior_wd;
    assert!(
        (prior_wd - 0.80).abs() < 1e-12,
        "writedown fraction must be (0.04 − 0)/0.05 = 0.80, got {prior_wd}"
    );
    // No loss reaches a 95% attachment at L = 6%.
    assert!(eff.prior_loss.abs() < 1e-15);

    assert!((eff.pool_factor - 0.90).abs() < 1e-12, "pool factor 1 − X");
    let expected_detach = 1.0; // Detachment at the top of the surviving 90% pool.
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

    assert_eq!(
        default_row.cashflow.get_date(),
        time::macros::date!(2025 - 04 - 01)
    );
    // Conditional mean of the first arrival for 1% annual intensity
    // over 90 ACT/365 days (bespoke short front to April 1), expressed as a fraction of that window.
    assert!(
        (fraction - 0.499_794_520_568_741_5).abs() < 1e-12,
        "{fraction}"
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
        let pricer = CdsTranchePricer::new();
        let cases = reference["cases"].as_array().expect("cases");
        assert_eq!(cases.len(), 10);
        for row in cases {
            let n = row["n"].as_u64().expect("N") as usize;
            let pd = row["pd"].as_f64().expect("PD");
            let rho = row["correlation"].as_f64().expect("rho");
            let cap = row["cap"].as_f64().expect("cap");
            let recovery = row["recovery"].as_f64().expect("recovery");
            let expected = row["expected_loss"].as_f64().expect("EL");
            // The fixture supplies effective correlation to the finite
            // pool engine. This also exercises the 99% boundary cases.
            let actual = super::super::pool::HomogeneousPool::new(&pricer, n, pd, recovery)
                .expect("finite pool")
                .expectation(
                    &pricer,
                    super::super::pool::PoolPayoff::Cap(cap),
                    rho,
                    PoolExposure::Loss,
                )
                .expect("loss");
            assert!(
                (actual - expected).abs() < 2e-10,
                "N={n}, PD={pd}, rho={rho}, cap={cap}: {actual:.15} vs {expected:.15}"
            );
        }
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
    let expected = 127_777.777_777_777_78; // USD 10m, 500 bp, 92 ACT/360 days.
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
    let expected = 124_932.813_638_389_45; // USD 10m, 500 bp ACT/360, 10% daily hazard.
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
    use time::macros::date;
    let base = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let survival = [0.99, 0.96, 0.88, 0.75];
    let weights = [0.1_f64, 0.2, 0.3, 0.4];
    let recoveries = [0.39863_f64, 0.59731, 0.19619, 0.49579];
    let curves: Vec<_> = survival
        .into_iter()
        .enumerate()
        .map(|(i, sp)| {
            let curve = HazardCurve::from_survival_probs(
                format!("HZ-{i}"),
                base,
                &[(1.0, sp)],
                recoveries[i],
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("annual survival");
            (format!("NAME-{i}"), Arc::new(curve))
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
    // See the fixture for the independent four-name state enumeration,
    // convergence on three factor grids and absolute error limits.
    #[derive(serde::Deserialize)]
    struct References {
        tails: Vec<[f64; 4]>,
    }
    let refs: References = serde_json::from_str(include_str!(
        "../../../tests/fixtures/tranche_distribution.json"
    ))
    .expect("Gaussian tail reference");
    assert_eq!(refs.tails.len(), 15);
    let pricer = CdsTranchePricer::new();
    for [rho, cap_pct, expected, budget] in refs.tails {
        let actual = pricer
            .calculate_equity_tranche_capped(cap_pct, rho, &index, maturity, PoolExposure::Loss)
            .expect("production pool loss");
        assert!(
            (actual - expected).abs() < budget,
            "rho={rho}, cap={cap_pct}%: production={actual}, exact-state reference={expected}, budget={budget}"
        );
    }
}

/// Original-engine snapshots supplement independent binomial quadrature.
/// The pool budget is 1e-10 per cap. A difference of two engines and two
/// caps is bounded by 4e-10 / tranche width. Monotonicity repair is nonexpansive.
/// For PV, add protection variation over all periods and coupon exposure;
/// all fixture discount factors are <= 1 and coupons are 5% per year.
#[test]
fn credit_performance_numerical_baseline() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let mut records = Vec::new();
    for (name, attach, detach, recovery_a, recovery_d, maturity_year, rho, hazard, realized) in [
        ("equity", 0.0, 3.0, 100.0, 97.0, 2030, 0.25, 0.02, 0.0),
        ("thin", 6.0, 6.1, 94.0, 93.9, 2030, 0.25, 0.02, 0.0),
        ("high", 60.0, 100.0, 40.0, 0.0, 2035, 0.75, 0.10, 0.0),
        ("distressed", 15.0, 30.0, 85.0, 70.0, 2030, 0.25, 0.25, 0.0),
        ("boundary", 3.0, 7.0, 97.0, 93.0, 2030, 0.999, 0.02, 0.0),
        ("seasoned", 7.0, 15.0, 93.0, 85.0, 2030, 0.25, 0.02, 0.02),
        ("noncontiguous", 4.0, 9.0, 96.0, 91.0, 2030, 0.25, 0.02, 0.0),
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
        tranche.attach_pct = attach;
        tranche.detach_pct = detach;
        tranche.maturity =
            Date::from_calendar_date(maturity_year, Month::January, 1).expect("maturity");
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
        let curve = inputs
            .el_curve(&pricer, index.base_correlation_curve())
            .expect("erosion curve");
        let raw: Vec<_> = [(attach, recovery_a), (detach, recovery_d)]
            .into_iter()
            .map(|(loss, recovery)| {
                [
                    (loss, PoolExposure::Loss),
                    (recovery, PoolExposure::Recovery),
                ]
                .into_iter()
                .map(|(strike, exposure)| {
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
            live_trade.attach_pct = 5.122_950_819_672_131;
            live_trade.detach_pct = 13.319_672_131_147_541;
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
        records.push(serde_json::json!({"name": name,"raw": raw, "curve":curve.iter().map(|p|[p.el_fraction,p.wd_fraction]).collect::<Vec<_>>(),"pv":pv,"delta":delta}));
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
    let reference: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/tranche_performance_reference.json"
    ))
    .expect("independent finite-pool references");
    let pins = reference["cases"].as_array().expect("cases");
    assert_eq!(records.len(), pins.len());
    for ((actual, archive), pin) in records.iter().zip(&baseline).zip(pins) {
        for expected in [pin, archive] {
            assert_eq!(actual["name"], expected["name"]);
            let fraction_bound = archive["fraction_bound"].as_f64().expect("bound");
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
                            (a.as_f64().expect("value") - e.as_f64().expect("value")).abs()
                                <= bound,
                            "{} {field}: {a} vs {e}, bound={bound}",
                            actual["name"]
                        );
                    }
                }
            }
            let pv_bound = archive["pv_bound"].as_f64().expect("PV bound");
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
    // USD 10m paying 500 bp over five ACT/360 days. Log-linear
    // discount from Jan 1 to Mar 20 at a one-year discount factor of 0.95.
    assert_eq!(
        rows[0].cashflow.get_date(),
        time::macros::date!(2025 - 03 - 20)
    );
    assert!((rows[0].cashflow.get_amount().amount() - 6_944.444_444_444_444).abs() < 1e-8);
    let pv = pricer.price_tranche(&tranche, &market, as_of).expect("PV");
    assert!((pv.amount() - 6_868.739_926_920_321_5).abs() < 1e-8);
}

#[test]
fn named_pool_removes_recognized_exits_and_reconciles_their_original_weights() {
    let pricer = CdsTranchePricer::new();
    let maturity = time::macros::date!(2026 - 01 - 01);
    let index = concentration_test_index(2, 0.90, 0.10);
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
    assert!((loss - 0.029_262_345_299_571_595).abs() < 1e-7, "{loss}");
    let invalid = crate::cds_tranche::TrancheCreditEvent {
        exited_issuers: vec!["NAME-1".into()],
        ..event
    };
    assert!(super::pool::PreparedPool::new(&pricer, &index, maturity, &[invalid], 0.1).is_err());
}

mod single_name_defaults {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::results::ValuationResult;
    use time::macros::date;

    const AS_OF: Date = date!(2025 - 01 - 01);

    fn hazard(id: &str, rate: f64, recovery: f64) -> Arc<HazardCurve> {
        Arc::new(
            HazardCurve::builder(id)
                .base_date(AS_OF)
                .day_count(DayCount::Act365F)
                .knots([(10.0, rate)])
                .recovery_rate(recovery)
                .build()
                .expect("hazard curve"),
        )
    }

    fn correlation(knots: [(f64, f64); 2]) -> Arc<BaseCorrelationCurve> {
        Arc::new(
            BaseCorrelationCurve::builder("CORR")
                .knots(knots)
                .build()
                .expect("correlation"),
        )
    }

    /// The index and its curves, with no discounting.
    fn market(index: CreditIndexData) -> MarketContext {
        let mut market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", AS_OF, 0.0, DayCount::Act365F).expect("discount"),
            )
            .and_then(|m| m.insert(Arc::clone(index.index_credit_curve())))
            .and_then(|m| m.insert(Arc::clone(index.base_correlation_curve())))
            .expect("market curves");
        for curve in index
            .issuer_credit_curves()
            .into_iter()
            .flat_map(|c| c.values())
        {
            market = market.insert(Arc::clone(curve)).expect("issuer curve");
        }
        market
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("credit index")
    }

    /// 125 equal names at 40% recovery on one curve, anonymous or named.
    fn equal_pool(rate: f64, named: bool) -> MarketContext {
        let curve = hazard("POOL", rate, 0.4);
        let mut index = CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.4)
            .index_credit_curve(Arc::clone(&curve))
            .base_correlation_curve(correlation([(3.0, 0.25), (7.0, 0.30)]));
        if named {
            index =
                index.issuer_curves((0..125).map(|i| (format!("NAME-{i:03}"), Arc::clone(&curve))));
        }
        market(index.build().expect("index"))
    }

    /// USD 10m of `[attach, detach]` to 1 January 2030, accruing from today.
    fn tranche(attach: f64, detach: f64, coupon_bp: f64, side: PayReceive) -> CdsTranche {
        let mut tranche = super_senior_tranche(attach, detach);
        tranche.start_date = Some(AS_OF);
        tranche.coupon_bp = coupon_bp;
        tranche.side = side;
        tranche
    }

    fn metrics(tranche: &CdsTranche, market: &MarketContext) -> ValuationResult {
        tranche
            .price_with_metrics(
                market,
                AS_OF,
                &[MetricId::JumpToDefault, MetricId::DefaultPayout],
                Default::default(),
            )
            .expect("default metrics")
    }

    fn assert_measure(result: &ValuationResult, key: &str, expected: f64, tolerance: f64) {
        let actual = result.get_measures()[key];
        assert!((actual - expected).abs() < tolerance, "{key}: {actual}");
    }

    // Independent one-factor Gaussian integration of the binomial pool loss:
    // 125 names with 25%/30% correlation at the 3%/7% strikes before, 124
    // names with 0.48% less subordination at the same correlations after.
    #[test]
    fn jump_is_the_payout_plus_the_change_in_value_of_what_remains() {
        for named in [false, true] {
            let market = equal_pool(0.02, named);
            for (attach, detach, payout, jump) in [
                // The first loss takes 0.48 of 3 points. Most of it was
                // already expected, so the mark falls by 985,423.
                (0.0, 3.0, 1_600_000.0, 614_576.681_145),
                // Subordination absorbs the loss, but 0.48 points less of it
                // is left.
                (3.0, 7.0, 0.0, 347_599.311_207),
            ] {
                let buyer = tranche(attach, detach, 0.0, PayReceive::Pay);
                let result = metrics(&buyer, &market);
                assert_measure(&result, "default_payout", payout, 1e-6);
                assert_measure(&result, "jump_to_default", jump, 0.01);
                if named {
                    assert_measure(&result, "jump_to_default::NAME-007", jump, 0.01);
                    assert_measure(&result, "default_payout::NAME-007", payout, 1e-6);
                }
                let seller = tranche(attach, detach, 0.0, PayReceive::Receive);
                let result = metrics(&seller, &market);
                assert_measure(&result, "default_payout", -payout, 1e-6);
                assert_measure(&result, "jump_to_default", -jump, 0.01);
            }
        }
    }

    #[test]
    fn each_issuer_has_its_own_jump_and_the_scalar_is_their_average() {
        // ALPHA can lose 3% of the pool, BETA 4% and CORE 43%, all at 50%
        // recovery. ALPHA or BETA alone stays below the 5% attachment, both
        // together cost 2 of the 10 points, and CORE alone exhausts the
        // tranche. One year at 10%, 20% and no hazard, 30% correlation: with
        // P(ALPHA and BETA) = 0.033055629541873 the base value is 66,111.26.
        let names = [
            ("ALPHA", 0.10, 0.06),
            ("BETA", 0.20, 0.08),
            ("CORE", 0.0, 0.86),
        ];
        let market = market(
            CreditIndexData::builder()
                .num_constituents(3)
                .recovery_rate(0.5)
                .index_credit_curve(hazard("POOL", 0.02, 0.5))
                .base_correlation_curve(correlation([(3.0, 0.30), (100.0, 0.30)]))
                .issuer_curves(names.map(|(id, rate, _)| (id.to_owned(), hazard(id, rate, 0.5))))
                .issuer_weights(names.map(|(id, _, weight)| (id.to_owned(), weight)))
                .issuer_recovery_rates(names.map(|(id, _, _)| (id.to_owned(), 0.5)))
                .build()
                .expect("index"),
        );
        let mut buyer = tranche(5.0, 15.0, 0.0, PayReceive::Pay);
        buyer.maturity = date!(2026 - 01 - 01);
        let result = metrics(&buyer, &market);
        // Once ALPHA is gone only BETA's own default probability matters.
        assert_measure(&result, "jump_to_default::ALPHA", 296_427.234_760, 0.01);
        assert_measure(&result, "jump_to_default::BETA", 124_213.904_844, 0.01);
        assert_measure(&result, "jump_to_default::CORE", 9_933_888.740_916, 0.01);
        assert_measure(&result, "jump_to_default", 3_451_509.960_174, 0.01);
        assert_measure(&result, "default_payout::ALPHA", 0.0, 1e-6);
        assert_measure(&result, "default_payout::BETA", 0.0, 1e-6);
        assert_measure(&result, "default_payout::CORE", 10_000_000.0, 1e-6);
        assert_measure(&result, "default_payout", 3_333_333.333_333_333, 1e-6);

        // ALPHA's default already recognized today: it leaves the pool, and
        // BETA's default now costs the full two points.
        buyer
            .credit_events
            .push(crate::cds_tranche::TrancheCreditEvent {
                date: AS_OF,
                exited_issuers: vec!["ALPHA".into()],
                loss: 0.03,
                recovered: 0.03,
            });
        let result = metrics(&buyer, &market);
        assert!(!result.get_measures().contains_key("jump_to_default::ALPHA"));
        assert_measure(&result, "default_payout::BETA", 2_000_000.0, 1e-6);
        // 2,000,000 less the 362,538.49 already expected from BETA.
        assert_measure(&result, "jump_to_default::BETA", 1_637_461.506_156, 0.01);
    }

    #[test]
    fn premium_stops_on_the_lost_and_the_recovered_principal() {
        // No hazard and no rates: the only value is the 100 bp premium. One
        // default at the close of 1 January 2025 leaves 1,825 ACT/360 days, so
        // each unit of principal taken away saves 5.0694...% of itself.
        let market = equal_pool(0.0, false);
        let saved = |principal: f64| principal * 0.050_694_444_444_444_44;
        for (attach, detach, payout, principal) in [
            // The loss retires 0.48 of 3 points.
            (0.0, 3.0, 1_600_000.0, 1_600_000.0),
            // The 0.32 points recovered retire the top of 70 points.
            (30.0, 100.0, 0.0, 45_714.285_714_285_71),
        ] {
            let buyer = tranche(attach, detach, 100.0, PayReceive::Pay);
            let result = metrics(&buyer, &market);
            assert_measure(&result, "default_payout", payout, 1e-6);
            assert_measure(&result, "jump_to_default", payout + saved(principal), 1e-6);
        }
    }

    #[test]
    fn nothing_jumps_without_a_live_tranche_and_the_last_name_ends_it() {
        let market = equal_pool(0.02, false);
        let mut wiped = tranche(0.0, 3.0, 100.0, PayReceive::Pay);
        wiped
            .credit_events
            .push(crate::cds_tranche::TrancheCreditEvent {
                date: AS_OF,
                exited_issuers: vec![],
                loss: 0.048,
                recovered: 0.032,
            });
        let result = metrics(&wiped, &market);
        assert_eq!(result.get_measures()["jump_to_default"], 0.0);
        assert_eq!(result.get_measures()["default_payout"], 0.0);

        // 124 of 125 names lost 0.372 of the pool in full recovery; the 100%
        // tranche has one name left. Its default pays 48,000 and, with no
        // hazard, ends 1,825 days of premium on its 80,000.
        let mut last = tranche(0.0, 100.0, 100.0, PayReceive::Pay);
        last.credit_events
            .push(crate::cds_tranche::TrancheCreditEvent {
                date: AS_OF,
                exited_issuers: vec![],
                loss: 0.0,
                recovered: 0.992,
            });
        let result = metrics(&last, &equal_pool(0.0, false));
        assert_measure(&result, "default_payout", 48_000.0, 1e-6);
        assert_measure(&result, "jump_to_default", 52_055.555_555_555_555, 1e-6);
    }
}
