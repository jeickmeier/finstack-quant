//! Bump-size routing through metric overrides and the sensitivity extension.
//!
//! Default-versus-explicit bit comparisons guard routing only. Fixed
//! numerical references below were calculated offline using the specified
//! European and path-dependent formulas, with no engine prices as inputs.
//! The default routing cases use absolute tolerances propagated through
//! the finite differences. The explicit bump cases use 1e-12 scaled bounds.
//! Instantaneous Greeks have a separate 5e-3 truncation-error allowance.

use crate::metrics::option_support::{equity_option_european_call, fx_option_european_call};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::exotics::lookback_option::{
    LookbackOption, LookbackType,
};
use finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations::instruments::fx::quanto_option::QuantoOption;
use finstack_quant_valuations::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides,
};
use finstack_quant_valuations::instruments::{Instrument, Monitoring, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};
use std::sync::Arc;

// ---------------------------------------------------------------- helpers

fn measure<I: Instrument>(
    inst: &I,
    market: &MarketContext,
    as_of: Date,
    id: MetricId,
    opts: PricingOptions,
) -> f64 {
    let result = inst
        .price_with_metrics(market, as_of, std::slice::from_ref(&id), opts)
        .unwrap_or_else(|e| panic!("{id} should compute: {e}"));
    result
        .get_measures()
        .get(&id)
        .copied()
        .unwrap_or_else(|| panic!("{id} missing from measures"))
}

fn assert_rel(label: &str, actual: f64, expected: f64, tol: f64) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol * expected.abs().max(1.0),
        "{label}: expected {expected}, got {actual} (diff {diff}, rel tol {tol})"
    );
}

/// Exercise the same pricing route with and without the documented widths.
/// Check both the independent reference in reported units and the routing bits.
fn assert_default_routing<I: Instrument>(
    default: &I,
    explicit: &I,
    market: &MarketContext,
    as_of: Date,
    references: &[(MetricId, f64, f64)],
) {
    for (id, expected, abs_tol) in references {
        let implicit = measure(
            default,
            market,
            as_of,
            id.clone(),
            PricingOptions::default(),
        );
        let specified = measure(
            explicit,
            market,
            as_of,
            id.clone(),
            PricingOptions::default(),
        );
        assert!(
            (implicit - expected).abs() <= *abs_tol,
            "{id}: expected {expected} ± {abs_tol}, got {implicit}"
        );
        assert_eq!(
            implicit.to_bits(),
            specified.to_bits(),
            "{id}: default {implicit} vs explicit {specified}"
        );
    }
}

/// Compare every value with its pinned bit pattern and report all mismatches.
fn assert_pins(pins: &[(&str, f64, u64)]) {
    let mismatches: Vec<String> = pins
        .iter()
        .filter(|(_, value, bits)| value.to_bits() != *bits)
        .map(|(name, value, bits)| {
            format!(
                "{name}: got {value} (0x{:016x}), pinned {} (0x{bits:016x})",
                value.to_bits(),
                f64::from_bits(*bits)
            )
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "default outputs moved:\n{}",
        mismatches.join("\n")
    );
}

fn overrides(spot: Option<f64>, vol: Option<f64>, rate: Option<f64>) -> MetricPricingOverrides {
    let mut po = MetricPricingOverrides::default();
    if let Some(v) = spot {
        po = po.with_spot_bump_decimal(v);
    }
    if let Some(v) = vol {
        po = po.with_vol_bump_decimal(v);
    }
    if let Some(v) = rate {
        po = po.with_rate_bump_bp(v);
    }
    po
}

// ---------------------------------------------------------- EquityOption

const EQ_SPOT: f64 = 100.0;
const EQ_VOL: f64 = 0.20;
const EQ_RATE: f64 = 0.03;
const EQ_DIV: f64 = 0.01;

fn equity_market(as_of: Date) -> MarketContext {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, EQ_RATE, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EQUITY-VOL",
            &expiries,
            &strikes,
            EQ_VOL,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::unitless(EQ_SPOT).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(EQ_DIV).expect("valid scalar"),
        )
}

