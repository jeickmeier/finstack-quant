//! Base-correlation calibration must reprice the complete settlement-quoted trade.

use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    BaseCorrelationParams, CalibrationEnvelope, CalibrationPlan, CalibrationSchema,
    CalibrationStep, StepParams,
};
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, TrancheInterval};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_credit::cds_tranche::{CdsTranche, CdsTranchePricer};
use std::sync::Arc;
use time::Month;

use crate::cal_utils;

fn create_market(base_date: Date, correlations: [f64; 2]) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.96),
            (3.0, 0.88),
            (5.0, 0.82),
            (10.0, 0.68),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let hazard = Arc::new(
        HazardCurve::builder("CDX_HAZARD")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(5.0, 0.0012), (10.0, 0.0015)])
            .build()
            .expect("hazard curve"),
    );
    let correlation = Arc::new(
        BaseCorrelationCurve::builder("CDX_CORR")
            .knots([(3.0, correlations[0]), (7.0, correlations[1])])
            .build()
            .expect("base correlation"),
    );
    let index = CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .build()
        .expect("credit index");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard.as_ref().clone())
        .expect("insert market curve")
        .insert(correlation.as_ref().clone())
        .expect("insert market curve")
        .insert_credit_index("CDX", index)
        .expect("credit index dependencies")
}

fn bind_numeric_gaussian(
    market: MarketContext,
    series: u16,
    maturity: Date,
    origin: Date,
) -> MarketContext {
    let selected = market
        .get_credit_index("CDX")
        .expect("pool")
        .to_builder()
        .numeric_tranche(
            series,
            1,
            maturity,
            origin,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .expect("Gaussian law"),
        )
        .build()
        .expect("numeric base correlation binding");
    market
        .insert_credit_index("CDX", selected)
        .expect("selected curve")
}

fn build_tranche(
    quote: &CdsTrancheQuote,
    notional: f64,
    upfront: Option<(Date, Money)>,
) -> CdsTranche {
    let a = f64_to_decimal(quote.attachment).expect("attachment");
    let d = f64_to_decimal(quote.detachment).expect("detachment");
    let interval = TrancheInterval::from_decimal_fractions(a, d).expect("resolved strikes");
    let tranche_notional =
        Money::new(notional, quote.convention.currency).expect("tranche notional");
    // Construct through the public instrument API, independently of the
    // calibration quote builder, to check its economic contract end to end.
    let mut tranche = CdsTranche::builder()
        .id(quote.id.as_str().into())
        .index_name(quote.index.clone())
        .series(quote.series)
        .index_version(quote.index_version)
        .attach_pct(interval.attachment_pct())
        .detach_pct(interval.detachment_pct())
        .notional(tranche_notional)
        .maturity(quote.maturity)
        .coupon_bp(quote.coupon_bp)
        .schedule(quote.schedule.clone())
        .first_covered_day(quote.terms.first_covered_day)
        .settlement(quote.terms.settlement.clone())
        .discount_curve_id("USD-OIS".into())
        .credit_index_id(quote.index.clone().into())
        .side(PayReceive::Pay)
        .credit_events(quote.credit_events.clone())
        .copula(finstack_quant_valuations_credit::cds_tranche::TrancheCopula::gaussian())
        .attributes(Attributes::new())
        .build()
        .expect("tranche");
    tranche.upfront = upfront;
    tranche
}

fn quote(attachment: f64, detachment: f64, maturity: Date) -> CdsTrancheQuote {
    CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2025 - 03 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2025 - 03 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: time::macros::date!(2025 - 03 - 26),
        credit_events: Vec::new(),
        id: QuoteId::new(format!("TRANCHE-{attachment}-{detachment}")),
        index: "CDX".to_string(),
        series: 40,
        index_version: 1,
        attachment,
        detachment,
        maturity,
        upfront_fraction: 0.0,
        coupon_bp: 100.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
    }
}

