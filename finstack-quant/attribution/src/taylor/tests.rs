use super::engine::*;
use super::factors::*;
use crate::AttributionMethod;
use crate::AttributionRequest;
use crate::ExecutionPolicy;
use crate::model_params::ModelParamsSnapshot;
use crate::pnl_support::*;
use crate::test_utils::{TestInstrument, calibrated_hazard_curve};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS;
use std::sync::Arc;
use time::macros::date;

#[test]
fn test_taylor_config_validation() {
    let mut config = TaylorAttributionConfig::default();
    assert!(!config.include_gamma);
    assert_eq!(config.rate_bump_bp, 1.0);
    assert_eq!(config.credit_spread_bump_bp, 1.0);
    assert_eq!(config.vol_bump, None);
    assert!(config.validate().is_ok());

    config.vol_bump = Some(0.20);
    assert!(config.validate().is_ok());

    config.vol_bump = Some(0.0);
    assert!(config.validate().is_err());

    config.vol_bump = Some(-0.01);
    assert!(config.validate().is_err());
}

#[test]
fn taylor_config_rejects_every_non_finite_bump() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for config in [
            TaylorAttributionConfig {
                rate_bump_bp: invalid,
                ..Default::default()
            },
            TaylorAttributionConfig {
                credit_spread_bump_bp: invalid,
                ..Default::default()
            },
            TaylorAttributionConfig {
                vol_bump: Some(invalid),
                ..Default::default()
            },
        ] {
            assert!(config.validate().is_err());
        }
    }
}

#[test]
fn taylor_config_rejects_retired_credit_bump_key() {
    // schema-rejection-test
    let err = serde_json::from_str::<TaylorAttributionConfig>(r#"{"credit_bump_bp": 1.0}"#)
        .expect_err("retired credit bump key must be rejected");
    assert!(err.to_string().contains("unknown field"), "{err}");
    let parsed: TaylorAttributionConfig =
        serde_json::from_str(r#"{"credit_spread_bump_bp": 2.0}"#).expect("canonical key");
    assert_eq!(parsed.credit_spread_bump_bp, 2.0);
}

#[test]
fn test_taylor_config_serde_roundtrip() {
    let config = TaylorAttributionConfig {
        include_gamma: true,
        rate_bump_bp: 0.5,
        credit_spread_bump_bp: 2.0,
        vol_bump: Some(0.005),
    };

    let json = serde_json::to_string(&config).expect("serialize should succeed");
    let parsed: TaylorAttributionConfig =
        serde_json::from_str(&json).expect("deserialize should succeed");

    assert_eq!(parsed, config);
    assert!(
        serde_json::from_str::<TaylorAttributionConfig>(
            r#"{"include_gamma":false,"unexpected":true}"#
        )
        .is_err()
    );

    let schema = serde_json::to_value(schemars::schema_for!(TaylorAttributionConfig))
        .expect("Taylor attribution config schema");
    assert_eq!(schema["additionalProperties"], false);
}

#[test]
fn test_taylor_attribution_empty_market() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-001",
        Money::from((1000_i64, Currency::USD)),
    ));

    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();
    let config = TaylorAttributionConfig::default();

    let finstack_config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest {
        execution_policy: ExecutionPolicy::Parallel,
        ..AttributionRequest::new(
            &instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &finstack_config,
        )
    };
    let result = attribute_pnl_taylor(&request, &config).expect("simple attribution");
    assert!(result.total_pnl.amount().abs() < 1e-10);
}

#[test]
fn test_taylor_compat_produces_pnl_attribution() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-001",
        Money::from((1000_i64, Currency::USD)),
    ));

    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();
    let config = TaylorAttributionConfig::default();

    let attribution = crate::attribute_pnl(
        &AttributionMethod::Taylor(config),
        &crate::AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..crate::AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("taylor compat attribution should succeed");

    assert_eq!(attribution.meta.instrument_id, "TEST-001");
    assert!(matches!(
        attribution.meta.method,
        AttributionMethod::Taylor(_)
    ));
}

#[test]
fn taylor_attribution_includes_forward_curve_factors() {
    let as_of_t0 = date!(2024 - 01 - 15);
    let as_of_t1 = date!(2024 - 01 - 16);
    let market_t0 = fra_market(as_of_t0, 0.03);
    let market_t1 = fra_market(as_of_t1, 0.04);
    let instrument = fra();
    let config = TaylorAttributionConfig::default();
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    assert!(
        result
            .factors
            .iter()
            .any(|f| f.factor_name.starts_with("Forward:")),
        "expected forward curve factor, got {:?}",
        result.factors
    );
}

