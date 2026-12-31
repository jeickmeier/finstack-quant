//! Credit-spread P&L attribution for convertible bonds.
//!
//! A `ConvertibleBond` carries credit risk through its issuer `HazardCurve`
//! (`credit_curve_id`), with fractional recovery of outstanding principal.
//! These tests pin that a
//! credit-spread move is attributed to `credit_curves_pnl` rather than leaking
//! into the residual.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use std::sync::Arc;
use time::Month;

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, TaylorAttributionConfig, attribute_pnl,
    attribute_pnl_metrics_based,
};
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations::instruments::fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use finstack_quant_valuations::metrics::MetricId;

pub(super) fn t0() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}
fn t1() -> Date {
    Date::from_calendar_date(2025, Month::January, 2).unwrap()
}

// Independent NumPy CRR controls use 1,826 daily steps at T0 and 1,825
// at T1, B2 exercise-boundary quadrature, weekend-following ACT/365F
// coupons, and the supplied ACT/360 CDS hazard pillars. Tangents use a
// one bp central difference on the interpolated 150/300 bp curves.
// A cent covers the difference from full CDS rebootstrap.
/// OTM (bond-like) convertible referencing an issuer hazard curve — the
/// configuration that exercises the credit factor.
pub(super) fn convertible_with_credit() -> Arc<dyn Instrument> {
    let conversion = ConversionSpec {
        ratio: Some(10.0),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };
    let fixed_coupon = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: rust_decimal::Decimal::from_f64_retain(0.05).unwrap(),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::None,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };
    Arc::new(ConvertibleBond {
        id: "CONV-CREDIT-ATTR".to_string().into(),
        notional: Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        issue_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: Some("USD-CREDIT".into()),
        settlement_days: None,
        recovery_rate: Some(0.0),
        conversion,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec:
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                fixed_coupon,
            ),
        instrument_pricing_overrides:
            finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    })
}

/// Market with a risk-free `USD-OIS` curve and a zero-recovery issuer curve
/// calibrated to flat CDS quotes at `credit_spread_bp`. Only the quotes vary;
/// `USD-OIS`, spot and vol are held fixed so the P&L is purely a credit move.
pub(super) fn market(credit_spread_bp: f64) -> MarketContext {
    market_with_rate(credit_spread_bp, 0.03)
}