fn envelope(
    base_date: Date,
    notional: f64,
    quotes: &[CdsTrancheQuote],
    market: &MarketContext,
) -> CalibrationEnvelope {
    let market_quotes: Vec<MarketQuote> = quotes
        .iter()
        .cloned()
        .map(MarketQuote::CdsTranche)
        .collect();
    let (prior_market, mut market_data) = cal_utils::split_market_context(market);
    cal_utils::extend_market_data(&mut market_data, &market_quotes);
    CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "base-correlation-regression".to_string(),
            description: None,
            quote_sets: [(
                "tranches".to_string(),
                cal_utils::quote_set_ids(&market_quotes),
            )]
            .into_iter()
            .collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "corr".to_string(),
                quote_set: "tranches".to_string(),
                params: StepParams::BaseCorrelation(BaseCorrelationParams {
                    copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
                    index_id: "CDX".to_string(),
                    series: 40,
                    index_version: 1,
                    curve_id: "CDX_CORR".into(),
                    maturity: quotes[0].maturity,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    currency: Currency::USD,
                    notional,
                }),
            }],
        },
        market_data,
        prior_market,
    }
}

#[test]
fn calibration_requires_its_own_target_and_preserves_unrelated_bindings() {
    let base = time::macros::date!(2025 - 03 - 21);
    let maturity = time::macros::date!(2030 - 06 - 20);
    let market = create_market(base, [0.1, 0.15]);
    let equity = quote(0.0, 0.03, maturity);
    let trade = build_tranche(&equity, 30_000., None);
    let pricer = CdsTranchePricer::gaussian();
    // A generic detachment curve cannot price this pool without a dated election.
    assert!(pricer.prepare(&trade, &market, base).is_err());
    let prepared = pricer
        .prepare_calibration(&trade, &market, base, &"CDX-FIT".into())
        .expect("prepare a new fit without a published curve");
    let prior = market
        .get_base_correlation("CDX_CORR")
        .expect("generic curve");
    let error = prepared
        .price(&prior)
        .expect_err("unrelated curve cannot be a trial");
    assert!(error.to_string().contains("CDX-FIT"), "{error}");

    // A curve explicitly selected for another series cannot be reused as
    // this fit's output ID even though the pool and maturity are identical.
    let market = bind_numeric_gaussian(market, 41, maturity, base);
    let request = envelope(base, cal_utils::STANDARD_NOTIONAL, &[equity], &market);
    let error = engine::calibrate(&request).expect_err("must preserve series 41");
    assert!(
        error
            .to_string()
            .contains("conflicts with an existing dated tranche source"),
        "{error}"
    );
    let source = market
        .get_tranche_index("CDX", 41, 1, maturity)
        .expect("preserved");
    assert!(source.correlation_bindings()[0].quote_ids.is_empty());
    assert!(market.get_tranche_index("CDX", 40, 1, maturity).is_err());
}

#[test]
fn original_five_year_skew_fails_the_daily_loss_constraint() {
    // The original quarterly settlement quotes imply 25% / 35% in their
    // original model. Keep both quotes and signed settlements here.
    // Independent 160- and 224-node conditional-binomial integration gives
    // positive terminal pool loss .00018024912347, but negative erosion for
    // the first 15 closes, starting at -1.61119826e-11 on March 22 and
    // reaching -4.62219540e-10 on March 31. No daily price exists.
    let base_date = time::macros::date!(2025 - 03 - 21);
    let maturity = time::macros::date!(2030 - 06 - 20);
    let market = create_market(base_date, [0.25, 0.35]);
    let market = bind_numeric_gaussian(market, 40, maturity, base_date);
    let equity = CdsTrancheQuote {
        upfront_fraction: 0.05858529485206536,
        ..quote(0.0, 0.03, maturity)
    };
    let trade = build_tranche(
        &equity,
        30_000.,
        Some((
            time::macros::date!(2025 - 03 - 26),
            Money::new(1757.5588455619607, Currency::USD).expect("settlement"),
        )),
    );
    // The daily opening accrual and civil protection move the original
    // equity trade off par. The two quadratures agree within USD 2e-10.
    let value = CdsTranchePricer::gaussian()
        .price_tranche(&trade, &market, base_date)
        .expect("equity projection");
    assert!((value.amount() - (-0.9938866786303606)).abs() < 0.0003);

    let mezzanine = CdsTrancheQuote {
        upfront_fraction: -0.04373272476758369,
        ..quote(0.03, 0.07, maturity)
    };
    let tranche = build_tranche(
        &mezzanine,
        40_000.,
        Some((
            time::macros::date!(2025 - 03 - 26),
            Money::new(-1749.3089907033477, Currency::USD).expect("settlement"),
        )),
    );
    let error = CdsTranchePricer::gaussian()
        .price_tranche(&tranche, &market, base_date)
        .expect_err("the daily grid exposes negative loss before the first coupon");
    assert!(error.to_string().contains("negative erosion"), "{error}");
}

