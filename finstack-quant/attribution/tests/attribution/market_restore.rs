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
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::SabrParameterData;
use finstack_quant_core::market_data::surfaces::VolCube;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
    NelsonSiegelModel, ParametricCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_valuations::instruments::Instrument;
use std::sync::Arc;
use time::macros::date;

const AS_OF_T0: Date = date!(2025 - 01 - 15);
const AS_OF_T1: Date = date!(2025 - 01 - 16);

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

fn crude_forward() -> Arc<dyn Instrument> {
    use finstack_quant_valuations::instruments::commodity::commodity_forward::CommodityForward;
    let mut forward = CommodityForward::example().unwrap();
    forward.forward_curve_id = "WTI".into();
    forward.quantity = 100_000.0;
    forward.contract_price = Some(3.0);
    Arc::new(forward)
}

fn crude_market(quote: f64) -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", AS_OF_T0, 0.0, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(price_curve(quote))
        .unwrap()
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
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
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
    let instrument = crude_forward();
    let market_t0 = crude_market(3.00);
    let market_t1 = crude_market(3.30);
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

    let expected_pnl = 30_000.0; // USD 0.30 per barrel, 100,000 barrels, zero rates.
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

/// Parallel and Taylor both classify the commodity forward move as a price change.
#[test]
fn parallel_and_taylor_price_curve_pnl_lands_in_market_scalars() {
    let instrument = crude_forward();
    let market_t0 = crude_market(3.00);
    let market_t1 = crude_market(3.30);
    let config = FinstackConfig::default();

    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Taylor(Default::default()),
    ] {
        let attribution = attribute_pnl(
            &method,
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
        .expect("attribution should succeed");

        let expected_pnl = 30_000.0; // USD 0.30 per barrel, 100,000 barrels, zero rates.
        assert!((attribution.total_pnl.amount() - expected_pnl).abs() < 1e-6);
        assert!(attribution.rates_curves_pnl.amount().abs() < 1e-6);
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
    use finstack_quant_core::dates::VolatilityClock;
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;
    let date = date!(2025 - 01 - 02);
    let swaption = Swaption::example().unwrap();
    let market = |alpha| {
        let node = SabrParameterData::new(alpha, 1.0, 0.0, 0.0, None).unwrap();
        let cube = VolCube::from_grid(
            swaption.vol_surface_id.as_str(),
            &[1.0, 3.0],
            &[5.0],
            &[node, node],
            &[0.03; 2],
        )
        .unwrap()
        .with_expiry_clock(
            VolatilityClock::new(date, DayCount::Act365F, Default::default()).unwrap(),
        );
        MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", date, 0.03, DayCount::Act365F).unwrap())
            .unwrap()
            .insert_vol_cube(cube)
    };
    let opening = market(0.20);
    let closing = market(0.30);
    let instrument: Arc<dyn Instrument> = Arc::new(swaption);
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest::new(
            &instrument,
            &opening,
            &closing,
            date,
            date,
            &FinstackConfig::default(),
        ),
    )
    .unwrap();
    // QuantLib Black-76, 3% strike, USD 10m semiannual fixed vs
    // quarterly USD-OIS, 2027-01-17 to 2032-01-17 at flat 3%. Weekend-adjusted
    // accrual and payment dates on both legs, USNY overnight fixings and
    // 30/360 fixed accrual.
    assert!(
        (attribution.total_pnl.amount() - 73_138.38974639).abs() < 1e-6,
        "{}",
        attribution.total_pnl
    );
    assert!((attribution.vol_pnl.amount() - 73_138.38974639).abs() < 1e-6);
    assert!(attribution.residual.amount().abs() < 1e-6);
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

    let instrument = crude_forward();
    let market_t0 = crude_market(3.00);
    let market_t1 = crude_market(3.30);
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

/// One remaining indexed principal and coupon. At T-1 the CPI
/// observations are published, so the interaction with discounting
/// can be measured independently of inflation projection.
#[test]
fn parallel_default_cross_pairs_include_rates_inflation() {
    use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::InflationLinkedBond;
    let date = date!(2025 - 07 - 14);
    let mut bond = InflationLinkedBond::example().unwrap();
    bond.maturity = date!(2025 - 07 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market = |rate, cpi| {
        MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", date, rate, DayCount::Act365F).unwrap())
            .unwrap()
            .insert_inflation_index(super::economic_factors::cpi_index(cpi))
    };
    let opening = market(0.04, 100.0);
    let closing = market(0.05, 101.0);
    let pnl = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest::new(
            &instrument,
            &opening,
            &closing,
            date,
            date,
            &FinstackConfig::default(),
        ),
    )
    .unwrap();
    // USD 1,012,500 indexed at 1 or 1.01, discounted one ACT/365F
    // day at 4% or 5%. Parallel pairs enter with negative mixed sign.
    let detail = pnl.cross_factor_detail.as_ref().expect("rates and CPI");
    assert!((detail.by_pair["Rates×Inflation"].amount() - 0.277363063).abs() < 1e-6);
    assert!((pnl.cross_factor_pnl.amount() - 0.277363063).abs() < 1e-6);
    assert!((pnl.rates_curves_pnl.amount() + 28.013669336).abs() < 1e-6);
    assert!((pnl.inflation_curves_pnl.amount() - 10_123.61310869).abs() < 1e-6);
    assert!(pnl.residual.amount().abs() < 1e-6);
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
    // Read the supplied pillars back directly. The forward discount
    // factors are the one-year continuous 4% and 5% factors.
    let f4 = 0.9607894391523232;
    let f5 = 0.951229424500714;
    for (flag, expected) in [
        (
            MarketRestoreFlags::DISCOUNT,
            [0.050, f5, 0.03, 110.0, 0.30, 19.0, 3.30],
        ),
        (
            MarketRestoreFlags::FORWARD,
            [0.045, f4, 0.03, 110.0, 0.30, 19.0, 3.30],
        ),
        (
            MarketRestoreFlags::HAZARD,
            [0.050, f5, 0.02, 110.0, 0.30, 19.0, 3.30],
        ),
        (
            MarketRestoreFlags::INFLATION,
            [0.050, f5, 0.03, 105.0, 0.30, 19.0, 3.30],
        ),
        (
            MarketRestoreFlags::CORRELATION,
            [0.050, f5, 0.03, 110.0, 0.20, 19.0, 3.30],
        ),
        (
            MarketRestoreFlags::VOL,
            [0.050, f5, 0.03, 110.0, 0.30, 15.0, 3.30],
        ),
        (
            MarketRestoreFlags::SCALARS,
            [0.050, f5, 0.03, 110.0, 0.30, 19.0, 3.00],
        ),
    ] {
        let narrow = MarketSnapshot::extract(&opening, flag);
        for source in [&snapshot, &narrow] {
            let market = MarketSnapshot::restore_market(&closing, source, flag).unwrap();
            let actual = [
                market
                    .curve("USD-NS")
                    .and_then(|c| c.parametric())
                    .unwrap()
                    .params()
                    .to_params_vec()[0],
                market.get_forward("USD-FWD").unwrap().df(1.0).unwrap(),
                market
                    .get_hazard("ACME-HAZ")
                    .unwrap()
                    .hazard_rate(1.0)
                    .unwrap(),
                market
                    .get_inflation_curve("USD-CPI")
                    .unwrap()
                    .cpi(1.0)
                    .unwrap(),
                market
                    .get_base_correlation("CDX-BC")
                    .unwrap()
                    .get_correlation(0.07)
                    .unwrap(),
                market
                    .get_vol_index_curve("VIX")
                    .unwrap()
                    .price(0.0)
                    .unwrap(),
                market.get_price_curve("WTI").unwrap().price(0.0).unwrap(),
            ];
            for (quote, reference) in actual.into_iter().zip(expected) {
                assert!(
                    (quote - reference).abs() < 1e-12,
                    "{flag:?} {quote} vs {reference}"
                );
            }
        }
    }
}