#[test]
fn taylor_buckets_fx_exposure_into_fx_pnl() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let instrument = crate::test_utils::eur_forward();
    let market_t0 = crate::test_utils::forward_market(as_of_t0, 1.10);
    let market_t1 = crate::test_utils::forward_market(as_of_t1, 1.20);
    let config = TaylorAttributionConfig::default();
    let attribution = crate::attribute_pnl(
        &AttributionMethod::Taylor(config.clone()),
        &crate::AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..crate::AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("taylor standard attribution should succeed");

    // USD P&L: 1_000_000 EUR * (1.20 - 1.10) = 100_000 USD, driven entirely
    // by the FX-rate move.
    assert_eq!(attribution.total_pnl.currency(), Currency::USD);
    assert!(
        (attribution.total_pnl.amount() - 100_000.0).abs() < 1e-6,
        "total_pnl = {}",
        attribution.total_pnl
    );

    // REGRESSION: the FX-driven P&L must land in `fx_pnl`, NOT `residual`.
    assert!(
        (attribution.fx_pnl.amount() - 100_000.0).abs() < 1e-6,
        "fx_pnl should capture the FX-exposure P&L, got {}",
        attribution.fx_pnl
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual should be ~0 once FX P&L is bucketed, got {}",
        attribution.residual
    );

    // The exported Fx row carries the repriced value behind the bucket:
    // fx_pnl = pv_t1 − (T1 value with the T0 FX matrix restored).
    let fx_row = attribution
        .sensitivity_steps
        .iter()
        .find(|step| step.factor == "Fx")
        .expect("exported Fx row");
    let repriced = fx_row.repriced_pv.expect("repriced value").amount();
    assert!((repriced - 0.0).abs() < 1e-6, "repriced = {repriced}");
    let pv_t1 = attribution.pv_t1.expect("pv_t1").amount();
    assert!((pv_t1 - 100_000.0).abs() < 1e-6);
    assert!((fx_row.explained_pnl.amount() - 100_000.0).abs() < 1e-6);
    assert!(fx_row.sensitivity.is_none() && fx_row.buckets.is_empty());

    // The internal Taylor factor decomposition should also expose an "Fx" factor.
    let taylor = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");
    assert!(
        taylor.factors.iter().any(|f| f.factor_name == "Fx"),
        "expected an Fx factor, got {:?}",
        taylor.factors
    );
}

/// Malformed config bumps (≤ 0 or > sane max) must be rejected at
/// validation rather than producing a `result_invalid` flagged result.
#[test]
fn taylor_rejects_non_positive_bump_at_validation() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("NF-001", Money::from((1000_i64, Currency::USD)))
            .with_discount_curves(&["USD-OIS"]),
    );

    let curve = |base, df1| {
        DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .knots(vec![(0.0, 1.0), (1.0, df1)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };
    let market_t0 = MarketContext::new()
        .insert(curve(as_of_t0, 0.98))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve(as_of_t1, 0.97))
        .expect("insert market curve");

    for bad in [
        TaylorAttributionConfig {
            rate_bump_bp: 0.0,
            ..TaylorAttributionConfig::default()
        },
        TaylorAttributionConfig {
            rate_bump_bp: -1.0,
            ..TaylorAttributionConfig::default()
        },
        TaylorAttributionConfig {
            credit_spread_bump_bp: 0.0,
            ..TaylorAttributionConfig::default()
        },
        TaylorAttributionConfig {
            credit_spread_bump_bp: 200.0,
            ..TaylorAttributionConfig::default()
        },
    ] {
        let err = crate::attribute_pnl(
            &AttributionMethod::Taylor(bad),
            &crate::AttributionRequest {
                execution_policy: ExecutionPolicy::Parallel,
                ..crate::AttributionRequest::new(
                    &instrument,
                    &market_t0,
                    &market_t1,
                    as_of_t0,
                    as_of_t1,
                    &finstack_quant_core::config::FinstackConfig::default(),
                )
            },
        )
        .expect_err("malformed bump config must error at validation");
        let msg = format!("{err}");
        assert!(
            msg.to_lowercase().contains("bump"),
            "validation error must mention 'bump', got: {msg}"
        );
    }
}

// ── Audit-fix regression tests (2026-08) ───────────────────────────────
//
// Cover: B7 cross-bucket gamma, credit key-rate gamma, multi-surface vega,
// vol reference-point measurement, factor-failure visibility, bump noise
// floor, total-return unexplained basis, and FX presence on either side.

use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
// Failure-only input for errors that a valid priced instrument cannot
// emit on demand. The mark is contractual and neither reads nor alters
// any market. The production schedule collector and error paths run as usual.
#[derive(Clone)]
struct BrokenSchedule {
    id: &'static str,
    mark: Money,
    coupon: Option<(Date, Money)>,
    cashflow_error: Option<&'static str>,
}

impl finstack_quant_cashflows::CashflowScheduleSource for BrokenSchedule {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(None)
    }

    fn raw_cashflow_schedule(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
        if let Some(error) = self.cashflow_error {
            return Err(finstack_quant_core::Error::Validation(error.to_string()));
        }
        let flows: Vec<CashFlow> = self
            .coupon
            .iter()
            .map(|(date, amount)| {
                CashFlowParams::new(*date, None, *amount, CFKind::Fixed, 0.0, None)
                    .build()
                    .expect("valid cashflow")
            })
            .collect();
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
    }
}

impl Instrument for BrokenSchedule {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        self.id
    }

    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::Bond
    }

    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        finstack_quant_valuations::pricer::ModelKey::Discounting
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        use std::sync::OnceLock;
        static ATTRS: OnceLock<finstack_quant_core::types::Attributes> = OnceLock::new();
        ATTRS.get_or_init(finstack_quant_core::types::Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        unreachable!("BrokenSchedule::attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations::instruments::MarketDependencies> {
        Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        Ok(self.mark)
    }
}

fn zero(id: &str, maturity: Date) -> Arc<dyn Instrument> {
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    Arc::new(
        Bond::zero_coupon(
            "ZC",
            Money::from((100_000_000_i64, Currency::USD)),
            date!(2024 - 01 - 01),
            maturity,
            finstack_quant_core::math::Compounding::Continuous,
            id,
        )
        .unwrap(),
    )
}