fn equity_fixture_with_strike(strike: f64) -> (EquityOption, MarketContext, Date) {
    let as_of = date(2025, 1, 2);
    let opt = equity_option_european_call("EQ-ROUTING", "SPX", strike, date(2025, 7, 2), 100.0)
        .expect("equity option");
    (opt, equity_market(as_of), as_of)
}

fn equity_fixture() -> (EquityOption, MarketContext, Date) {
    equity_fixture_with_strike(100.0)
}

#[test]
fn equity_option_defaults_are_bit_identical() {
    let (opt, market, as_of) = equity_fixture();
    let mut explicit = opt.clone();
    explicit.metric_pricing_overrides = overrides(Some(0.01), Some(0.01), Some(1.0));
    assert_default_routing(
        &opt,
        &explicit,
        &market,
        as_of,
        &[
            // Offline 100-digit decimal Black–Scholes and Gaussian power
            // series, 100 shares. Central USD 1 and one-vol-point stencils,
            // with ±2 USD for speed. Charm and color roll 181 to 180 days
            // on ACT/365F. Allow a few 1e-12 USD per premium, amplified by
            // the 365 annualization and the stencil coefficient sums.
            (MetricId::Vanna, 0.000_352_907_617_927_494_1, 4e-12),
            (MetricId::Volga, 0.000_017_199_573_118_265_996, 1.6e-11),
            (MetricId::Charm, -5.046_014_670_249_542, 3e-9),
            (MetricId::Speed, -0.055_516_737_932_219_94, 1.2e-11),
            (MetricId::Color, 2.906_126_838_670_348, 1.2e-8),
        ],
    );
}

#[test]
fn equity_option_vanna_volga_honour_bump_config() {
    // Out of the money: at the forward-ATM strike d2 ≈ 0, so vanna and volga
    // vanish and a relative comparison would test only finite-difference noise.
    let (mut opt, market, as_of) = equity_fixture_with_strike(110.0);
    let (h_s, h_v) = (0.02, 0.02);
    opt.metric_pricing_overrides = overrides(Some(h_s), Some(h_v), None);

    let vanna = measure(
        &opt,
        &market,
        as_of,
        MetricId::Vanna,
        PricingOptions::default(),
    );
    let volga = measure(
        &opt,
        &market,
        as_of,
        MetricId::Volga,
        PricingOptions::default(),
    );

    // Black–Scholes, 100 shares, 181 ACT/365F days. The first pair uses
    // 2% spot and two vol points. The second pair is instantaneous.
    assert_rel("equity vanna", vanna, 1.160_922_477_411_349, 1e-12);
    assert_rel("equity volga", volga, 0.442_391_092_809_899_1, 1e-12);
    assert_rel(
        "vanna vs Black-Scholes",
        vanna,
        1.163_542_760_776_322_7,
        5e-3,
    );
    assert_rel(
        "volga vs Black-Scholes",
        volga,
        0.439_089_409_136_133_7,
        5e-3,
    );
}

#[test]
fn equity_option_charm_honours_explicit_spot_bump() {
    let (mut opt, market, as_of) = equity_fixture();
    let h_s = 0.02;
    opt.metric_pricing_overrides = overrides(Some(h_s), None, None);
    let charm = measure(
        &opt,
        &market,
        as_of,
        MetricId::Charm,
        PricingOptions::default(),
    );

    // MODELS-ANALYTIC-01 §7, offline Black–Scholes using log1p relative
    // moneyness, fused d1/d2 numerators and dated ACT/365F discount ratios.
    // A 76-digit Decimal erf series rounded at each binary64 CDF gives
    // 102 / 98 USD premiums of 722.4933406015004 / 501.34110841963775
    // at 181 days and 720.6966732317242 / 499.60005348563993 at 180.
    // The annualized roll amplifies premium rounding. The former
    // ln(S/K) routing value was -5.0746347645987555 and the unrounded
    // mathematical result is -5.074634764732143.
    assert_rel("annual charm", charm, -5.074_634_764_785_486, 1e-12);
}

