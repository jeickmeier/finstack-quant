//! Taylor vol-factor P&L attribution unit tests.
//!
//! Verifies that Taylor maps volatility attribution into `PnlAttribution::vol_pnl`
//! with consistent vol-point units and sensible first/second-order scaling.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use std::sync::Arc;
use time::macros::date;

// ---- Constants ----

/// Spot used for the test equity option.
const SPOT: f64 = 100.0;
/// Strike set at-the-money for maximum vega sensitivity.
const STRIKE: f64 = 100.0;
/// Flat implied vol in absolute units (20%).
const VOL_BASE: f64 = 0.20;
/// Risk-free rate.
const RATE: f64 = 0.05;
/// Continuous dividend yield.
const DIV_YIELD: f64 = 0.02;

// ---- Helpers ----

fn build_market(as_of: Date, vol: f64) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0f64, 1.0f64),
            (
                0.5f64,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 0.5f64)
                    .expect("valid continuous zero quote"),
            ),
            (
                1.0f64,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                2.0f64,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 2.0f64)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Flat vol surface covering the expiry used by the test option.
    let surface = VolSurface::builder("EQ-VOL")
        .expiry_clock(VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.1, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::new(SPOT, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EQ-DIV",
            MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
        )
}

fn build_option() -> EquityOption {
    EquityOption {
        id: "VOL-ATTR-TEST".into(),
        underlying_ticker: "EQ".to_string(),
        strike: STRIKE,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry: date!(2026 - 01 - 01), // 1Y to expiry from as_of
        payment_date: None,
        quantity: 1_000_000.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "EQ-SPOT".into(),
        vol_surface_id: "EQ-VOL".into(),
        div_yield_id: Some("EQ-DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

// ---- Test ----

/// Vega is reported in USD per one volatility point. The 364-day ATM
/// control is the central difference at 19% and 21%.
/// The endpoint difference includes one day of time decay.
#[test]
fn taylor_vol_factor_matches_full_revaluation() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    let market_t0 = build_market(as_of_t0, VOL_BASE);
    let market_t1 = build_market(as_of_t1, 0.21); // exactly +1 vol point

    let option = build_option();
    let inst: Arc<dyn Instrument> = Arc::new(option.clone());

    // Independent Black-Scholes ledger, 5% rate and 2% yield,
    // one million ATM calls on USD 100, 365 then 364 ACT/365F days.
    // Cent tolerance allows for numerical differences in the normal CDF.
    assert!((option.value_raw(&market_t0, as_of_t0).unwrap() - 9_227_005.508154).abs() < 1e-5);
    // Taylor attribution.
    let config = TaylorAttributionConfig {
        include_gamma: false,
        vol_bump: Some(0.01), // one Black vol point
        ..TaylorAttributionConfig::default()
    };
    let result = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &inst,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution must succeed");
    super::audit_steps::assert_sensitivity_structure(&result);
    assert!((result.pv_t1.unwrap().amount() - 9_591_705.242195).abs() < 0.01);
    assert!((result.vol_pnl.amount() - 378_532.981376).abs() < 0.01);
    assert!((result.total_pnl.amount() - 364_699.734041).abs() < 0.01);
    assert!((result.residual.amount() - 118.497728).abs() < 0.01);
}

/// A five-point shift makes volga material. The independent 364-day
/// Black-Scholes ledger has 19%, 20%, 21% marks of USD 8,834,639.279443,
/// 9,213,053.763091 and 9,591,705.242195. Check the reported vega and
/// volga contributions separately, including the sign of the residual.
#[test]
fn taylor_vol_factor_gamma_matches_full_revaluation() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    let market_t0 = build_market(as_of_t0, VOL_BASE);
    let market_t1 = build_market(as_of_t1, 0.25); // +5 vol points

    let option = build_option();
    let inst: Arc<dyn Instrument> = Arc::new(option);

    // Taylor attribution with include_gamma = true.
    let config = TaylorAttributionConfig {
        include_gamma: true,
        vol_bump: Some(0.01),
        ..TaylorAttributionConfig::default()
    };
    let result = attribute_pnl(
        &AttributionMethod::Taylor(config),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &inst,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &finstack_quant_core::config::FinstackConfig::default(),
            )
        },
    )
    .expect("Taylor attribution with gamma must succeed");
    super::audit_steps::assert_sensitivity_structure(&result);
    let vol = result
        .sensitivity_steps
        .iter()
        .find(|s| s.factor == "Vol:EQ-VOL")
        .expect("single vol surface");
    assert!((vol.explained_pnl.amount() - 1_892_664.906881).abs() < 0.01);
    assert!((vol.gamma_pnl.unwrap().amount() - 2_962.443206).abs() < 0.01);
    assert!((result.vol_pnl.amount() - 1_895_627.350087).abs() < 0.01);
    assert!((result.pv_t1.unwrap().amount() - 11_107_471.433168).abs() < 0.01);
    assert!((result.total_pnl.amount() - 1_880_465.925014).abs() < 0.01);
    assert!((result.residual.amount() + 1_209.680010).abs() < 0.01);
}