fn fra() -> Arc<dyn Instrument> {
    Arc::new(
        finstack_quant_valuations::instruments::rates::fra::ForwardRateAgreement::example()
            .unwrap(),
    )
}

fn fra_market(date: Date, rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", date, 0.0))
        .unwrap()
        .insert(flat_forward_curve("USD-SOFR-3M", date, rate))
        .unwrap()
}

/// Discount curve with a flat continuously-compounded zero rate `z`,
/// knotted densely across the key-rate bucket grid (plus 1.5y).
fn flat_zero_curve(id: &'static str, base: Date, z: f64) -> DiscountCurve {
    let tenors = [
        0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0,
    ];
    let mut knots = vec![(0.0, 1.0)];
    knots.extend(tenors.iter().map(|&t| {
        (
            t,
            finstack_quant_core::cashflow::flat_discount_factor(z, t)
                .expect("valid continuous zero quote"),
        )
    }));
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

/// Forward curve with a flat continuously-compounded projection zero rate
/// `r`, knotted densely across the bucket grid (plus 1.5y).
fn flat_forward_curve(id: &'static str, base: Date, r: f64) -> ForwardCurve {
    let tenors = [
        0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0,
    ];
    let mut knots = vec![(0.0, 1.0)];
    knots.extend(tenors.iter().map(|&t| {
        (
            t,
            finstack_quant_core::cashflow::flat_discount_factor(r, t)
                .expect("valid continuous zero quote"),
        )
    }));
    ForwardCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve")
}

use finstack_quant_core::market_data::term_structures::ForwardCurve;

/// Two-expiry (0.5y / 5y) surface with per-expiry flat vols.
fn two_expiry_surface(id: &'static str, front_expiry: f64, front: f64, back: f64) -> VolSurface {
    VolSurface::builder(id)
        .expiries(&[front_expiry, 5.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[front, front])
        .row(&[back, back])
        .build()
        .expect("vol surface")
}

/// B7: key-rate gamma must capture cross-bucket convexity. A zero maturing
/// between two buckets (t = 1.5y, triangular weights 0.5/0.5) under a
/// +100bp parallel move has analytic convexity P&L ½·t²·PV₀·Δz²; the old
/// diagonal-only per-bucket sum recovered only ~half of it.
#[test]
fn keyrate_gamma_captures_cross_bucket_convexity() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let (z0, z1) = (0.03, 0.04);

    let market_t0 = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", as_of_t0, z0))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", as_of_t1, z1))
        .expect("insert market curve");

    let instrument = zero("USD-OIS", date!(2026 - 07 - 16));
    let config = TaylorAttributionConfig {
        include_gamma: true,
        ..TaylorAttributionConfig::default()
    };
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    let factor = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Rates:USD-OIS")
        .expect("rates factor must be present");
    // Act/365F, 546 days remaining, USD 100m at 3%, +100bp, analytic 1/2 PV t² dz².
    let expected_gamma = 10697.43982802961;
    let gamma = factor.gamma_pnl.expect("gamma requested via include_gamma");
    assert!(
        ((gamma - expected_gamma) / expected_gamma).abs() < 0.01,
        "gamma_pnl {gamma:.2} must be within 1% of analytic {expected_gamma:.2} \
         (diagonal-only key-rate gamma understates it ~2x)"
    );
}