#[test]
fn bump_config_and_sensitivities_extension_agree() {
    let (opt, market, as_of) = equity_fixture();
    let mut cfg = FinstackConfig::default();
    cfg.extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({"spot_bump_decimal": 0.02, "vol_bump_decimal": 0.02, "rate_bump_bp": 5.0}),
        )
        .expect("extension key");
    let via_ext = PricingOptions::default().with_config(&cfg);
    let mut via_po = opt.clone();
    via_po.metric_pricing_overrides = overrides(Some(0.02), Some(0.02), Some(5.0));

    for id in [MetricId::Vanna, MetricId::Volga, MetricId::Charm] {
        let ext = measure(&opt, &market, as_of, id.clone(), via_ext.clone());
        let po = measure(
            &via_po,
            &market,
            as_of,
            id.clone(),
            PricingOptions::default(),
        );
        assert_eq!(
            ext.to_bits(),
            po.to_bits(),
            "{id}: extension {ext} vs bump_config {po}"
        );
    }

    let (quanto, qmarket) = (quanto_option(), quanto_market());
    let mut quanto_po = quanto.clone();
    quanto_po.metric_pricing_overrides = overrides(None, None, Some(5.0));
    let ext = measure(&quanto, &qmarket, QUANTO_AS_OF, MetricId::Rho, via_ext);
    let po = measure(
        &quanto_po,
        &qmarket,
        QUANTO_AS_OF,
        MetricId::Rho,
        PricingOptions::default(),
    );
    assert_eq!(
        ext.to_bits(),
        po.to_bits(),
        "quanto rho: extension {ext} vs bump_config {po}"
    );
}

// -------------------------------------------------------------- FxOption

const FX_SPOT: f64 = 1.10;
const FX_VOL: f64 = 0.12;

fn fx_fixture_with_strike(
    strike: f64,
) -> (
    finstack_quant_valuations::instruments::fx::fx_option::FxOption,
    MarketContext,
    Date,
) {
    let as_of = date(2025, 1, 2);
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [0.9, 1.0, 1.1, 1.2, 1.3];
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, FX_SPOT)])
        .expect("EUR/USD");
    let market = MarketContext::new()
        .insert_fx(FxMatrix::new(provider, None))
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.04, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of, 0.02, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &expiries,
            &strikes,
            FX_VOL,
            None,
        ));
    let opt = fx_option_european_call(
        "FX-ROUTING",
        Currency::EUR,
        Currency::USD,
        strike,
        date(2025, 7, 2),
        Money::new(1_000_000.0, Currency::EUR).expect("money"),
        "EURUSD-VOL",
    )
    .expect("fx option");
    (opt, market, as_of)
}

fn fx_fixture() -> (
    finstack_quant_valuations::instruments::fx::fx_option::FxOption,
    MarketContext,
    Date,
) {
    fx_fixture_with_strike(FX_SPOT)
}

#[test]
fn fx_option_defaults_are_bit_identical() {
    let (opt, market, as_of) = fx_fixture();
    let d = PricingOptions::default;
    assert_pins(&[
        (
            "vanna",
            measure(&opt, &market, as_of, MetricId::Vanna, d()),
            0xc0a34726bab18300,
        ),
        (
            "volga",
            measure(&opt, &market, as_of, MetricId::Volga, d()),
            0x4008886939fae200,
        ),
    ]);
}

