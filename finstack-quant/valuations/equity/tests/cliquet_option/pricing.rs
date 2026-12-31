//! Cliquet pricing, historical resets and Monte Carlo diagnostics.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetPayoffType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, Pricer, PricerKey};
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_equity::EQUITY;
use finstack_quant_valuations_equity::cliquet_option::CliquetOption;
use finstack_quant_valuations_test_support::date::date;

fn cliquet_pricer() -> &'static dyn Pricer {
    EQUITY
        .pricers()
        .get_pricer(PricerKey::new(
            InstrumentType::CliquetOption,
            ModelKey::MonteCarloGBM,
        ))
        .expect("registered cliquet pricer")
}

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let surface = VolSurface::builder("SPX-VOL")
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .secondary_values(&[80.0, 100.0, 120.0, 140.0])
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .build()
        .expect("surface");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
}

fn live_option() -> CliquetOption {
    CliquetOption::builder()
        .payoff_type(CliquetPayoffType::Additive)
        .id(InstrumentId::new("CLIQ-TEST"))
        .strike_setting_date_opt(Some(date(2024, 1, 1)))
        .underlying_ticker("SPX".to_string())
        .reset_dates(vec![date(2024, 6, 30), date(2024, 12, 31)])
        .expiry(date(2024, 12, 31))
        .local_cap(0.05)
        .local_floor(0.0)
        .global_cap(0.20)
        .global_floor(0.0)
        .notional(Money::from((100_000_i64, Currency::USD)))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(100_000)
                .with_mc_seed_scenario("base"),
        )
        .attributes(Attributes::new())
        .build()
        .expect("cliquet option")
}

#[test]
fn capture_cliquet_dates_separate_reset_grid_from_deferred_payment() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2024, 1, 1);
    let market = market(as_of);
    let mut option = live_option();
    option.reset_dates = vec![
        date(2024, 3, 31),
        date(2024, 6, 30),
        date(2024, 9, 30),
        date(2024, 12, 31),
    ];
    option.expiry = date(2025, 2, 1);
    let price = || option.base_value(&market, as_of);
    let ordinary = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(3, 17)),
        tree: None,
    };
    let (observed, capture) = with_capture(Some(&request), price).unwrap();
    assert_eq!(ordinary, observed);
    let data = capture.unwrap().paths.unwrap();
    assert_eq!(data.as_of, Some(as_of));
    let expected = std::iter::once(Some(as_of))
        .chain(option.reset_dates.iter().copied().map(Some))
        .collect::<Vec<_>>();
    for path in &data.paths {
        assert_eq!(path.dates, expected);
        assert_eq!(path.times.len(), 5);
        assert_eq!(path.cashflows[0].payment_date, Some(option.expiry));
        assert_eq!(
            path.cashflows[0].discount_factor,
            Some(data.parameters["settlement_discount_factor"])
        );
    }
}

/// A negative `global_floor` is a silently-inert knob on this instrument:
/// the engine prices the LONG OPTION LEG, whose payoff is floored at zero,
/// so a capital-at-risk floor like −20% can never bind. Accepting it would
/// let a user believe they modelled a 20%-max-loss note while the engine
/// silently prices full downside protection. Validation must fail closed.
#[test]
fn negative_global_floor_is_rejected_as_inert_config() {
    let mut option = live_option();
    option.global_floor = -0.20;

    let err = option
        .validate()
        .expect_err("negative global_floor must be rejected, not silently ignored");
    assert!(
        err.to_string().contains("global_floor"),
        "error must name the field: {err}"
    );
}

#[test]
fn live_zero_cap_preserves_absolute_uncertainty_on_json_round_trip() {
    let as_of = date(2024, 1, 1);
    let mut option = live_option();
    option.global_cap = 0.0;
    let result = cliquet_pricer()
        .price_dyn(&option, &market(as_of), as_of)
        .expect("live cliquet with zero cap and floor");
    let wire = serde_json::to_string(&result).expect("serialize zero price");
    let restored: ValuationResult =
        serde_json::from_str(&wire).expect("restore numeric diagnostics");
    assert_eq!(restored.value.amount(), 0.0);
    for id in ["mc_stderr", "mc_ci_95_low", "mc_ci_95_high"] {
        assert_eq!(
            restored.get_measures().get(&MetricId::custom(id)),
            Some(&0.0)
        );
    }
    assert!(
        !restored
            .get_measures()
            .contains_key(&MetricId::custom("mc_relative_stderr"))
    );
}