#[test]
fn directional_gamma_is_stable_for_dv01_neutral_twist() {
    let start = date!(2025 - 01 - 15);
    let rate = 0.03_f64;
    // A forward-starting four-year deposit pays USD 1m at 1Y
    // and receives USD 225,499.370315875 at 5Y. At a 3% flat yield
    // the two discounted dollar durations are equal and opposite.
    let instrument: Arc<dyn Instrument> = Arc::new(
        finstack_quant_valuations::instruments::rates::deposit::Deposit::builder()
            .id("NEUTRAL".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(date!(2026 - 01 - 15))
            .maturity(date!(2030 - 01 - 14))
            .day_count(DayCount::Act365F)
            .fixed_rate_opt(Some(rust_decimal::Decimal::new(-1_936_251_574_210_312, 16)))
            .discount_curve_id("HEDGE".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap(),
    );
    let opening = MarketContext::new()
        .insert(flat_zero_curve("HEDGE", start, rate))
        .expect("insert market curve");
    let mut moves = vec![0.0; STANDARD_BUCKETS_YEARS.len()];
    for (tenor, movement) in [(1.0, 10.0), (5.0, -10.0)] {
        let i = STANDARD_BUCKETS_YEARS
            .iter()
            .position(|t| *t == tenor)
            .unwrap();
        moves[i] = movement;
    }
    let closing = bump_curve_direction(
        &opening,
        &CurveId::new("HEDGE"),
        &STANDARD_BUCKETS_YEARS,
        &moves,
        1.0,
    )
    .unwrap();
    // A same-date move: the horizon is the opening market.
    let deps = MarketDependencies::new();
    let window = HorizonWindow::new(
        instrument.as_ref(),
        &deps,
        (&opening, &closing),
        (start, start),
        false,
    );
    let horizon = Horizon::build(&instrument, window).unwrap();
    let factor = compute_curve_factor(CurveFactorInputs {
        kind: CurveKind::Discount,
        horizon: &horizon,
        market_t1: &closing,
        curve_id: &CurveId::new("HEDGE"),
        config: &TaylorAttributionConfig {
            include_gamma: true,
            ..Default::default()
        },
        repricings: &mut 0,
    })
    .unwrap();
    // Half the difference of the two discounted second moments at 10 bp.
    let expected = 1.94089106710;
    assert!(
        (factor.gamma_pnl.unwrap() - expected).abs() < 1e-3,
        "{factor:?}, expected {expected}"
    );
}

#[test]
fn total_return_methods_propagate_cashflow_failure() {
    let start = date!(2025 - 01 - 15);
    let end = date!(2025 - 02 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(BrokenSchedule {
        id: "BROKEN-CASH",
        mark: Money::from((1000_i64, Currency::USD)),
        cashflow_error: Some("cash schedule unavailable"),
        coupon: None,
    });
    let market = MarketContext::new();
    let config = finstack_quant_core::config::FinstackConfig::default();
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(crate::default_waterfall_order()),
    ] {
        let error = crate::attribute_pnl(
            &method,
            &AttributionRequest::new(&instrument, &market, &market, start, end, &config),
        )
        .unwrap_err();
        assert!(error.to_string().contains("cash schedule unavailable"));
    }
    let opening = finstack_quant_valuations::results::ValuationResult::stamped(
        "BROKEN-CASH",
        start,
        Money::from((1000_i64, Currency::USD)),
    );
    let closing = finstack_quant_valuations::results::ValuationResult::stamped(
        "BROKEN-CASH",
        end,
        opening.value,
    );
    let error = crate::attribute_pnl_metrics_based(
        &instrument,
        &market,
        &market,
        &opening,
        &closing,
        start,
        end,
    )
    .unwrap_err();
    assert!(error.to_string().contains("cash schedule unavailable"));
}

/// B7 (forward-curve copy): same cross-bucket convexity check for the
/// forward-curve factor path.
#[test]
fn forward_keyrate_gamma_captures_cross_bucket_convexity() {
    let as_of_t0 = date!(2024 - 01 - 15);
    let as_of_t1 = date!(2024 - 01 - 16);
    let instrument = fra();
    let market_t0 = fra_market(as_of_t0, 0.03);
    let market_t1 = fra_market(as_of_t1, 0.04);
    let config = TaylorAttributionConfig {
        include_gamma: true,
        ..TaylorAttributionConfig::default()
    };
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    let factor = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Forward:USD-SOFR-3M")
        .expect("forward factor must be present");
    // Receive fixed 4.5%, ACT/360 accrual. PV = N[(1+K dcf)exp(-z*91/365)-1].
    // Second derivative at z=3% for a 100bp projection shock.
    let expected_gamma = 31.19830428135897;
    let gamma = factor.gamma_pnl.expect("gamma requested via include_gamma");
    assert!(
        ((gamma - expected_gamma) / expected_gamma).abs() < 0.01,
        "forward gamma_pnl {gamma:.2} must be within 1% of analytic {expected_gamma:.2}"
    );
}

#[test]
fn hazard_credit_bumps_replay_quotes_and_require_recipe() {
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    let start = date!(2025 - 01 - 15);
    let discount = flat_zero_curve("USD-OIS", start, 0.03);
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
    let hazard = calibrated_hazard_curve(
        &discount,
        start,
        "HAZ",
        "ISSUER",
        0.4,
        convention,
        &[(1, 100.0), (3, 120.0), (5, 150.0)],
    )
    .unwrap();
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let bumped = bump_credit_market(
        &market,
        &CurveId::new("HAZ"),
        10.0,
        &CachedRecalibrationProvider::default(),
    )
    .unwrap();
    let delivered = bumped.get_hazard("HAZ").unwrap();
    // Independent clean-CDS integration. Quarterly ACT/360, US
    // settlement T+3, accrued on default with half-day adjustment,
    // zero rates of 3% ACT/365F and 40% recovery. Refit 110/130/160
    // bp to the Dec 20, 2025/27/29 contracts for the six survivals.
    for (tenor, probability) in [
        (0.5, 0.9909116766147),
        (1.0, 0.9816202797564),
        (2.0, 0.9590628569427),
        (3.0, 0.9366881353285),
        (4.0, 0.9044949248261),
        (5.0, 0.8734081688237),
    ] {
        let actual = delivered.sp(tenor).unwrap();
        assert!((actual - probability).abs() < 1e-9, "{tenor}: {actual}");
    }
    let par = finstack_quant_calibration::recalibration::hazard_pillar_par_spreads(
        &delivered, &bumped, start,
    )
    .unwrap();
    assert_eq!(par.len(), 3);
    for (actual, expected) in par.iter().zip([110.0, 130.0, 160.0]) {
        assert!((actual.unwrap() - expected).abs() < 1e-6, "{par:?}");
    }
    let bare = finstack_quant_core::market_data::term_structures::HazardCurve::builder("BARE")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.02), (5.0, 0.02)])
        .build()
        .unwrap();
    let missing = market.insert(bare).expect("insert market curve");
    let error = bump_credit_market(
        &missing,
        &CurveId::new("BARE"),
        10.0,
        &CachedRecalibrationProvider::default(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("calibration recipe"));
}