/// A strike skew around the ATM column leaves this contract's quote unchanged.
#[test]
fn vol_skew_change_attributes_less_than_parallel_shift() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    // T1 surface: skew steepens ±2 vol points around an UNCHANGED ATM column.
    let skewed = || {
        VolSurface::builder("EQ-VOL")
            .expiry_clock(
                VolatilityClock::new(as_of_t1, DayCount::Act365F, Default::default()).unwrap(),
            )
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.22, 0.20, 0.18])
            .row(&[0.22, 0.20, 0.18])
            .row(&[0.22, 0.20, 0.18])
            .build()
            .unwrap()
    };
    let base_market = build_market(as_of_t0, VOL_BASE);
    let skew_market = {
        let mut m = build_market(as_of_t1, VOL_BASE);
        m.replace_surfaces_mut([(
            finstack_quant_core::types::CurveId::new("EQ-VOL"),
            std::sync::Arc::new(skewed()),
        )])
        .unwrap();
        m
    };
    let parallel_market = build_market(as_of_t1, 0.21);

    let option: Arc<dyn Instrument> = Arc::new(build_option());
    let run = |market_t1: &MarketContext| {
        attribute_pnl(
            &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            &AttributionRequest {
                execution_policy: ExecutionPolicy::Serial,
                ..AttributionRequest::new(
                    &option,
                    &base_market,
                    market_t1,
                    as_of_t0,
                    as_of_t1,
                    &finstack_quant_core::config::FinstackConfig::default(),
                )
            },
        )
        .expect("taylor attribution should succeed")
    };

    let skew_attr = run(&skew_market);
    let parallel_attr = run(&parallel_market);

    // Unchanged ATM quote leaves only one day of decay. Taylor
    // uses the aged 364-day 19%/21% central vega for a one-point move.
    assert!(!skew_attr.result_invalid && !parallel_attr.result_invalid);
    assert!(skew_attr.vol_pnl.amount().abs() < 1e-6);
    assert!(skew_attr.residual.amount().abs() < 1e-6);
    assert!((skew_attr.total_pnl.amount() + 13_951.745063).abs() < 1e-5);
    assert!(
        (parallel_attr.vol_pnl.amount() - 378_532.981376).abs() < 1e-5,
        "{}",
        parallel_attr.vol_pnl
    );
    assert!((parallel_attr.total_pnl.amount() - 364_699.734041).abs() < 1e-5);
    assert!(
        (parallel_attr.residual.amount() - 118.497728).abs() < 1e-5,
        "{}",
        parallel_attr.residual
    );
}

#[test]
fn equity_carry_holds_the_opening_quote_and_vol_restore_uses_its_own_date() {
    use finstack_quant_attribution::{AttributionFactor, default_waterfall_order};
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 03);
    let opening = build_market(start, VOL_BASE);
    let closing = build_market(end, 0.21);
    let option = build_option();
    // Independently valued BSM ladder in USD. 364 and 363 days at
    // 20% vol, then 363 days at 21%, 5% USD curve and 2% dividend.
    let expected_carry: f64 = -13_968.598623881117;
    let expected_vol: f64 = 378_183.8014472574;
    assert!(option.value_raw(&opening, end).is_err());
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest {
        full_cross_attribution: true,
        ..AttributionRequest::new(&instrument, &opening, &closing, start, end, &config)
    };
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Waterfall(vec![
            AttributionFactor::Carry,
            AttributionFactor::Volatility,
            AttributionFactor::RatesCurves,
            AttributionFactor::MarketScalars,
        ]),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!(
            (pnl.carry.amount() - expected_carry).abs() < 1e-6,
            "{method:?}"
        );
        if matches!(method, AttributionMethod::Taylor(_)) {
            // Vega is measured at the horizon with the opening quote held
            // and bumped, so one vol point of move is first-order exact up
            // to volga.
            assert!(
                ((pnl.vol_pnl.amount() - expected_vol) / expected_vol).abs() < 0.01,
                "Taylor vol {} vs {expected_vol}",
                pnl.vol_pnl.amount()
            );
        } else {
            // Curves and spot are unchanged economically across the snapshots.
            assert!(
                (pnl.vol_pnl.amount() - expected_vol).abs() < 1e-5,
                "{method:?}"
            );
        }
    }
}

