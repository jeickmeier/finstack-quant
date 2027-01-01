//! Parity between valuations `Theta`, scenario `TimeRollForward`,
//! `compute_horizon_return`, and P&L attribution across horizon-rolled
//! instruments, scheduleless physical deliveries, capped-expiry hazard replay,
//! and volatility-shock isolation.

use finstack_quant_attribution::{AttributionMethod, default_waterfall_order};
use finstack_quant_calibration::{
    api::{engine, schema::CalibrationEnvelope},
    recalibration::CachedRecalibrationProvider,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, Tenor, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, RollForwardReport, ScenarioEngine, ScenarioSpec, TimeRollMode,
    compute_horizon_return,
};
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::equity::equity_future::EquityFuture;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::equity::vol_index_future::VolatilityIndexFuture;
use finstack_quant_valuations::instruments::exotics::range_accrual::RangeAccrual;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    BondFuture, DeliverableBond,
};
use finstack_quant_valuations::instruments::fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::tba::AgencyTba;
use finstack_quant_valuations::instruments::fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use finstack_quant_valuations::instruments::{
    Instrument, ListedFutureTerms, Position, PricingOptions,
};
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

fn flat_disc(id: &str, base: Date, df_1y: f64) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, df_1y),
            (5.0, df_1y.powi(5)),
            (10.0, df_1y.powi(10)),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn flat_fwd(id: &str, base: Date, rate: f64) -> ForwardCurve {
    ForwardCurve::builder(id)
        .index_tenor(Tenor::quarterly())
        .base_date(base)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([
            (0.0, 1.0),
            (1.0, (-rate).exp()),
            (5.0, (-5.0 * rate).exp()),
            (10.0, (-10.0 * rate).exp()),
        ])
        .build()
        .expect("forward curve")
}

fn fixing_series(id: &str, date: Date, rate: f64) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        id,
        vec![(date, rate)],
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Flat,
    )
    .expect("fixing series")
}

fn flat_vol_surface(id: &str, clock_date: Date, expiries: &[f64], vol: f64) -> VolSurface {
    let clock = VolatilityClock::new(
        clock_date,
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .expect("clock");
    let mut builder = VolSurface::builder(id)
        .expiry_clock(clock)
        .expiries(expiries)
        .secondary_values(&[0.01, 0.05, 0.5, 1.0, 1.5, 50.0, 100.0, 150.0, 5000.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in expiries {
        builder = builder.row(&[vol, vol, vol, vol, vol, vol, vol, vol, vol]);
    }
    builder.build().expect("vol surface")
}

fn roll_scenario(period: &str) -> ScenarioSpec {
    ScenarioSpec {
        id: format!("roll_{period}"),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: period.to_string(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    }
}

fn apply_roll(
    market: &mut MarketContext,
    as_of: Date,
    period: &str,
    instruments: &mut Vec<Box<dyn Instrument>>,
) -> RollForwardReport {
    let scenario = roll_scenario(period);
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: Some(instruments),
        calendar: None,
        as_of,
    };
    ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect("apply time roll")
        .time_roll
        .expect("time roll report")
}

fn valuation_theta(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    period: &str,
) -> f64 {
    let mut cloned = instrument.clone_box();
    cloned
        .get_metric_pricing_overrides_mut()
        .expect("instrument supports metric pricing overrides")
        .theta_period = Some(Tenor::parse(period).expect("valid tenor"));
    cloned
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default()
                .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default())),
        )
        .expect("valuation theta")
        .get_measures()["theta"]
}

fn assert_theta_parity(
    name: &str,
    inst: Arc<dyn Instrument>,
    market: &MarketContext,
    as_of: Date,
    period: &str,
) {
    let theta = valuation_theta(inst.as_ref(), market, as_of, period);
    assert_roll_carry(name, inst, market, as_of, period, theta);
}

