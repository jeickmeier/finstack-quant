//! Finite-difference Greeks over built-in options.

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::sensitivities::fd_greeks::{
    GenericFdVanna, GenericFdVega, GenericFdVolga,
};
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use std::sync::Arc;
use time::macros::date;

use finstack_quant_core::market_data::{
    scalars::MarketScalar,
    surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
    term_structures::DiscountCurve,
};
use finstack_quant_core::{currency::Currency, dates::DayCount, money::Money};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::equity::{equity_option::EquityOption, spot::Equity};
use finstack_quant_valuations::metrics::sensitivities::fd_greeks::{
    GenericFdDelta, GenericFdGamma,
};
use finstack_quant_valuations::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::instruments::{
    GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
};

pub(super) fn call() -> EquityOption {
    EquityOption::european(
        finstack_quant_valuations::instruments::equity::equity_option::EquityOptionParams {
            id: "CALL".into(),
            ticker: "EQ".into(),
            strike: 100.0,
            expiry: date!(2026 - 01 - 01),
            quantity: 1.0,
            currency: Currency::USD,
            option_type: OptionType::Call,
            discount_curve_id: "USD-OIS".into(),
        },
    )
    .expect("European call")
}

fn surface(id: &str, vol: f64) -> VolSurface {
    VolSurface::builder(id)
        .expiry_clock(act365f_clock(date!(2025 - 01 - 01)))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0])
        .secondary_values(&[95.0, 100.0])
        .row(&[vol; 2])
        .build()
        .expect("surface")
}

pub(super) fn market(vol: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", date!(2025 - 01 - 01), 0.0, DayCount::Act365F)
                .expect("discount"),
        )
        .expect("market")
        .insert_price("EQ-SPOT", MarketScalar::unitless(100.0).expect("quote"))
        .insert_surface(surface("EQ-VOL", vol))
}

fn context(inst: impl Instrument + 'static, market: MarketContext) -> MetricContext {
    let as_of = date!(2025 - 01 - 01);
    let base = inst.value(&market, as_of).expect("base");
    MetricContext::new(
        Arc::new(inst),
        Arc::new(market),
        as_of,
        base,
        MetricContext::default_config(),
    )
}

pub(super) fn call_context(vol: f64) -> MetricContext {
    context(call(), market(vol))
}

#[test]
fn provider_returns_requested_sparse_greek() {
    let greeks = call()
        .option_greeks(
            &market(0.25),
            date!(2025 - 01 - 01),
            &OptionGreeksRequest {
                greek: OptionGreekKind::Vanna,
                base_pv: None,
                bumps: GreekBumps::default(),
            },
        )
        .expect("vanna");
    // Same one-year analytical corner prices as the generic stencil below.
    assert!((greeks.vanna.expect("requested vanna") - 0.0019807891157785917).abs() < 1e-9);
    assert_eq!(greeks.delta, None);
    assert_eq!(greeks.gamma, None);
    assert_eq!(greeks.volga, None);
}

#[test]
fn seed_scenario_lives_in_model_config() {
    let option = call();
    assert!(
        option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario
            .is_none()
    );
}

