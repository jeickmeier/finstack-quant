//! Spread and rate risk of single-name CDS and options on them when every bump
//! refits the par spreads.
//!
//! The expected values come from an independent worksheet with quarterly
//! coupons, ACT/360 through maturity, the QuantLib US settlement calendar, a
//! three-day rebate, 40% recovery and daily midpoint default payments. Amounts
//! are USD per basis point on USD 10m.

use crate::instruments::test_support::credit;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionStrike, ProtectionStartConvention,
};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);
/// Midpoint against exact daily integration, and two residuals of 1e-8 per unit.
const SPREAD_TOLERANCE: f64 = 0.20;
/// Daily integration within a central difference in the discount curve.
const RATE_TOLERANCE: f64 = 1e-4;

fn discount_market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (3.0, 0.94),
            (5.0, 0.88),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new().insert(curve).unwrap()
}

/// Hazard curve fitted to par spreads, which every bump refits.
fn quoted_market() -> MarketContext {
    let market = discount_market();
    let hazard = credit::calibrated_hazard_curve_with_pillars(
        &market,
        AS_OF,
        "ACME-HAZARD",
        "ACME",
        "USD-OIS",
        &[(365, 100.0), (1095, 110.0), (1825, 120.0), (3650, 150.0)],
    )
    .unwrap();
    market.insert(hazard).unwrap()
}

/// The fitted intensities supplied directly, so a rate bump leaves them fixed.
fn direct_market() -> MarketContext {
    let hazard = HazardCurve::from_dates(
        "ACME-HAZARD",
        AS_OF,
        &[
            (date!(2026 - 01 - 01), 0.016854660893476),
            (date!(2028 - 01 - 01), 0.019432673045208),
            (date!(2029 - 12 - 31), 0.023031096705267),
            (date!(2034 - 12 - 30), 0.032104155498436),
        ],
        DayCount::Act365F,
        0.40,
        None,
    )
    .unwrap();
    discount_market().insert(hazard).unwrap()
}

fn cds(years: i32) -> CreditDefaultSwap {
    credit::cds_buy_protection(
        format!("CDS-{years}Y"),
        Money::new(10_000_000.0, Currency::USD).unwrap(),
        100.0,
        AS_OF,
        AS_OF.replace_year(2025 + years).unwrap(),
        "USD-OIS",
        "ACME-HAZARD",
    )
    .unwrap()
}

fn assert_measure(result: &ValuationResult, name: &str, expected: f64, tolerance: f64) {
    let actual = result.get_measures()[name];
    assert!(
        (actual - expected).abs() < tolerance,
        "{name}: {actual}, expected {expected}"
    );
}

/// Every key under `prefix` and no other, at its expected value.
fn assert_buckets(
    result: &ValuationResult,
    prefix: &str,
    expected: &[(&str, f64)],
    tolerance: f64,
) {
    let count = result
        .get_measures()
        .keys()
        .filter(|id| id.as_str().starts_with(prefix))
        .count();
    assert_eq!(count, expected.len(), "{prefix}");
    for (key, value) in expected {
        assert_measure(result, &format!("{prefix}{key}"), *value, tolerance);
    }
}

#[test]
fn spread_risk_is_reported_per_hazard_curve_and_quote_pillar() {
    let result = cds(5)
        .price_with_metrics(
            &quoted_market(),
            AS_OF,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            credit::pricing_options(),
        )
        .unwrap();
    for name in ["cs01", "cs01::ACME-HAZARD"] {
        assert_measure(&result, name, 4529.5879037115, SPREAD_TOLERANCE);
    }
    assert_measure(&result, "bucketed_cs01", 4529.5874120408, SPREAD_TOLERANCE);
    assert_buckets(
        &result,
        "bucketed_cs01::ACME-HAZARD::",
        &[
            ("1y", -4.3234701209),
            ("37m", -17.6348847234),
            ("61m", 4546.2592683074),
            ("122m", 5.2864985776),
        ],
        SPREAD_TOLERANCE,
    );
}

