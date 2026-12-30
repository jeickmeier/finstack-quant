//! Independent continuous and discrete controls for the same SPX market.

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::types::OptionMarketParams;
use finstack_quant_models::volatility::{
    get_surface_vol_clamped, variance_replication::carr_madan_forward_variance,
};
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df;
use finstack_quant_valuations_core::instruments::pricing::market_inputs::{
    resolve_optional_dividend_yield, scalar_price_amount,
};
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PendingVarianceInterval, project_pending_close_to_close,
};

fn spx() -> (VarianceSwap, MarketContext) {
    let fixture: GoldenFixture = serde_json::from_str(include_str!(
        "../../../data/pricing/quantlib/variance_swap/spx_variance_swap_1y_skew_quantlib.json"
    ))
    .expect("SPX golden");
    let pricing = fixture.pricing().expect("pricing body");
    let market = resolve_market(&pricing.market).expect("SPX snapshot");
    let envelope: InstrumentEnvelope =
        serde_json::from_value(pricing.instrument.clone()).expect("SPX contract");
    let InstrumentJson::VarianceSwap(swap) = envelope.instrument else {
        panic!("expected an equity variance swap")
    };
    assert_eq!(
        swap.start_date,
        parse_iso_date(&fixture.metadata.valuation_date).unwrap()
    );
    (swap, market)
}

#[test]
fn continuous_strip_matches_original_quantlib_log_contract() {
    // QuantLib 1.44 ReplicatingVarianceSwapEngine, variance_reference.cpp.
    // Strikes 10..600 at 0.0625, dk=5 for the wing extension. The original
    // tolerance covers the one-point strike spacing of the Finstack surface.
    const EXPECTED: f64 = 0.050_716_547_628_677_736;
    const ABS: f64 = 0.000_023_149_141_326_173_073;
    let (swap, market) = spx();
    let spot = scalar_price_amount(
        market.get_price(&swap.spot_id).unwrap(),
        swap.notional.currency(),
    )
    .unwrap();
    let dividend_yield =
        resolve_optional_dividend_yield(&market, swap.div_yield_id.as_ref()).unwrap();
    let surface = market.get_surface(&swap.vol_surface_id).unwrap();
    let time_to_expiry = swap
        .day_count
        .year_fraction(swap.start_date, swap.maturity, Default::default())
        .unwrap();
    assert_eq!(time_to_expiry, 1.0);
    assert_eq!(spot, 100.0);
    assert_eq!(dividend_yield, 0.0);
    let df = market
        .get_discounting(&swap.discount_curve_id)
        .unwrap()
        .df_between_dates(swap.start_date, swap.maturity)
        .unwrap();
    let rate = zero_rate_from_df(df, time_to_expiry, "SPX strip").unwrap();
    assert!((rate - 0.04).abs() <= 1e-15);
    let actual = carr_madan_forward_variance(
        surface.secondary_values(),
        104.081_077_419_238_82, // forward from the QuantLib reference run
        rate,
        time_to_expiry,
        |time, strike| get_surface_vol_clamped(&surface, time, strike),
        |strike, volatility, option_type| {
            bs_price(&OptionMarketParams {
                spot,
                strike,
                rate,
                dividend_yield,
                volatility,
                time_to_expiry,
                option_type,
            })
        },
    )
    .expect("continuous SPX replication");
    assert!((actual - EXPECTED).abs() <= ABS, "{actual}");
}

#[test]
fn dated_spx_intervals_match_independent_calendar_and_moments() {
    // Isolate the return projection from strike quadrature by feeding the
    // independent endpoint integrals through the production interval API.
    let (swap, _) = spx();
    let dates = swap.observation_dates().unwrap();
    let rows = include_str!("../../../data/valuations/spx_variance_intervals.csv")
        .lines()
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(dates.len(), 252);
    assert_eq!(rows.len(), 251);
    let mut intervals = Vec::new();
    let mut expected = Vec::new();
    let mut previous = 0.0;
    for (pair, row) in dates.windows(2).zip(rows) {
        let [start, end, cumulative, _, carry, square]: [&str; 6] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        assert_eq!(pair[0], parse_iso_date(start).unwrap());
        assert_eq!(pair[1], parse_iso_date(end).unwrap());
        let current = cumulative.parse().unwrap();
        intervals.push(
            PendingVarianceInterval::strip(carry.parse().unwrap(), previous, current).unwrap(),
        );
        expected.push(square.parse::<f64>().unwrap());
        previous = current;
    }
    let pending = project_pending_close_to_close(&intervals, swap.annualization_factor()).unwrap();
    let moments = pending.interval_squared_returns().unwrap();
    assert_eq!(moments.len(), expected.len());
    for (i, (actual, target)) in moments.iter().zip(expected).enumerate() {
        // Rounding each cumulative integral to binary64 can cost up to
        // 3.5e-18 per endpoint before subtraction and projection.
        assert!((actual - target).abs() <= 2e-17, "{}: {actual}", dates[i]);
    }
    // Decimal summation of the independent 251 dated second moments.
    // Both values allow for endpoint rounding before forming increments.
    assert!((pending.annualized_variance().unwrap() - 0.050_919_718_909_237_986).abs() < 1e-14);
    let equal = project_pending_close_to_close(&intervals, 251.0).unwrap();
    assert!((equal.annualized_variance().unwrap() - 0.050_717_656_532_614_03).abs() < 1e-14);
}

#[test]
fn strip_increments_require_resolved_nonnegative_variation() {
    // At 1/32 the spacing above is 2^-57. Two one-ulp uncertainty
    // intervals touch at two steps, and separate at three steps.
    for end in [0.031, 0.03125, 0.031250000000000014, f64::INFINITY] {
        assert!(PendingVarianceInterval::strip(0.0, 0.03125, end).is_err());
    }
    let resolved = PendingVarianceInterval::strip(0.0, 0.03125, 0.03125000000000002).unwrap();
    let zero = PendingVarianceInterval::strip(0.0, 0.0, 0.0).unwrap();
    let summary = project_pending_close_to_close(&[zero, resolved], 252.0).unwrap();
    // With zero carry the extra squared mean rounds away at this scale.
    assert_eq!(
        summary.interval_squared_returns().unwrap(),
        [0.0, 2.081_668_171_172_168_5e-17]
    );
}

#[test]
fn flat_spx_projection_preserves_holiday_gaps_and_annualization() {
    // Separate flat 20% contract. Offline Decimal with 70 digits, summing
    // 0.04 dt + (0.02 dt)^2 on the independent ACT/365F intervals. Allow
    // 1e-14 for binary64 discount interpolation and log carry.
    let (mut swap, market) = spx();
    swap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let actual = swap
        .seasoned_expected_variance(&market, swap.start_date)
        .unwrap();
    assert!(
        (actual - 0.040_161_560_048_415_83).abs() < 1e-14,
        "{actual}"
    );
}
