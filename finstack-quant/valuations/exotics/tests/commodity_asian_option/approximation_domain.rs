//! Approximation-domain qualification for commodity Asian options (Follow-up #20).
//!
//! Independently qualifies the shared discrete Asian kernel
//! (`asian_option_price`) and the distinct `AsianGeometricBS` /
//! `AsianTurnbullWakeman` registry routes across:
//! - Long averaging windows (12M contango, 24M backwardation)
//! - Nonflat forward curves
//! - Seasoned effective strikes (including `K* <= 0` linear call / zero put)
//! - Exact geometric Kemna–Vorst and single-fixing Black-76 reductions
//! - Deterministic zero-volatility reductions
//! - Model-key mismatch and invalid fixing refusals
//!
//! Numerical targets were prepared offline under the single-Brownian-factor
//! discrete lognormal law documented in `VALUATIONS-FX-AND-EXOTICS-COMMODITY-ASIAN`.

use super::fixture_price;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::{
    CommodityAsianGeometricPricer, CommodityAsianOption, CommodityAsianTurnbullWakemanPricer,
};
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("month"), day).expect("date")
}

#[test]
fn doc_reference_seasoned_geometric_and_arithmetic_asian() {
    // COMMODITY-ASIAN independent calculation:
    // obs=[68], proj=[(0.25, 75), (0.75, 92)], sig=0.35, K=80, qty=600, df=0.984.
    let qty = 600.0;
    let geo = qty
        * fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            80.0,
            0.35,
            0.984,
            &[68.0],
            &[(0.25, 75.0), (0.75, 92.0)],
        )
        .expect("geometric call");
    let tw = qty
        * fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            0.35,
            0.984,
            &[68.0],
            &[(0.25, 75.0), (0.75, 92.0)],
        )
        .expect("arithmetic TW call");
    assert!(
        (geo - 1_827.014_796_295_219_4).abs() < 1e-8,
        "geometric call={geo}"
    );
    assert!(
        (tw - 2_491.857_910_675_996_7).abs() < 1e-8,
        "turnbull-wakeman call={tw}"
    );
}

#[test]
fn long_window_contango_and_backwardation_domain_checks() {
    // 12-month contango forward curve: F_k = 70 + 2*k, t_k = (k+1)/12, sig=0.30, K=80, df=0.95.
    let contango_12m: Vec<(f64, f64)> = (0..12)
        .map(|i| ((i + 1) as f64 / 12.0, 70.0 + 2.0 * i as f64))
        .collect();
    let tw_12m = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        80.0,
        0.30,
        0.95,
        &[],
        &contango_12m,
    )
    .expect("12m contango TW call");
    let geo_12m = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        80.0,
        0.30,
        0.95,
        &[],
        &contango_12m,
    )
    .expect("12m contango geo call");
    assert!(
        (tw_12m - 6.296_350_585_882_227).abs() < 1e-10,
        "tw_12m={tw_12m}"
    );
    assert!(
        (geo_12m - 5.624_742_204_006_114).abs() < 1e-10,
        "geo_12m={geo_12m}"
    );
    // Jensen's inequality: arithmetic average >= geometric average, so call_arith >= call_geo.
    assert!(tw_12m > geo_12m);

    // 24-month backwardation forward curve: F_k = 100 - k, t_k = (k+1)/12, sig=0.25, K=90, df=0.92.
    let back_24m: Vec<(f64, f64)> = (0..24)
        .map(|i| ((i + 1) as f64 / 12.0, 100.0 - i as f64))
        .collect();
    let tw_24m_put = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        90.0,
        0.25,
        0.92,
        &[],
        &back_24m,
    )
    .expect("24m backwardation TW put");
    let geo_24m_put = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Put,
        90.0,
        0.25,
        0.92,
        &[],
        &back_24m,
    )
    .expect("24m backwardation geo put");
    assert!(
        (tw_24m_put - 7.411_879_315_499_104).abs() < 1e-10,
        "tw_24m_put={tw_24m_put}"
    );
    assert!(
        (geo_24m_put - 8.141_972_922_696_581).abs() < 1e-10,
        "geo_24m_put={geo_24m_put}"
    );
    assert!(geo_24m_put > tw_24m_put);
}

