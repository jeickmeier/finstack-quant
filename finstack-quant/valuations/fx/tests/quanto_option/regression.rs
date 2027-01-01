//! Numeric regression tests for QuantoOption greeks.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{
    Instrument, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::quanto_option::QuantoOption;
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2026 - 01 - 02);
const EXPIRY: Date = date!(2027 - 01 - 04);

fn flat_surface(id: &str, level: f64) -> VolSurface {
    let strikes = vec![10_000.0, 25_000.0, 35_000.0, 50_000.0, 75_000.0];
    let tenors = vec![0.25, 0.5, 1.0, 2.0, 5.0];
    let row = vec![level; strikes.len()];
    let mut b = VolSurface::builder(CurveId::new(id))
        .expiries(&tenors)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..tenors.len() {
        b = b.row(&row);
    }
    b.build().expect("flat surface")
}

fn flat_fx_surface(id: &str, level: f64) -> VolSurface {
    let strikes = vec![0.005, 0.006, 0.007, 0.008, 0.009];
    let tenors = vec![0.25, 0.5, 1.0, 2.0, 5.0];
    let row = vec![level; strikes.len()];
    let mut b = VolSurface::builder(CurveId::new(id))
        .expiries(&tenors)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..tenors.len() {
        b = b.row(&row);
    }
    b.build().expect("flat fx surface")
}

fn build_market(equity_vol: f64, fx_vol: f64) -> MarketContext {
    market_with_surfaces(
        flat_surface("NKY-VOL", equity_vol),
        flat_fx_surface("JPYUSD-VOL", fx_vol),
    )
}