/// [`market`] with the flat risk-free rate `rf` (decimal) as well.
fn market_with_rate(credit_spread_bp: f64, rf: f64) -> MarketContext {
    let base = t0();

    // LogLinear so the flat zero rate extrapolates cleanly past the last knot
    // to the 30Y tenors the key-rate attribution samples (Linear DF
    // extrapolation would go negative → NaN zero rate).
    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(rf, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0,
                finstack_quant_core::cashflow::flat_discount_factor(rf, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let credit_curve = super::attribution_support::calibrated_hazard_curve(
        &ois,
        base,
        "USD-CREDIT",
        "CONVERTIBLE-ISSUER",
        0.0,
        finstack_quant_valuations::market::conventions::ids::CdsConventionKey {
            currency: Currency::USD,
            doc_clause: finstack_quant_valuations::market::conventions::ids::CdsDocClause::IsdaNa,
        },
        &[1, 3, 5, 7, 10].map(|years| (years, credit_spread_bp)),
    )
    .unwrap();
    MarketContext::new()
        .insert(ois)
        .expect("insert market curve")
        .insert(credit_curve)
        .expect("insert market curve")
        // Spot well below the $100 conversion price → bond-like, so the credit
        // factor is material rather than swamped by equity optionality.
        .insert_price("AAPL", MarketScalar::unitless(50.0).expect("valid scalar"))
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

/// Taylor attribution must explain a convertible-bond credit-spread move.
///
/// The credit factor measures the move on the issuer hazard curve, so the
/// entire credit-spread P&L is explained rather than left in the residual.
#[test]
fn taylor_explains_convertible_credit_spread_move() {
    let conv = convertible_with_credit();
    let market_t0 = market(150.0);
    let market_t1 = market(300.0); // +150bp credit widening
    let config = TaylorAttributionConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &conv,
                &market_t0,
                &market_t1,
                t0(),
                t1(),
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution should succeed");
    super::audit_steps::assert_sensitivity_structure(&attribution);

    assert!(attribution.rates_curves_pnl.amount().abs() < 1e-6);
    assert!((attribution.total_pnl.amount() + 60.39317670223).abs() < 1e-8);
    assert!(
        (attribution.credit_curves_pnl.amount() + 63.44847324050).abs() < 0.01,
        "{}",
        attribution.credit_curves_pnl
    );
    // Carry holds the opening hazard curve fixed; credit uses the T+1 tangent.
    assert!((attribution.carry.amount() - 0.10128426974).abs() < 1e-6);
    assert!((attribution.residual.amount() - 2.95401226853).abs() < 0.01);
}

#[test]
fn taylor_serial_execution_policy_matches_parallel_for_convertible_credit() {
    let conv = convertible_with_credit();
    let market_t0 = market(150.0);
    let market_t1 = market(300.0);
    let config = TaylorAttributionConfig::default();

    let parallel = attribute_pnl(
        &AttributionMethod::Taylor(config.clone()),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &conv,
                &market_t0,
                &market_t1,
                t0(),
                t1(),
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("parallel Taylor attribution should succeed");
    let serial = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &conv,
                &market_t0,
                &market_t1,
                t0(),
                t1(),
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("serial Taylor attribution should succeed");

    for attribution in [&parallel, &serial] {
        assert!((attribution.total_pnl.amount() + 60.39317670223).abs() < 1e-8);
        assert!((attribution.credit_curves_pnl.amount() + 63.44847324050).abs() < 0.01);
    }
    assert_eq!(parallel.total_pnl, serial.total_pnl);
    assert_eq!(parallel.rates_curves_pnl, serial.rates_curves_pnl);
    assert_eq!(parallel.credit_curves_pnl, serial.credit_curves_pnl);
    assert_eq!(parallel.vol_pnl, serial.vol_pnl);
    assert_eq!(parallel.fx_pnl, serial.fx_pnl);
    assert_eq!(parallel.residual, serial.residual);
    assert_eq!(parallel.meta.num_repricings, serial.meta.num_repricings);
}

/// Metrics-based attribution must likewise explain the convertible credit move
/// (it shares the same par-spread-only measurement path as Taylor).
#[test]
fn metrics_based_explains_convertible_credit_spread_move() {
    let conv = convertible_with_credit();
    let market_t0 = market(150.0);
    let market_t1 = market(300.0);

    // `required_metrics()` is the engine's cross-instrument menu, not a
    // request, so narrow it to what a convertible actually supports, exactly
    // as the execution path does.
    let metrics = finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .applicable_subset(
            &AttributionMethod::MetricsBased.required_metrics(),
            conv.key(),
        );
    let opts = finstack_quant_valuations::instruments::PricingOptions::default()
        .with_recalibration_provider(Arc::new(
            finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default(),
        ));
    let val_t0 = conv
        .price_with_metrics(&market_t0, t0(), &metrics, opts.clone())
        .unwrap();
    let val_t1 = conv
        .price_with_metrics(&market_t1, t1(), &metrics, opts)
        .unwrap();

    let attribution =
        attribute_pnl_metrics_based(&conv, &market_t0, &market_t1, &val_t0, &val_t1, t0(), t1())
            .unwrap();

    assert!(attribution.rates_curves_pnl.amount().abs() < 1e-6);
    assert!((attribution.total_pnl.amount() + 60.39317670223).abs() < 1e-8);
    assert!(
        (attribution.credit_curves_pnl.amount() + 63.47630955138).abs() < 0.01,
        "{}",
        attribution.credit_curves_pnl
    );
    // Same independent cash ladder, using opening CS01. Flat
    // spread interpolation and the full CDS fit differ by under a cent.
    assert!((attribution.carry.amount() - 0.10128426974).abs() < 1e-6);
    assert!((attribution.residual.amount() - 2.98184857942).abs() < 0.01);
    // Sanity: the convertible registers a non-zero Cs01 for this curve.
    let cs01 = *val_t0.get_measures().get(MetricId::Cs01.as_str()).unwrap();
    assert!(
        (cs01 + 0.42317539701).abs() < 0.00005,
        "convertible Cs01 should be non-trivial, got {cs01}"
    );
}

#[test]
fn repricing_methods_classify_issuer_hazard_curve_as_credit() {
    let instrument = convertible_with_credit();
    let opening = market(150.0);
    let closing = market(300.0);
    assert!((instrument.value(&opening, t0()).unwrap().amount() - 1_045.73752241502).abs() < 1e-8);
    assert!((instrument.value(&closing, t0()).unwrap().amount() - 985.21814451716).abs() < 1e-8);
    let config = finstack_quant_core::config::FinstackConfig::default();
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
    ] {
        for full_cross_attribution in [false, true] {
            let result = attribute_pnl(
                &method,
                &AttributionRequest {
                    full_cross_attribution,
                    ..AttributionRequest::new(&instrument, &opening, &closing, t0(), t0(), &config)
                },
            )
            .unwrap();
            assert!(
                (result.credit_curves_pnl.amount() + 60.51937789785).abs() < 1e-8,
                "{method:?}: {result:?}"
            );
            assert!(result.rates_curves_pnl.amount().abs() < 1e-8);
            assert!(result.residual.amount().abs() < 1e-8);
        }
    }
}

fn conversion_change_spec(
    method: AttributionMethod,
) -> finstack_quant_attribution::AttributionSpec {
    let opening = convertible_with_credit();
    let mut closing = opening
        .as_any()
        .downcast_ref::<ConvertibleBond>()
        .unwrap()
        .clone();
    let opening_conversion = closing.conversion.clone();
    closing.conversion.ratio = Some(30.0);
    let state =
        finstack_quant_core::market_data::context::MarketContextState::try_from(&market(150.0))
            .expect("coherent market snapshot");
    finstack_quant_attribution::AttributionSpec {
        instrument:
            finstack_quant_valuations::instruments::json_loader::InstrumentJson::ConvertibleBond(
                closing,
            ),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: state.clone(),
            market_t1: state,
            options: finstack_quant_attribution::AttributionOptions {
                model_params_t0: Some(
                    finstack_quant_attribution::ModelParamsSnapshot::Convertible {
                        conversion_spec: opening_conversion,
                    },
                ),
                ..finstack_quant_attribution::AttributionOptions::new(t0(), t0(), method)
            },
        },
    }
}

#[test]
fn metrics_spec_restores_opening_conversion_and_rounding() {
    let mut spec = conversion_change_spec(AttributionMethod::MetricsBased);
    spec.inputs.options.rounding_scale = Some(4);
    spec.inputs.options.metrics = Some(vec!["delta".to_string()]);
    let result = spec.execute().unwrap().attribution;
    let opening = convertible_with_credit()
        .value(&market(150.0), t0())
        .unwrap();
    let closing = spec
        .instrument
        .into_boxed()
        .unwrap()
        .value(&market(150.0), t0())
        .unwrap();
    // The conversion ratio changes from 10 to 30 shares, all else unchanged.
    assert!((opening.amount() - 1_045.73752241502).abs() < 1e-8);
    assert!(
        (closing.amount() - 1_634.64405545526).abs() < 1e-8,
        "{closing:?}"
    );
    assert!((result.total_pnl.amount() - 588.90653304024).abs() < 1e-8);
    assert!((result.model_params_pnl.amount() - 588.90653304024).abs() < 1e-8);
    assert!(result.residual.amount().abs() < 1e-8);
    assert_eq!(result.meta.rounding.get_output_scale(Currency::USD), 4);
}

#[test]
fn taylor_market_gamma_uses_opening_conversion_state() {
    let method = AttributionMethod::Taylor(TaylorAttributionConfig {
        include_gamma: true,
        ..Default::default()
    });
    let mut changed = conversion_change_spec(method);
    // A rates move with unchanged CDS quotes: rebuild the issuer curve against
    // the new discount curve so both dependency markets remain replayable.
    changed.inputs.market_t1 =
        finstack_quant_core::market_data::context::MarketContextState::try_from(&market_with_rate(
            150.0, 0.035,
        ))
        .expect("coherent market snapshot");
    let mut fixed = changed.clone();
    fixed.instrument =
        finstack_quant_valuations::instruments::json_loader::InstrumentJson::ConvertibleBond(
            convertible_with_credit()
                .as_any()
                .downcast_ref::<ConvertibleBond>()
                .unwrap()
                .clone(),
        );
    fixed.inputs.options.model_params_t0 = None;
    let changed_result = changed.execute().unwrap().attribution;
    let fixed_result = fixed.execute().unwrap().attribution;
    // Independent daily CRR prices use the five CDS pillars refitted at
    // 3.5% USD as inputs. With opening hazards frozen, a parallel
    // one bp central bump gives -20.948152 USD of linear P&L and
    // +0.327559 USD of convexity. One cent allows for key-rate bump
    // discretization.
    for (result, total) in [
        (&fixed_result, -20.58286836804),
        (&changed_result, 581.50367305558),
    ] {
        assert!(!result.result_invalid, "{:?}", result.meta.notes);
        assert!(
            (result.total_pnl.amount() - total).abs() < 1e-6,
            "{:?}",
            result.total_pnl
        );
        assert!(result.credit_curves_pnl.amount().abs() < 1e-8);
        assert!(
            (result.rates_curves_pnl.amount() + 20.62059228294).abs() < 0.01,
            "{:?}",
            result.rates_curves_pnl
        );
    }
    assert!(
        (changed_result.credit_curves_pnl.amount() - fixed_result.credit_curves_pnl.amount()).abs()
            < 1e-8
    );
    assert!(
        (changed_result.rates_curves_pnl.amount() - fixed_result.rates_curves_pnl.amount()).abs()
            < 1e-8
    );
}

#[test]
fn requested_reporting_currency_requires_fx() {
    let mut spec = conversion_change_spec(AttributionMethod::Parallel);
    spec.inputs.options.target_currency = Some(Currency::EUR);
    let error = spec.execute().unwrap_err();
    assert!(error.to_string().contains("fx"), "{error}");
}