fn assert_roll_carry(
    name: &str,
    inst: Arc<dyn Instrument>,
    market: &MarketContext,
    as_of: Date,
    period: &str,
    expected: f64,
) {
    let mut roll_market = market.clone();
    let mut portfolio = vec![inst.clone_box()];
    let report = apply_roll(&mut roll_market, as_of, period, &mut portfolio);
    assert!(
        report.failed_instruments.is_empty(),
        "{name}: time roll failed: {:?}",
        report.failed_instruments
    );
    let roll_carry = report
        .instrument_carry
        .iter()
        .find(|(id, _)| id == inst.id())
        .map(|(_, m)| m.amount())
        .unwrap_or_else(|| panic!("{name}: missing carry row"));
    assert!(
        (roll_carry - expected).abs() < 1e-5,
        "{name}: time roll carry {roll_carry} != expected {expected}"
    );

    let horizon = compute_horizon_return(
        &inst,
        market,
        as_of,
        &roll_scenario(period),
        Some(AttributionMethod::Parallel),
        Some(FinstackConfig::default()),
        None,
    )
    .unwrap_or_else(|e| panic!("{name}: compute_horizon_return failed: {e}"));
    assert!(
        (horizon.attribution.carry.amount() - expected).abs() < 1e-5,
        "{name}: horizon carry {} != expected {expected}",
        horizon.attribution.carry.amount()
    );
    assert!(
        horizon.attribution.residual.amount().abs() < 1e-5,
        "{name}: horizon residual {} too large",
        horizon.attribution.residual.amount()
    );
}