#[test]
fn seasoned_nonpositive_effective_strike_reduces_to_linear_call_and_zero_put() {
    // obs=[100, 110], proj=[(0.5, 80)], K=60 -> n*K - sum(obs) = 180 - 210 = -30 <= 0.
    let call = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        60.0,
        0.35,
        0.97,
        &[100.0, 110.0],
        &[(0.5, 80.0)],
    )
    .expect("linear call");
    let put = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        60.0,
        0.35,
        0.97,
        &[100.0, 110.0],
        &[(0.5, 80.0)],
    )
    .expect("zero put");
    assert!((call - 35.566_666_666_666_67).abs() < 1e-12, "call={call}");
    assert_eq!(put, 0.0);
}

#[test]
fn deterministic_zero_vol_and_single_fixing_reductions() {
    // Zero-vol deterministic reduction.
    let det_tw = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        75.0,
        0.0,
        0.984,
        &[68.0],
        &[(0.25, 75.0), (0.75, 92.0)],
    )
    .expect("det tw");
    let det_geo = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        75.0,
        0.0,
        0.984,
        &[68.0],
        &[(0.25, 75.0), (0.75, 92.0)],
    )
    .expect("det geo");
    assert!((det_tw - 3.28).abs() < 1e-12, "det_tw={det_tw}");
    assert!(
        (det_geo - 2.662_371_957_680_659).abs() < 1e-12,
        "det_geo={det_geo}"
    );

    // Single fixing reduces both arithmetic and geometric to exact Black-76.
    let single_tw = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        80.0,
        0.30,
        0.98,
        &[],
        &[(0.5, 85.0)],
    )
    .expect("single tw");
    let single_geo = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        80.0,
        0.30,
        0.98,
        &[],
        &[(0.5, 85.0)],
    )
    .expect("single geo");
    let expected_single = 9.555_269_474_199_639;
    assert!((single_tw - expected_single).abs() < 1e-12);
    assert!((single_geo - expected_single).abs() < 1e-12);
}

#[test]
fn commodity_asian_model_keys_reject_mismatched_averaging_method() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 4, 2);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let fwd = PriceCurve::builder("WTI-FWD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 75.0), (1.0, 80.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let vol = VolSurface::from_grid(
        "WTI-VOL",
        &[0.1, 1.0],
        &[50.0, 100.0],
        &[0.30; 4],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("vol");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd")
        .insert_surface(vol);

    let arith = CommodityAsianOption::builder()
        .id(InstrumentId::new("ASIAN-ARITH"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .averaging_method(AveragingMethod::Arithmetic)
        .strike(75.0)
        .quantity(100.0)
        .fixing_dates(vec![date(2025, 2, 3), date(2025, 3, 3), expiry])
        .expiry(expiry)
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("WTI-VOL"))
        .day_count(DayCount::Act365F)
        .build()
        .expect("arith option");

    let mut geom = arith.clone();
    geom.id = InstrumentId::new("ASIAN-GEOM");
    geom.averaging_method = AveragingMethod::Geometric;

    assert_eq!(arith.default_model(), ModelKey::AsianTurnbullWakeman);
    assert_eq!(geom.default_model(), ModelKey::AsianGeometricBS);

    assert!(
        CommodityAsianGeometricPricer
            .price_dyn(&arith, &market, as_of)
            .is_err()
    );
    assert!(
        CommodityAsianTurnbullWakemanPricer
            .price_dyn(&geom, &market, as_of)
            .is_err()
    );
    assert!(
        CommodityAsianTurnbullWakemanPricer
            .price_dyn(&arith, &market, as_of)
            .is_ok()
    );
    assert!(
        CommodityAsianGeometricPricer
            .price_dyn(&geom, &market, as_of)
            .is_ok()
    );
}

#[test]
fn numerical_refusals_reject_negative_geometric_fixing_and_zero_forward() {
    assert!(
        fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            80.0,
            0.30,
            0.98,
            &[-5.0],
            &[(0.5, 80.0)],
        )
        .is_err()
    );
    assert!(
        fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            0.30,
            0.98,
            &[],
            &[(0.5, 0.0)],
        )
        .is_err()
    );
    assert!(
        fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            -0.1,
            0.98,
            &[],
            &[(0.5, 80.0)],
        )
        .is_err()
    );
}
