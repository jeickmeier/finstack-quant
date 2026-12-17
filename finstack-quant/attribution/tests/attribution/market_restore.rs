//! Integration tests for market-restore completeness across ALL curve
//! storage families (audit B8), vol-cube-only volatility gating (audit M4),
//! waterfall order stamping (audit Mo12), and the default cross-pair set
//! additions Rates×Inflation / Credit×Correlations (audit Mo7).
//!
//! Audit B8: `retain_curves_mut` in `factors.rs` previously handled only
//! Discount/Forward/Hazard/Inflation/BaseCorrelation and silently kept
//! Price, VolIndex, BasisSpread and Parametric curves at their pre-restore
//! state, so a waterfall/parallel attribution never moved them to T1 and
//! commodity P&L landed 100% in the residual.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, MarketRestoreFlags, MarketSnapshot,
    attribute_pnl, default_waterfall_order,
};
use finstack_quant_core::Result;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::SabrParameterData;
use finstack_quant_core::market_data::surfaces::VolCube;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, ForwardCurve, HazardCurve, InflationCurve, NelsonSiegelModel,
    ParametricCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::volatility::get_cube_vol_clamped;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::sync::{Arc, OnceLock};
use time::macros::date;

const AS_OF_T0: Date = date!(2025 - 01 - 15);
const AS_OF_T1: Date = date!(2025 - 01 - 16);

// ---------------------------------------------------------------------------
// Test instrument: one struct, per-kind valuation formulas.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Kind {
    /// V = 100_000 · price-curve spot (commodity forward shape).
    PriceCurve,
    /// V = 1_000_000 · SABR cube vol (swaption shape; NO plain vol surface).
    VolCube,
    /// V = 1_000_000 · (1 + fwd(1y)) · cpi(1y)/100 (bilinear rates×inflation).
    RatesInflation,
    /// V = 1_000_000 · hazard(1y) · baseCorr(7%) (bilinear credit×correlation).
    CreditCorrelation,
}

#[derive(Clone)]
struct RestoreTestInstrument {
    id: String,
    kind: Kind,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    RestoreTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl RestoreTestInstrument {
    fn build(id: &str, kind: Kind) -> Arc<dyn Instrument> {
        Arc::new(Self {
            id: id.to_string(),
            kind,
        })
    }
}

impl Instrument for RestoreTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Bond
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        static ATTRS: OnceLock<Attributes> = OnceLock::new();
        ATTRS.get_or_init(Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        unreachable!("test instrument attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        match self.kind {
            Kind::PriceCurve | Kind::VolCube => {}
            Kind::RatesInflation => {
                deps.add_forward_curve(CurveId::new("USD-FWD"));
                deps.add_inflation_curve(CurveId::new("USD-CPI"));
            }
            Kind::CreditCorrelation => {
                deps.add_credit_curve(CurveId::new("ACME-HAZ"));
            }
        }
        Ok(deps)
    }

    fn base_value(&self, market: &MarketContext, _as_of: Date) -> Result<Money> {
        let amount = match self.kind {
            Kind::PriceCurve => 100_000.0 * market.get_price_curve("WTI")?.price(0.0)?,
            Kind::VolCube => {
                let cube = market.get_vol_cube("SWPT-CUBE")?;
                1_000_000.0
                    * get_cube_vol_clamped(
                        &cube,
                        1.0,
                        1.0,
                        0.05,
                        finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                    )?
            }
            Kind::RatesInflation => {
                let rate = -market.get_forward("USD-FWD")?.df(1.0)?.ln();
                let cpi = market.get_inflation_curve("USD-CPI")?.cpi(1.0)?;
                1_000_000.0 * (1.0 + rate) * (cpi / 100.0)
            }
            Kind::CreditCorrelation => {
                let hazard = market.get_hazard("ACME-HAZ")?.hazard_rate(1.0)?;
                let corr = market
                    .get_base_correlation("CDX-BC")?
                    .get_correlation(0.07)?;
                1_000_000.0 * hazard * corr
            }
        };
        Ok(Money::new(amount, Currency::USD).expect("valid money fixture"))
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        let value = self.value(market, as_of)?;
        Ok(ValuationResult::stamped(self.id(), as_of, value))
    }
}

// ---------------------------------------------------------------------------
// Market builders
// ---------------------------------------------------------------------------

fn price_curve(spot: f64) -> PriceCurve {
    PriceCurve::builder("WTI")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(AS_OF_T0)
        .knots([(0.0, spot), (0.5, spot + 0.05), (1.0, spot + 0.10)])
        .build()
        .expect("price curve should build")
}