#[test]
fn combined_greeks_reuse_only_identical_seeded_prices() {
    // Independently tabulated with Python math.erfc for a one-year ATM
    // call at zero rates. USD per spot unit or volatility point. The 1%
    // spot step is USD 1. Symmetric second derivatives require min_vol >= bump
    // (no implicit 0.5 * min_vol shrink), and vega becomes one-sided when
    // min_vol <= bump.
    let cases = [
        (
            0.25,
            9,
            [
                0.5496986551607002,
                0.01583189114197836,
                0.39583606339772714,
                0.0019807891157785917,
                -0.000247397016146067,
            ],
        ),
        (
            0.015,
            9,
            [
                0.5023958273505826,
                0.2565316741768413,
                0.39892939819456075,
                // Full unshrunk ±0.01 vol stencil (Python math.erfc, 2026-12-31;
                // previously shrank to 0.5 * 0.015 = 0.0075 and took 11 calls).
                0.002234142807488904,
                -0.000014959821257321,
            ],
        ),
    ];
    for (vol, expected_calls, [delta, gamma, vega, vanna, volga]) in cases {
        for reverse in [false, true] {
            let mut ctx = call_context(vol);
            let (dispatch, calls) = super::counted_crn_dispatch(ctx.instrument.as_ref(), None);
            ctx.set_pricer_dispatch(dispatch);
            let mut checks: [(&dyn MetricCalculator, f64); 5] = [
                (&GenericFdDelta, delta),
                (&GenericFdVega, vega),
                (&GenericFdVanna, vanna),
                (&GenericFdGamma, gamma),
                (&GenericFdVolga, volga),
            ];
            if reverse {
                checks.reverse();
            }
            for (calculator, expected) in checks {
                let actual = calculator.calculate(&mut ctx).expect("Greek");
                assert!(
                    (actual - expected).abs() < 1e-9,
                    "vol={vol}, got {actual}, expected {expected}"
                );
            }
            assert_eq!(
                calls.load(std::sync::atomic::Ordering::Relaxed),
                expected_calls
            );
        }
    }
    // Record 11 Cl. 2/6: symmetric volga/vanna refuse implicit 0.5 * min_vol shrink.
    let mut low_ctx = call_context(0.005);
    assert!(GenericFdVolga.calculate(&mut low_ctx).is_err());
    assert!(GenericFdVanna.calculate(&mut low_ctx).is_err());
}

#[test]
fn delta_preserves_sub_cent_spot_exposure() {
    let equity = Equity::new("FRACTION", "EQ", Currency::USD, 1.0, "USD")
        .with_quantity(0.00003)
        .with_spot_id("EQ-SPOT");
    let mut ctx = context(equity, market(0.25));
    assert!((ctx.base_value.amount() - 0.003).abs() < 1e-12);
    let delta = GenericFdDelta.calculate(&mut ctx).expect("delta");
    assert!((delta - 0.00003).abs() < 1e-8);
}

#[test]
fn cached_prices_follow_bump_instrument_and_dispatch_changes() {
    use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
    use finstack_quant_valuations::pricer::{ModelKey, PricerRegistry, PricingDispatch};
    let mut ctx = call_context(0.25);
    let gamma = GenericFdGamma.calculate(&mut ctx).expect("initial gamma");
    assert!((gamma - 0.01583189114197836).abs() < 1e-9);
    ctx.set_metric_pricing_overrides(Some(
        MetricPricingOverrides::default().with_spot_bump_decimal(0.02),
    ));
    let gamma = GenericFdGamma.calculate(&mut ctx).expect("two-dollar step");
    assert!((gamma - 0.015827042153976123).abs() < 1e-9);
    let equity = Equity::new("EQ", "EQ", Currency::USD, 1.0, "USD")
        .with_quantity(3.0)
        .with_spot_id("EQ-SPOT");
    ctx.set_instrument(Arc::new(equity));
    assert!(
        GenericFdGamma
            .calculate(&mut ctx)
            .expect("linear gamma")
            .abs()
            < 1e-9
    );
    ctx.set_pricer_dispatch(PricingDispatch::registered(
        ModelKey::Black76,
        Arc::new(PricerRegistry::new()),
    ));
    GenericFdGamma
        .calculate(&mut ctx)
        .expect_err("no pricer in the new registry");
}