#[test]
fn swaption_carry_and_vol_restore_hold_opening_cube_coordinates() {
    use finstack_quant_attribution::AttributionFactor::{Carry, RatesCurves, Volatility};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;

    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 04 - 02);
    let swaption = Swaption::example().unwrap();
    let market = |base, rate, alpha| {
        let node = |level| SabrParameterData::new(level, 1.0, 0.0, 0.0, None).unwrap();
        let cube = VolCube::from_grid(
            swaption.vol_surface_id.as_str(),
            &[1.0, 3.0],
            &[5.0],
            &[node(alpha), node(alpha + 0.20)],
            &[0.03; 2],
        )
        .unwrap()
        .with_expiry_clock(
            VolatilityClock::new(base, DayCount::Act365F, Default::default()).unwrap(),
        );
        MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", base, rate, DayCount::Act365F).unwrap())
            .unwrap()
            .insert_vol_cube(cube)
    };
    let opening = market(start, 0.030, 0.12);
    let closing = market(end, 0.035, 0.16);

    // Independent QuantLib Black-76 controls for 10m USD payer at
    // 3%, collateralized settlement, semiannual 30/360 fixed leg and
    // quarterly overnight coupons. Payment and accrual dates of both legs
    // follow weekends, USD-OIS fixings follow USNY holidays.
    // SABR beta=1, nu=0 gives Black vols 22.35616438% then 23.89041096%.
    // Aged marks before and after the rate move are USD 161,722.82243376
    // and 303,507.58185177. Microdollars allow for daily compounding.
    let carry = -9_072.61232679;
    let rates = 141_784.75941801;
    let volatility = 9_782.74561265;
    let opening_pv = swaption.value_raw(&opening, start).unwrap();
    let closing_pv = swaption.value_raw(&closing, end).unwrap();
    assert!((opening_pv - 170_795.43476054).abs() < 1e-6, "{opening_pv}");
    assert!((closing_pv - 313_290.32746442).abs() < 1e-6);
    assert!(swaption.value_raw(&opening, end).is_err());

    let instrument: Arc<dyn Instrument> = Arc::new(swaption);
    let config = FinstackConfig::default();
    let request = AttributionRequest {
        full_cross_attribution: true,
        ..AttributionRequest::new(&instrument, &opening, &closing, start, end, &config)
    };
    for method in [
        AttributionMethod::Waterfall(vec![Carry, RatesCurves, Volatility]),
        AttributionMethod::Parallel,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!((pnl.carry.amount() - carry).abs() < 1e-6, "{method:?}");
        // Every method, Taylor included, attributes the SABR cube move.
        // Taylor reprices cube stores (no cube-vega sensitivity), so it matches
        // the waterfall's last step exactly here (rates do not interact with the
        // cube restore because the T1 rates are held in both legs).
        assert!(
            (pnl.vol_pnl.amount() - volatility).abs() < 1e-6,
            "{method:?}: vol {} vs hand {volatility}; notes {:?}",
            pnl.vol_pnl.amount(),
            pnl.meta.notes
        );
        if matches!(method, AttributionMethod::Waterfall(_)) {
            assert!((pnl.rates_curves_pnl.amount() - rates).abs() < 1e-6);
        }
    }
}