fn market_with_surfaces(equity_vol: VolSurface, fx_vol: VolSurface) -> MarketContext {
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd disc");
    let jpy = DiscountCurve::builder("JPY-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (1.0, 0.999), (5.0, 0.995)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("jpy disc");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::JPY, Currency::USD, 0.006_666_666_666_666_667)])
        .expect("rate");
    let fx = FxMatrix::new(provider, None);

    MarketContext::new()
        .insert(usd)
        .expect("insert market curve")
        .insert(jpy)
        .expect("insert market curve")
        .insert_surface(equity_vol)
        .insert_surface(fx_vol)
        .insert_fx(fx)
        // Dividend yield is read as a unitless price scalar by
        // `resolve_optional_dividend_yield`, not a discount curve.
        .insert_price(
            "NKY-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
        .insert_price(
            "NKY-SPOT",
            MarketScalar::unitless(35_000.0).expect("valid scalar"),
        )
        // Quote-per-base direction (USD per JPY), matching the JPYUSD id.
        .insert_price(
            "JPYUSD-SPOT",
            MarketScalar::unitless(0.006_666_666_666_666_667).expect("valid scalar"),
        )
}

fn build_option(correlation: f64) -> QuantoOption {
    QuantoOption::builder()
        .id(InstrumentId::new("QUANTO-REGRESSION"))
        .underlying_ticker("NKY".to_string())
        .strike(35_000.0)
        .option_type(OptionType::Call)
        .expiry(EXPIRY)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .quantity_opt(Some(4_000.0))
        .payoff_fx_rate_opt(Some(0.007_142_857_142_857_143))
        .base_currency(Currency::JPY)
        .quote_currency(Currency::USD)
        .correlation(correlation)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
        .spot_id("NKY-SPOT".into())
        .vol_surface_id(CurveId::new("NKY-VOL"))
        .div_yield_id_opt(Some(PriceId::new("NKY-DIV")))
        .fx_spot_id_opt(Some("JPYUSD-SPOT".into()))
        .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
        .attributes(Attributes::new())
        .build()
        .expect("quanto option")
}

fn fx_vega_via_registry(option: &QuantoOption, market: &MarketContext) -> f64 {
    let result = option
        .price_with_metrics(
            market,
            AS_OF,
            &[MetricId::FxVega],
            PricingOptions::default(),
        )
        .expect("price with FxVega");
    result
        .get_measures()
        .get(&MetricId::FxVega)
        .copied()
        .expect("FxVega in measures")
}

fn correlation01_via_registry(option: &QuantoOption, market: &MarketContext) -> f64 {
    let result = option
        .price_with_metrics(
            market,
            AS_OF,
            &[MetricId::Correlation01],
            PricingOptions::default(),
        )
        .expect("price with Correlation01");
    result
        .get_measures()
        .get(&MetricId::Correlation01)
        .copied()
        .expect("Correlation01 in measures")
}

/// Pins the FX-vega scaling fix: previously the calculator used a multiplicative
/// `surface.scaled(1 + 0.01)` bump but divided by the absolute `0.01`, which
/// under-reported vega by roughly the FX-vol level. After the fix, an absolute
/// 1-vol-point bump and 2*0.01 divisor produce a vega that scales correctly
/// across vol levels.
#[test]
fn fx_vega_scales_with_vol_level_after_additive_fix() {
    let option = build_option(-0.2);

    let market_low = build_market(0.20, 0.05);
    let market_high = build_market(0.20, 0.20);

    let vega_low = fx_vega_via_registry(&option, &market_low);
    let vega_high = fx_vega_via_registry(&option, &market_high);

    // Offline QuantLib 1.43 BlackCalculator on the log-linear curves
    // above, 367 ACT/365F days and one FX vol point on each side.
    // The 1e-8 USD tolerance allows cancellation in the cash difference.
    assert!((vega_low - 203.724_454_667_113_6).abs() < 1e-8);
    assert!((vega_high - 209.618_372_014_731).abs() < 1e-8);
}

/// Pins the boundary-aware correlation01 fix: at correlation near +/-1, the
/// calculator must shrink the bump width symmetrically (so both bumps stay in
/// [-1, 1]) and divide by the actual width applied. Previously the divisor was
/// fixed at the unbumped width, biasing the result by up to a full bump.
#[test]
fn correlation01_finite_at_boundary() {
    // Same offline Black calculation. A half-point stencil at ±0.995
    // still reports USD per one full correlation point.
    let market = build_market(0.20, 0.10);
    for (rho, expected) in [
        (-0.995, -110.726_716_614_197_26),
        (-0.99, -110.676_620_941_769_22),
        (0.0, -100.885_829_873_710_46),
        (0.99, -91.397_102_400_940_64),
        (0.995, -91.350_054_027_243_39),
    ] {
        let value = correlation01_via_registry(&build_option(rho), &market);
        assert!((value - expected).abs() < 1e-8, "rho={rho}, got {value}");
    }
    // Exact boundary endpoints ρ = ±1 use the analytic inward derivative.
    // Offline ∂V/∂ρ * 0.01 on the 367-day ACT/365F fixture (tolerance 1e-8 USD).
    for (rho, expected_call, expected_put) in [
        (-1.0, -110.776_820_197_937_16, 86.420_044_039_257_1),
        (1.0, -91.303_018_158_370_12, 98.120_124_483_368_8),
    ] {
        let call = correlation01_via_registry(&build_option(rho), &market);
        assert!(
            (call - expected_call).abs() < 1e-8,
            "call rho={rho}: {call} vs {expected_call}"
        );
        let mut put_opt = build_option(rho);
        put_opt.option_type = OptionType::Put;
        let put = correlation01_via_registry(&put_opt, &market);
        assert!(
            (put - expected_put).abs() < 1e-8,
            "put rho={rho}: {put} vs {expected_put}"
        );
    }
}

/// Pins the OptionGreeks dispatcher fix: unsupported greek kinds now error
/// instead of returning a default-zero `OptionGreeks`. (Catching e.g. Theta
/// before it silently reports 0 to the caller.)
#[test]
fn option_greeks_errors_on_unsupported_kind() {
    let market = build_market(0.20, 0.10);
    let option = build_option(-0.2);

    let request = OptionGreeksRequest {
        greek: OptionGreekKind::Theta,
        base_pv: None,
        bumps: finstack_quant_valuations_core::instruments::GreekBumps::default(),
    };
    let error = option
        .option_greeks(&market, AS_OF, &request)
        .expect_err("theta belongs to the universal metric");
    assert!(matches!(
        error,
        finstack_quant_core::Error::Validation(reason) if reason.contains("use the universal Theta metric")
    ));
}

/// Offline QuantLib 1.43 BlackCalculator at 367 ACT/365F days. Spot risk
/// uses ±350 index points, volatility and correlation use ±0.01. FX spot
/// risk is zero with a fixed payoff conversion and a flat FX smile.
#[test]
fn standard_quanto_metrics_match_independent_black_values() {
    let option = build_option(-0.2);
    let market = build_market(0.20, 0.10);

    let result = option
        .price_with_metrics(
            &market,
            AS_OF,
            &[
                MetricId::Delta,
                MetricId::Gamma,
                MetricId::Vega,
                MetricId::Fx01,
                MetricId::FxVega,
                MetricId::Correlation01,
            ],
            PricingOptions::default(),
        )
        .expect("price with metrics");

    for (metric, expected) in [
        (MetricId::Delta, 14.610_341_837_965_867),
        (MetricId::Gamma, 0.001_562_287_684_790_885_1),
        (MetricId::Vega, 3_952.086_456_548_037),
        (MetricId::Fx01, 0.0),
        (MetricId::FxVega, 205.683_250_350_899_47),
        (MetricId::Correlation01, -102.841_610_448_544_09),
    ] {
        let v = result
            .get_measures()
            .get(&metric)
            .copied()
            .unwrap_or_else(|| panic!("metric {metric} missing from result"));
        assert!((v - expected).abs() < 1e-8, "{metric}: {v} vs {expected}");
    }
}

// Offline QuantLib 1.43 BlackCalculator with quanto-adjusted equity carry,
// log-linear USD/JPY discounts and 367 ACT/365F days. Central differences
// use ±1% spot and ±1 vol point. Allow cancellation error in USD results.
const QUANTO_VEGA: f64 = 4_038.625_580_832_049_3; // correlation -0.35

#[test]
fn vanna_is_reported_per_vol_point() {
    let option = build_option(-0.2);
    let equity_vol = 0.20;
    let fx_vol = 0.10;
    let market = build_market(equity_vol, fx_vol);

    let result = option
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::Vanna],
            PricingOptions::default(),
        )
        .expect("price with Vanna");
    let vanna = result
        .get_measures()
        .get(&MetricId::Vanna)
        .copied()
        .expect("Vanna in measures");

    let vanna_ref: f64 = 0.082_780_545_596_594_2; // correlation -0.20
    assert!(
        (vanna - vanna_ref).abs() <= 1e-9 * vanna_ref.abs().max(1.0),
        "quanto vanna must be per vol point: expected {vanna_ref}, got {vanna}"
    );
}