#[test]
fn fx_option_vanna_volga_honour_bump_config() {
    // Out of the money: near the forward-ATM strike d1·d2 ≈ 0, so volga
    // vanishes and a relative comparison would test only finite-difference noise.
    let (mut opt, market, as_of) = fx_fixture_with_strike(1.25);
    let h_v = 0.02;
    opt.metric_pricing_overrides = overrides(None, Some(h_v), None);
    let vanna = measure(
        &opt,
        &market,
        as_of,
        MetricId::Vanna,
        PricingOptions::default(),
    );
    let volga = measure(
        &opt,
        &market,
        as_of,
        MetricId::Volga,
        PricingOptions::default(),
    );

    // QuantLib 1.43 BlackCalculator on the EUR/USD forward, 181 ACT/365F
    // days. Delta per vol point and USD per vol point squared at ±2 points.
    assert_rel("FX vanna", vanna, 18_604.931_479_191_42, 1e-12);
    assert_rel("FX volga", volga, 196.761_386_880_161_33, 1e-12);

    opt.metric_pricing_overrides = overrides(None, Some(0.01), None);
    let fine = measure(
        &opt,
        &market,
        as_of,
        MetricId::Volga,
        PricingOptions::default(),
    );
    assert_rel("FX volga at one point", fine, 198.155_264_853_510_18, 1e-12);
    // The finer width also agrees with the instantaneous GK curvature.
    assert_rel(
        "FX volga vs Garman-Kohlhagen",
        fine,
        198.567_035_972_977_5,
        5e-3,
    );
}

// ----------------------------------------------------------- QuantoOption

const QUANTO_AS_OF: Date = time::macros::date!(2026 - 01 - 02);

fn flat_surface(id: &str, strikes: &[f64], level: f64) -> VolSurface {
    let tenors = [0.25, 0.5, 1.0, 2.0, 5.0];
    let mut b = VolSurface::builder(CurveId::new(id))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&tenors)
        .secondary_values(strikes);
    for _ in 0..tenors.len() {
        b = b.row(&vec![level; strikes.len()]);
    }
    b.build().expect("flat surface")
}

fn quanto_market() -> MarketContext {
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(QUANTO_AS_OF)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd");
    let jpy = DiscountCurve::builder("JPY-OIS")
        .base_date(QUANTO_AS_OF)
        .knots([(0.0, 1.0), (1.0, 0.999), (5.0, 0.995)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("jpy");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::JPY, Currency::USD, 0.006_666_666_666_666_667)])
        .expect("rate");
    MarketContext::new()
        .insert(usd)
        .expect("insert market curve")
        .insert(jpy)
        .expect("insert market curve")
        .insert_surface(flat_surface(
            "NKY-VOL",
            &[10_000.0, 25_000.0, 35_000.0, 50_000.0, 75_000.0],
            0.20,
        ))
        .insert_surface(flat_surface("JPYUSD-VOL", &[0.5, 0.8, 1.0, 1.2, 1.5], 0.10))
        .insert_fx(FxMatrix::new(provider, None))
        .insert_price(
            "NKY-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
        .insert_price(
            "NKY-SPOT",
            MarketScalar::unitless(35_000.0).expect("valid scalar"),
        )
        .insert_price(
            "JPYUSD-SPOT",
            MarketScalar::unitless(0.006_666_666_666_666_667).expect("valid scalar"),
        )
}

fn quanto_option() -> QuantoOption {
    let mut option = QuantoOption::builder()
        .id(InstrumentId::new("QUANTO-ROUTING"))
        .underlying_ticker("NKY".to_string())
        .strike(35_000.0)
        .option_type(OptionType::Call)
        .position(finstack_quant_valuations::instruments::Position::Long)
        .spot_basis(finstack_quant_valuations::instruments::fx::FxSpotBasis::Cash)
        .expiry(time::macros::date!(2027 - 01 - 04))
        .payment_date(time::macros::date!(2027 - 01 - 04))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
        .quantity(4_000.0)
        .payoff_fx_rate(0.007_142_857_142_857_143)
        .base_currency(Currency::JPY)
        .quote_currency(Currency::USD)
        .correlation(-0.2)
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
        .expect("quanto option");
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option
}