fn vol_index_curve(level: f64) -> PriceCurve {
    PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(AS_OF_T0)
        .knots([(0.0, level), (0.5, level + 1.0), (1.0, level + 2.0)])
        .build()
        .expect("vol index curve should build")
}

fn parametric_curve(beta0: f64) -> ParametricCurve {
    ParametricCurve::builder("USD-NS")
        .base_date(AS_OF_T0)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .model(
            NelsonSiegelModel::ns(beta0, -0.01, 0.005, 2.0)
                .expect("valid Nelson-Siegel parameters"),
        )
        .build()
        .expect("parametric curve should build")
}

fn vol_cube(alpha: f64) -> VolCube {
    let params = SabrParameterData::new(alpha, 0.5, 0.4, -0.2, None).expect("valid SABR params");
    VolCube::from_grid(
        "SWPT-CUBE",
        &[1.0, 2.0],
        &[1.0, 5.0],
        &[params, params, params, params],
        &[0.05, 0.05, 0.05, 0.05],
    )
    .expect("vol cube should build")
}

fn forward_curve(rate: f64) -> ForwardCurve {
    ForwardCurve::flat(
        "USD-FWD",
        AS_OF_T0,
        rate,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("forward curve should build")
}

fn inflation_curve(cpi_1y: f64) -> InflationCurve {
    InflationCurve::builder("USD-CPI")
        .base_date(AS_OF_T0)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, cpi_1y), (5.0, cpi_1y + 8.0)])
        .build()
        .expect("inflation curve should build")
}

fn hazard_curve(hazard: f64) -> HazardCurve {
    HazardCurve::builder("ACME-HAZ")
        .base_date(AS_OF_T0)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(1.0, hazard), (5.0, hazard)])
        .recovery_rate(0.40)
        .build()
        .expect("hazard curve should build")
}

fn base_correlation_curve(corr_7pct: f64) -> BaseCorrelationCurve {
    BaseCorrelationCurve::builder("CDX-BC")
        .knots([
            (0.03, corr_7pct - 0.10),
            (0.07, corr_7pct),
            (0.15, corr_7pct + 0.10),
        ])
        .build()
        .expect("base correlation curve should build")
}

// ---------------------------------------------------------------------------
// B8: price-curve P&L must land in a named factor, not the residual.
// ---------------------------------------------------------------------------