#[test]
fn base_correlation_step_builds_curve_and_reprices_settlement_quoted_trades() {
    // March 21 is just after the semiannual roll. The standard 5Y quote
    // matures June 20, 2030, 91 days beyond the old anniversary-based check.
    let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
    let maturity = Date::from_calendar_date(2030, Month::June, 20).expect("maturity");
    let notional = cal_utils::STANDARD_NOTIONAL;
    // Offline 125-name Gaussian conditional binomial worksheet. Integrate
    // capped losses over [-10,10] (160 and 224 point Gauss-Legendre),
    // 40% recovery, NYSE Following, daily opening ACT/360 through maturity,
    // 100bp, civil-close protection and Hagan-West discounting. A 25% / 30%
    // skew gives strictly positive daily losses (minimum pool erosion
    // 1.2840687e-11). Convert PV to Mar 26 cash at DF .9994470735212474.
    let quotes = [
        CdsTrancheQuote {
            upfront_fraction: 0.05855214696776806,
            ..quote(0.0, 0.03, maturity)
        },
        CdsTrancheQuote {
            upfront_fraction: -0.041983185483376255,
            ..quote(0.03, 0.07, maturity)
        },
    ];
    let source_market = bind_numeric_gaussian(
        create_market(base_date, [0.10, 0.15]),
        40,
        maturity,
        base_date,
    );
    let result = engine::calibrate(&envelope(base_date, notional, &quotes, &source_market))
        .expect("calibrate standard 5Y tranches");
    assert!(result.result.report.success);
    let step = result.result.step_reports.get("corr").expect("step report");
    assert!(step.success);
    assert!(step.max_residual < 1e-8, "residual: {}", step.max_residual);

    let market = MarketContext::try_from(result.result.final_market).expect("restore context");
    let curve = market
        .get_base_correlation("CDX_CORR")
        .expect("calibrated curve");
    assert!(curve.get_shape_report().is_monotonic);
    assert_eq!(curve.detachment_points(), &[3.0, 7.0]);
    for (actual, expected) in curve.correlations().iter().zip([0.25, 0.30]) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "rho={actual}, expected={expected}"
        );
    }
    let index = market
        .get_tranche_index("CDX", 40, 1, maturity)
        .expect("fitted source");
    assert_eq!(index.correlation_bindings().len(), 1);
    let binding = &index.correlation_bindings()[0];
    assert_eq!(binding.market_origin, base_date);
    assert_eq!(
        binding.quote_ids,
        [quotes[0].id.as_str(), quotes[1].id.as_str()]
    );
    assert!(
        source_market
            .get_credit_index("CDX")
            .expect("original index")
            .correlation_bindings()[0]
            .quote_ids
            .is_empty()
    );
    assert_eq!(index.base_correlation_curve().id().as_str(), "CDX_CORR");
    assert_eq!(
        index.base_correlation_curve().correlations(),
        curve.correlations()
    );
    assert_eq!(
        index.base_correlation_curve().detachment_points(),
        curve.detachment_points()
    );

    // Raw USD tolerances correspond to 1e-8 of the two tranche notionals.
    for (quote, amount, cash, limit) in [
        (&quotes[0], 30_000., 1756.5644090330418, 0.0003),
        (&quotes[1], 40_000., -1679.3274193350503, 0.0004),
    ] {
        let tranche = build_tranche(
            quote,
            amount,
            Some((
                time::macros::date!(2025 - 03 - 26),
                Money::new(cash, Currency::USD).expect("settlement"),
            )),
        );
        let pricer = CdsTranchePricer::gaussian();
        let npv = pricer
            .price_tranche(&tranche, &market, base_date)
            .expect("reprice complete quoted trade");
        let prepared = pricer
            .prepare(&tranche, &market, base_date)
            .expect("prepared fit");
        assert!(
            prepared
                .price(&curve)
                .expect("fitted source")
                .amount()
                .abs()
                < limit
        );
        let numeric = source_market
            .get_base_correlation("CDX_CORR")
            .expect("numeric source");
        assert!(
            prepared
                .price(&numeric)
                .expect_err("same ID, no fit")
                .to_string()
                .contains("fit identity")
        );
        assert_eq!(npv.currency(), Currency::USD);
        let npv = npv.amount();
        assert!(
            npv.abs() < limit,
            "complete quoted trade did not reprice: NPV={npv}"
        );
    }
    check_fitted_pool_ownership(&market, maturity);
}