/// Credit convexity must not vanish on the BucketedCs01 (key-rate) path:
/// with `include_gamma = true` a discount-style credit zero must report a
/// second-order term matching the analytic ½·t²·PV₀·Δz².
#[test]
fn credit_keyrate_path_computes_parallel_gamma() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = as_of_t0;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    let market = |spread| {
        let discount = flat_zero_curve("USD-OIS", as_of_t0, 0.0);
        let hazard = calibrated_hazard_curve(
            &discount,
            as_of_t0,
            "ACME-HAZ",
            "ACME",
            0.0,
            CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            &[(1, spread), (3, spread), (5, spread), (7, spread)],
        )
        .unwrap();
        MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert(hazard)
            .unwrap()
    };
    let market_t0 = market(100.0);
    let market_t1 = market(200.0);
    let mut bond = Bond::zero_coupon(
        "RISKY-ZC",
        Money::from((50_000_000_i64, Currency::USD)),
        date!(2024 - 01 - 15),
        date!(2029 - 12 - 20),
        finstack_quant_core::math::Compounding::Continuous,
        "USD-OIS",
    )
    .unwrap();
    bond.credit_curve_id = Some("ACME-HAZ".into());
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let config = TaylorAttributionConfig {
        include_gamma: true,
        ..TaylorAttributionConfig::default()
    };
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    let factor = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Credit:ACME-HAZ")
        .expect("credit factor");
    // Zero recovery, zero rates, ISDA quarterly ACT/360 CDS calibration on
    // (1Y, 3Y, 5Y, 7Y) par spreads moving 100 -> 200 bp.
    assert!(
        (factor.explained_pnl + 2_378_137.972_664).abs() < 0.01,
        "{factor:?}"
    );
    let gamma = factor.gamma_pnl.expect("parallel gamma");
    assert!((gamma - 59_422.071_762).abs() < 0.01, "{factor:?}");
}

fn exchange_option() -> Arc<dyn Instrument> {
    use finstack_quant_valuations::instruments::commodity::commodity_spread_option::CommoditySpreadOption;
    let mut option = CommoditySpreadOption::example().unwrap();
    option.correlation = 0.0;
    option.strike = 0.0;
    option.expiry = date!(2026 - 01 - 15);
    Arc::new(option)
}

fn exchange_market(front: f64, back: f64, second: f64) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let date = date!(2025 - 01 - 15);
    let forward = |id: &'static str| {
        PriceCurve::builder(id)
            .kind(PriceCurveKind::Price)
            .base_date(date)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([(0.0, 100.0), (2.0, 100.0)])
            .build()
            .unwrap()
    };
    MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", date, 0.0))
        .unwrap()
        .insert(forward("RBOB-FORWARD"))
        .unwrap()
        .insert(forward("WTI-FORWARD"))
        .unwrap()
        .insert_surface(two_expiry_surface("RBOB-VOL", 0.5, front, back))
        .insert_surface(two_expiry_surface("WTI-VOL", 0.5, second, second))
}

/// An exchange option has two distinct volatility stores.
#[test]
fn vega_covers_all_volatility_dependencies() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = as_of_t0;
    let instrument = exchange_option();
    let market_t0 = exchange_market(0.20, 0.20, 0.20);
    let market_t1 = exchange_market(0.22, 0.22, 0.24);
    let config = TaylorAttributionConfig::default();
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    let factor_a = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Vol:RBOB-VOL")
        .expect("first vol surface factor must be present");
    let factor_b = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Vol:WTI-VOL")
        .expect("second vol surface factor must not be silently dropped");

    // Margrabe exchange-option formula, independent one-year
    // forwards each at 100, zero rates, quantity 10,000. Each
    // restored surface holds the other at its closing quote.
    assert!(
        (factor_a.explained_pnl - 5_186.24611855).abs() < 1e-6,
        "{factor_a:?}"
    );
    assert!(
        (factor_b.explained_pnl - 11_136.18863262).abs() < 1e-6,
        "{factor_b:?}"
    );
}

/// The vol move must be measured at the instrument's own reference
/// expiry/strike when available: a front-up/back-down term-structure
/// inversion averages to ~0 across the surface, but a front-expiry
/// instrument experienced ≈ +4 vol points.
#[test]
fn vol_move_uses_instrument_reference_point() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    let mut option = EquityOption::example().unwrap();
    option.strike = 100.0;
    option.expiry = date!(2025 - 07 - 16);
    option.quantity = 10_000.0;
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let market = |date, front_expiry, front, back| {
        MarketContext::new()
            .insert(flat_zero_curve("USD-OIS", date, 0.0))
            .unwrap()
            .insert_price(
                "EQUITY-SPOT",
                MarketScalar::price(Money::from((100_i64, Currency::USD))),
            )
            .insert_price("EQUITY-DIVYIELD", MarketScalar::unitless(0.0).unwrap())
            .insert_surface(
                two_expiry_surface("EQUITY-VOL", front_expiry, front, back).with_expiry_clock(
                    finstack_quant_core::dates::VolatilityClock::new(
                        date,
                        DayCount::Act365F,
                        Default::default(),
                    )
                    .unwrap(),
                ),
            )
    };
    // The July 16 front contract is 182 and 181 ACT/365F days out.
    let market_t0 = market(as_of_t0, 0.4986301369863014, 0.20, 0.28);
    let market_t1 = market(as_of_t1, 0.4958904109589041, 0.24, 0.24);

    let config = TaylorAttributionConfig::default();
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &config,
    )
    .expect("taylor attribution should succeed");

    assert!(!result.result_invalid, "{:?}", result.notes);
    let factor = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Vol:EQUITY-VOL")
        .expect("vol factor must be present");
    assert!(
        // 181-day at-the-money BSM call central vega at 19/21%
        // on 10,000 shares, applied to the four-point front move.
        (factor.explained_pnl - 11_209.4733066).abs() < 1e-6,
        "front-expiry volatility P&L must reflect the +4-point move, got {}",
        factor.explained_pnl
    );
}