#[test]
fn zero_shock_roll_and_horizon_match_theta_across_fixed_instruments() {
    let as_of = date!(2024 - 01 - 01);

    // 1. Settlement-dated curve (base > as_of) with short 1D roll on a Bond.
    // Offline control: 20 semiannual 4.25% coupons (21,250 USD) + 1,000,000 USD
    // principal discounted on DF(t) = 0.96^t from settlement 2024-01-04 gives
    // 1,008,726.236307; rolling the curve forward 1D multiplies by 0.96^(-1/365)
    // for +112.823342 USD carry (tolerance 5.0 USD covers holiday-adjusted
    // coupon dates).
    let settle = date!(2024 - 01 - 04);
    let bond = Arc::new(Bond::example().expect("bond"));
    let settle_market = MarketContext::new()
        .insert(flat_disc("USD-TREASURY", settle, 0.96))
        .expect("market");
    let settle_theta = valuation_theta(bond.as_ref(), &settle_market, as_of, "1D");
    assert!(
        (settle_theta - 112.823342).abs() < 5.0,
        "bond_settlement_dated theta {settle_theta} vs offline 112.823342"
    );
    assert_theta_parity("bond_settlement_dated", bond, &settle_market, as_of, "1D");

    // 2. RangeAccrual crossing observations at 6M.
    // Cross-path parity check only (valuation_theta == TimeRollForward == horizon_return);
    // standalone numerical references live in finstack-quant-valuations.
    let range = Arc::new(RangeAccrual::example().expect("range accrual"));
    let range_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "SPX-VOL",
            as_of,
            &[1.0 / 365.0, 0.25, 1.0, 2.0],
            0.20,
        ))
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        )
        .insert_price("SPX-DIV", MarketScalar::unitless(0.01).expect("div"));
    assert_theta_parity("range_accrual_6m", range, &range_market, as_of, "6M");

    // 3. VarianceSwap crossing close observations without a market price series.
    let mut vs = VarianceSwap::example().expect("variance swap");
    vs.start_date = as_of;
    vs.maturity = date!(2025 - 01 - 01);
    vs.settlement_date = date!(2025 - 01 - 02);
    vs.publication.as_of = as_of;
    let vs_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "SPX-VOL",
            as_of,
            &[1.0 / 365.0, 0.25, 1.0, 2.0],
            0.20,
        ))
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        )
        .insert_price("SPX-DIVYIELD", MarketScalar::unitless(0.01).expect("div"));
    // Independent erfc Black prices on the forward-split refinement of the
    // nine strikes and 64 trapezoids per wing. ACT/365F, 251 USNY returns,
    // 21 held close-to-close returns at zero. Initial and terminal values
    // 363.01826961253005 and -2823.914782692123, respectively.
    let equity_carry = -3186.933052304653;
    let theta = valuation_theta(&vs, &vs_market, as_of, "1M");
    assert!((theta - equity_carry).abs() < 1e-5, "equity theta {theta}");
    assert_roll_carry(
        "variance_swap_1m",
        Arc::new(vs),
        &vs_market,
        as_of,
        "1M",
        equity_carry,
    );

    // 4. FxVarianceSwap crossing close observations without a market price series.
    let mut fx_vs = FxVarianceSwap::example().expect("fx variance swap");
    fx_vs.start_date = as_of;
    fx_vs.maturity = date!(2025 - 01 - 01);
    fx_vs.settlement_date = date!(2025 - 01 - 02);
    fx_vs.publication.as_of = as_of;
    let fx_vs_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("usd")
        .insert(flat_disc("EUR-OIS", as_of, 0.97))
        .expect("eur")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            as_of,
            &[0.001, 0.25, 1.0, 2.0],
            0.12,
        ))
        .insert_price("EURUSD", MarketScalar::unitless(1.10).expect("fx spot"));
    // Same quadrature, 247 joint-calendar returns at 12% Black.
    // Initial and terminal values -24214.778851433282 and -25465.407933335373.
    let fx_carry = -1250.6290819020905;
    let theta = valuation_theta(&fx_vs, &fx_vs_market, as_of, "1M");
    assert!((theta - fx_carry).abs() < 1e-5, "fx theta {theta}");
    assert_roll_carry(
        "fx_variance_swap_1m",
        Arc::new(fx_vs),
        &fx_vs_market,
        as_of,
        "1M",
        fx_carry,
    );

    // 5. FiIndexTotalReturnSwap crossing reset boundaries.
    // Cross-path parity check only; standalone numerical references live in finstack-quant-valuations.
    let mut fi_trs = FiIndexTotalReturnSwap::example().expect("fi trs");
    fi_trs.initial_level = Some(100.0);
    let fi_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert(flat_fwd("USD-SOFR-3M", as_of, 0.04))
        .expect("fwd")
        .insert_price(
            "US-CORP-INDEX",
            MarketScalar::unitless(100.0).expect("index"),
        )
        .insert_price(
            "US-CORP-YIELD",
            MarketScalar::unitless(0.05).expect("yield"),
        )
        .insert_price(
            "US-CORP-DURATION",
            MarketScalar::unitless(5.0).expect("dur"),
        )
        .insert_price(
            "US-CORP-SPREAD-DURATION",
            MarketScalar::unitless(4.5).expect("sdur"),
        )
        .insert_series(fixing_series(
            "FIXING:USD-SOFR-3M",
            date!(2023 - 12 - 28),
            0.04,
        ));
    assert_theta_parity("fi_trs_6m", Arc::new(fi_trs), &fi_market, as_of, "6M");

    // 6. RevolvingCredit crossing scheduled draw/repay events.
    // Cross-path parity check only; standalone numerical references live in finstack-quant-valuations.
    let revolver = Arc::new(RevolvingCredit::example().expect("revolver"));
    let rc_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert(flat_fwd("USD-SOFR-3M", as_of, 0.04))
        .expect("fwd")
        .insert_series(fixing_series(
            "FIXING:USD-SOFR-3M",
            date!(2023 - 12 - 28),
            0.04,
        ));
    assert_theta_parity("revolving_credit_6m", revolver, &rc_market, as_of, "6M");

    // 7. EquityFuture crossing last_trading_date without settlement_price is rejected explicitly
    // (no fabricated lock-in mark), matching theta_observed_state returning Ok(None).
    let eq_fut = EquityFuture::builder()
        .id(InstrumentId::new("ES-FUT-PARITY"))
        .underlying_ticker("SPX".to_string())
        .underlying_currency(Currency::USD)
        .terms(
            ListedFutureTerms::new(
                2.0,
                50.0,
                Currency::USD,
                4800.0,
                date!(2024 - 06 - 28),
                date!(2024 - 07 - 01),
                Position::Long,
            )
            .expect("terms"),
        )
        .spot_id("SPX-SPOT".into())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("equity future");
    let eq_fut_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(4800.0, Currency::USD).expect("spot")),
        );
    let mut eq_fut_opts = eq_fut.clone();
    eq_fut_opts.metric_pricing_overrides.theta_period = Some(Tenor::parse("6M").expect("tenor"));
    let theta_err = eq_fut_opts
        .price_with_metrics(
            &eq_fut_market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect_err("crossing last_trading_date without settlement_price must fail")
        .to_string();
    assert!(
        theta_err.contains("requires settlement_price after last_trading_date"),
        "unexpected equity_future_6m theta error: {theta_err}"
    );
    let mut eq_roll_market = eq_fut_market.clone();
    let mut eq_portfolio: Vec<Box<dyn Instrument>> = vec![Box::new(eq_fut)];
    let eq_report = apply_roll(&mut eq_roll_market, as_of, "6M", &mut eq_portfolio);
    assert_eq!(eq_report.failed_instruments.len(), 1);
    assert!(
        eq_report.failed_instruments[0]
            .1
            .contains("requires settlement_price after last_trading_date"),
        "unexpected equity_future_6m roll error: {:?}",
        eq_report.failed_instruments
    );

    // Live EquityFuture expiring after the 6M roll maintains Theta == TimeRollForward parity.
    let eq_fut_live = Arc::new(
        EquityFuture::builder()
            .id(InstrumentId::new("ES-FUT-LIVE"))
            .underlying_ticker("SPX".to_string())
            .underlying_currency(Currency::USD)
            .terms(
                ListedFutureTerms::new(
                    2.0,
                    50.0,
                    Currency::USD,
                    4800.0,
                    date!(2024 - 09 - 20),
                    date!(2024 - 09 - 23),
                    Position::Long,
                )
                .expect("terms"),
            )
            .spot_id("SPX-SPOT".into())
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(Attributes::new())
            .build()
            .expect("live equity future"),
    );
    assert_theta_parity(
        "equity_future_live_6m",
        eq_fut_live,
        &eq_fut_market,
        as_of,
        "6M",
    );

    // 8. VolatilityIndexFuture crossing settlement_date without settlement_price is rejected
    // explicitly (no fabricated SOQ lock-in mark).
    let vix_fut = VolatilityIndexFuture::builder()
        .id(InstrumentId::new("VIX-FUT-PARITY"))
        .terms(
            ListedFutureTerms::new(
                5.0,
                1000.0,
                Currency::USD,
                18.0,
                date!(2024 - 06 - 28),
                date!(2024 - 07 - 01),
                Position::Long,
            )
            .expect("terms"),
        )
        .vol_index_curve_id(CurveId::new("VIX"))
        .attributes(Attributes::new())
        .build()
        .expect("vix future");
    let vix_curve = PriceCurve::builder("VIX")
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .knots([(0.0, 17.5), (0.5, 19.0), (1.0, 20.0)])
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("vix curve");
    let vix_market = MarketContext::new().insert(vix_curve).expect("vix market");
    let mut vix_opts = vix_fut.clone();
    vix_opts.metric_pricing_overrides.theta_period = Some(Tenor::parse("6M").expect("tenor"));
    let vix_theta_err = vix_opts
        .price_with_metrics(
            &vix_market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect_err("crossing settlement_date without settlement_price must fail")
        .to_string();
    assert!(
        vix_theta_err.contains("requires terms.settlement_price on settlement date"),
        "unexpected vol_index_future_6m theta error: {vix_theta_err}"
    );
    let mut vix_roll_market = vix_market.clone();
    let mut vix_portfolio: Vec<Box<dyn Instrument>> = vec![Box::new(vix_fut)];
    let vix_report = apply_roll(&mut vix_roll_market, as_of, "6M", &mut vix_portfolio);
    assert_eq!(vix_report.failed_instruments.len(), 1);
    assert!(
        vix_report.failed_instruments[0]
            .1
            .contains("requires terms.settlement_price on settlement date"),
        "unexpected vol_index_future_6m roll error: {:?}",
        vix_report.failed_instruments
    );

    // Live VolatilityIndexFuture expiring after the 6M roll maintains Theta == TimeRollForward parity.
    let vix_fut_live = Arc::new(
        VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-FUT-LIVE"))
            .terms(
                ListedFutureTerms::new(
                    5.0,
                    1000.0,
                    Currency::USD,
                    18.0,
                    date!(2024 - 09 - 20),
                    date!(2024 - 09 - 23),
                    Position::Long,
                )
                .expect("terms"),
            )
            .vol_index_curve_id(CurveId::new("VIX"))
            .attributes(Attributes::new())
            .build()
            .expect("live vix future"),
    );
    assert_theta_parity(
        "vol_index_future_live_6m",
        vix_fut_live,
        &vix_market,
        as_of,
        "6M",
    );

    // 9. Swaption with a 2D VolSurface rolled inside expiry.
    // Offline Black-76 control (semi-annual 30/360 fixed vs quarterly ACT/360 float
    // on flat 0.96^t curve, sigma=0.25, notional=10M): PV(2026-01-15)=502,126.72,
    // PV(2026-07-15)=497,914.31 -> carry=-4,212.41 USD (tolerance 1e-1 USD covers
    // minor schedule/settlement date conventions).
    let swaption_as_of = date!(2026 - 01 - 15);
    let swaption = Arc::new(Swaption::example().expect("swaption"));
    let swaption_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", swaption_as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "USD-SWPNVOL",
            swaption_as_of,
            &[0.25, 1.0, 2.0],
            0.25,
        ));
    let swaption_expected = -4212.405915;
    let swaption_theta = valuation_theta(swaption.as_ref(), &swaption_market, swaption_as_of, "6M");
    assert!(
        (swaption_theta - swaption_expected).abs() < 1.0,
        "swaption_2d_6m theta {swaption_theta} vs offline {swaption_expected}"
    );
    assert_theta_parity(
        "swaption_2d_6m",
        Arc::clone(&swaption) as Arc<dyn Instrument>,
        &swaption_market,
        swaption_as_of,
        "6M",
    );

    // Rolled past a 2D VolSurface's minimum grid expiry: theta and TimeRollForward
    // hold the opening 1.0Y coordinate instead of failing on the 0.75Y grid floor.
    let swaption_floor_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", swaption_as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "USD-SWPNVOL",
            swaption_as_of,
            &[0.75, 1.0, 2.0],
            0.25,
        ));
    let floor_theta = valuation_theta(
        swaption.as_ref(),
        &swaption_floor_market,
        swaption_as_of,
        "6M",
    );
    assert!(
        (floor_theta - swaption_expected).abs() < 1.0,
        "swaption_2d_floor_6m theta {floor_theta} vs offline {swaption_expected}"
    );
    let mut floor_roll_market = swaption_floor_market;
    let mut floor_portfolio = vec![swaption.clone_box()];
    let floor_report = apply_roll(
        &mut floor_roll_market,
        swaption_as_of,
        "6M",
        &mut floor_portfolio,
    );
    assert!(
        floor_report.failed_instruments.is_empty(),
        "swaption_2d_floor_6m: time roll failed: {:?}",
        floor_report.failed_instruments
    );
    let floor_carry = floor_report
        .instrument_carry
        .iter()
        .find(|(id, _)| id == swaption.id())
        .map(|(_, m)| m.amount())
        .expect("swaption_2d_floor_6m: missing carry row");
    assert!(
        (floor_carry - floor_theta).abs() < 1e-5,
        "swaption_2d_floor_6m: time roll carry {floor_carry} != theta {floor_theta}"
    );

    // 10. Bermudan EquityOption whose remaining dates need an even step count.
    // Cross-path parity check only; tree pricing references live in finstack-quant-valuations.
    let mut berm = EquityOption::example().expect("equity option");
    berm.strike = 100.0;
    berm.exercise_style = ExerciseStyle::Bermudan;
    berm.exercise_dates = Some(vec![
        date!(2024 - 04 - 01),
        date!(2024 - 07 - 01),
        date!(2024 - 10 - 01),
    ]);
    berm.expiry = date!(2025 - 01 - 01);
    berm.option_type = OptionType::Put;
    berm.div_yield_id = None;
    let berm_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "EQUITY-VOL",
            as_of,
            &[0.5, 1.0, 2.0],
            0.20,
        ))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        );
    assert_theta_parity(
        "bermudan_equity_option_1d",
        Arc::new(berm),
        &berm_market,
        as_of,
        "1D",
    );
}

