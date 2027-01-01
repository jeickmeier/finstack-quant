//! Public source-aware risk regressions for the production audit.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations::instruments::fx::NdfQuoteConvention;
use finstack_quant_valuations::instruments::fx::fx_forward::FxForward;
use finstack_quant_valuations::instruments::fx::fx_option::FxOption;
use finstack_quant_valuations::instruments::fx::fx_spot::FxSpot;
use finstack_quant_valuations::instruments::fx::ndf::Ndf;
use finstack_quant_valuations::instruments::{Instrument, OptionGreeksProvider, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use std::sync::Arc;
use time::macros::date;

fn market() -> MarketContext {
    let as_of = date!(2025 - 01 - 01);
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("FX quote");
    let mut market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));
    for id in ["USD-OIS", "EUR-OIS"] {
        market = market
            .insert(
                DiscountCurve::builder(id)
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (10.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
    }
    market.insert_surface(
        VolSurface::builder("EURUSD-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 1.5])
            .secondary_values(&[1.0, 1.4])
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2])
            .build()
            .expect("surface"),
    )
}

#[test]
fn fx01_follows_active_spot_and_forward_overrides() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let market = market();
    let mut forward = FxForward::example().expect("forward");
    forward.maturity = maturity;
    forward.notional = Money::from((100_i64, Currency::EUR));
    forward.contract_rate = 1.0;
    forward.quoted_spot = Some(1.1);
    let mut spot = FxSpot::builder()
        .id("SPOT".into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .notional(Money::from((1_i64, Currency::EUR)))
        .contract_rate(1.0)
        .quoted_spot(1.1)
        .settlement_date(maturity)
        .build()
        .expect("valid FX spot");
    spot.notional = Money::from((100_i64, Currency::EUR));
    let ndf = Ndf::builder()
        .id("NDF".into())
        .base_currency(Currency::EUR)
        .settlement_currency(Currency::USD)
        .fixing_date(date!(2025 - 12 - 30))
        .maturity(maturity)
        .notional(Money::from((100_i64, Currency::EUR)))
        .contract_rate(1.0)
        .quote_convention(NdfQuoteConvention::SettlementPerBase)
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id_opt(Some("EUR-OIS".into()))
        .quoted_forward_opt(Some(1.1))
        .build()
        .expect("NDF");
    for instrument in [&forward as &dyn Instrument, &spot, &ndf] {
        let result = instrument
            .price_with_metrics(&market, as_of, &[MetricId::Fx01], PricingOptions::default())
            .expect("risk");
        assert!(
            (result.get_measures()["fx01"] - 1.1).abs() < 1e-10,
            "{}: {:?}",
            instrument.id(),
            result.get_measures()
        );
    }
    // The recorded fixing replaces the quote from its own date, not before.
    let mut fixed = ndf;
    fixed.observed_fixing = Some(1.1);
    for (date, expected) in [(as_of, 1.1), (fixed.fixing_date, 0.0)] {
        let result = fixed
            .price_with_metrics(&market, date, &[MetricId::Fx01], PricingOptions::default())
            .expect("observed fixing risk");
        assert!(
            (result.get_measures()["fx01"] - expected).abs() < 1e-10,
            "{date}"
        );
    }

    let bare = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve");
    for (instrument, date, expected) in [
        (&forward as &dyn Instrument, as_of, 1.1),
        (&spot, as_of, 1.1),
        (&fixed, fixed.fixing_date, 0.0),
    ] {
        let result = instrument
            .price_with_metrics(&bare, date, &[MetricId::Fx01], PricingOptions::default())
            .expect("override requires no FX matrix");
        assert!((result.get_measures()["fx01"] - expected).abs() < 1e-10);
    }
}

