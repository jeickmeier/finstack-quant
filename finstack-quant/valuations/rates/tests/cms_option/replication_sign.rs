//! CMS static replication against independent lognormal density integration.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_rates::cms_option::CmsOption;
use finstack_quant_valuations_rates::cms_option::replication_pricer::CmsReplicationPricer;
use rust_decimal::Decimal;
use time::Month;

fn single_curve_market(as_of: Date, v: f64) -> MarketContext {
    let mut mkt = MarketContext::new();

    mkt = mkt
        .insert(
            DiscountCurve::builder(CurveId::new("USD-FLAT"))
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([
                    (0.0, 1.0),
                    (0.25, 0.9925280548191384),
                    (0.5, 0.9851119396030626),
                    (1.0, 0.9704455335485082),
                    (2.0, 0.9417645335842487),
                    (3.0, 0.9139311852712282),
                    (5.0, 0.8607079764250578),
                    (7.0, 0.8105842459701871),
                    (10.0, 0.7408182206817179),
                    (12.0, 0.697676326071031),
                    (15.0, 0.6376281516217733),
                    (20.0, 0.5488116360940264),
                    (30.0, 0.4065696597405991),
                ])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");

    // Flat vol surface
    let strikes = vec![
        0.005, 0.01, 0.015, 0.02, 0.025, 0.03, 0.035, 0.04, 0.05, 0.06, 0.07, 0.08, 0.10,
    ];
    let expiries = vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0];
    let flat_row = vec![v; strikes.len()];
    let mut builder = VolSurface::builder(CurveId::new("USD-FLAT-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&flat_row);
    }
    mkt = mkt.insert_surface(builder.build().unwrap());
    mkt
}

/// Create a single-period CMS option using the single-curve market.
fn single_curve_cms(
    fixing: Date,
    payment: Date,
    strike_rate: f64,
    cms_tenor_years: u32,
    option_type: OptionType,
) -> CmsOption {
    CmsOption {
        id: InstrumentId::new("CMS-TEST"),
        strike: Decimal::try_from(strike_rate).expect("valid strike"),
        cms_tenor: Tenor::new(cms_tenor_years, TenorUnit::Years).expect("CMS tenor"),
        fixing_dates: vec![fixing],
        payment_dates: vec![payment],
        accrual_fractions: vec![1.0],
        option_type,
        notional: Money::new(1.0, Currency::USD).expect("valid money fixture"),
        day_count: DayCount::Act365F,
        index_id: Some(finstack_quant_core::types::IndexId::new("USD-LIBOR-3M")),
        cms_fixing_index_id: None,
        swap_fixed_frequency: Some(Tenor::semi_annual()),
        swap_float_frequency: Some(Tenor::quarterly()),
        swap_fixed_day_count: Some(DayCount::Act365F),
        swap_float_day_count: Some(DayCount::Act365F),
        // Both legs use the same "USD-FLAT" curve so the single-curve path is taken.
        discount_curve_id: CurveId::new("USD-FLAT"),
        forward_curve_id: CurveId::new("USD-FLAT"),
        vol_surface_id: CurveId::new("USD-FLAT-VOL"),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Price a `CmsOption` using `CmsReplicationPricer` directly.
fn replication_price(inst: &CmsOption, mkt: &MarketContext, as_of: Date) -> f64 {
    CmsReplicationPricer
        .price_dyn(inst, mkt, as_of)
        .expect("replication pricing should succeed")
        .value
        .amount()
}

/// Both payoff sides require the unit OTM hedge at a positive derivative jump.
/// A regular positive hedge outside binary64 must fail the entire replication.
fn assert_unrepresentable_jump(inst: &CmsOption, mkt: &MarketContext, as_of: Date) {
    let error = CmsReplicationPricer
        .price_dyn(inst, mkt, as_of)
        .expect_err("unrepresentable Black hedge premium");
    assert!(
        error
            .to_string()
            .contains("Black-76 premium is outside the representable range"),
        "{error}"
    );
}

// Offline Hagan (2003), eqs. 2.7–2.9. Integrated the lognormal density
// directly, split at the strike, over ±12 standard deviations (adaptive
// Gauss–Legendre, 1e-13). Each row holds the strike, call and put PV in
// USD for unit accrual and notional. The 3% OIS curve is ACT/365F.
// At one year and K=1e-5, d2 exceeds 39.9. The mandatory OTM put
// underflows for both calls and puts. The same density integral gives
// the quoted values at the representable half-basis-point strike.
#[test]
fn replication_matches_independent_density_across_strikes_and_payment_lags() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    for (year, tenor, vol, month, rows) in [
        (
            2026,
            10,
            0.2,
            Month::April,
            [
                (-0.01, 0.03891909880163957, 0.0),
                (0.0, 0.029286164990288986, 0.0),
                (5e-5, 0.029238000321232187, 0.0),
                (0.02, 0.010051931526317429, 3.163415872963457e-5),
                (0.03, 0.0025223765510767123, 0.002135012994839513),
                (0.04, 0.0002641675888235918, 0.009509737843936987),
                (0.15, 1.5136914975555429e-18, 0.11520784217996992),
            ],
        ),
        (
            2026,
            10,
            0.2,
            Month::December,
            [
                (-0.01, 0.03812282596890227, 0.0),
                (0.0, 0.028681154393006086, 0.0),
                (5e-5, 0.028633946035126555, 0.0),
                (0.02, 0.009829080891169245, 3.1269649955536266e-5),
                (0.03, 0.0024580799780518953, 0.0021019403127343693),
                (0.04, 0.00025606805908263584, 0.009341599969661298),
                (0.15, 1.3679204544241483e-18, 0.11294391924543672),
            ],
        ),
        (
            2030,
            20,
            0.8,
            Month::April,
            [
                (-0.01, 0.17694204250198461, 0.0),
                (0.0, 0.16839909882776477, 0.0),
                (1e-5, 0.16839055620476032, 3.206697255418165e-10),
                (0.02, 0.15828819306815423, 0.00697498158882907),
                (0.03, 0.15484408932310076, 0.01207382151799549),
                (0.04, 0.15181679788295374, 0.017589473752068263),
                (0.15, 0.129230507995201, 0.08897556428073358),
            ],
        ),
        (
            2030,
            20,
            0.8,
            Month::December,
            [
                (-0.01, 0.09079382232659905, 0.0),
                (0.0, 0.08242049909579668, 0.0),
                (1e-5, 0.08241212610928435, 3.367184330110149e-10),
                (0.02, 0.07298013791723786, 0.007306285283045906),
                (0.03, 0.0699378096233462, 0.012637280219956621),
                (0.04, 0.06732473047487296, 0.018397524302285747),
                (0.15, 0.0493842209445407, 0.09256357031077937),
            ],
        ),
    ] {
        let fixing = Date::from_calendar_date(year, Month::January, 2).unwrap();
        let payment = Date::from_calendar_date(year, month, 2).unwrap();
        let market = single_curve_market(as_of, vol);
        if year == 2026 {
            // Direct-density call PVs at K=1e-5 are 0.029276532056477633
            // (April) and 0.028671712721430185 (December). The jump still
            // requires an independently representable Black unit premium.
            for kind in [OptionType::Call, OptionType::Put] {
                let inst = single_curve_cms(fixing, payment, 1e-5, tenor, kind);
                assert_unrepresentable_jump(&inst, &market, as_of);
            }
        }
        for (strike, call, put) in rows {
            for (kind, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let inst = single_curve_cms(fixing, payment, strike, tenor, kind);
                let actual = replication_price(&inst, &market, as_of);
                assert!(
                    (actual - expected).abs() < 2e-9,
                    "{year} {month:?} K={strike} {kind:?}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn replication_zero_volatility_preserves_intrinsic_for_itm_and_sub_bp_strikes() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let fixing = Date::from_calendar_date(2026, Month::January, 2).unwrap();
    let payment = Date::from_calendar_date(2026, Month::April, 2).unwrap();
    for vol in [0.0, 1e-8] {
        let market = single_curve_market(as_of, vol);
        // Zero-variance limit of the same density, discounted to the valuation date.
        for (strike, call, put) in [
            (-0.01, 0.03874975778979744, 0.0),
            (0.0, 0.029116823978446848, 0.0),
            (1e-5, 0.029107191044635498, 0.0),
            (0.02, 0.009850956355745656, 0.0),
            (0.03, 0.00021802254439506379, 0.0),
            (0.04, 0.0, 0.009414911266955532),
        ] {
            for (kind, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let inst = single_curve_cms(fixing, payment, strike, 10, kind);
                if vol > 0.0 && strike > 0.0 {
                    // Even the nearest positive strike in this panel is more
                    // than 700,000 standard deviations from the forward.
                    assert_unrepresentable_jump(&inst, &market, as_of);
                } else {
                    assert!((replication_price(&inst, &market, as_of) - expected).abs() < 1e-10);
                }
            }
        }
    }
}

#[test]
fn tiny_positive_volatility_keeps_the_atm_replication_jump() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let fixing = Date::from_calendar_date(2026, Month::January, 2).unwrap();
    let payment = Date::from_calendar_date(2026, Month::April, 2).unwrap();
    let market = single_curve_market(as_of, 1e-8);
    // QuantLib Fed schedule from 2026-01-06 to 2036-01-07 and ACT/365F
    // par rate. Direct normal-density integration of the weighted payoff
    // over ±12 standard deviations, split at zero (SciPy adaptive quadrature).
    for (kind, expected) in [
        (OptionType::Call, 1.161_593_217_910_451_8e-10),
        (OptionType::Put, 1.161_593_214_835_457_6e-10),
    ] {
        let inst = single_curve_cms(fixing, payment, 0.030_226_330_366_910_78, 10, kind);
        let actual = replication_price(&inst, &market, as_of);
        assert!((actual - expected).abs() < 1e-14, "{kind:?} {actual}");
    }
}

#[test]
fn replication_cap_floor_prices_share_one_cms_forward_across_strikes() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let fixing = Date::from_calendar_date(2030, Month::January, 2).unwrap();
    let payment = Date::from_calendar_date(2030, Month::April, 2).unwrap();
    let market = single_curve_market(as_of, 0.5);
    // The same 20Y forward underlies both sides. Bound each leg separately
    // so parity errors cannot offset and the implied rate stays within 1e-9.
    for (strike, call, put) in [
        (1e-5, 0.04667650489717607, 1.7178050927671328e-17),
        (0.01, 0.03911755937637125, 0.0009754552097408096),
        (0.03, 0.02968840402557735, 0.008632187207386564),
        (0.06, 0.02178730739209534, 0.026359921596564032),
        (0.15, 0.011341898606736405, 0.09280100587918352),
    ] {
        for (kind, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
            let inst = single_curve_cms(fixing, payment, strike, 20, kind);
            assert!((replication_price(&inst, &market, as_of) - expected).abs() < 2e-10);
        }
    }
}