#[test]
fn invalid_spot_is_rejected_before_repricing() {
    for (spot, calc) in [
        (0.0, &GenericFdDelta as &dyn MetricCalculator),
        (-10.0, &GenericFdGamma),
    ] {
        let quotes =
            market(0.25).insert_price("EQ-SPOT", MarketScalar::unitless(spot).expect("scalar"));
        let mut ctx = MetricContext::new(
            Arc::new(call()),
            Arc::new(quotes),
            date!(2025 - 01 - 01),
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        let err = calc
            .calculate(&mut ctx)
            .expect_err("non-positive spot")
            .to_string();
        assert!(
            err.contains("Invalid spot price") && err.contains("must be finite and positive"),
            "{err}"
        );
    }
}

#[test]
fn expired_second_order_greeks_do_not_read_live_inputs() {
    for as_of in [date!(2026 - 01 - 01), date!(2026 - 01 - 02)] {
        let mut ctx = MetricContext::new(
            Arc::new(call()),
            Arc::new(MarketContext::new()),
            as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        assert!(matches!(
            GenericFdVanna.calculate(&mut ctx),
            Err(finstack_quant_core::Error::MetricNotApplicable { .. })
        ));
        assert!(matches!(
            GenericFdVolga.calculate(&mut ctx),
            Err(finstack_quant_core::Error::MetricNotApplicable { .. })
        ));
    }
}

#[test]
fn expired_first_and_second_order_greeks_are_zero_against_live_market() {
    let as_of = date!(2026 - 01 - 02);
    let mut option = call();
    option.exercise = Some(
        finstack_quant_valuations::instruments::equity::equity_option::EquityOptionExercise {
            date: date!(2026 - 01 - 01),
            spot: 95.0,
            settlement_date: date!(2026 - 01 - 01),
            exercised: false,
            discharged: false,
        },
    );
    let quotes = market(0.25);
    let base = option.value(&quotes, as_of).expect("expired PV");
    assert_eq!(base.amount(), 0.0);
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(quotes),
        as_of,
        base,
        MetricContext::default_config(),
    );
    assert_eq!(GenericFdDelta.calculate(&mut ctx).expect("delta"), 0.0);
    assert_eq!(GenericFdGamma.calculate(&mut ctx).expect("gamma"), 0.0);
    assert!(matches!(
        GenericFdVanna.calculate(&mut ctx),
        Err(finstack_quant_core::Error::MetricNotApplicable { .. })
    ));
    assert!(matches!(
        GenericFdVolga.calculate(&mut ctx),
        Err(finstack_quant_core::Error::MetricNotApplicable { .. })
    ));
}

#[test]
fn vanna_bumps_only_primary_spot_vol_surface_on_quanto_option() {
    use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
    use finstack_quant_valuations::instruments::Position;
    use finstack_quant_valuations::instruments::fx::FxSpotBasis;
    use finstack_quant_valuations::instruments::fx::quanto_option::QuantoOption;

    let as_of = date!(2025 - 01 - 01);
    let option = QuantoOption::builder()
        .id(InstrumentId::new("QUANTO-VANNA-PRIMARY-SURFACE"))
        .underlying_ticker("NKY".to_string())
        .strike(35_000.0)
        .option_type(OptionType::Call)
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .expiry(date!(2026 - 01 - 01))
        .payment_date(date!(2026 - 01 - 01))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .quantity(4_000.0)
        .payoff_fx_rate(1.0 / 140.0)
        .base_currency(Currency::JPY)
        .quote_currency(Currency::USD)
        .correlation(-0.5)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
        .spot_id("NKY-SPOT".into())
        .vol_surface_id(CurveId::new("NKY-VOL"))
        .div_yield_id_opt(Some(PriceId::new("NKY-DIV")))
        .fx_spot_id_opt(Some(PriceId::new("JPYUSD-SPOT")))
        .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
        .attributes(Attributes::new())
        .build()
        .expect("quanto option");

    let eq_vol = VolSurface::builder("NKY-VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0, 2.0])
        .secondary_values(&[34_000.0, 36_000.0])
        .row(&[0.20, 0.20])
        .row(&[0.20, 0.20])
        .build()
        .expect("equity vol surface");
    let fx_vol = VolSurface::builder("JPYUSD-VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0, 2.0])
        .secondary_values(&[0.006, 0.008])
        .row(&[0.10, 0.10])
        .row(&[0.10, 0.10])
        .build()
        .expect("fx vol surface");

    let quotes = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("usd"))
        .expect("usd")
        .insert(DiscountCurve::flat("JPY-OIS", as_of, 0.005, DayCount::Act365F).expect("jpy"))
        .expect("jpy")
        .insert_surface(eq_vol)
        .insert_surface(fx_vol)
        .insert_price(
            "NKY-SPOT",
            MarketScalar::price(Money::from((35_000_i64, Currency::JPY))),
        )
        .insert_price(
            "JPYUSD-SPOT",
            MarketScalar::unitless(0.0068).expect("valid fx spot"),
        )
        .insert_price(
            "NKY-DIV",
            MarketScalar::unitless(0.015).expect("valid div yield"),
        );

    let mut ctx = context(option, quotes);
    // Independent analytical closed-form quanto Black-Scholes corner values
    // (Python math.erfc, 1% spot bump and 1 vol-point equity vol bump; FX vol
    // surface held fixed because it is paired with secondary JPYUSD-SPOT).
    assert!((ctx.base_value.amount() - 77_301.493_592_779_08).abs() < 1e-8);
    let vanna = GenericFdVanna.calculate(&mut ctx).expect("quanto vanna");
    assert!(
        (vanna - 0.090_157_304_466_826_78).abs() < 1e-9,
        "quanto vanna {vanna} should bump only primary equity vol surface"
    );
}

#[test]
fn parallel_volatility_risk_covers_both_spread_option_surfaces() {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations::instruments::commodity::commodity_spread_option::CommoditySpreadOption;

    let mut spread = CommoditySpreadOption::example().expect("spread");
    spread.expiry = date!(2026 - 01 - 01);
    let mut quotes = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", date!(2025 - 01 - 01), 0.0, DayCount::Act365F)
                .expect("discount"),
        )
        .expect("market");
    for (curve, price, vol_id, vol) in [
        ("RBOB-FORWARD", 100.0, "RBOB-VOL", 0.20),
        ("WTI-FORWARD", 95.0, "WTI-VOL", 0.30),
    ] {
        let forward = PriceCurve::builder(curve)
            .base_date(date!(2025 - 01 - 01))
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([(0.0, price), (1.0, price)])
            .build()
            .expect("forward");
        quotes = quotes
            .insert(forward)
            .expect("forward curve")
            .insert_surface(surface(vol_id, vol));
    }
    let mut ctx = context(spread, quotes);
    // Independent one-year Kirk ATM call using Python math.erf, correlation
    // 0.85 and weight 0.95. Parallel one-point moves on both smile grids.
    assert!((ctx.base_value.amount() - 62157.92286032304).abs() < 1e-8);
    let vega = GenericFdVega.calculate(&mut ctx).expect("vega");
    let volga = GenericFdVolga.calculate(&mut ctx).expect("volga");
    assert!((vega - 1708.2249737559978).abs() < 1e-9, "{vega}");
    assert!((volga - 25.986509512498742).abs() < 1e-9, "{volga}");
}

#[test]
fn generic_greeks_follow_the_active_override_without_a_surface() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = EquityOption::example().expect("option");
    option.expiry = date!(2026 - 01 - 01);
    option.strike = 120.0;
    option.spot_id = "EQ-SPOT".into();
    option.vol_surface_id = "EQ-VOL".into();
    option.div_yield_id = None;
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
        .insert_price(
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
    let evaluate = |inst: &EquityOption, market: &MarketContext, calc: &dyn MetricCalculator| {
        let base = inst.value(market, as_of).expect("PV");
        let mut context = MetricContext::new(
            Arc::new(inst.clone()),
            Arc::new(market.clone()),
            as_of,
            base,
            MetricContext::default_config(),
        );
        calc.calculate(&mut context).expect("active quote Greek")
    };
    let mut overridden = option.clone();
    overridden.instrument_pricing_overrides = overridden
        .instrument_pricing_overrides
        .with_implied_volatility(0.2);
    // One hundred European calls with strike 120 and spot 100. Independent
    // ACT/365F Black-Scholes corner prices tabulated offline with Python erfc.
    let checks: [(&dyn MetricCalculator, f64); 3] = [
        (&GenericFdVega, 28.677569532415426),
        (&GenericFdVolga, 1.17945675829354),
        (&GenericFdVanna, 1.4508410300416053),
    ];
    for (calc, expected) in checks {
        for (inst, market) in [
            (&option, &quoted),
            (&overridden, &quoted),
            (&overridden, &bare),
        ] {
            let actual = evaluate(inst, market, calc);
            assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
        }
    }
}

mod asian {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations::instruments::exotics::asian_option::{
        AsianMcEstimator, AsianOption,
    };
    use finstack_quant_valuations::instruments::{Instrument, Position, PricingOptions};
    use finstack_quant_valuations::metrics::MetricId;
    use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
    use time::macros::date;

    fn option() -> AsianOption {
        AsianOption::builder()
            .id("ASIAN-FD-GREEKS".into())
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .position(Position::Long)
            .mc_estimator(AsianMcEstimator::PlainGbm)
            .averaging_method(AveragingMethod::Arithmetic)
            .expiry(date!(2026 - 01 - 01))
            .fixing_dates(vec![date!(2025 - 07 - 01), date!(2026 - 01 - 01)])
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id("USD-OIS".into())
            .spot_id("SPX".into())
            .vol_surface_id("SPX-VOL".into())
            .div_yield_id_opt(None)
            .attributes(Default::default())
            .build()
            .expect("valid Asian option")
    }

    #[test]
    fn asian_mc_registry_prices_all_five_fd_greeks() {
        let as_of = date!(2025 - 01 - 01);
        let option = option();
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (2.0, 0.9048374180359595)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve")
            .insert_surface(
                VolSurface::builder("SPX-VOL")
                    .secondary_axis(VolSurfaceAxis::Strike)
                    .quote_type(VolQuoteType::BlackLognormal)
                    .interpolation_mode(VolInterpolationMode::Vol)
                    .expiries(&[0.5, 1.0, 2.0])
                    .secondary_values(&[80.0, 100.0, 120.0])
                    .row(&[0.25; 3])
                    .row(&[0.25; 3])
                    .row(&[0.25; 3])
                    .build()
                    .expect("volatility surface"),
            )
            .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"));
        let spot_metrics = [MetricId::Delta, MetricId::Gamma];

        assert_eq!(Instrument::expiry(&option), Some(option.expiry));
        let result = STANDARD
            .pricers()
            .price_with_metrics(
                &option,
                ModelKey::MonteCarloGBM,
                &market,
                as_of,
                &spot_metrics,
                PricingOptions::default(),
            )
            .expect("Asian MC price and paired spot Greeks");

        assert_eq!(result.value.currency(), Currency::USD);
        // Offline quadrature over the first fixing (181/365), using
        // conditional lognormal calls at expiry. USD per spot unit,
        // with 1 USD step. Tolerances round up five standard errors at
        // the default 100,000 paths, estimated separately from 200,000
        // plain GBM samples.
        assert!((result.value.amount() - 957.7435393952).abs() < 23.0);
        assert_eq!(
            result.provenance.as_ref().expect("model provenance").model,
            ModelKey::MonteCarloGBM,
        );
        for (metric, prefix, expected, tolerance) in [
            (MetricId::Delta, "delta", 60.4281983723, 0.90),
            (MetricId::Gamma, "gamma", 1.9167855919, 0.18),
        ] {
            let value = result.get_measures().get(&metric).expect("requested Greek");
            assert!(
                (value - expected).abs() < tolerance,
                "{metric}: {value} vs {expected}"
            );
            let se = result
                .get_measures()
                .get(&MetricId::custom(format!("{prefix}_mc_stderr")))
                .copied()
                .expect("paired MC stderr");
            let lo = result
                .get_measures()
                .get(&MetricId::custom(format!("{prefix}_mc_ci_95_low")))
                .copied()
                .expect("paired MC CI low");
            let hi = result
                .get_measures()
                .get(&MetricId::custom(format!("{prefix}_mc_ci_95_high")))
                .copied()
                .expect("paired MC CI high");
            assert!(
                se > 0.0 && lo < *value && *value < hi,
                "{prefix}: se={se}, ci=({lo}, {hi})"
            );
        }

        // Unqualified stochastic vol-bump stencils are refused with a structured error (Rec 11 Cl. 4).
        for unqualified in [MetricId::Vega, MetricId::Vanna, MetricId::Volga] {
            let err = STANDARD
                .pricers()
                .price_with_metrics(
                    &option,
                    ModelKey::MonteCarloGBM,
                    &market,
                    as_of,
                    std::slice::from_ref(&unqualified),
                    PricingOptions::default(),
                )
                .expect_err("unqualified stochastic vol stencil must be refused");
            assert!(
                err.to_string().contains("Unqualified stochastic"),
                "{unqualified}: unexpected error {err}"
            );
        }
    }

    #[test]
    fn asian_mc_registry_expired_vanna_volga_need_only_realized_fixings() {
        let mut option = option();
        option.fixing_authority =
            Some(finstack_quant_core::market_data::scalars::SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            });
        option.payment_date = None;
        option.payment_status =
            Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
        option.past_fixings = vec![
            (date!(2025 - 07 - 01), 100.0),
            (date!(2026 - 01 - 01), 120.0),
        ];
        let market = MarketContext::new();
        let metrics = [MetricId::Vanna, MetricId::Volga];
        let registry = STANDARD.pricers();

        for (as_of, status) in [
            (
                option.expiry,
                finstack_quant_valuations::instruments::PaymentDisposition::Pending,
            ),
            (
                date!(2026 - 01 - 02),
                finstack_quant_valuations::instruments::PaymentDisposition::Discharged,
            ),
        ] {
            option.payment_status = Some(status);
            let err = registry
                .price_with_metrics(
                    &option,
                    ModelKey::MonteCarloGBM,
                    &market,
                    as_of,
                    &metrics,
                    PricingOptions::default(),
                )
                .expect_err(
                    "expired second-order Greeks return MetricNotApplicable without live inputs",
                );
            assert!(
                err.to_string().contains("not applicable"),
                "unexpected error: {err}"
            );
        }

        option.payment_status =
            Some(finstack_quant_valuations::instruments::PaymentDisposition::Pending);
        option.past_fixings.pop();
        let error = registry
            .price_with_metrics(
                &option,
                ModelKey::MonteCarloGBM,
                &market,
                option.expiry,
                &metrics,
                PricingOptions::default(),
            )
            .expect_err("expired pricing must still require every historical fixing");
        assert!(error.to_string().contains("missing a past fixing"));
    }

    #[test]
    fn wired_mc_instruments_publish_paired_crn_spot_greeks() {
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_valuations::instruments::equity::autocallable::Autocallable;
        use finstack_quant_valuations::instruments::equity::cliquet_option::CliquetOption;
        use finstack_quant_valuations::instruments::exotics::barrier_option::BarrierOption;
        use finstack_quant_valuations::instruments::exotics::lookback_option::LookbackOption;
        use finstack_quant_valuations::instruments::exotics::range_accrual::RangeAccrual;
        use finstack_quant_valuations::instruments::fx::fx_barrier_option::FxBarrierOption;
        use std::sync::Arc;

        let as_of = date!(2024 - 01 - 02);
        let usd = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("usd");
        let eur = DiscountCurve::flat("EUR-OIS", as_of, 0.03, DayCount::Act365F).expect("eur");
        let eq_vol = VolSurface::builder("SPX-VOL")
            .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.05, 1.0, 3.0])
            .secondary_values(&[100.0, 4500.0, 6000.0])
            .row(&[0.20; 3])
            .row(&[0.20; 3])
            .row(&[0.20; 3])
            .build()
            .expect("eq vol");
        let fx_vol = VolSurface::builder("EURUSD-VOL")
            .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 1.0, 2.0])
            .secondary_values(&[0.9, 1.1, 1.3])
            .row(&[0.10; 3])
            .row(&[0.10; 3])
            .row(&[0.10; 3])
            .build()
            .expect("fx vol");
        let fx_provider = SimpleFxProvider::new();
        fx_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("fx quote");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price("SPX-SPOT", MarketScalar::unitless(4500.0).expect("spx"))
            .insert_price("SPX-DIV", MarketScalar::unitless(0.015).expect("div"))
            .insert_price("EURUSD-SPOT", MarketScalar::unitless(1.10).expect("fx"))
            .insert_fx(FxMatrix::new(Arc::new(fx_provider), None));

        let mut barrier = BarrierOption::example().expect("barrier");
        barrier.monitoring_start_date = Some(as_of);
        barrier.expiry = date!(2024 - 12 - 20);
        barrier.strike = 4500.0;
        barrier.barrier = 5200.0;
        barrier.spot_id = "SPX-SPOT".into();
        barrier.vol_surface_id = "SPX-VOL".into();
        barrier.discount_curve_id = "USD-OIS".into();
        barrier.div_yield_id = Some("SPX-DIV".into());
        barrier.instrument_pricing_overrides.model_config.mc_paths = Some(2_048);

        let mut lookback = LookbackOption::example().expect("lookback");
        lookback.monitoring_start = Some(as_of);
        lookback.expiry = date!(2024 - 12 - 20);
        lookback.strike = Some(4500.0);
        lookback.spot_id = "SPX-SPOT".into();
        lookback.vol_surface_id = "SPX-VOL".into();
        lookback.discount_curve_id = "USD-OIS".into();
        lookback.div_yield_id = Some("SPX-DIV".into());
        lookback.instrument_pricing_overrides.model_config.mc_paths = Some(2_048);

        let mut range = RangeAccrual::example().expect("range");
        range.terms.start_date = as_of;
        range.terms.initial_level = Some(4500.0);
        range.terms.spot_id = "SPX-SPOT".into();
        range.terms.vol_surface_id = "SPX-VOL".into();
        range.terms.discount_curve_id = "USD-OIS".into();
        range.instrument_pricing_overrides.model_config.mc_paths = Some(2_048);

        let mut cliquet = CliquetOption::example().expect("cliquet");
        cliquet.instrument_pricing_overrides.model_config.mc_paths = Some(2_048);
        cliquet
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("paired_test".into());

        let mut autocall = Autocallable::example().expect("autocall");
        autocall.spot_id = "SPX-SPOT".into();
        autocall.vol_surface_id = "SPX-VOL".into();
        autocall.discount_curve_id = "USD-OIS".into();
        autocall.div_yield_id = Some("SPX-DIV".into());
        autocall.initial_level = Some(4500.0);
        autocall.observations.retain(|obs| obs.date > as_of);
        autocall.instrument_pricing_overrides.model_config.mc_paths = Some(2_048);
        autocall
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("paired_test".into());

        let mut fx_barrier = FxBarrierOption::example().expect("fx_barrier");
        fx_barrier.monitoring_start_date = Some(as_of);
        fx_barrier
            .instrument_pricing_overrides
            .model_config
            .mc_paths = Some(2_048);
        fx_barrier
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("paired_test".into());

        let instruments: Vec<(&str, &dyn Instrument)> = vec![
            ("barrier", &barrier),
            ("lookback", &lookback),
            ("range_accrual", &range),
            ("cliquet", &cliquet),
            ("autocallable", &autocall),
            ("fx_barrier", &fx_barrier),
        ];

        let registry = STANDARD.pricers();
        for (name, inst) in instruments {
            let res = registry
                .price_with_metrics(
                    inst,
                    ModelKey::MonteCarloGBM,
                    &market,
                    as_of,
                    &[MetricId::Delta, MetricId::Gamma],
                    PricingOptions::default(),
                )
                .unwrap_or_else(|e| panic!("{name}: paired MC spot Greeks failed: {e}"));
            let m = res.get_measures();
            for (metric, prefix) in [(MetricId::Delta, "delta"), (MetricId::Gamma, "gamma")] {
                let val = m[&metric];
                let se = m[&MetricId::custom(format!("{prefix}_mc_stderr"))];
                let lo = m[&MetricId::custom(format!("{prefix}_mc_ci_95_low"))];
                let hi = m[&MetricId::custom(format!("{prefix}_mc_ci_95_high"))];
                let paths = m[&MetricId::custom(format!("{prefix}_mc_num_paths"))];
                assert!(val.is_finite(), "{name} {prefix} must be finite");
                assert!(
                    se.is_finite() && se >= 0.0,
                    "{name} {prefix}_mc_stderr={se}"
                );
                assert!(
                    lo <= val && val <= hi,
                    "{name} {prefix} CI ({lo}, {hi}) must bracket {val}"
                );
                assert_eq!(paths, 2_048.0, "{name} {prefix}_mc_num_paths");
            }
        }
    }
}