#[test]
fn quanto_defaults_are_bit_identical() {
    let (opt, market) = (quanto_option(), quanto_market());
    let mut explicit = opt.clone();
    explicit.metric_pricing_overrides = overrides(Some(0.01), Some(0.01), Some(1.0));
    assert_default_routing(
        &opt,
        &explicit,
        &market,
        QUANTO_AS_OF,
        &[
            // Offline 60-digit decimal Black on the quanto forward,
            // JPY/USD conversion fixed at 1/140. Log-linear DFs at 367/365,
            // central 350 NKY points, one vol point, and central ±1 bp rate bumps.
            // Allow 2e-9 USD per premium for binary64 log carry and discount
            // rounding, scaled by each stencil. A flat FX smile and fixed
            // payment rate leave no FX spot exposure.
            (MetricId::Delta, 14.610_341_837_965_878, 6e-12),
            (MetricId::Gamma, 0.001_562_287_684_789_004, 7e-14),
            (MetricId::Vega, 3_952.086_456_548_015_6, 2e-9),
            (MetricId::Rho, -7.527_138_240_207_606, 4e-9),
            (MetricId::ForeignRho, 51.420_803_383_391_28, 4e-9),
            (MetricId::Fx01, 0.0, 0.0),
            (MetricId::FxVega, 205.683_250_350_896_8, 2e-9),
        ],
    );
}

#[test]
fn quanto_rho_and_fx_greeks_honour_bump_config() {
    let market = quanto_market();
    let mut opt = quanto_option();
    let (h_s, h_v, h_r) = (0.02, 0.02, 5.0);
    opt.metric_pricing_overrides = overrides(Some(h_s), Some(h_v), Some(h_r));
    let m = |id| measure(&opt, &market, QUANTO_AS_OF, id, PricingOptions::default());
    // Offline 60-digit fixed-FX quanto Black prices with log-linear USD/JPY
    // curves and a -0.2 correlation. Rhos are USD per bp at central ±5 bp.
    // Spot sensitivity is per NKY point, FX vega per absolute vol point.
    assert_rel(
        "quanto rho",
        m(MetricId::Rho),
        -7.527_138_544_601_747,
        1e-12,
    );
    assert_rel(
        "quanto foreign rho",
        m(MetricId::ForeignRho),
        51.420_818_110_321_51,
        1e-12,
    );
    assert_eq!(m(MetricId::Fx01), 0.0);
    assert_rel(
        "quanto FX vega",
        m(MetricId::FxVega),
        205.683_368_166_213_77,
        1e-12,
    );
    assert_rel(
        "quanto delta",
        m(MetricId::Delta),
        14.606_593_212_833_312,
        1e-12,
    );
}

// -------------------------------------------------------- FxBarrierOption

fn barrier_fixture() -> (FxBarrierOption, MarketContext, Date) {
    let as_of = date(2024, 1, 1);
    let expiries = [0.25, 0.5, 1.0, 2.0, 5.0];
    let strikes = [0.9, 1.0, 1.1, 1.2, 1.3];
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of, 0.01, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &expiries,
            &strikes,
            0.15,
            None,
        ))
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        );
    let option = FxBarrierOption::builder()
        .id(InstrumentId::new("FXBAR-ROUTING"))
        .strike(1.10)
        .barrier(1.60)
        .option_type(OptionType::Call)
        .position(finstack_quant_valuations::instruments::Position::Long)
        .spot_basis(finstack_quant_valuations::instruments::fx::FxSpotBasis::Cash)
        .barrier_type(BarrierType::UpAndOut)
        .expiry(date(2025, 1, 1))
        .payment_date(date(2025, 1, 1))
        .monitoring_start_date_opt(Some(as_of))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("money"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .fx_spot_id("EURUSD-SPOT".into())
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("fx barrier option");
    (option, market, as_of)
}

