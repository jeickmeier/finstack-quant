//! Independent reciprocal-NDF and total-trade barrier rebate contracts.

use finstack_quant_core::types::PayoutTiming;
use finstack_quant_core::{
    currency::Currency,
    dates::{Date, DayCount},
    market_data::{
        context::MarketContext,
        scalars::MarketScalar,
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::DiscountCurve,
    },
    money::Money,
    types::BarrierType,
};
use finstack_quant_valuations::instruments::fx::NdfQuoteConvention;
use finstack_quant_valuations::instruments::{
    Instrument, exotics::barrier_option::BarrierOption, fx::ndf::Ndf,
};
use time::macros::date;

fn market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("zero discount curve"),
        )
        .expect("insert market curve")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_surface(
            VolSurface::builder("SPX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0])
                .secondary_values(&[100.0])
                .row(&[0.2])
                .build()
                .expect("volatility"),
        )
}

#[test]
fn production_barrier_ndf_reciprocal_quotes_keep_long_base_payoff() {
    // The fixing date: the recorded fixing is known from here on.
    let as_of = date!(2024 - 06 - 28);
    let market = market(as_of);
    let mut inverse = Ndf::example().expect("example");
    inverse.base_currency = Currency::CNY;
    inverse.settlement_currency = Currency::USD;
    inverse.notional = Money::from((7_000_000_i64, Currency::CNY));
    inverse.fixing_date = date!(2024 - 06 - 28);
    inverse.maturity = date!(2024 - 07 - 02);
    inverse.contract_rate = 7.0;
    inverse.observed_fixing = Some(8.0);
    inverse.domestic_discount_curve_id = "USD-OIS".into();
    inverse.quote_convention = NdfQuoteConvention::BasePerSettlement;
    let mut direct = inverse.clone();
    direct.quote_convention = NdfQuoteConvention::SettlementPerBase;
    direct.contract_rate = 0.142_857_142_857_142_85;
    direct.observed_fixing = Some(0.125);
    // Long 7m CNY loses USD value when CNY weakens from 7 to 8 per USD:
    // 7m / 8 - 7m / 7 = -125,000 USD in either quotation convention.
    for contract in [&inverse, &direct] {
        let pv = contract.value(&market, as_of).expect("NDF value");
        assert_eq!(pv.currency(), Currency::USD);
        assert!((pv.amount() + 125_000.0).abs() < 1e-8, "{pv}");
    }
    // USD settlements for explicit fixings one basis point either side
    // of each starting quote, from the same long CNY economics.
    for (mut contract, fixing, expected) in [
        (inverse.clone(), 8.0008, -125_087.491_250_874_94),
        (inverse, 7.9992, -124_912.491_249_124_87),
        (direct.clone(), 0.1250125, -124_912.5),
        (direct, 0.1249875, -125_087.5),
    ] {
        contract.observed_fixing = Some(fixing);
        let pv = contract.value(&market, as_of).expect("NDF value");
        assert!((pv.amount() - expected).abs() < 1e-8, "{pv}");
    }
}

fn barrier() -> BarrierOption {
    let mut option = BarrierOption::example().expect("barrier option");
    option.strike = 100.0;
    option.barrier = 120.0;
    option.barrier_type = BarrierType::UpAndOut;
    option.expiry = date!(2025 - 01 - 02);
    option.day_count = DayCount::Act365F;
    option.div_yield_id = None;
    option.monitoring = finstack_quant_valuations::instruments::Monitoring::Continuous;
    option.monitoring_start_date = Some(date!(2024 - 01 - 02));
    option.quantity = 1_000.0;
    option.rebate = Some(Money::from((25_i64, Currency::USD)));
    option
}

#[test]
fn production_barrier_ndf_known_expiry_rebate_is_total_trade_money() {
    let as_of = date!(2024 - 01 - 02);
    let market = market(as_of);
    let mut option = barrier();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    option
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    option.observed_barrier_breached = Some(true);
    option.rebate_timing = Some(PayoutTiming::AtExpiry);
    for scale in [1.0, 1_000.0] {
        option.quantity = scale;
        assert!(
            (option.value(&market, as_of).expect("known rebate").amount() - 25.0).abs() < 1e-10
        );
    }
}