#[test]
fn fixed_cliquet_uses_the_payment_clock_and_requires_same_day_evidence() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::instruments::PaymentDisposition::{Discharged, Pending};
    let as_of = date(2024, 1, 30);
    let mut option = live_option();
    option.day_count = DayCount::ThirtyE360;
    option.notional = Money::from((1000_i64, Currency::USD));
    option.initial_level = Some(100.);
    option.reset_dates = vec![as_of];
    option.past_fixings = vec![(as_of, 110.)];
    option.expiry = date(2024, 1, 31);
    // MC21 reference: capped USD 50, one ACT/365F day at 5%, zero
    // remaining 30E/360 model time. No current spot or volatility quote.
    let curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();
    let market = MarketContext::new().insert(curve).unwrap();
    let pv = option.base_value(&market, as_of).unwrap();
    assert!((pv.amount() - 49.993151154).abs() < 1e-9);
    let empty = MarketContext::new();
    assert!(option.base_value(&empty, option.expiry).is_err());
    option.payment_status = Some(Pending);
    assert_eq!(
        option.base_value(&empty, option.expiry).unwrap().amount(),
        50.
    );
    assert!(option.base_value(&empty, date(2024, 2, 1)).is_err());
    option.payment_status = Some(Discharged);
    assert!(option.base_value(&empty, as_of).is_err());
    assert_eq!(
        option.base_value(&empty, option.expiry).unwrap().amount(),
        0.
    );
}

#[test]
fn expired_cliquet_returns_zero_for_price_and_unitless_spot() {
    let as_of = date(2025, 1, 1);
    let mut option = CliquetOption::example().expect("example");
    assert!(option.base_value(&MarketContext::new(), as_of).is_err());
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Discharged);

    let unitless_market = market(as_of);
    let price_market = unitless_market.clone().insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );

    let pv_unitless = option
        .base_value(&unitless_market, as_of)
        .expect("unitless pv");
    let pv_price = option.base_value(&price_market, as_of).expect("price pv");

    assert_eq!(pv_unitless.amount(), 0.0);
    assert_eq!(pv_price.amount(), 0.0);
}

#[test]
fn cliquet_rejects_missing_dividend_yield_when_id_is_configured() {
    let as_of = date(2024, 1, 1);
    let option = live_option();
    let err = option
        .base_value(&market(as_of), as_of)
        .expect("base case should succeed");
    assert!(err.amount().is_finite());

    let missing_div_market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("SPX-VOL")
                .expiry_clock(
                    finstack_quant_valuations_test_support::volatility::act365f_clock(as_of),
                )
                .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .secondary_values(&[80.0, 100.0, 120.0, 140.0])
                .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
                .quote_type(
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                )
                .interpolation_mode(
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                )
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .build()
                .expect("surface"),
        )
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );

    let err = option
        .base_value(&missing_div_market, as_of)
        .expect_err("missing div should error");
    assert!(err.to_string().contains("Failed to fetch dividend yield"));
}

#[test]
fn cliquet_rejects_price_scalar_dividend_yield_and_keeps_multiplicative_seeded() {
    let as_of = date(2024, 1, 1);
    let mut option = live_option();
    option.payoff_type = CliquetPayoffType::Multiplicative;

    let bad_market = market(as_of).insert_price(
        "SPX-DIV",
        MarketScalar::price(Money::from((1_i64, Currency::USD))),
    );
    let err = option
        .base_value(&bad_market, as_of)
        .expect_err("price div should error");
    assert!(err.to_string().contains("unitless scalar"));

    let good_market = market(as_of);
    let pv1 = option.base_value(&good_market, as_of).expect("pv1");
    let pv2 = option.base_value(&good_market, as_of).expect("pv2");
    assert_eq!(pv1.amount(), pv2.amount());
}