#[test]
fn equity_scalar_volatility_risk_is_separate_from_source_nodes() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    let as_of = date!(2025 - 01 - 01);
    let mut option = EquityOption::example().expect("option");
    option.expiry = date!(2026 - 01 - 01);
    option.strike = 120.0;
    option.spot_id = "EQ-SPOT".into();
    option.vol_surface_id = "EQ-VOL".into();
    option.div_yield_id = None;
    let bare = market().insert_price(
        "EQ-SPOT",
        MarketScalar::unitless(100.0).expect("valid scalar"),
    );
    let quoted = bare.clone().insert_surface(
        VolSurface::builder("EQ-VOL")
            .expiry_clock(act365f_clock(as_of))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0])
            .secondary_values(&[120.0])
            .row(&[0.2])
            .build()
            .expect("surface"),
    );
    let metrics = [
        MetricId::Vega,
        MetricId::Vanna,
        MetricId::Volga,
        MetricId::BucketedVega,
    ];
    let reference = option
        .price_with_metrics(&quoted, as_of, &metrics, PricingOptions::default())
        .expect("surface risk");
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    let scalar_metrics = [MetricId::Vega, MetricId::Vanna, MetricId::Volga];
    for market in [&quoted, &bare] {
        let actual = option
            .price_with_metrics(market, as_of, &scalar_metrics, PricingOptions::default())
            .expect("scalar risk");
        for key in ["vega", "vanna", "volga"] {
            assert!(reference.get_measures()[key].abs() > 1e-6);
            assert!(
                (reference.get_measures()[key] - actual.get_measures()[key]).abs() < 1e-8,
                "{key}"
            );
        }
        // Record 11 §7: scalar implied-vol overrides have no grid bucket series
        // or BucketedVegaResidual.
        assert!(
            !actual.get_measures().contains_key("bucketed_vega_residual"),
            "BucketedVegaResidual must be unavailable on scalar override"
        );
        let err = option
            .price_with_metrics(
                market,
                as_of,
                &[MetricId::BucketedVega],
                PricingOptions::default(),
            )
            .expect_err("bucketed vega must be unavailable on scalar override");
        assert!(
            err.to_string().contains("not applicable"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn touch_vega_follows_the_active_scalar_quote() {
    use finstack_quant_valuations::instruments::fx::fx_touch_option::FxTouchOption;
    let as_of = date!(2025 - 01 - 01);
    let market = market();
    let mut option = FxTouchOption::example().expect("touch");
    option.monitoring_start_date = Some(as_of);
    option.expiry = date!(2026 - 01 - 01);
    let expected = option
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .expect("surface risk")
        .get_measures()["vega"];
    assert!(expected.abs() > 1e-6);
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    let actual = option
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .expect("scalar risk")
        .get_measures()["vega"];
    assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.0);
    // USD 1m down one-touch at 1.05, paid at expiry, spot 1.10,
    // zero carry. Offline first-passage value at 1% less zero at 0%.
    let expected = 3.364_605_499_403_588;
    let actual = option
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .expect("zero-vol forward difference")
        .get_measures()["vega"];
    assert!((actual - expected).abs() < 1e-8);
}

#[test]
fn analytical_barrier_price_and_risk_use_the_active_quote() {
    use finstack_quant_core::{market_data::scalars::MarketScalar, types::BarrierType};
    use finstack_quant_valuations::instruments::exotics::barrier_option::BarrierOption;
    use finstack_quant_valuations::pricer::ModelKey;
    let as_of = date!(2025 - 01 - 01);
    let mut option = BarrierOption::example().expect("barrier");
    option.expiry = date!(2026 - 01 - 01);
    option.strike = 100.0;
    option.barrier = 80.0;
    option.barrier_type = BarrierType::DownAndIn;
    option.rebate_timing = Some(finstack_quant_core::types::PayoutTiming::AtExpiry);
    option.observed_barrier_breached = Some(true);
    option.spot_id = "SPOT".into();
    option.vol_surface_id = "VOL".into();
    option.discount_curve_id = "USD-OIS".into();
    option.div_yield_id = None;
    let market =
        market().insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"));
    let quoted = market.clone().insert_surface(
        VolSurface::builder("VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .row(&[0.2])
            .build()
            .expect("surface"),
    );
    let options = PricingOptions::default().with_model(ModelKey::BarrierBSContinuous);
    let metrics = [MetricId::Vega, MetricId::Vanna, MetricId::Volga];
    let reference = option
        .price_with_metrics(&quoted, as_of, &metrics, options.clone())
        .expect("surface risk");
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    let actual = option
        .price_with_metrics(&market, as_of, &metrics, options)
        .expect("override requires no surface");
    assert_eq!(actual.value, reference.value);
    for metric in metrics {
        assert!((actual.get_measures()[&metric] - reference.get_measures()[&metric]).abs() < 1e-8);
    }
}

#[test]
fn fx_vanna_volga_shift_effective_volatility_at_off_grid_quotes() {
    let as_of = date!(2025 - 01 - 01);
    let market = market();
    let mut option = FxOption::example().expect("option");
    option.expiry = date!(2026 - 01 - 01);
    option.strike = 1.2;
    // Offline Garman–Kohlhagen delta and vega differences at 19% and
    // 21% for a 1Y EUR 1m call with zero rates and 1.10 spot / 1.20 strike.
    // Vanna is delta per vol point and volga is USD per vol point squared.
    let expected_vanna = 10_106.050_665_277_318;
    let expected_volga = 37.359_382_389_568_964;
    for use_override in [false, true] {
        if use_override {
            option.instrument_pricing_overrides = option
                .instrument_pricing_overrides
                .with_implied_volatility(0.2);
        }
        let base = option.value(&market, as_of).expect("PV").amount();
        let vanna = option
            .option_greeks(
                &market,
                as_of,
                &finstack_quant_valuations::instruments::OptionGreeksRequest {
                    greek: finstack_quant_valuations::instruments::OptionGreekKind::Vanna,
                    base_pv: None,
                    bumps: finstack_quant_valuations::instruments::GreekBumps::default(),
                },
            )
            .expect("vanna")
            .vanna
            .expect("some");
        let volga = option
            .option_greeks(
                &market,
                as_of,
                &finstack_quant_valuations::instruments::OptionGreeksRequest {
                    greek: finstack_quant_valuations::instruments::OptionGreekKind::Volga,
                    base_pv: Some(base),
                    bumps: finstack_quant_valuations::instruments::GreekBumps::default(),
                },
            )
            .expect("volga")
            .volga
            .expect("some");
        assert!(
            (vanna - expected_vanna).abs() < 1e-8,
            "override={use_override}: {vanna} vs {expected_vanna}"
        );
        assert!(
            (volga - expected_volga).abs() < 1e-8,
            "override={use_override}: {volga} vs {expected_volga}"
        );
    }
}