#[test]
fn fx_barrier_defaults_are_bit_identical() {
    let (opt, market, as_of) = barrier_fixture();
    let mut explicit = opt.clone();
    explicit.metric_pricing_overrides = overrides(Some(0.01), Some(0.01), Some(1.0));
    assert_default_routing(
        &opt,
        &explicit,
        &market,
        as_of,
        &[
            // Offline 100-digit decimal integration of the terminal
            // Gaussian less its upper-barrier reflection from K to H.
            // USD on EUR 1m, 366/365 years, ±0.011 spot, ±1 vol point,
            // one-sided +1 bp USD. Allow 5e-10 USD per premium for
            // reflected-leg cancellation, divided by the stencil widths.
            (MetricId::Delta, 456_548.329_395_424_1, 5e-8),
            (MetricId::Gamma, 678_069.528_613_940_7, 1.7e-5),
            (MetricId::Vega, 1_211.767_729_804_076_2, 5e-10),
            (MetricId::Rho, 44.593_768_869_025_99, 1e-9),
            (MetricId::Vanna, -38_310.236_277_254_5, 5e-8),
            (MetricId::Volga, -725.631_537_015_391_2, 2e-9),
        ],
    );
}

#[test]
fn fx_barrier_greeks_honour_bump_config() {
    let (mut opt, market, as_of) = barrier_fixture();
    let (h_s, h_v, h_r) = (0.02, 0.02, 5.0);
    opt.metric_pricing_overrides = overrides(Some(h_s), Some(h_v), Some(h_r));
    let m = |id| measure(&opt, &market, as_of, id, PricingOptions::default());
    // QuantLib 1.43 AnalyticBarrierEngine for a continuously monitored
    // up-and-out call, zero rebate, 366 ACT/365F days. USD derivatives
    // use 2% spot, two vol points and a five-bp domestic rate change.
    // Gamma and rho use the 60-digit reflection formula to avoid cancellation.
    assert_rel(
        "barrier delta",
        m(MetricId::Delta),
        455_209.306_857_900_6,
        1e-12,
    );
    assert_rel(
        "barrier gamma",
        m(MetricId::Gamma),
        673_282.323_266_078_2,
        1e-12,
    );
    assert_rel(
        "barrier vega",
        m(MetricId::Vega),
        1_221.010_972_550_551_7,
        1e-12,
    );
    assert_rel(
        "barrier rho",
        m(MetricId::Rho),
        44.608_078_007_984_34,
        1e-12,
    );
}

// --------------------------------------------------------- LookbackOption

fn lookback_fixture() -> (LookbackOption, MarketContext, Date) {
    let as_of = date(2025, 1, 2);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.606_530_659_712_633_4)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let surface = VolSurface::from_grid(
        "SPX-VOL",
        &[0.01, 10.0],
        &[1.0, 10_000.0],
        &[0.20, 0.20, 0.20, 0.20],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("money")),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );
    let option = LookbackOption::builder()
        .id(InstrumentId::new("LOOKBACK-ROUTING"))
        .monitoring_start_opt(Some(as_of))
        .underlying_ticker("SPX".to_string())
        .strike_opt(Some(100.0))
        .option_type(OptionType::Call)
        .position(finstack_quant_valuations::instruments::Position::Long)
        .lookback_type(LookbackType::FixedStrike)
        .expiry(date(2026, 1, 2))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .monitoring(Monitoring::Continuous)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("lookback option");
    (option, market, as_of)
}

#[test]
fn lookback_rho_is_retired() {
    let (opt, market, as_of) = lookback_fixture();
    // Discount-only `Rho` was retired from `LookbackOption` in favor of `Dv01`.
    let err = opt
        .price_with_metrics(&market, as_of, &[MetricId::Rho], PricingOptions::default())
        .expect_err("retired lookback rho must be rejected");
    assert!(err.to_string().contains("rho"), "{err}");
}