#[test]
fn portfolio_time_roll_handles_scheduleless_instruments_per_instrument() {
    let as_of = date!(2025 - 03 - 10);
    let bond = Bond::example().expect("bond");
    let ctd = bond.clone();

    let pre_bf = BondFuture::builder()
        .id(InstrumentId::new("TY-PRE"))
        .terms(
            ListedFutureTerms::new(
                1.0,
                10000.0,
                Currency::USD,
                105.0,
                date!(2025 - 06 - 20),
                date!(2025 - 06 - 30),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(date!(2025 - 06 - 02))
        .repo_day_count(finstack_quant_core::dates::DayCount::Act360)
        .deliverable_basket(vec![DeliverableBond {
            bond: ctd.clone(),
            conversion_factor: 0.85,
        }])
        .discount_curve_id(CurveId::new("USD-OIS"))
        .repo_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("pre bond future");

    let post_bf = BondFuture::builder()
        .id(InstrumentId::new("TY-POST"))
        .terms(
            ListedFutureTerms::new(
                1.0,
                10000.0,
                Currency::USD,
                105.0,
                date!(2025 - 03 - 20),
                date!(2025 - 03 - 31),
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(date!(2025 - 03 - 14))
        .repo_day_count(finstack_quant_core::dates::DayCount::Act360)
        .deliverable_basket(vec![DeliverableBond {
            bond: ctd,
            conversion_factor: 0.85,
        }])
        .discount_curve_id(CurveId::new("USD-OIS"))
        .repo_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("post bond future");

    let tba = AgencyTba::example().expect("tba");
    let mut market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert(flat_disc("USD-TREASURY", as_of, 0.96))
        .expect("treasury");
    let mut portfolio: Vec<Box<dyn Instrument>> = vec![
        Box::new(bond.clone()),
        Box::new(pre_bf),
        Box::new(post_bf),
        Box::new(tba.clone()),
    ];
    let report = apply_roll(&mut market, as_of, "7D", &mut portfolio);
    let carried: Vec<&str> = report
        .instrument_carry
        .iter()
        .map(|(id, _)| id.as_str())
        .collect();
    assert!(
        carried.contains(&bond.id()),
        "missing bond carry: {carried:?}"
    );
    assert!(
        carried.contains(&"TY-PRE"),
        "missing TY-PRE carry: {carried:?}; failed: {:?}",
        report.failed_instruments
    );
    assert!(
        carried.contains(&tba.id()),
        "missing TBA carry: {carried:?}"
    );
    assert_eq!(
        report.failed_instruments.len(),
        1,
        "{:?}",
        report.failed_instruments
    );
    assert_eq!(report.failed_instruments[0].0, "TY-POST");
    assert!(
        report.failed_instruments[0].1.contains(
            "BondFuture physical delivery cannot be represented as a standalone cashflow schedule"
        ),
        "{:?}",
        report.failed_instruments
    );
}

#[test]
fn capped_expiry_time_roll_replays_calibrated_hazard_curve_like_theta() {
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration inputs");
    let calibrated = engine::calibrate(&envelope).expect("calibrate");
    let mut market = MarketContext::try_from(calibrated.result.final_market).expect("market");
    let as_of = market
        .get_hazard("ISSUER-A-CDS")
        .expect("hazard")
        .base_date();

    let mut cds = CreditDefaultSwap::example().expect("cds");
    cds.protection_leg.credit_curve_id = CurveId::new("ISSUER-A-CDS");
    cds.premium_leg.discount_curve_id = CurveId::new("USD-OIS");
    cds.premium_leg.start = as_of;
    cds.premium_leg.end = as_of + time::Duration::days(15);

    let theta = valuation_theta(&cds, &market, as_of, "1M");
    let mut portfolio: Vec<Box<dyn Instrument>> = vec![Box::new(cds)];
    let report = apply_roll(&mut market, as_of, "1M", &mut portfolio);
    assert!(
        report.failed_instruments.is_empty(),
        "{:?}",
        report.failed_instruments
    );
    let carry = report.instrument_carry[0].1.amount();
    assert!(
        (carry - theta).abs() < 1e-5,
        "capped hazard replay carry {carry} != theta {theta}"
    );
}

#[test]
fn attribution_isolates_vol_shock_without_masking_on_rolled_instruments() {
    let as_of = date!(2024 - 01 - 01);
    let vol_shock_scenario = ScenarioSpec {
        id: "roll_1m_vol_up".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("EQUITY-VOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let mut option = EquityOption::example().expect("option");
    option.strike = 100.0;
    option.expiry = date!(2025 - 01 - 01);
    option.div_yield_id = None;
    let opt_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "EQUITY-VOL",
            as_of,
            &[0.5, 1.0, 2.0],
            0.20,
        ))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        );
    let opt_arc: Arc<dyn Instrument> = Arc::new(option);
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let res = compute_horizon_return(
            &opt_arc,
            &opt_market,
            as_of,
            &vol_shock_scenario,
            Some(method.clone()),
            Some(FinstackConfig::default()),
            None,
        )
        .expect("equity option horizon return");
        // Offline Black-Scholes control at rolled date 2024-02-01 (T = 335/365, S=K=100, q=0, r=-ln(0.96)):
        // 100 * (BS(0.25) - BS(0.20)) = 183.630750805671 USD.
        assert!(
            (res.attribution.vol_pnl.amount() - 183.630750805671).abs() < 1e-4,
            "{method:?} vol_pnl under +25% vol shock: expected 183.630750805671, got {}",
            res.attribution.vol_pnl
        );
    }

    let range_scenario = ScenarioSpec {
        id: "roll_1m_range_vol_up".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("SPX-VOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let range: Arc<dyn Instrument> = Arc::new(RangeAccrual::example().expect("range"));
    let range_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "SPX-VOL",
            as_of,
            &[1.0 / 365.0, 0.25, 1.0, 2.0],
            0.20,
        ))
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        )
        .insert_price("SPX-DIV", MarketScalar::unitless(0.01).expect("div"));
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let res = compute_horizon_return(
            &range,
            &range_market,
            as_of,
            &range_scenario,
            Some(method.clone()),
            Some(FinstackConfig::default()),
            None,
        )
        .expect("range accrual horizon return");
        assert!(
            res.attribution.vol_pnl.amount().abs() > 1.0,
            "{method:?} range vol_pnl must reflect +25% vol shock, got {}",
            res.attribution.vol_pnl
        );
    }

    let swaption_as_of = date!(2026 - 01 - 15);
    let swaption_scenario = ScenarioSpec {
        id: "roll_1m_swaption_vol_up".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("USD-SWPNVOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let swaption = Swaption::example().expect("swaption");
    let swaption_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", swaption_as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "USD-SWPNVOL",
            swaption_as_of,
            &[0.5, 1.0, 2.0],
            0.25,
        ));
    let swaption_arc: Arc<dyn Instrument> = Arc::new(swaption);
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
    ] {
        let res = compute_horizon_return(
            &swaption_arc,
            &swaption_market,
            swaption_as_of,
            &swaption_scenario,
            Some(method.clone()),
            Some(FinstackConfig::default()),
            None,
        )
        .expect("swaption horizon return");
        // Offline Black-76 control at rolled date 2026-02-15:
        // 10M * (B76(0.3125) - B76(0.25)) = 17,696.460828 USD (tolerance 1.0 USD covers
        // minor schedule/settlement date conventions).
        assert!(
            (res.attribution.vol_pnl.amount() - 17696.460828).abs() < 1.0,
            "{method:?} swaption vol_pnl under +25% vol shock: expected 17696.460828, got {}",
            res.attribution.vol_pnl
        );
    }

    // Also verify TimeRollForward + tenor-bucketed VolSurfaceBucketPct on the re-anchored clock.
    // `2024-02-01` -> `2025-02-01` spans 366 days (leap year), so include `366.0 / 365.0`
    // in the test surface grid.
    let bucket_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, 0.96))
        .expect("disc")
        .insert_surface(flat_vol_surface(
            "EQUITY-VOL",
            as_of,
            &[0.5, 366.0 / 365.0, 2.0],
            0.20,
        ))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
        );
    let bucket_scenario = ScenarioSpec {
        id: "roll_1m_bucket_vol_up".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
            },
            OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: CurveId::new("EQUITY-VOL"),
                tenors: Some(vec!["1Y".into()]),
                strikes: Some(vec![100.0]),
                pct: 25.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let bucket_res = compute_horizon_return(
        &opt_arc,
        &bucket_market,
        as_of,
        &bucket_scenario,
        Some(AttributionMethod::Parallel),
        Some(FinstackConfig::default()),
        None,
    )
    .expect("equity option bucketed horizon return");
    // Offline Black-Scholes control at T = 335/365 with linear vol interpolation between
    // 0.5 (0.20) and 366/365 (0.25): sigma = 0.241553133515 -> vol_pnl = 152.561119236677 USD.
    assert!(
        (bucket_res.attribution.vol_pnl.amount() - 152.561119236677).abs() < 1e-4,
        "bucketed vol_pnl under +25% 1Y ATM vol shock: expected 152.561119236677, got {}",
        bucket_res.attribution.vol_pnl
    );
}