#[test]
fn volatility_expiry_times_follow_each_explicit_clock() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    let opening_date = date!(2025 - 01 - 01);
    let closing_date = date!(2025 - 01 - 02);
    let expiry = date!(2025 - 07 - 01);
    let surface = two_expiry_surface("VOL", 0.5, 0.20, 0.21);
    let clocked = |anchor| {
        surface.clone().with_expiry_clock(
            VolatilityClock::new(anchor, DayCount::Act360, DayCountContextState::default())
                .unwrap(),
        )
    };
    let (opening, closing) = volatility_expiry_times(
        &clocked(opening_date),
        &clocked(closing_date),
        expiry,
        opening_date,
    )
    .unwrap();
    assert!((opening - 0.5027777777777778).abs() < 1e-14);
    assert!((closing - 0.5).abs() < 1e-14);
    let (opening, closing) =
        volatility_expiry_times(&surface, &surface, expiry, opening_date).unwrap();
    assert_eq!(opening.to_bits(), closing.to_bits());
    assert!((opening - 0.4958904109589041).abs() < 1e-14);
}

/// Without a reference expiry/strike there is no move to pair a vega with, so
/// the surface is restored to T0 and repriced: parallel and twisted moves are
/// both attributed in full.
#[test]
fn vol_without_reference_point_is_repriced() {
    let instrument = exchange_option();
    let date = date!(2025 - 01 - 15);
    let opening = exchange_market(0.20, 0.20, 0.20);
    // Margrabe again, only RBOB moves. At 1y its vol is 22% on a
    // parallel shift or 22 1/3% between the twisted 6m and 5y quotes.
    for (back, expected) in [(0.22, 5_715.70067206), (0.25, 6_692.08390714)] {
        let closing = exchange_market(0.22, back, 0.20);
        let pnl = crate::attribute_pnl(
            &AttributionMethod::Taylor(Default::default()),
            &AttributionRequest::new(
                &instrument,
                &opening,
                &closing,
                date,
                date,
                &Default::default(),
            ),
        )
        .unwrap();
        assert!(!pnl.result_invalid, "{:?}", pnl.meta.notes);
        assert!(
            (pnl.vol_pnl.amount() - expected).abs() < 1e-6,
            "{:?}",
            pnl.vol_pnl
        );
        assert!((pnl.total_pnl.amount() - expected).abs() < 1e-6);
    }
}

/// Factor failures must be visible: a curve present in market dependencies
/// but missing from one market must be recorded in metadata notes and flag
/// the result invalid — while the run still completes.
#[test]
fn failed_factor_is_recorded_in_notes_and_flags_invalid() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    // A share has a live spot mark at both endpoints, but the closing
    // discount curve required for the declared rates factor is absent.
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    let mut share = Equity::new("FAIL-001", "AAPL", Currency::USD, 1.0, "USD").with_spot_id("AAPL");
    share.discount_curve_id = "USD-OIS".into();
    let instrument: Arc<dyn Instrument> = Arc::new(share);
    let market_t1 = MarketContext::new().insert_price(
        "AAPL",
        MarketScalar::price(Money::from((180_i64, Currency::USD))),
    );
    let market_t0 = market_t1
        .clone()
        .insert(flat_zero_curve("USD-OIS", as_of_t0, 0.03))
        .unwrap();

    let attribution = crate::attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &crate::AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            // Diagnostic run: strict validation would turn the invalid
            // result into an error.
            strict_validation: false,
            ..crate::AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("attribution must complete despite the failed factor");

    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|n| n.contains("USD-OIS") && n.contains("failed")),
        "failed factor must be recorded in metadata notes, got {:?}",
        attribution.meta.notes
    );
    assert!(
        attribution.result_invalid,
        "a failed dependency-backed factor must flag the result invalid"
    );
}

/// Bumps below the second-difference noise floor must be rejected at
/// validation (Press et al., Numerical Recipes §5.7).
#[test]
fn taylor_rejects_sub_noise_floor_bumps() {
    for bad in [
        TaylorAttributionConfig {
            rate_bump_bp: 1e-6,
            ..TaylorAttributionConfig::default()
        },
        TaylorAttributionConfig {
            rate_bump_bp: 0.009,
            ..TaylorAttributionConfig::default()
        },
        TaylorAttributionConfig {
            credit_spread_bump_bp: 1e-6,
            ..TaylorAttributionConfig::default()
        },
    ] {
        assert!(
            bad.validate().is_err(),
            "sub-noise-floor bump must fail validation: {bad:?}"
        );
    }

    // Boundary values remain valid.
    let ok = TaylorAttributionConfig {
        rate_bump_bp: 0.01,
        credit_spread_bump_bp: 0.01,
        ..TaylorAttributionConfig::default()
    };
    assert!(ok.validate().is_ok());
}