fn check_fitted_pool_ownership(market: &MarketContext, maturity: Date) {
    use finstack_quant_core::market_data::context::{CreditCompositionState, MarketContextState};

    // Use the actual solved curve. Clearing its election does not erase
    // the original 125-name pool, even after a full wire round trip.
    let mut state = MarketContextState::try_from(market).expect("fitted state");
    let source = state.credit_indices[0].clone();
    let mut selection = source.clone();
    state.credit_indices[0].correlation_bindings.clear();
    let unbound = MarketContext::try_from(state).expect("remove election");
    let mut restored: MarketContext =
        serde_json::from_slice(&serde_json::to_vec(&unbound).expect("serialize unbound market"))
            .expect("restore unbound market");
    assert!(restored.get_tranche_index("CDX", 40, 1, maturity).is_err());
    selection.composition = CreditCompositionState::Homogeneous {
        num_constituents: 100,
        recovery_rate: 0.4,
    };
    let rejected = restored
        .insert_credit_index_state(&selection)
        .expect_err("changed original pool");
    assert!(
        rejected
            .to_string()
            .contains("does not match the original tranche fit")
    );
    assert_eq!(
        restored
            .get_credit_index("CDX")
            .expect("unchanged index")
            .num_constituents(),
        125
    );
    assert!(restored.get_tranche_index("CDX", 40, 1, maturity).is_err());

    let mut tampered = MarketContextState::try_from(market).expect("fitted state");
    tampered.credit_indices[0] = selection;
    assert!(MarketContext::try_from(tampered).is_err());
    restored
        .insert_credit_index_state(&source)
        .expect("restore original pool");
    assert!(restored.get_tranche_index("CDX", 40, 1, maturity).is_ok());
}

#[test]
fn restored_market_selects_exact_three_and_five_year_tranche_correlations() {
    let base = time::macros::date!(2025 - 03 - 21);
    let notional = cal_utils::STANDARD_NOTIONAL;
    // Same worksheet at 15% (13 periods) and 45% (21 periods).
    let short_market = create_market(base, [0.1, 0.2]);
    let short = CdsTrancheQuote {
        upfront_fraction: 0.042284152428041795,
        ..quote(0., 0.03, time::macros::date!(2028 - 06 - 20))
    };
    let long = CdsTrancheQuote {
        id: QuoteId::new("EQUITY-5Y"),
        upfront_fraction: 0.036474628753654474,
        ..quote(0., 0.03, time::macros::date!(2030 - 06 - 20))
    };
    let mut request = envelope(base, notional, std::slice::from_ref(&short), &short_market);
    let mut second = request.plan.steps[0].clone();
    second.id = "fit-5y".into();
    second.quote_set = "5y".into();
    let StepParams::BaseCorrelation(params) = &mut second.params else {
        unreachable!()
    };
    params.maturity = long.maturity;
    params.curve_id = "CDX-40-V1-5Y".into();
    request
        .plan
        .quote_sets
        .insert("5y".into(), vec![long.id.clone()]);
    request.market_data.push(
        finstack_quant_calibration::api::market_datum::MarketDatum::CdsTrancheQuote(long.clone()),
    );
    request.plan.steps.push(second);
    let result = engine::calibrate(&request).expect("two dated fits");
    assert!(result.result.report.success);
    assert!(result.result.step_reports["corr"].success);
    assert!(result.result.step_reports["fit-5y"].success);
    let bytes = serde_json::to_vec(&result.result.final_market).expect("serialize");
    let state: finstack_quant_core::market_data::context::MarketContextState =
        serde_json::from_slice(&bytes).expect("restore");
    for key in ["market_origin", "quote_ids"] {
        let mut incomplete: serde_json::Value = serde_json::from_slice(&bytes).expect("wire");
        incomplete["credit_indices"][0]["correlation_bindings"][0]
            .as_object_mut()
            .expect("source")
            .remove(key)
            .expect("required provenance");
        assert!(serde_json::from_value::<finstack_quant_core::market_data::context::MarketContextState>(incomplete).is_err());
    }
    let market = MarketContext::try_from(state).expect("qualified market");
    for (quote, rho, cash) in [
        (&short, 0.15, 1268.5245728412538),
        (&long, 0.45, 1094.2388626096342),
    ] {
        let source = market
            .get_tranche_index("CDX", 40, 1, quote.maturity)
            .expect("dated source");
        let binding = source
            .correlation_bindings()
            .iter()
            .find(|binding| binding.maturity == quote.maturity)
            .expect("restored source identity");
        assert_eq!(binding.market_origin, base);
        assert_eq!(binding.quote_ids, [quote.id.as_str()]);
        assert_eq!(&binding.curve_id, source.base_correlation_curve().id());
        assert_eq!(source.num_constituents(), 125);
        assert_eq!(source.recovery_rate(), Some(0.4));
        assert!(source.members().is_none());
        assert!(Arc::ptr_eq(
            source.index_credit_curve(),
            &market.get_hazard("CDX_HAZARD").expect("rebound hazard")
        ));
        assert!((source.base_correlation_curve().correlations()[0] - rho).abs() < 1e-4);
        let tranche = build_tranche(
            quote,
            30_000.,
            Some((
                time::macros::date!(2025 - 03 - 26),
                Money::new(cash, Currency::USD).expect("settlement"),
            )),
        );
        let pv = CdsTranchePricer::gaussian()
            .price_tranche(&tranche, &market, base)
            .expect("ordinary pricing");
        assert_eq!(pv.currency(), Currency::USD);
        assert!(pv.amount().abs() < 0.003);
        let other_model = CdsTranchePricer::with_copula(
            finstack_quant_models::correlation::CopulaSpec::student_t(5.0)
                .expect("Student-t copula"),
        )
        .expect("alternate pricer");
        assert!(other_model.price_tranche(&tranche, &market, base).is_err());
        assert!(
            market
                .get_tranche_index("CDX", 40, 2, quote.maturity)
                .is_err()
        );
    }
    assert!(
        market
            .get_tranche_index("CDX", 40, 1, time::macros::date!(2029 - 06 - 20))
            .is_err()
    );
}