/// Calendar-arbitrageable total variance must fail pricing rather than
/// being floored into an internally inconsistent path process.
#[test]
fn cliquet_rejects_non_monotone_total_variance_surface() {
    let as_of = date(2024, 1, 1);

    // Steeply *inverted* vol term structure: short-dated vol far exceeds
    // long-dated vol, so total variance σ²·t is NON-monotone in maturity.
    //   t = 0.5: σ = 0.60 => total var = 0.36 * 0.5 = 0.18
    //   t = 1.0: σ = 0.20 => total var = 0.04 * 1.0 = 0.04  (< 0.18!)
    let inverted_surface = VolSurface::builder("SPX-VOL")
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .secondary_values(&[80.0, 100.0, 120.0, 140.0])
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.80, 0.80, 0.80, 0.80])
        .row(&[0.60, 0.60, 0.60, 0.60])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.15, 0.15, 0.15, 0.15])
        .build()
        .expect("inverted surface");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(inverted_surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        );

    // Reset dates at ~0.5y and ~1.0y exercise the non-monotone period.
    let option = CliquetOption::builder()
        .payoff_type(CliquetPayoffType::Additive)
        .id(InstrumentId::new("CLIQ-NONMONO"))
        .strike_setting_date_opt(Some(as_of))
        .underlying_ticker("SPX".to_string())
        .reset_dates(vec![date(2024, 7, 1), date(2024, 12, 31)])
        .expiry(date(2024, 12, 31))
        .local_cap(0.05)
        .local_floor(0.0)
        .global_cap(0.20)
        .global_floor(0.0)
        .notional(Money::from((100_000_i64, Currency::USD)))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(100_000)
                .with_mc_seed_scenario("base"),
        )
        .attributes(Attributes::new())
        .build()
        .expect("non-monotone cliquet");

    let error = option
        .base_value(&market, as_of)
        .expect_err("non-monotone total variance must fail");
    assert!(error.to_string().contains("total variance is non-monotone"));
}

/// Seasoned cliquet: reset dates strictly before as_of without fixings
/// (or without the strike-set level) must error, never silently reprice
/// as a shorter new contract.
#[test]
fn seasoned_cliquet_requires_initial_level_and_fixings() {
    let as_of = date(2024, 9, 1); // first reset (2024-06-30) is past
    let option = live_option();
    let mkt = market(as_of);

    let err = option
        .base_value(&mkt, as_of)
        .expect_err("missing initial_level");
    assert!(
        err.to_string().contains("initial_level"),
        "expected initial_level error, got: {err}"
    );

    let mut with_level = live_option();
    with_level.initial_level = Some(100.0);
    let err = with_level
        .base_value(&mkt, as_of)
        .expect_err("missing fixing");
    assert!(
        err.to_string().contains("past_fixings"),
        "expected past_fixings error, got: {err}"
    );
}

/// A seasoned cliquet must carry its locked-in past period returns: with a
/// positive locked-in return it is worth strictly more than the identical
/// contract whose past period return was zero.
#[test]
fn seasoned_cliquet_carries_locked_in_returns() {
    let as_of = date(2024, 9, 1);
    let mkt = market(as_of);

    // Past period 100 -> 104 (capped at 5%): locked-in +4%.
    let mut up = live_option();
    up.initial_level = Some(100.0);
    up.past_fixings = vec![(date(2024, 6, 30), 104.0)];

    // Past period flat: locked-in 0%.
    let mut flat = live_option();
    flat.initial_level = Some(100.0);
    flat.past_fixings = vec![(date(2024, 6, 30), 100.0)];

    let pv_up = up.base_value(&mkt, as_of).expect("pv up");
    let pv_flat = flat.base_value(&mkt, as_of).expect("pv flat");
    assert!(
        pv_up.amount() > pv_flat.amount(),
        "locked-in +4% must be worth more than locked-in 0%: up={} flat={}",
        pv_up.amount(),
        pv_flat.amount()
    );
    // The locked-in return is worth roughly 4% of notional discounted; it
    // must not have been silently discarded (old behavior: identical PVs).
    assert!(
        pv_up.amount() - pv_flat.amount() > 1_000.0,
        "locked-in return contribution too small: diff={}",
        pv_up.amount() - pv_flat.amount()
    );
}