#[test]
fn variance_roll_freezes_official_information_and_settles_once() {
    use finstack_quant_valuations::metrics::collect_period_cash;
    let start = date!(2025 - 01 - 02);
    let next = date!(2025 - 01 - 03);
    let last = date!(2025 - 01 - 06);
    let due = date!(2025 - 01 - 07);
    let after = date!(2025 - 01 - 08);
    let mut equity = VarianceSwap::example().unwrap();
    equity.start_date = start;
    equity.maturity = last;
    equity.settlement_date = due;
    equity.publication.as_of = start;
    let mut fx = FxVarianceSwap::example().unwrap();
    fx.start_date = start;
    fx.maturity = last;
    fx.settlement_date = due;
    fx.publication.as_of = start;
    let official = equity.publication.authority();
    let instruments: [(&str, Arc<dyn Instrument>); 2] =
        [("SPX", Arc::new(equity)), ("EURUSD", Arc::new(fx))];
    for (id, instrument) in instruments {
        let mut surface = VolSurface::builder(format!("{id}-VOL"))
            .expiry_clock(
                VolatilityClock::new(start, DayCount::Act365F, DayCountContextState::default())
                    .unwrap(),
            )
            .expiries(&[1.0 / 365.0, 0.25, 1.])
            .secondary_values(&[50., 75., 90., 100., 110., 125., 150.])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for _ in 0..3 {
            surface = surface.row(&[0.20; 7]);
        }
        let empty = MarketContext::new()
            .insert(flat_disc("USD-OIS", start, 1.))
            .unwrap()
            .insert(flat_disc("EUR-OIS", start, 1.))
            .unwrap()
            .insert_price(id, MarketScalar::unitless(101.).unwrap())
            .insert_price("SPX-DIVYIELD", MarketScalar::unitless(0.).unwrap())
            .insert_surface(surface.build().unwrap());
        let series = ScalarTimeSeries::new(
            id,
            vec![(start, 100.), (next, 102.), (last, 101.)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(official.clone())
        .unwrap();
        let market = empty.clone().insert_series(series);
        assert!(
            instrument
                .theta_observed_state(&empty, start, last, instrument.default_model())
                .is_err()
        );
        assert!(
            instrument
                .theta_observed_state(&market, start, start, instrument.default_model())
                .unwrap()
                .is_none()
        );
        // Independent erfc Black premiums on the forward-split refinement of
        // the seven strikes, 64 trapezoids per wing at 20%, zero carry.
        // A=252, USD 1m, strike .04. The frozen live level 101 fills the
        // Jan 3 and Jan 6 scenario closes. Neither
        // stored future row belongs to the opening information set.
        for (period, close, terminal, cash, pnl) in [
            ("1D", next, 14008.034149081604, 0., -13707.07178880022),
            ("4D", last, -27524.85540497389, 0., -55239.961342855706),
            ("5D", due, -27524.85540497389, 0., -55239.961342855706),
            ("6D", after, 0., -27524.85540497389, -55239.961342855706),
        ] {
            let theta = valuation_theta(instrument.as_ref(), &market, start, period);
            assert!((theta - pnl).abs() < 1e-5, "{id} {period} theta {theta}");
            let period_cash =
                collect_period_cash(instrument.as_ref(), &market, start, close, Currency::USD)
                    .unwrap();
            assert!((period_cash.total.amount() - cash).abs() < 1e-7);
            let result = compute_horizon_return(
                &instrument,
                &market,
                start,
                &roll_scenario(period),
                Some(AttributionMethod::Parallel),
                None,
                None,
            )
            .unwrap();
            assert!((result.initial_value.amount() - 27715.105937881825).abs() < 1e-5);
            assert!(
                (result.terminal_value.amount() - terminal).abs() < 1e-5,
                "{id} {period} terminal {:?}",
                result.terminal_value
            );
            assert!(
                (result.attribution.total_pnl.amount() - pnl).abs() < 1e-5,
                "{id} {period} pnl {:?}",
                result.attribution.total_pnl
            );
        }
        let original = market.get_series(id).unwrap();
        assert_eq!(original.get_value_exact(next).unwrap(), 102.);
        assert_eq!(original.get_value_exact(last).unwrap(), 101.);
        // The subsequently released official 100, 102, 101 path gives a
        // different payment from the held-spot projection.
        let actual = instrument.value(&market, due).unwrap();
        assert!((actual.amount() - 21640.685922080058).abs() < 1e-7);
        let paid =
            collect_period_cash(instrument.as_ref(), &market, due, after, Currency::USD).unwrap();
        assert!((paid.total.amount() - 21640.685922080058).abs() < 1e-7);
    }
}