#[test]
fn base_correlation_rejects_thin_tranche_mispricing_above_ten_basis_points() {
    let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
    let maturity = Date::from_calendar_date(2030, Month::June, 20).expect("maturity");
    let notional = cal_utils::STANDARD_NOTIONAL;
    // Equity-tranche upfront is maximal at zero correlation. Add 170 bp of
    // tranche-notional upfront beyond that bound: portfolio scaling reduced
    // this to 5.1 bp, incorrectly accepting it under the 10 bp fit tolerance.
    let market = create_market(base_date, [0.0, 0.0]);
    // Zero-correlation cash fraction 0.0694706164611864 plus 170bp.
    let unreachable = CdsTrancheQuote {
        upfront_fraction: 0.0864706164611864,
        ..quote(0., 0.03, maturity)
    };
    let err = engine::calibrate(&envelope(base_date, notional, &[unreachable], &market))
        .expect_err("170 bp error on a 3% tranche must fail calibration");
    assert!(err.to_string().contains("exceeds tolerance"), "{err}");
}

#[test]
fn credit_performance_calibrated_off_grid_accuracy() {
    use finstack_quant_core::contract::LoadLimits;
    let mut input = CalibrationEnvelope::from_slice_strict(
        include_bytes!("../../examples/market_bootstrap/05_cdx_base_correlation.json"),
        &LoadLimits::default(),
    )
    .expect("example envelope")
    .0;
    // A current, typed credit fixture supplies the benchmark's dependency
    // curves. This isolated step takes its quotes from the dealer envelope.
    #[derive(serde::Deserialize)]
    struct Dependencies {
        market: MarketContext,
    }
    let Dependencies { market: frozen } = serde_json::from_str(include_str!(
        "../../../valuations/credit/tests/fixtures/valuation_b4_calibration.json"
    ))
    .expect("credit benchmark market");
    let (prior, _) = cal_utils::split_market_context(&frozen);
    input.prior_market = prior;
    input
        .plan
        .steps
        .retain(|step| matches!(step.params, StepParams::BaseCorrelation(_)));
    let quote_set = input.plan.steps[0].quote_set.clone();
    input.plan.quote_sets.retain(|name, _| name == &quote_set);
    let output = engine::calibrate(&input).expect("calibration");
    assert!(output.result.report.success);
    let market = MarketContext::try_from(output.result.final_market).expect("market");
    let actual = market
        .get_base_correlation("CDX-NA-IG-46_CORR")
        .expect("correlation");
    // Independent ACT/360 Gaussian conditional-binomial worksheet with
    // 125 names, 40% recovery, zero-lag civil protection and daily opening
    // accrual through maturity. Solve the five quoted upfronts in order
    // by Brent, then linearly interpolate the equity correlations at each strike.
    // 160 and 224 Legendre nodes agree to USD 0.00000013 on the three PVs.
    let controls = [
        0.20065049038546393,
        0.21107874370086638,
        0.21955507148503486,
        0.2314847350596449,
        0.24454113831555985,
    ];
    assert_eq!(actual.correlations().len(), 5);
    for (rho, expected) in actual.correlations().iter().zip(controls) {
        assert!((rho - expected).abs() < 1e-7, "{rho} vs {expected}");
    }
    let as_of = time::macros::date!(2026 - 05 - 08);
    let maturity = time::macros::date!(2031 - 06 - 20);
    for (attachment, detachment, amount, expected) in [
        (0.01, 0.05, 400_000., 189815.92576635096),
        (0.06, 0.061, 10_000., 2116.2613694685133),
        (0.12, 0.25, 1_300_000., -23884.798554264802),
    ] {
        let q = CdsTrancheQuote {
            index: "CDX-NA-IG-46".to_string(),
            series: 46,
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2026 - 03 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2026 - 03 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            ..quote(attachment, detachment, maturity)
        };
        let tranche = build_tranche(&q, amount, None);
        let pv = CdsTranchePricer::gaussian()
            .price_tranche(&tranche, &market, as_of)
            .expect("off-grid price");
        assert_eq!(pv.currency(), Currency::USD);
        // S0 error budget, USD 10m pool x 4e-10 cap allowance x 44.3.
        assert!(
            (pv.amount() - expected).abs() <= 0.1772,
            "{attachment}-{detachment}: {pv:?} vs {expected}"
        );
    }
}