/// Public total P&L and residual include realized period coupon income.
#[test]
fn unexplained_uses_total_return_actual_pnl() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 02 - 15);

    let instrument: Arc<dyn Instrument> = Arc::new(
        {
    let __issue = date!(2024 - 02 - 01);
    let __maturity = date!(2026 - 02 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.01).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("COUPON-001".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
            .discount_curve_id("USD-OIS".into())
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
        .unwrap(),
    );
    let market = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", as_of_t0, 0.0))
        .unwrap();
    let finstack_config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market,
        &market,
        as_of_t0,
        as_of_t1,
        &finstack_config,
    );
    let result = attribute_pnl_taylor(&request, &TaylorAttributionConfig::default())
        .expect("coupon attribution");
    assert!(!result.result_invalid);
    // A 1% semiannual coupon paid from an undiscounted ladder
    // causes a matching USD 5,000 ex-coupon price drop.
    assert!((result.mark_to_market_pnl.unwrap().amount() + 5_000.0).abs() < 1e-6);
    assert!(result.total_pnl.amount().abs() < 1e-6);
    assert!(result.residual.amount().abs() < 1e-6);
}

#[test]
fn theta_cashflow_failures_are_recorded_without_a_successful_theta() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 02 - 15);
    let market = MarketContext::new();
    let config = TaylorAttributionConfig::default();
    let finstack_config = finstack_quant_core::config::FinstackConfig::default();

    for (cashflow_error, coupon_currency, expected_error) in [
        (
            Some("coupon schedule unavailable"),
            Currency::USD,
            "coupon schedule unavailable",
        ),
        (None, Currency::EUR, "fx_matrix"),
    ] {
        let instrument: Arc<dyn Instrument> = Arc::new(BrokenSchedule {
            id: "FAILED-COUPON",
            mark: Money::from((1_000_000_i64, Currency::USD)),
            coupon: Some((
                date!(2025 - 02 - 01),
                Money::from((5_000_i64, coupon_currency)),
            )),
            cashflow_error,
        });
        let result = compute_taylor_result(
            &AttributionRequest {
                execution_policy: ExecutionPolicy::Serial,
                ..AttributionRequest::new(
                    &instrument,
                    &market,
                    &market,
                    as_of_t0,
                    as_of_t1,
                    &finstack_quant_core::config::FinstackConfig::default(),
                )
            },
            &config,
        )
        .expect("failed period cashflow collection should retain diagnostic attribution");

        // Failed cash collection follows an attempted theta valuation.
        assert_eq!(result.num_repricings, 3);
        assert!(result.result_invalid);
        assert_eq!(result.theta_coupon_income, None);
        assert!(
            result
                .factors
                .iter()
                .all(|factor| factor.factor_name != "Theta")
        );
        assert!(result.notes.iter().any(|note| {
            note.contains(expected_error)
                && note.contains("total P&L excludes period cash receipts")
        }));

        let attribution = crate::attribute_pnl(
            &AttributionMethod::Taylor(config.clone()),
            &crate::AttributionRequest {
                execution_policy: ExecutionPolicy::Serial,
                strict_validation: false,
                ..crate::AttributionRequest::new(
                    &instrument,
                    &market,
                    &market,
                    as_of_t0,
                    as_of_t1,
                    &finstack_config,
                )
            },
        )
        .expect("public attribution should preserve the failed-factor diagnostics");

        assert!(attribution.result_invalid);
        assert!(attribution.carry_detail.is_none());
        assert!(
            attribution
                .meta
                .notes
                .iter()
                .any(|note| note.contains(expected_error))
        );
    }
}

/// The FX-exposure factor must run when either side carries an FX matrix.
#[test]
fn fx_factor_runs_when_only_t1_has_fx() {
    // A domestic zero has no FX exposure. The closing-only matrix still
    // participates in factor discovery and must give a zero P&L.
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let instrument = zero("USD-OIS", date!(2026 - 01 - 16));
    let market_t0 = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", as_of_t0, 0.03))
        .unwrap();
    let market_t1 = market_t0
        .clone()
        .insert_fx(crate::test_utils::eur_usd(1.20));
    let result = compute_taylor_result(
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
        &TaylorAttributionConfig::default(),
    )
    .expect("taylor attribution should succeed");

    let fx = result
        .factors
        .iter()
        .find(|f| f.factor_name == "Fx")
        .expect("Fx factor must run when only T1 carries an FX matrix");
    assert!(
        (fx.explained_pnl - 0.0).abs() < 1e-6,
        "a domestic zero has no FX exposure, so the Fx factor must be zero, got {}",
        fx.explained_pnl
    );
}

#[test]
fn taylor_buckets_spot_move_into_market_scalars_pnl() {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let instrument: Arc<dyn Instrument> = Arc::new(
        finstack_quant_valuations::instruments::equity::spot::Equity::new(
            "SPOT-001",
            "AAPL",
            Currency::USD,
            1.0,
            "USD",
        )
        .with_spot_id("AAPL")
        .with_quantity(100.0),
    );
    let market_t0 = MarketContext::new()
        .insert(flat_zero_curve("USD", as_of_t0, 0.03))
        .unwrap()
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::from((180_i64, Currency::USD))),
        );
    let market_t1 = MarketContext::new()
        .insert(flat_zero_curve("USD", as_of_t0, 0.03))
        .unwrap()
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::from((185_i64, Currency::USD))),
        );

    let attribution = crate::attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &crate::AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..crate::AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("taylor attribution should succeed");

    // 100 shares × $5 spot move = $500, previously dumped into residual.
    assert!(
        (attribution.market_scalars_pnl.amount() - 500.0).abs() < 1e-6,
        "market_scalars_pnl = {}",
        attribution.market_scalars_pnl
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual should shrink once the spot move is attributed, got {}",
        attribution.residual
    );
}