#[test]
fn quanto_vega_is_per_volatility_percentage_point() {
    let option = build_option(-0.35);
    let market = build_market(0.20, 0.10);
    let expected = QUANTO_VEGA;
    let result = option
        .price_with_metrics(&market, AS_OF, &[MetricId::Vega], PricingOptions::default())
        .expect("vega result");
    let vega = result.metric(MetricId::Vega).expect("vega");
    assert!(
        (vega - expected).abs() < 1e-9 * expected.abs().max(1.0),
        "currency per 0.01 volatility move: expected {expected}, got {vega}"
    );
}

#[test]
fn quanto_theta_holds_both_opening_quotes_without_redating_the_surface() {
    let option = build_option(-0.2);
    let clock = VolatilityClock::new(AS_OF, DayCount::Act365F, DayCountContextState::default())
        .expect("clock");
    // 367 ACT/365F days at opening. Resampling either surface on the
    // remaining term would move the quote off its opening knot.
    let dated = |id: &str, strikes: &[f64], short, opening| {
        VolSurface::builder(CurveId::new(id))
            .expiries(&[1.0, 1.005_479_452_054_794_5])
            .secondary_values(strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[short, short])
            .row(&[opening, opening])
            .build()
            .expect("dated surface")
            .with_expiry_clock(clock.clone())
    };
    let market = market_with_surfaces(
        dated("NKY-VOL", &[25_000., 50_000.], 0.18, 0.20),
        dated("JPYUSD-VOL", &[0.005, 0.009], 0.09, 0.10),
    );
    let result = option
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("held-volatility theta");
    // QuantLib 1.43 BlackCalculator, USD on the log-linear curves above,
    // 367 to 366 ACT/365F days. Allow roundoff in the one-day difference.
    assert!((result.value.amount() - 74_861.184_006_715_2).abs() < 1e-8);
    assert!(
        (result.metric(MetricId::Theta).expect("theta") - (-91.713_549_828_054_97)).abs() < 1e-8
    );

    let tomorrow = date!(2026 - 01 - 03);
    let stale = option
        .value(&market.condition(tomorrow).expect("curves"), tomorrow)
        .expect_err("ordinary pricing still checks the dated FX source");
    assert!(stale.to_string().contains("expiry_clock reference_date"));
}