#[test]
fn tranche_quote_domains_include_whole_pool_and_one_percent_strikes() {
    let maturity = time::macros::date!(2030 - 06 - 20);
    for d in [0.005, 0.01, 1.0] {
        quote(0.0, d, maturity)
            .validate()
            .expect("valid contractual layer");
    }
    let schema = serde_json::to_value(schemars::schema_for!(CdsTrancheQuote)).expect("schema");
    let fields = &schema["properties"];
    for field in ["attachment", "detachment", "upfront_fraction"] {
        let minimum = if field == "upfront_fraction" {
            -1.0
        } else {
            0.0
        };
        assert_eq!(fields[field]["minimum"], minimum);
        assert_eq!(fields[field]["maximum"], 1.0);
    }
}

#[test]
fn base_correlation_rejects_unanchored_mezzanine_and_whole_portfolio() {
    let base = time::macros::date!(2025 - 03 - 21);
    let maturity = time::macros::date!(2030 - 06 - 20);
    let market = create_market(base, [0.2, 0.3]);
    for (attachment, detachment) in [(0.03, 0.07), (0.0, 1.0)] {
        let q = quote(attachment, detachment, maturity);
        let request = envelope(base, cal_utils::STANDARD_NOTIONAL, &[q], &market);
        let error = engine::calibrate(&request)
            .expect_err("one quote cannot identify both endpoints or the entire pool");
        assert!(error.to_string().contains("does not identify"), "{error}");
    }
}

#[test]
fn base_correlation_rejects_two_quotes_for_the_same_effective_knot() {
    let base = time::macros::date!(2025 - 03 - 21);
    let maturity = time::macros::date!(2030 - 06 - 20);
    let market = create_market(base, [0.2, 0.3]);
    let quotes = [
        quote(0.0, 0.03, maturity),
        quote(0.0, 0.03_f64.next_up(), maturity),
    ];
    let error = engine::calibrate(&envelope(
        base,
        cal_utils::STANDARD_NOTIONAL,
        &quotes,
        &market,
    ))
    .expect_err("two indistinguishable detachments cannot identify two correlations");
    assert!(error.to_string().contains("does not identify"), "{error}");
}