/// Rate risk by key, with the par spreads refitted and with fixed intensities.
#[test]
fn rate_risk_by_key_depends_on_whether_the_hazard_curve_is_refitted() {
    const KEYS: [&str; 11] = [
        "3m", "6m", "1y", "2y", "3y", "4y", "5y", "6y", "7y", "8y", "10y",
    ];
    let mut config = FinstackConfig::default();
    config
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({
                "dv01_buckets_years": [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.]
            }),
        )
        .unwrap();
    let (quoted, direct) = (quoted_market(), direct_market());
    for (market, years, dv01, total, buckets) in [
        (
            &quoted,
            5,
            -23.2333984673,
            -23.2333982449,
            [
                -0.2034898122,
                -0.4300601302,
                -1.6956759193,
                -3.7597957067,
                -5.3820383596,
                -6.8562158347,
                -4.9659825820,
                0.0194527920,
                0.0126856969,
                0.0205677241,
                0.0071538867,
            ],
        ),
        (
            &quoted,
            10,
            -183.7290814270,
            -183.7290745129,
            [
                -0.4019243749,
                -1.0478561450,
                -4.1619954901,
                -9.2459350137,
                -13.3556949107,
                -17.1086158918,
                -20.1626365820,
                -22.8186017147,
                -24.7609626245,
                -39.7053334769,
                -30.9595182886,
            ],
        ),
        (
            &direct,
            5,
            -24.9502846213,
            -24.9502842355,
            [
                -0.1093806159,
                0.0003758796,
                -0.9109168892,
                -2.7482549308,
                -7.1305895614,
                -12.2331813892,
                -1.8259193319,
                0.0075826033,
                0.0,
                0.0,
                0.0,
            ],
        ),
        (
            &direct,
            10,
            -243.6413581031,
            -243.6413465185,
            [
                -0.1093806159,
                0.0003758797,
                -0.9109168892,
                -2.7482549308,
                -7.1305895614,
                -12.2331813891,
                -25.6624277196,
                -40.2120660527,
                -43.3493967881,
                -69.8433535674,
                -41.4421548838,
            ],
        ),
    ] {
        let result = cds(years)
            .price_with_metrics(
                market,
                AS_OF,
                &[MetricId::Dv01, MetricId::BucketedDv01],
                credit::pricing_options().with_config(&config),
            )
            .unwrap();
        assert_measure(&result, "dv01", dv01, RATE_TOLERANCE);
        assert_measure(&result, "bucketed_dv01", total, RATE_TOLERANCE);
        let expected: Vec<_> = KEYS.into_iter().zip(buckets).collect();
        assert_buckets(
            &result,
            "bucketed_dv01::USD-OIS::",
            &expected,
            RATE_TOLERANCE,
        );
    }
}

/// The option worksheet integrates the clean exercise payment over a lognormal
/// spread with 128 Gauss-Legendre points, adds front-end losses and solves the
/// mean spread to the forward clean value. Delta is the hedge ratio for one basis
/// point, vega one volatility point and theta one day of variance. Spread gamma is
/// the second difference of 144,817.58058623, 148,736.56810924 and 152,688.20371892
/// at -1, 0 and +1 bp, over the squared decimal move.
#[test]
fn option_greeks_match_a_worksheet_that_refits_the_par_spreads() {
    let surface = VolSurface::flat(
        "CDSOPT-VOL",
        0.30,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )
    .unwrap();
    let option = CdsOption::builder()
        .id("CDSOPT-CALL-CORP-5Y".into())
        .strike(CdsOptionStrike::Spread(rust_decimal::Decimal::new(1, 2)))
        .option_type(finstack_quant_models::types::OptionType::Call)
        .expiry(date!(2025 - 06 - 30))
        .underlying_maturity(date!(2029 - 12 - 31))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .settlement(finstack_quant_valuations_core::instruments::SettlementType::Cash)
        .recovery_rate(0.4)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("ACME-HAZARD".into())
        .vol_surface_id("CDSOPT-VOL".into())
        .protection_start_convention(ProtectionStartConvention::Forward)
        .build()
        .unwrap();
    let result = option
        .price_with_metrics(
            &quoted_market().insert_surface(surface),
            AS_OF,
            &[
                MetricId::Delta,
                MetricId::SpreadGamma,
                MetricId::Vega,
                MetricId::Theta,
            ],
            credit::pricing_options(),
        )
        .unwrap();
    let value = result.value.amount();
    assert!((value - 148_736.56864786).abs() < 1.0, "value {value}");
    // Quadrature and US holidays allow 0.1 dollar on vega and theta. An error of 0.10
    // dollar in each price, weighted 1, 2 and 1, allows 4e7 on spread gamma.
    for (name, expected, tolerance) in [
        ("delta", 0.975991785966, 1e-5),
        ("spread_gamma", 3_264_808_667.77, 4e7),
        ("vega", 785.646347875, 0.1),
        ("theta", -65.502754988, 0.1),
    ] {
        assert_measure(&result, name, expected, tolerance);
    }
}