/// A cliquet whose reset dates are all observed is a deterministic
/// cashflow: clamp the locked-in returns and discount from expiry.
#[test]
fn fully_observed_cliquet_is_deterministic() {
    let as_of = date(2025, 1, 10);
    let mkt = market(as_of);

    let mut option = live_option();
    option.expiry = date(2025, 1, 31); // settlement after last reset
    option.initial_level = Some(100.0);
    // Periods: 100->103 (+3%), 103->105.06 (~+2%); both inside the 5% cap.
    option.past_fixings = vec![(date(2024, 6, 30), 103.0), (date(2024, 12, 31), 105.06)];

    let pv = option.base_value(&mkt, as_of).expect("deterministic pv");

    // USD 5,000 due in 21 days, evaluated offline with Hagan-West
    // monotone-convex interpolation of the 0.97 and 0.94 annual discounts.
    let expected = 4991.31391250246;
    assert!(
        (pv.amount() - expected).abs() < 1e-9,
        "fully observed cliquet must be deterministic: pv={} expected={expected}",
        pv.amount()
    );
}

/// A cliquet's return is fixed on the final reset date but the contract
/// pays at `expiry` (settlement), so the live MC branch must discount the
/// terminal payoff with `DF(as_of, expiry)` — exactly like the
/// fully-observed branch of the same pricer. Two otherwise-identical
/// cliquets whose expiry differs only by a settlement gap after the last
/// reset simulate identical paths (same id-derived seed, same reset
/// schedule and horizon), so their PVs must differ by exactly the
/// discount-factor ratio between the two settlement dates.
///
/// Before the fix the MC branch discounted at `reset_dates.last()`, so the
/// two PVs were identical and the settlement gap was silently ignored.
#[test]
fn live_cliquet_discounts_terminal_payoff_at_expiry_not_last_reset() {
    let as_of = date(2024, 1, 1);
    let mkt = market(as_of);

    let pay_at_reset = live_option(); // expiry == last reset (2024-12-31)
    let mut deferred = live_option();
    deferred.expiry = date(2025, 6, 30); // six-month settlement gap

    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(3, 17)),
        tree: None,
    };
    let (at_reset, reset_capture) =
        with_capture(Some(&request), || pay_at_reset.base_value(&mkt, as_of)).unwrap();
    let (delayed, delayed_capture) =
        with_capture(Some(&request), || deferred.base_value(&mkt, as_of)).unwrap();
    assert!(delayed.amount() > 0.0 && delayed.amount() < at_reset.amount());

    // Check the actual cashflows with the Hagan-West discounts at ACT/365F
    // days 365 and 546, independently evaluated from the annual curve quotes.
    let resets = reset_capture.unwrap().paths.unwrap();
    let payments = delayed_capture.unwrap().paths.unwrap();
    assert_eq!(resets.paths.len(), 3);
    assert_eq!(payments.paths.len(), 3);
    for (reset, payment) in resets.paths.iter().zip(&payments.paths) {
        let first = &reset.cashflows[0];
        let second = &payment.cashflows[0];
        assert_eq!(first.amount, second.amount);
        assert_eq!(first.payment_date, Some(pay_at_reset.expiry));
        assert_eq!(second.payment_date, Some(deferred.expiry));
        assert!((first.discount_factor.unwrap() - 0.97).abs() < 1e-12);
        assert!((second.discount_factor.unwrap() - 0.955091395939622).abs() < 1e-12);
    }
}