/// An FX option priced off an `FxDeltaVolSurface` (delta-quoted smile, its
/// own store in `MarketContext`). Only the ATM vols move (+1 vol point) between
/// T0 and T1; curves and spot are flat. Before the audit fix Taylor filtered
/// the dependency out (`get_surface` misses the delta store); after it, no
/// method could value the option at T1 on the opening surface.
#[test]
fn fx_delta_vol_surface_option_is_attributed_by_every_repricing_method() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
    use finstack_quant_core::money::fx::{CurrencyPair, FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations::instruments::fx::FxSpotBasis;
    use finstack_quant_valuations::instruments::fx::fx_option::{
        FxDeltaConvention, FxOption, FxOptionDelivery,
    };

    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let eurusd = CurrencyPair::new(Currency::EUR, Currency::USD).unwrap();
    let curve = |id: &str, base: Date, rate: f64| {
        DiscountCurve::builder(id)
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (
                    1.0,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                        .expect("valid continuous zero quote"),
                ),
                (
                    5.0,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, 5.0)
                        .expect("valid continuous zero quote"),
                ),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap()
    };
    let surface = |base: Date, atm: f64| {
        FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: eurusd,
                expiries: vec![0.10, 0.25, 0.50, 1.0],
                atm_vols: vec![atm; 4],
                rr_25d: vec![0.025; 4],
                bf_25d: vec![0.008; 4],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(
                    VolatilityClock::new(base, DayCount::Act365F, DayCountContextState::default())
                        .unwrap(),
                ),
            },
        )
        .unwrap()
    };
    let market = |base: Date, atm: f64| {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .unwrap();
        MarketContext::new()
            .insert(curve("USD-OIS", base, 0.03))
            .unwrap()
            .insert(curve("EUR-OIS", base, 0.01))
            .unwrap()
            .insert_fx(FxMatrix::new(Arc::new(provider), None))
            .insert_fx_delta_vol_surface(surface(base, atm))
    };
    let opening = market(start, 0.10);
    let closing = market(end, 0.11);

    let option = FxOption::builder()
        .spot_basis(FxSpotBasis::Cash)
        .delivery(FxOptionDelivery::cash_at_expiry())
        .id(InstrumentId::new("FX-DELTA-OPT"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .strike(1.22)
        .option_type(OptionType::Call)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(date!(2025 - 07 - 02))
        .day_count(DayCount::Act365F)
        .notional(Money::new(1_000_000.0, Currency::EUR).unwrap())
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-DELTA"))
        .attributes(Default::default())
        .build()
        .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    // An `FxDeltaVolSurface` prices only on its own clock date. Theta holds
    // the opening effective volatility (as for an equity option), so every
    // method can value the option at T1 on the opening state, and restoring
    // the T0 delta surface reprices it the same way.
    // Independent Garman-Kohlhagen using ATM delta-neutral straddle
    // and 25-delta forward call pillars, interpolated in strike. Opening
    // sigma is held for the aged price, closing sigma resets at 174 days.
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request)
            .unwrap_or_else(|e| panic!("{method:?} on a delta-quoted surface: {e}"));
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!((pnl.pv_t0.unwrap().amount() - 30_310.358572593).abs() < 1e-6);
        assert!((pnl.pv_t1.unwrap().amount() - 32_700.544662071).abs() < 1e-6);
        assert!(
            (pnl.vol_pnl.amount() - 3_254.048602157).abs() < 1e-6,
            "{method:?}: {:?}",
            pnl.vol_pnl
        );
        assert!(
            (pnl.carry.amount() + 863.862512679).abs() < 1e-6,
            "{method:?}: {:?}",
            pnl.carry
        );
    }
}

/// A range accrual has a final observation date and two distinct strikes
/// on the same surface. Taylor must reprice that surface once, matching
/// Parallel for a +1 vol point shift.
#[test]
fn taylor_range_accrual_attributes_its_surface_once() {
    use finstack_quant_valuations::instruments::exotics::range_accrual::{
        BoundsType, RangeAccrual, RangeAccrualTerms,
    };
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let opening = build_market(start, VOL_BASE);
    let closing = build_market(end, 0.21);
    let observation_dates = (2..=12)
        .map(|month| {
            Date::from_calendar_date(2025, time::Month::try_from(month).unwrap(), 28).unwrap()
        })
        .collect::<Vec<_>>();
    let range = RangeAccrual::builder()
        .id("RANGE-EQ-1Y".into())
        .position(finstack_quant_valuations::instruments::Position::Long)
        .static_replication_bandwidth_opt(Some(1e-4))
        .terms(
            RangeAccrualTerms::builder()
                .underlying_ticker("EQ".to_string())
                .observation_dates(observation_dates)
                .start_date(start)
                .lower_bound(90.0)
                .upper_bound(110.0)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.08)
                .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
                .day_count(DayCount::Act365F)
                .discount_curve_id("USD-OIS".into())
                .spot_id("EQ-SPOT".into())
                .vol_surface_id("EQ-VOL".into())
                .div_yield_id_opt(Some("EQ-DIV".into()))
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()
                .unwrap(),
        )
        .attributes(Default::default())
        .build()
        .unwrap();
    assert_eq!(range.expiry(), Some(date!(2025 - 12 - 28)));
    let deps = range.market_dependencies().unwrap();
    assert_eq!(
        deps.volatility_dependencies.len(),
        2,
        "two declarations, one surface"
    );

    let instrument: Arc<dyn Instrument> = Arc::new(range);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let parallel = attribute_pnl(&AttributionMethod::Parallel, &request).unwrap();
    // Digital-spread coupon ledger. Eleven 28th-of-month observations,
    // 1bp outer super-replicating call spreads at 90 and 110, ACT/365 and discount at 5%.
    let reference: f64 = -15_158.00494176;
    assert!(
        (parallel.vol_pnl.amount() - reference).abs() < 0.01,
        "{}",
        parallel.vol_pnl
    );

    // The surface has two reference strikes. A double count would be ~2x.
    let taylor = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!taylor.result_invalid, "{:?}", taylor.meta.notes);
    assert!(
        (taylor.vol_pnl.amount() - reference).abs() <= 1e-6 * reference.abs(),
        "Taylor vol {} vs call spreads {reference}; notes {:?}",
        taylor.vol_pnl.amount(),
        taylor.meta.notes
    );
}

