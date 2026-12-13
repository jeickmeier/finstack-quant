//! Metrics tests for commodity swaptions.
//!
//! Exercises the registered-but-previously-untested rate-risk calculators:
//! `Dv01` and `BucketedDv01`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_exotics::EXOTICS;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_swaption::CommoditySwaption;
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;

/// Build a NG commodity swaption (1y pay-fixed receiver schedule) plus its
/// market: a discount curve, a price (forward) curve, and a flat vol surface.
fn ng_swaption() -> (CommoditySwaption, MarketContext, Date) {
    let as_of = date(2025, 1, 1);

    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);
    let price_curve = flat_price_curve("NG-FORWARD", as_of, 3.50, 2.0);
    let vol_surface = flat_vol_surface("NG-VOL", &[0.25, 0.5, 1.0, 2.0], &[2.0, 3.5, 5.0], 0.30);

    let market = MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface);

    let swaption = CommoditySwaption::builder()
        .id(InstrumentId::new("NG-SWAPTION-METRICS"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .expiry(date(2025, 6, 15))
        .underlying_start_date(date(2025, 7, 1))
        .underlying_maturity(date(2026, 6, 30))
        .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .fixed_price(3.50)
        .quantity(10_000.0)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
        .build()
        .expect("should build");
    (swaption, market, as_of)
}

/// `Dv01` and `BucketedDv01` are registered but were previously unexercised.
/// Both must compute to finite values and the bucketed aggregate must reconcile
/// with the parallel DV01.
#[test]
fn test_commodity_swaption_dv01_and_bucketed_dv01() -> finstack_quant_core::Result<()> {
    let registry = EXOTICS.metrics();
    let (swaption, market, as_of) = ng_swaption();
    let pv = swaption.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(swaption),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let res = registry.compute(&[MetricId::Dv01, MetricId::BucketedDv01], &mut ctx)?;
    let dv01 = *res.get(&MetricId::Dv01).expect("dv01");
    let bucketed = *res.get(&MetricId::BucketedDv01).expect("bucketed_dv01");

    assert!(dv01.is_finite(), "DV01 should be finite, got {dv01}");
    assert!(
        bucketed.is_finite(),
        "BucketedDv01 aggregate should be finite, got {bucketed}"
    );
    assert!(
        (bucketed - dv01).abs() <= 1.0 + 0.05 * dv01.abs(),
        "BucketedDv01 ({bucketed}) should reconcile with parallel DV01 ({dv01})"
    );

    Ok(())
}

#[test]
fn commodity_swaption_zero_vol_greeks_are_unavailable_and_the_regular_limit_matches_price_shifts()
-> finstack_quant_core::Result<()> {
    use finstack_quant_valuations_core::instruments::{
        GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
    };
    let request = OptionGreeksRequest {
        greek: OptionGreekKind::Delta,
        base_pv: None,
        bumps: GreekBumps::default(),
    };
    for kind in [OptionType::Call, OptionType::Put] {
        for f in [2.0, 3.5, 5.0] {
            for quote_vol in [false, true] {
                let (mut option, base_market, as_of) = ng_swaption();
                option.option_type = kind;
                option
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = quote_vol.then_some(0.0);
                let market = base_market
                    .clone()
                    .insert(flat_price_curve("NG-FORWARD", as_of, f, 2.0))
                    .expect("insert market curve")
                    .insert_surface(flat_vol_surface(
                        "NG-VOL",
                        &[0.5, 1.0],
                        &[2.0, 3.5, 5.0],
                        0.0,
                    ));
                // Pin the exact resolved forward for the documented ATM policy,
                // avoiding floating point noise in the weighted average.
                if f == 3.5 {
                    option.fixed_price = option.forward_swap_rate(&market, as_of)?;
                }
                let greeks = option.option_greeks(&market, as_of, &request)?;
                assert!(greeks.delta.is_none() && greeks.gamma.is_none() && greeks.vega.is_none());
                if f != 3.5 {
                    let up_market = market
                        .clone()
                        .insert(flat_price_curve("NG-FORWARD", as_of, f + 0.0001, 2.0))
                        .expect("insert market curve");
                    let down_market = market
                        .clone()
                        .insert(flat_price_curve("NG-FORWARD", as_of, f - 0.0001, 2.0))
                        .expect("insert market curve");
                    let price_delta =
                        |option: &CommoditySwaption| -> finstack_quant_core::Result<f64> {
                            Ok((option.value(&up_market, as_of)?.amount()
                                - option.value(&down_market, as_of)?.amount())
                                / 0.0002)
                        };
                    let fd = price_delta(&option)?;
                    // At this extreme the price slope still has its economic limit,
                    // but the nonzero gamma and vega cannot fit in a complete bundle.
                    option
                        .instrument_pricing_overrides
                        .market_quotes
                        .implied_volatility = Some(1e-10);
                    assert!((price_delta(&option)? - fd).abs() < 1e-4);
                    assert!(option.option_greeks(&market, as_of, &request).is_err());

                    // At 3% vol both forwards are still over 17 standard deviations
                    // from the strike, and all three Greeks remain representable.
                    option
                        .instrument_pricing_overrides
                        .market_quotes
                        .implied_volatility = Some(0.03);
                    let limit = option
                        .option_greeks(&market, as_of, &request)?
                        .delta
                        .expect("regular delta");
                    assert!((limit - fd).abs() < 1e-4, "regular limit={limit}, fd={fd}");
                }
            }
        }
    }
    Ok(())
}