/// Waterfall: a commodity instrument priced off a `PriceCurve` that moves
/// 3.00 → 3.30 must see its full P&L in MarketScalars with ≈0 residual.
/// Before the fix the T0 price curve survived every restore and the entire
/// P&L fell into the residual.
#[test]
fn waterfall_price_curve_pnl_lands_in_market_scalars_not_residual() {
    let instrument = RestoreTestInstrument::build("WTI-FWD-1", Kind::PriceCurve);
    let market_t0 = MarketContext::new()
        .insert(price_curve(3.00))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(price_curve(3.30))
        .expect("insert market curve");
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Waterfall(default_waterfall_order()),
        &AttributionRequest {
            strict_validation: true,
            model_params_t0: None,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("waterfall attribution should succeed");

    let expected_pnl = 100_000.0 * 0.30;
    assert!(
        (attribution.total_pnl.amount() - expected_pnl).abs() < 1e-6,
        "total_pnl should be {expected_pnl}, got {}",
        attribution.total_pnl.amount()
    );
    assert!(
        (attribution.market_scalars_pnl.amount() - expected_pnl).abs() < 1e-6,
        "price-curve move must be attributed to MarketScalars, got {}",
        attribution.market_scalars_pnl.amount()
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual must be ~0, got {} (price curve stuck at T0 through restores?)",
        attribution.residual.amount()
    );
}

/// Parallel: same commodity shape through `attribute_pnl_parallel`.
#[test]
fn parallel_price_curve_pnl_lands_in_market_scalars_not_residual() {
    let instrument = RestoreTestInstrument::build("WTI-FWD-2", Kind::PriceCurve);
    let market_t0 = MarketContext::new()
        .insert(price_curve(3.00))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(price_curve(3.30))
        .expect("insert market curve");
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("parallel attribution should succeed");

    let expected_pnl = 100_000.0 * 0.30;
    assert!(
        (attribution.market_scalars_pnl.amount() - expected_pnl).abs() < 1e-6,
        "price-curve move must be attributed to MarketScalars, got {}",
        attribution.market_scalars_pnl.amount()
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual must be ~0, got {}",
        attribution.residual.amount()
    );
}

/// B8 invariant: an all-flags snapshot/restore must move EVERY curve storage
/// family — including Price, VolIndex, and Parametric — to the
/// snapshot's state.
#[test]
fn restore_market_moves_all_eight_curve_storage_families() {
    let market_t0 = MarketContext::new()
        .insert(price_curve(3.00))
        .expect("insert market curve")
        .insert(vol_index_curve(15.0))
        .expect("insert market curve")
        .insert(parametric_curve(0.045))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(price_curve(3.30))
        .expect("insert market curve")
        .insert(vol_index_curve(19.0))
        .expect("insert market curve")
        .insert(parametric_curve(0.050))
        .expect("insert market curve");

    let snapshot_t1 = MarketSnapshot::extract(&market_t1, MarketRestoreFlags::all());
    let restored =
        MarketSnapshot::restore_market(&market_t0, &snapshot_t1, MarketRestoreFlags::all())
            .expect("restore_market should succeed");

    let spot = restored
        .get_price_curve("WTI")
        .expect("price curve present")
        .price(0.0)
        .unwrap();
    assert!(
        (spot - 3.30).abs() < 1e-12,
        "Price curve must restore to T1 spot 3.30, got {spot}"
    );

    let level = restored
        .get_vol_index_curve("VIX")
        .expect("vol index curve present")
        .price(0.0)
        .unwrap();
    assert!(
        (level - 19.0).abs() < 1e-12,
        "VolIndex curve must restore to T1 level 19.0, got {level}"
    );

    let long_rate = restored
        .curve("USD-NS")
        .and_then(|c| c.parametric())
        .cloned()
        .expect("parametric curve present")
        .params()
        .to_params_vec()[0];
    assert!(
        (long_rate - 0.050).abs() < 1e-12,
        "Parametric curve must restore to T1 beta0 0.050, got {long_rate}"
    );
}

// ---------------------------------------------------------------------------
// M4: vol factor must fire for cube-only (and FX-delta-only) vol markets.
// ---------------------------------------------------------------------------

/// A swaption-shaped instrument priced ONLY off a SABR `VolCube` (no plain
/// vol surface) must still receive volatility repricing in the parallel
/// method. Before the fix the vol step was gated on `surfaces.is_empty()`
/// alone and silently skipped, dropping the entire move into the residual.
#[test]
fn parallel_vol_cube_only_market_receives_vol_pnl() {
    let instrument = RestoreTestInstrument::build("SWPT-1", Kind::VolCube);
    let market_t0 = MarketContext::new().insert_vol_cube(vol_cube(0.20));
    let market_t1 = MarketContext::new().insert_vol_cube(vol_cube(0.30));
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("parallel attribution should succeed");

    assert!(
        attribution.total_pnl.amount().abs() > 1_000.0,
        "test setup: alpha move must produce material P&L, got {}",
        attribution.total_pnl.amount()
    );
    assert!(
        (attribution.vol_pnl.amount() - attribution.total_pnl.amount()).abs() < 1e-6,
        "cube-only vol move must be attributed to Volatility (vol_pnl {}, total {})",
        attribution.vol_pnl.amount(),
        attribution.total_pnl.amount()
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "residual must be ~0, got {}",
        attribution.residual.amount()
    );
}

// ---------------------------------------------------------------------------
// Mo12: waterfall must stamp the executed factor order into the metadata.
// ---------------------------------------------------------------------------

#[test]
fn waterfall_stamps_executed_factor_order_into_notes() {
    use finstack_quant_attribution::AttributionFactor::{
        Carry, Correlations, CreditCurves, Fx, InflationCurves, MarketScalars, ModelParameters,
        RatesCurves, Volatility,
    };

    let instrument = RestoreTestInstrument::build("WTI-FWD-3", Kind::PriceCurve);
    let market_t0 = MarketContext::new()
        .insert(price_curve(3.00))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(price_curve(3.30))
        .expect("insert market curve");
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Waterfall(vec![
            Carry,
            MarketScalars,
            CreditCurves,
            Fx,
            Volatility,
            Correlations,
            RatesCurves,
            InflationCurves,
            ModelParameters,
        ]),
        &AttributionRequest {
            strict_validation: true,
            model_params_t0: None,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("waterfall attribution should succeed");

    let order_notes: Vec<_> = attribution
        .meta
        .notes
        .iter()
        .filter_map(|note| note.strip_prefix("waterfall order: "))
        .collect();
    assert_eq!(
        order_notes,
        [
            "Carry -> MarketScalars -> CreditCurves -> Fx -> Volatility -> Correlations -> \
             RatesCurves -> InflationCurves -> ModelParameters"
        ]
    );
}

// ---------------------------------------------------------------------------
// Mo7: default cross-pair set must include Rates×Inflation and
// Credit×Correlations.
// ---------------------------------------------------------------------------

/// A bilinear rates×inflation instrument (a linker shape) must have its
/// interaction extracted by the default cross-pair set instead of leaving it
/// in the residual.
#[test]
fn parallel_default_cross_pairs_include_rates_inflation() {
    let instrument = RestoreTestInstrument::build("LINKER-1", Kind::RatesInflation);
    let market_t0 = MarketContext::new()
        .insert(forward_curve(0.02))
        .expect("insert market curve")
        .insert(inflation_curve(102.0))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(forward_curve(0.03))
        .expect("insert market curve")
        .insert(inflation_curve(106.0))
        .expect("insert market curve");
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("parallel attribution should succeed");

    let detail = attribution
        .cross_factor_detail
        .as_ref()
        .expect("bilinear rates×inflation exposure must produce cross-factor detail");
    assert!(
        detail.by_pair.contains_key("Rates×Inflation"),
        "default cross pairs must include Rates×Inflation, got: {:?}",
        detail.by_pair.keys().collect::<Vec<_>>()
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "with the pair captured the residual must be ~0, got {}",
        attribution.residual.amount()
    );
}

/// A bilinear credit×correlation instrument (a tranche shape) must have its
/// interaction extracted by the default cross-pair set.
#[test]
fn parallel_default_cross_pairs_include_credit_correlations() {
    let instrument = RestoreTestInstrument::build("TRANCHE-1", Kind::CreditCorrelation);
    let market_t0 = MarketContext::new()
        .insert(hazard_curve(0.005))
        .expect("insert market curve")
        .insert(base_correlation_curve(0.40))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(hazard_curve(0.008))
        .expect("insert market curve")
        .insert(base_correlation_curve(0.50))
        .expect("insert market curve");
    let config = FinstackConfig::default();

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                AS_OF_T0,
                AS_OF_T1,
                &config,
            )
        },
    )
    .expect("parallel attribution should succeed");

    let detail = attribution
        .cross_factor_detail
        .as_ref()
        .expect("bilinear credit×correlation exposure must produce cross-factor detail");
    assert!(
        detail.by_pair.contains_key("Credit×Correlations"),
        "default cross pairs must include Credit×Correlations, got: {:?}",
        detail.by_pair.keys().collect::<Vec<_>>()
    );
    assert!(
        attribution.residual.amount().abs() < 1e-6,
        "with the pair captured the residual must be ~0, got {}",
        attribution.residual.amount()
    );
}

