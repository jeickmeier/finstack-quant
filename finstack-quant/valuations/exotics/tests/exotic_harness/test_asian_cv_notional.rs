//! Regression tests for the arithmetic-Asian control-variate notional scaling.
//!
//! The CV adjustment mixes per-path MC payoffs (notional-scaled) with the
//! analytical geometric-Asian control mean. The control must be scaled to the
//! same notional units before the adjustment; a per-unit control silently
//! collapses the adjusted price by roughly `β·P_geo·(N−1)` for notional `N`.
//!
//! Independent NumPy replay, seed 10272601762591823250, Philox4x32-10
//! groups 0..1000 for OLS and 1000..21000 for pricing, the exact
//! Kemna-Vorst geometric control mean, and OLS adjustment at 5% discount /
//! 1% dividend yield.

mod cv_notional_tests {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::Position;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
    use finstack_quant_valuations_exotics::EXOTICS;
    use finstack_quant_valuations_exotics::exotics::asian_option::{AsianMcEstimator, AsianOption};
    use time::Month;

    const SPOT: f64 = 100.0;
    const STRIKE: f64 = 100.0;
    const VOL: f64 = 0.20;
    const RATE: f64 = 0.05;
    const DIV_YIELD: f64 = 0.01;

    fn date(y: i32, m: Month, d: u8) -> Date {
        Date::from_calendar_date(y, m, d).expect("valid test date")
    }

    fn market(as_of: Date) -> MarketContext {
        let discount = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[(5.0, RATE)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .expect("discount curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .row(&[VOL; 5])
            .build()
            .expect("vol surface");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(SPOT, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
            )
    }

    fn arithmetic_asian(option_type: OptionType, notional: f64, expiry: Date) -> AsianOption {
        let mut overrides = InstrumentPricingOverrides::default();
        overrides.model_config.mc_paths = Some(20_000);
        overrides.model_config.asian_control_pilot_groups = Some(1_000);
        AsianOption {
            id: InstrumentId::new("ASIAN-CV-NOTIONAL"),
            underlying_ticker: "SPX".to_string(),
            spot_id: "SPX".into(),
            strike: STRIKE,
            option_type,
            position: Position::Long,
            expiry,
            payment_date: None,
            payment_status: None,
            fixing_authority: None,
            mc_estimator: Some(AsianMcEstimator::GeometricControlVariate),
            averaging_method: AveragingMethod::Arithmetic,
            quantity: notional,
            currency: Currency::USD,
            fixing_dates: vec![
                date(2025, Month::April, 1),
                date(2025, Month::July, 1),
                date(2025, Month::October, 1),
                date(2026, Month::January, 1),
            ],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPX-VOL".into(),
            div_yield_id: Some("SPX-DIV".into()),
            instrument_pricing_overrides: overrides,
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        }
    }

    fn priced(option_type: OptionType, notional: f64) -> f64 {
        let as_of = date(2025, Month::January, 1);
        let expiry = date(2026, Month::January, 1);
        let market = market(as_of);
        let option = arithmetic_asian(option_type, notional, expiry);

        let registry = EXOTICS.pricers();
        let pricer = registry
            .get_pricer(PricerKey::new(
                InstrumentType::AsianOption,
                ModelKey::MonteCarloGBM,
            ))
            .expect("Asian MC pricer is registered");
        pricer
            .price_dyn(&option, &market, as_of)
            .expect("Asian MC price")
            .value
            .amount()
    }

    // Split the 1e-10 per-unit agreement budget between the two
    // positions so a regression in either price fails independently.
    fn assert_notional_linear(option_type: OptionType, unit: f64, scaled: f64) {
        let unit_pv = priced(option_type, 1.0);
        let scaled_pv = priced(option_type, 100_000.0);
        assert!((unit_pv - unit).abs() < 5e-11, "{unit_pv} vs {unit}");
        assert!((scaled_pv - scaled).abs() < 5e-6, "{scaled_pv} vs {scaled}");
    }

    #[test]
    fn arithmetic_asian_call_cv_price_scales_with_notional() {
        assert_notional_linear(
            OptionType::Call,
            6.539_474_602_660_647,
            653_947.460_266_064_7,
        );
    }

    #[test]
    fn arithmetic_asian_put_cv_price_scales_with_notional() {
        assert_notional_linear(
            OptionType::Put,
            4.135_755_873_319_341,
            413_575.587_331_934_1,
        );
    }
}