/// An option priced from an implied-vol override still declares its surface.
/// With the surface in neither market there is no market vol move: Taylor
/// notes the dependency and stays valid.
#[test]
fn taylor_override_priced_option_without_surface_stays_valid() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let without_surface = |as_of: Date| {
        let full = build_market(as_of, VOL_BASE);
        MarketContext::new()
            .insert(full.get_discount("USD-OIS").unwrap().as_ref().clone())
            .unwrap()
            .insert_price(
                "EQ-SPOT",
                MarketScalar::price(Money::new(SPOT, Currency::USD).unwrap()),
            )
            .insert_price("EQ-DIV", MarketScalar::unitless(DIV_YIELD).unwrap())
    };
    let mut option = build_option();
    option.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_implied_volatility(VOL_BASE);
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let opening = without_surface(start);
    let closing = without_surface(end);
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!pnl.result_invalid, "{:?}", pnl.meta.notes);
    assert_eq!(pnl.vol_pnl.amount(), 0.0);
    assert!(
        pnl.meta
            .notes
            .iter()
            .any(|n| n.contains("'EQ-VOL' is in no volatility store")),
        "{:?}",
        pnl.meta.notes
    );
}

/// The same range accrual under a strike-tilted vol move (+1pt at 80, +2pt at
/// 120). Repricing both strikes preserves the contribution from skew.
#[test]
fn taylor_range_accrual_tilted_vol_move_is_repriced() {
    use finstack_quant_valuations::instruments::exotics::range_accrual::{
        BoundsType, RangeAccrual, RangeAccrualTerms,
    };
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 09);
    let opening = build_market(start, VOL_BASE);
    let tilted = VolSurface::builder("EQ-VOL")
        .expiry_clock(VolatilityClock::new(end, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.1, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21, 0.215, 0.22])
        .row(&[0.21, 0.215, 0.22])
        .row(&[0.21, 0.215, 0.22])
        .row(&[0.21, 0.215, 0.22])
        .build()
        .unwrap();
    let closing = build_market(end, VOL_BASE).insert_surface(tilted);
    let observation_dates = (2..=12)
        .map(|month| {
            Date::from_calendar_date(2025, time::Month::try_from(month).unwrap(), 28).unwrap()
        })
        .collect::<Vec<_>>();
    let range = RangeAccrual::builder()
        .id("RANGE-EQ-1Y".into())
        .position(finstack_quant_valuations::instruments::Position::Long)
        .static_replication_bandwidth_opt(Some(1e-4))
        .terms(
            RangeAccrualTerms::builder()
                .underlying_ticker("EQ".to_string())
                .observation_dates(observation_dates)
                .start_date(start)
                .lower_bound(90.0)
                .upper_bound(110.0)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.08)
                .notional(Money::new(10_000_000.0, Currency::USD).unwrap())
                .day_count(DayCount::Act365F)
                .discount_curve_id("USD-OIS".into())
                .spot_id("EQ-SPOT".into())
                .vol_surface_id("EQ-VOL".into())
                .div_yield_id_opt(Some("EQ-DIV".into()))
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()
                .unwrap(),
        )
        .attributes(Default::default())
        .build()
        .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(range);
    let config = finstack_quant_core::config::FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
    let parallel = attribute_pnl(&AttributionMethod::Parallel, &request).unwrap();
    assert!(!parallel.result_invalid, "{:?}", parallel.meta.notes);
    // Same outer-spread coupon ledger with a 0.025 vol point per USD strike slope.
    let reference: f64 = -20_135.77366828;
    assert!(
        (parallel.vol_pnl.amount() - reference).abs() < 0.01,
        "{}",
        parallel.vol_pnl
    );
    let taylor = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(!taylor.result_invalid, "{:?}", taylor.meta.notes);
    assert!(
        (taylor.vol_pnl.amount() - reference).abs() < 0.01,
        "{}",
        taylor.vol_pnl
    );
}