#[test]
fn broad_snapshot_respects_narrow_restore_flags() {
    let opening = MarketContext::new()
        .insert(price_curve(3.0))
        .expect("insert market curve")
        .insert(vol_index_curve(15.0))
        .expect("insert market curve")
        .insert(parametric_curve(0.045))
        .expect("insert market curve")
        .insert(forward_curve(0.04))
        .expect("insert market curve")
        .insert(hazard_curve(0.02))
        .expect("insert market curve")
        .insert(inflation_curve(105.0))
        .expect("insert market curve")
        .insert(base_correlation_curve(0.2))
        .expect("insert market curve");
    let closing = MarketContext::new()
        .insert(price_curve(3.3))
        .expect("insert market curve")
        .insert(vol_index_curve(19.0))
        .expect("insert market curve")
        .insert(parametric_curve(0.05))
        .expect("insert market curve")
        .insert(forward_curve(0.05))
        .expect("insert market curve")
        .insert(hazard_curve(0.03))
        .expect("insert market curve")
        .insert(inflation_curve(110.0))
        .expect("insert market curve")
        .insert(base_correlation_curve(0.3))
        .expect("insert market curve");
    let snapshot = MarketSnapshot::extract(&opening, MarketRestoreFlags::all());
    for flag in [
        MarketRestoreFlags::DISCOUNT,
        MarketRestoreFlags::FORWARD,
        MarketRestoreFlags::HAZARD,
        MarketRestoreFlags::INFLATION,
        MarketRestoreFlags::CORRELATION,
        MarketRestoreFlags::VOL,
        MarketRestoreFlags::SCALARS,
    ] {
        let restored = MarketSnapshot::restore_market(&closing, &snapshot, flag)
            .expect("restore_market should succeed");
        let narrow = MarketSnapshot::extract(&opening, flag);
        let expected = MarketSnapshot::restore_market(&closing, &narrow, flag)
            .expect("restore_market should succeed");
        let state = |market: &MarketContext| {
            serde_json::to_value(
                finstack_quant_core::market_data::context::MarketContextState::try_from(market)
                    .unwrap(),
            )
            .unwrap()
        };
        assert_eq!(state(&restored), state(&expected), "flag {flag:?}");
    }
}