#[test]
fn taylor_buckets_model_param_move_into_model_params_pnl() {
    use finstack_quant_cashflows::builder::{
        DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec,
    };

    let as_of_t0 = date!(2024 - 01 - 01);
    let as_of_t1 = date!(2024 - 01 - 02);
    use crate::model_params::{extract_model_params, instrument_with_model_params};
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
        AssetPool, DealType, PoolAsset, StandardDealParams, Tranche, TrancheStructure,
    };
    use finstack_quant_valuations::results::structured_credit::TrancheSeniority;
    let legal = date!(2024 - 07 - 02);
    let face = Money::from((100_000_000_i64, Currency::USD));
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "COLLATERAL",
        face,
        0.07,
        legal,
        DayCount::Act360,
    ));
    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        face,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        legal,
    )
    .unwrap();
    let deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO".into(),
            pool,
            tranches: TrancheStructure::new(vec![tranche]).unwrap(),
            closing_date: as_of_t1,
            maturity: legal,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .unwrap()
    .with_model_assumptions(
        PrepaymentModelSpec::constant_cpr(0.08).expect("valid model"),
        DefaultModelSpec::constant_cdr(0.0).expect("valid model"),
        RecoveryModelSpec::constant(0.0, 0).expect("valid model"),
    )
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(deal);
    let params_t0 = ModelParamsSnapshot::StructuredCredit {
        prepayment_spec: PrepaymentModelSpec::constant_cpr(0.06).expect("valid model"),
        default_spec: DefaultModelSpec::constant_cdr(0.0).expect("valid model"),
        recovery_spec: RecoveryModelSpec::constant(0.0, 0).expect("valid model"),
    };
    let restored = instrument_with_model_params(&instrument, &params_t0).unwrap();
    for (deal, expected) in [(&instrument, 0.08), (&restored, 0.06)] {
        let ModelParamsSnapshot::StructuredCredit {
            prepayment_spec, ..
        } = extract_model_params(deal.as_ref())
        else {
            panic!("missing structured credit snapshot")
        };
        assert_eq!(
            serde_json::to_value(prepayment_spec).unwrap(),
            serde_json::to_value(PrepaymentModelSpec::constant_cpr(expected).expect("valid model"))
                .unwrap()
        );
    }
    let market = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", date!(2024 - 01 - 01), 0.0))
        .unwrap();
    let attribution = crate::attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &crate::AttributionRequest {
            model_params_t0: Some(&params_t0),
            ..crate::AttributionRequest::new(
                &instrument,
                &market,
                &market,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("taylor attribution should succeed");

    assert!(
        // Principal is undiscounted. Only the second 91-day coupon
        // differs, paid at 6% on 92% or 94% annual survival to Apr 2.
        (attribution.model_params_pnl.amount() + 8_007.72074566).abs() < 0.01,
        "{}",
        attribution.model_params_pnl
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual should shrink once the model-param move is attributed, got {}",
        attribution.residual
    );
}

/// Rate sensitivities are measured on curves conditioned to T₁: a key-rate
/// bucket there must shift the T₁-clock zero rate at its own tenor only, keep
/// the T₁ base date, and the buckets together must make a parallel shift.
#[test]
fn key_rate_bumps_on_a_rolled_curve_use_the_closing_clock() {
    use finstack_quant_core::math::Compounding;
    let start = date!(2025 - 01 - 15);
    let horizon = date!(2025 - 04 - 15);
    let id = CurveId::new("USD-OIS");
    let opening = MarketContext::new()
        .insert(flat_zero_curve("USD-OIS", start, 0.03))
        .unwrap();
    let rolled = opening.condition(horizon).unwrap();
    assert_eq!(rolled.get_discount("USD-OIS").unwrap().base_date(), horizon);
    let zero = |market: &MarketContext, t: f64| {
        market
            .get_discount("USD-OIS")
            .unwrap()
            .zero_rate(t, Compounding::Continuous)
            .unwrap()
    };
    let two_years = STANDARD_BUCKETS_YEARS
        .iter()
        .position(|t| *t == 2.0)
        .unwrap();
    let target = rolled.curve_target(&id).unwrap();
    let bumped = rolled
        .bump([target.into_bump(key_rate_bump_on_grid(
            &STANDARD_BUCKETS_YEARS,
            two_years,
            1.0,
        ))])
        .unwrap();
    assert_eq!(bumped.get_discount("USD-OIS").unwrap().base_date(), horizon);
    assert!((zero(&bumped, 2.0) - 0.0301).abs() < 1e-13);
    assert!((zero(&bumped, 10.0) - 0.03).abs() < 1e-13);

    let ones = vec![1.0; STANDARD_BUCKETS_YEARS.len()];
    let parallel = bump_curve_direction(&rolled, &id, &STANDARD_BUCKETS_YEARS, &ones, 1.0).unwrap();
    for t in [0.1, 0.5, 1.7, 4.0, 12.0, 25.0] {
        assert!((zero(&parallel, t) - 0.0301).abs() < 1e-13, "tenor {t}");
    }
}