#[test]
fn production_barrier_ndf_expired_at_hit_rebate_has_already_been_paid() {
    let mut option = barrier();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    option
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    option.observed_barrier_breached = Some(true);
    option.rebate_timing = Some(PayoutTiming::AtHit);
    option.at_hit_payment = Some(
        finstack_quant_valuations::instruments::AtHitPayment::Discharged {
            hit_date: date!(2024 - 01 - 02),
            discharge_date: date!(2024 - 01 - 02),
        },
    );
    option.expiry_fixing = Some(100.0);
    for as_of in [option.expiry, date!(2025 - 01 - 03)] {
        let value = option.value(&market(as_of), as_of).expect("expired value");
        assert_eq!(value.amount(), 0.0);
    }
}

#[test]
fn production_barrier_ndf_quanto_uses_asset_financing_and_payoff_discounting() {
    use finstack_quant_valuations::instruments::exotics::range_accrual::{
        BoundsType, RangeAccrual,
    };
    let as_of = date!(2025 - 01 - 02);
    let expiry = date!(2026 - 01 - 02);
    let market = market(as_of)
        .insert(
            DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.818_730_753_077_981_8)]) // 10% continuous
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("asset financing curve"),
        )
        .expect("insert market curve")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::EUR))),
        )
        .insert_price("EURUSD", MarketScalar::unitless(1.1).expect("valid scalar"))
        .insert_surface(
            VolSurface::builder("FX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0])
                .secondary_values(&[1.0])
                .row(&[0.1])
                .build()
                .expect("FX volatility"),
        );
    let mut note = RangeAccrual::example().expect("example");
    note.static_replication_bandwidth = Some(1e-6);
    note.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    note.terms.observation_dates = vec![expiry];
    note.terms.start_date = as_of;
    note.terms.day_count = DayCount::Act365F;
    note.terms.lower_bound = 80.0;
    note.terms.upper_bound = 120.0;
    note.terms.bounds_type = BoundsType::Absolute;
    note.terms.initial_level = None;
    note.terms.div_yield_id = None;
    note.terms.quanto = Some(
        serde_json::from_value(serde_json::json!({
            "asset_currency": "EUR",
            "asset_discount_curve_id": "EUR-OIS",
            "correlation": 0.5,
            "fx_vol_surface_id": "FX-VOL",
            "fx_spot_id": "EURUSD"
        }))
        .expect("quanto inputs"),
    );
    // EUR asset financing is 10%; correlation is to USD per EUR. Under
    // the USD measure, log(S_T/S_0) has mean .10 - .5*.2*.1 - .5*.2^2.
    // The coupon is paid in USD and its USD discount factor is one.
    // Offline lognormal interval probability over [80,120], multiplied
    // by the USD 8,000 coupon. Retain the two-cent analytical tolerance.
    let expected = 5_131.566_118_078_407;
    let value = note.value(&market, as_of).expect("quanto range accrual");
    assert_eq!(value.currency(), Currency::USD);
    assert!(
        (value.amount() - expected).abs() < 0.02,
        "{value} versus {expected}"
    );
    note.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);
    use finstack_quant_valuations::pricer::{InstrumentType, ModelKey, PricerKey};
    let simulated = finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .get_pricer(PricerKey::new(
            InstrumentType::RangeAccrual,
            ModelKey::MonteCarloGBM,
        ))
        .expect("range MC pricer")
        .price_dyn(&note, &market, as_of)
        .expect("quanto range MC")
        .value
        .amount();
    // The one-observation coupon is Bernoulli; 100 USD is over 3.5 standard
    // errors at 20k paths, and is well below the reproduced 378 USD drift bias.
    assert!(
        (simulated - expected).abs() < 100.0,
        "MC {simulated}, independent expectation {expected}"
    );
    // The active asset quote must also change the covariance adjustment and
    // the interval distribution; it is not merely surface-risk metadata.
    note.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.4);
    let expected_override = 3_098.112_965_071_096; // Same integral with 40% asset volatility.
    let overridden = note
        .value(&market, as_of)
        .expect("active quanto volatility")
        .amount();
    assert!(
        (overridden - expected_override).abs() < 0.02,
        "active volatility: {overridden}, independent {expected_override}"
    );
}