/// W-36: an explicitly scheduled inception fixing establishes the same
/// anchor as the recorded initial level without creating a return.
///
/// Before the fix, `reset_times` was built from ALL `reset_dates` with no
/// `t > 0` filter, so the t=0 reset recorded `initial_spot` as
/// `reset_spots[0]`. With a *positive* `local_floor` that phantom period
/// contributes a guaranteed `local_floor` of fake return (`0.max(floor)`),
/// inflating every path's payoff and making the two prices diverge.
#[test]
fn cliquet_t0_strike_setting_contributes_no_period() {
    let as_of = date(2024, 1, 1);

    // Positive local floor: a guaranteed-zero phantom period would pay
    // `local_floor`, so the bug is observable as a price difference.
    let local_floor = 0.01;

    // Spot observed on the contractual strike-setting date.
    let with_t0 = CliquetOption::builder()
        .payoff_type(CliquetPayoffType::Additive)
        .id(InstrumentId::new("CLIQ-T0"))
        .underlying_ticker("SPX".to_string())
        .strike_setting_date_opt(Some(as_of))
        .reset_dates(vec![date(2024, 6, 30), date(2024, 12, 31)])
        .expiry(date(2024, 12, 31))
        .local_cap(0.05)
        .local_floor(local_floor)
        .global_cap(0.50)
        .global_floor(0.0)
        .notional(Money::from((100_000_i64, Currency::USD)))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(100_000)
                .with_mc_seed_scenario("base"),
        )
        .attributes(Attributes::new())
        .build()
        .expect("with-t0 cliquet");

    // Same contract with its initial level already fixed.
    let without_t0 = CliquetOption::builder()
        .initial_level_opt(Some(100.0))
        .payoff_type(CliquetPayoffType::Additive)
        .id(InstrumentId::new("CLIQ-T0"))
        .underlying_ticker("SPX".to_string())
        .reset_dates(vec![date(2024, 6, 30), date(2024, 12, 31)])
        .expiry(date(2024, 12, 31))
        .local_cap(0.05)
        .local_floor(local_floor)
        .global_cap(0.50)
        .global_floor(0.0)
        .notional(Money::from((100_000_i64, Currency::USD)))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(100_000)
                .with_mc_seed_scenario("base"),
        )
        .attributes(Attributes::new())
        .build()
        .expect("without-t0 cliquet");

    let mkt = market(as_of);
    let mut ambiguous = with_t0.clone();
    ambiguous.reset_dates.insert(0, as_of);
    assert!(ambiguous.base_value(&mkt, as_of).is_err());
    ambiguous.strike_setting_date = None;
    assert!(ambiguous.base_value(&mkt, as_of).is_err());
    let pv_with = with_t0.base_value(&mkt, as_of).expect("pv with t0 reset");
    let pv_without = without_t0
        .base_value(&mkt, as_of)
        .expect("pv without t0 reset");

    assert_eq!(
        pv_with.amount(),
        pv_without.amount(),
        "a t=0 strike-set reset must not change the cliquet price; \
         with={} without={}",
        pv_with.amount(),
        pv_without.amount()
    );
}
#[test]
fn future_resets_must_bind_to_distinct_positive_model_times() {
    let as_of = date(2024, 1, 30);
    let market = market(as_of);
    let mut option = live_option();
    option.initial_level = Some(100.0);
    option.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
    for dates in [
        vec![date(2024, 1, 31), option.expiry],
        vec![date(2024, 3, 30), date(2024, 3, 31), option.expiry],
    ] {
        option.reset_dates = dates;
        assert!(cliquet_pricer().price_dyn(&option, &market, as_of).is_err());
    }
}

#[test]
fn fixed_run_checks_precision_only_after_using_the_entire_budget() {
    let as_of = date(2024, 1, 1);
    let market = market(as_of);
    let mut option = live_option();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(5_100);
    let pricer = cliquet_pricer();
    let baseline = pricer.price_dyn(&option, &market, as_of).unwrap();
    option
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(f64::MAX);
    let result = pricer.price_dyn(&option, &market, as_of).unwrap();
    assert_eq!(result.value, baseline.value);
    assert_eq!(
        result.get_measures()[&MetricId::custom("mc_num_paths")],
        5_100.0
    );
    option
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(f64::MIN_POSITIVE);
    let err = pricer.price_dyn(&option, &market, as_of).unwrap_err();
    assert!(err.to_string().contains("fixed budget of 5100"));
}

#[test]
fn registry_result_reports_monte_carlo_uncertainty() {
    let as_of = date(2024, 1, 1);
    let mut option = live_option();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    let result = cliquet_pricer()
        .price_dyn(&option, &market(as_of), as_of)
        .expect("cliquet result");

    for key in [
        "mc_stderr",
        "mc_ci_95_low",
        "mc_ci_95_high",
        "mc_num_paths",
        "mc_num_simulated_paths",
        "mc_relative_stderr",
    ] {
        assert!(result.get_measures().contains_key(&MetricId::custom(key)));
    }
    assert_eq!(
        result.get_measures()[&MetricId::custom("mc_num_paths")],
        64.0
    );
    assert_eq!(
        result.get_measures()[&MetricId::custom("mc_num_simulated_paths")],
        128.0
    );

    option
        .instrument_pricing_overrides
        .model_config
        .mc_antithetic = Some(false);
    let unpaired = cliquet_pricer()
        .price_dyn(&option, &market(as_of), as_of)
        .expect("unpaired cliquet result");
    assert_eq!(
        unpaired.get_measures()[&MetricId::custom("mc_num_simulated_paths")],
        64.0
    );
}