#[test]
fn quanto_generic_theta_horizon_caps_at_expiry() {
    let mut option = build_option(-0.35);
    option.expiry = AS_OF + time::Duration::days(2);
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option.metric_pricing_overrides.theta_period =
        Some(finstack_quant_core::dates::Tenor::weekly());
    let market = build_market(0.20, 0.10);
    let result = option
        .price_with_metrics(
            &market,
            AS_OF,
            &[
                MetricId::Theta,
                MetricId::ThetaCarry,
                MetricId::ThetaPeriodDays,
            ],
            PricingOptions::default(),
        )
        .expect("generic theta");
    assert_eq!(Instrument::expiry(&option), Some(option.expiry));
    assert_eq!(result.metric(MetricId::ThetaPeriodDays), Some(7.0));
    // The fixture remains at the strike, so its terminal intrinsic value and
    // intervening cash are zero. Theta is the loss of its remaining time value.
    assert_eq!(result.metric(MetricId::ThetaCarry), Some(0.0));
    // Offline QuantLib 1.43 BlackCalculator, two ACT/365F days and -35% correlation.
    assert!((result.value.amount() - 5_899.659_038_494_712).abs() < 1e-8);
    assert!(
        (result.metric(MetricId::Theta).expect("theta") - (-5_899.659_038_494_712)).abs() < 1e-8
    );

    let after_expiry = option.expiry + time::Duration::days(1);
    let expired = option
        .price_with_metrics(
            &market,
            after_expiry,
            &[MetricId::Theta, MetricId::ThetaPeriodDays],
            PricingOptions::default(),
        )
        .expect("expired theta");
    assert_eq!(expired.metric(MetricId::Theta), Some(0.0));
    assert_eq!(expired.metric(MetricId::ThetaPeriodDays), Some(7.0));
}

#[test]
fn quanto_vol_greeks_bump_the_implied_volatility_override() {
    // The explicit market quote takes precedence over the 30% surface.
    let market = build_market(0.30, 0.10);
    let mut base = build_option(-0.35);
    base.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);
    let vega_ref = QUANTO_VEGA;
    let volga_ref: f64 = -0.123_824_615_395_278_67;
    let result = base
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::Vega, MetricId::Volga, MetricId::Vanna],
            PricingOptions::default(),
        )
        .expect("override vol greeks");
    let vega = result.metric(MetricId::Vega).expect("vega");
    let volga = result.metric(MetricId::Volga).expect("volga");
    let vanna = result.metric(MetricId::Vanna).expect("vanna");
    assert!(vega.abs() > 1.0, "vega must not be zero, got {vega}");
    assert!(
        (vega - vega_ref).abs() <= 1e-9 * vega_ref.abs().max(1.0),
        "override vega: expected {vega_ref}, got {vega}"
    );
    assert!(
        (volga - volga_ref).abs() <= 1e-9 * volga_ref.abs().max(1.0),
        "override volga: expected {volga_ref}, got {volga}"
    );
    assert!((vanna - 0.085_206_435_416_101_73).abs() < 1e-9);
}

#[test]
fn quanto_missing_curve_surfaces_as_not_found() {
    let mut option = build_option(-0.35);
    option.domestic_discount_curve_id = CurveId::new("MISSING-OIS");
    let error = option
        .value(&build_market(0.20, 0.10), AS_OF)
        .expect_err("missing curve must fail");
    assert!(
        matches!(
            error,
            finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::MissingCurve { ref requested, .. }
            ) if requested == "MISSING-OIS"
        ),
        "missing curve must stay MissingCurve, got {error:?}"
    );
}