fn barrier_model_value(
    option: &BarrierOption,
    market: &MarketContext,
    as_of: Date,
    model: finstack_quant_valuations::pricer::ModelKey,
) -> f64 {
    use finstack_quant_valuations::pricer::{InstrumentType, PricerKey};
    finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .get_pricer(PricerKey::new(InstrumentType::BarrierOption, model))
        .expect("registered barrier model")
        .price_dyn(option, market, as_of)
        .expect("barrier model value")
        .value
        .amount()
}

#[test]
fn production_barrier_ndf_all_engines_keep_known_rebate_units_and_lifecycle() {
    use finstack_quant_valuations::pricer::ModelKey;
    let mut option = barrier();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    option
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    option.observed_barrier_breached = Some(true);
    option.expiry_fixing = Some(100.0);
    option.payment_date = Some(date!(2025 - 01 - 03));
    for model in [
        ModelKey::BarrierBSContinuous,
        ModelKey::MonteCarloGBM,
        ModelKey::MonteCarloHeston,
        ModelKey::PdeCrankNicolson1D,
    ] {
        for as_of in [date!(2024 - 01 - 02), option.expiry, date!(2025 - 01 - 03)] {
            option.payment_status = if as_of >= date!(2025 - 01 - 03) {
                Some(finstack_quant_valuations::instruments::PaymentDisposition::Pending)
            } else {
                None
            };
            option.rebate_timing = Some(PayoutTiming::AtExpiry);
            option.at_hit_payment = None;
            assert!(
                (barrier_model_value(&option, &market(as_of), as_of, model) - 25.0).abs() < 1e-10,
                "{model:?}/{as_of}"
            );
            option.rebate_timing = Some(PayoutTiming::AtHit);
            option.at_hit_payment = Some(
                finstack_quant_valuations::instruments::AtHitPayment::Discharged {
                    hit_date: date!(2024 - 01 - 02),
                    discharge_date: date!(2024 - 01 - 02),
                },
            );
            assert_eq!(
                barrier_model_value(&option, &market(as_of), as_of, model),
                0.0,
                "{model:?}/{as_of}"
            );
        }
    }
}

#[test]
fn production_barrier_ndf_discrete_gbm_and_heston_do_not_observe_between_dates() {
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations::{instruments::Monitoring, pricer::ModelKey};
    let as_of = date!(2024 - 01 - 02);
    let expiry = date!(2025 - 01 - 02);
    // Continuous dividend yield for 80% carry over 366 ACT/365F days.
    let market = market(as_of)
        .insert_price(
            "DIV",
            MarketScalar::unitless(0.222_533_869_480_017_88).expect("valid scalar"),
        )
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "SPX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0: 1e-16,
                        kappa: 1.0,
                        theta: 1e-16,
                        vol_of_vol: 1e-12,
                        rho: 0.0,
                    },
            },
        )
        .expect("Heston block")
        .insert_surface(
            VolSurface::builder("SPX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0])
                .secondary_values(&[100.0])
                .row(&[1e-8])
                .build()
                .expect("near-zero vol"),
        );
    let mut option = barrier();
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    option
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    option.option_type = OptionType::Put;
    option.quantity = 1.0;
    option.barrier = 90.0;
    option.rebate = Some(Money::new(2.5, Currency::USD).expect("rebate"));
    option.rebate_timing = Some(PayoutTiming::AtHit);
    option.div_yield_id = Some("DIV".into());
    for model in [ModelKey::MonteCarloGBM, ModelKey::MonteCarloHeston] {
        option.monitoring = Monitoring::Continuous;
        assert!((barrier_model_value(&option, &market, as_of, model) - 2.5).abs() < 1e-10);
        option.monitoring = Monitoring::Discrete {
            observation_dates: vec![expiry],
        };
        // Spot starts above the up barrier but ends at 80, below its only
        // contractual observation. The terminal put pays 100 - 80 = 20.
        let discrete = barrier_model_value(&option, &market, as_of, model);
        assert!((discrete - 20.0).abs() < 0.001, "{model:?}: {discrete}");
    }
}
