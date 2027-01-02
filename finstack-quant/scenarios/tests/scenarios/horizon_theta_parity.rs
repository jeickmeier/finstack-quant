//! Parity between valuations `Theta`, scenario `TimeRollForward`,
//! `compute_horizon_return`, and P&L attribution across horizon-rolled
//! instruments, scheduleless physical deliveries, horizon hazard replay,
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

// Original 1y, 5y and 10y discount factors, frozen outside the test to
// binary64 using repeated squaring of the annual 96% and 97% factors.
const DF_96: [f64; 3] = [0.96, 0.8153726976, 0.664832635991501];
const DF_97: [f64; 3] = [0.97, 0.8587340256999999, 0.7374241268949282];
const ZERO_RATES: [f64; 3] = [1., 1., 1.];

fn flat_disc(id: &str, base: Date, factors: [f64; 3]) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, factors[0]),
            (5.0, factors[1]),
            (10.0, factors[2]),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

// Original projection factors for a 4% continuous curve at 1y, 5y
// and 10y, evaluated independently as exp(-0.04 t).
fn flat_fwd(id: &str, base: Date) -> ForwardCurve {
    ForwardCurve::builder(id)
        .index_tenor(Tenor::quarterly())
        .base_date(base)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9607894391523232),
            (5.0, 0.8187307530779818),
            (10.0, 0.6703200460356393),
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

fn roll_scenario(period: &str, carry: bool) -> ScenarioSpec {
    ScenarioSpec {
        id: format!("roll_{period}"),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: period.to_string(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                carry,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    }
}

fn apply_roll(
    market: &mut MarketContext,
    as_of: Date,
    period: &str,
    instruments: &mut Vec<Box<dyn Instrument>>,
) -> RollForwardReport {
    let scenario = roll_scenario(period, true);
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
        &roll_scenario(period, false),
        horizon_controls(AttributionMethod::Parallel, None),
        Some(FinstackConfig::default()),
    )
    .unwrap_or_else(|e| panic!("{name}: compute_horizon_return failed: {e}"));
    assert!(
        (horizon.get_attribution().carry.amount() - expected).abs() < 1e-5,
        "{name}: horizon carry {} != expected {expected}",
        horizon.get_attribution().carry.amount()
    );
    assert!(
        horizon.get_attribution().residual.amount().abs() < 1e-5,
        "{name}: horizon residual {} too large",
        horizon.get_attribution().residual.amount()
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
        .insert(flat_disc("USD-TREASURY", settle, DF_96))
        .expect("market");
    let settle_theta = valuation_theta(bond.as_ref(), &settle_market, as_of, "1D");
    assert!(
        (settle_theta - 112.823342).abs() < 5.0,
        "bond_settlement_dated theta {settle_theta} vs offline 112.823342"
    );
    assert_theta_parity("bond_settlement_dated", bond, &settle_market, as_of, "1D");

    // 2. RangeAccrual crossing observations at 6M.
    // Independent lognormal truncated moments and QuantLib calls on the
    // elected 1% outer spreads [94.05, 95] and [105, 106.05], q=1%,
    // r=-ln(.96), sigma=20%. Six held observations hit at 100.
    // Opening USD 2608.3755386449, July 1 USD 5616.910775020271.
    // Use the existing 1e-5 USD path budget for binary64 digital differences.
    let range = Arc::new(RangeAccrual::example().expect("range accrual"));
    let range_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
    let range_theta = valuation_theta(range.as_ref(), &range_market, as_of, "6M");
    assert!(
        (range_theta - 3008.535236375371).abs() < 1e-5,
        "{range_theta}"
    );
    assert_roll_carry(
        "range_accrual_6m",
        Arc::clone(&range) as Arc<dyn Instrument>,
        &range_market,
        as_of,
        "6M",
        3008.535236375371,
    );
    assert_theta_parity("range_accrual_6m", range, &range_market, as_of, "6M");

    // 3. VarianceSwap crossing close observations without a market price series.
    let mut vs = VarianceSwap::example().expect("variance swap");
    vs.start_date = as_of;
    vs.maturity = date!(2025 - 01 - 01);
    vs.settlement_date = date!(2025 - 01 - 02);
    vs.publication.as_of = as_of;
    let vs_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
        .insert(flat_disc("USD-OIS", as_of, DF_96))
        .expect("usd")
        .insert(flat_disc("EUR-OIS", as_of, DF_97))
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
        .insert(flat_disc("USD-OIS", as_of, DF_96))
        .expect("disc")
        .insert(flat_fwd("USD-SOFR-3M", as_of))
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
    // Offline 65-digit Decimal schedule (SCENARIOS-013). Opening USD
    // 11258424.513895489, closing 16051848.14272911, settlements
    // -4495528.1834473901. The existing 1e-5 USD budget covers the
    // binary64 projection, discount factors and subtraction at this size.
    let revolver = Arc::new(RevolvingCredit::example().expect("revolver"));
    let rc_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
        .expect("disc")
        .insert(flat_fwd("USD-SOFR-3M", as_of))
        .expect("fwd")
        .insert_series(fixing_series(
            "FIXING:USD-SOFR-3M",
            date!(2023 - 12 - 28),
            0.04,
        ));
    let rc_expected = 297_895.445_386_231;
    let rc_theta = valuation_theta(revolver.as_ref(), &rc_market, as_of, "6M");
    assert!(
        (rc_theta - rc_expected).abs() < 1e-5,
        "revolver theta {rc_theta}"
    );
    assert_roll_carry(
        "revolving_credit_6m",
        Arc::clone(&revolver) as Arc<dyn Instrument>,
        &rc_market,
        as_of,
        "6M",
        rc_expected,
    );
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
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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

    // The March contract also crosses settlement. Its opening quote is still
    // observable even though there is no official closing settlement.
    let eq_fut_capped = EquityFuture::builder()
        .id(InstrumentId::new("ES-FUT-CAPPED"))
        .underlying_ticker("SPX".to_string())
        .underlying_currency(Currency::USD)
        .terms(
            ListedFutureTerms::new(
                2.0,
                50.0,
                Currency::USD,
                4800.0,
                date!(2024 - 03 - 15),
                date!(2024 - 03 - 18),
                Position::Long,
            )
            .expect("terms"),
        )
        .spot_id("SPX-SPOT".into())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("capped equity future");
    let mut capped_roll_market = eq_fut_market.clone();
    let mut capped_portfolio: Vec<Box<dyn Instrument>> = vec![Box::new(eq_fut_capped)];
    let capped_report = apply_roll(&mut capped_roll_market, as_of, "6M", &mut capped_portfolio);
    assert_eq!(capped_report.failed_instruments.len(), 1);
    assert!(
        capped_report.failed_instruments[0]
            .1
            .contains("requires settlement_price after last_trading_date")
    );
    // Opening mark for the 77-day horizon at 0.96 annual discount
    // and USD 480,000 underlying, evaluated independently with 50 digits.
    assert!(
        (capped_report.coverage.rows[0].opening.unwrap().amount() - 4151.496544801026).abs() < 1e-8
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
        .insert(flat_disc("USD-OIS", swaption_as_of, DF_96))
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
        .insert(flat_disc("USD-OIS", swaption_as_of, DF_96))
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
    // At constant tenor the remaining 184/365 years fall strictly
    // below the first quote. Optional carry fails only on the closing leg.
    let mut shifted = swaption_floor_market.clone();
    let mut shifted_inventory = vec![swaption.clone_box()];
    let missed = apply_roll(&mut shifted, swaption_as_of, "6M", &mut shifted_inventory);
    assert_eq!(
        missed.coverage.status,
        finstack_quant_scenarios::CarryStatus::Incomplete
    );
    assert_eq!(missed.coverage.rows.len(), 1);
    assert_eq!(
        missed.coverage.rows[0].failure,
        Some(finstack_quant_scenarios::CarryStage::ClosingPrice)
    );
    assert_eq!(missed.failed_instruments.len(), 1);
    assert!(missed.failed_instruments[0].1.contains("out of bounds"));
    assert!(missed.instrument_carry.is_empty());
    assert!(missed.total_carry.is_empty());

    // Preserve uses the product's qualified opening 1Y quote. Model
    // time still rolls. Offline Black-76 endpoint marks on the USD swap.
    let mut held = roll_scenario("6M", true);
    let OperationSpec::TimeRollForward { policy, .. } = &mut held.operations[0] else {
        unreachable!()
    };
    policy.volatility = finstack_quant_scenarios::RollVolatility::Preserve;
    let mut floor_roll_market = swaption_floor_market;
    let mut floor_portfolio = vec![swaption.clone_box()];
    let floor_report = ScenarioEngine::default()
        .apply(
            &held,
            &mut ExecutionContext {
                market: &mut floor_roll_market,
                instruments: Some(&mut floor_portfolio),
                as_of: swaption_as_of,
                model: None,
                calendar: None,
            },
        )
        .expect("held quote roll")
        .time_roll
        .expect("time roll report");
    assert_eq!(
        floor_report.coverage.status,
        finstack_quant_scenarios::CarryStatus::Complete
    );
    let row = &floor_report.coverage.rows[0];
    assert!((row.opening.unwrap().amount() - 502_126.717_208_097_86).abs() < 1.0);
    assert!((row.closing.unwrap().amount() - 497_914.311_293_414_5).abs() < 1.0);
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

    assert!((floor_carry - swaption_expected).abs() < 1.0);

    // 10. The exercise dates require 366 LR steps today and 365 tomorrow.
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
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
    // SCENARIOS-013: offline 64-digit first-exercise probabilities under
    // cash and share measures. The largest exercising up-counts are
    // (38,84,132,183) and (37,84,131,182). Keep the existing 1e-5 USD
    // path budget for binary64 inversion, discounting and subtraction.
    let berm: Arc<dyn Instrument> = Arc::new(berm);
    let opening = 627.1269750833961;
    let closing = 626.442_118_520_753; // 626.4421185207529 rounded to binary64.
    let expected = -0.6848565626432162;
    let theta = valuation_theta(berm.as_ref(), &berm_market, as_of, "1D");
    assert!((theta - expected).abs() < 1e-5, "Bermudan theta {theta}");
    let report = apply_roll(
        &mut berm_market.clone(),
        as_of,
        "1D",
        &mut vec![berm.clone_box()],
    );
    let row = &report.coverage.rows[0];
    assert!((row.opening.expect("opening").amount() - opening).abs() < 1e-5);
    assert!((row.closing.expect("closing").amount() - closing).abs() < 1e-5);
    assert!((row.carry[&Currency::USD].amount() - expected).abs() < 1e-5);
    let horizon = compute_horizon_return(
        &berm,
        &berm_market,
        as_of,
        &roll_scenario("1D", false),
        horizon_controls(AttributionMethod::Parallel, None),
        Some(FinstackConfig::default()),
    )
    .expect("Bermudan horizon");
    assert!((horizon.get_initial_value().amount() - opening).abs() < 1e-5);
    assert!((horizon.get_terminal_value().amount() - closing).abs() < 1e-5);
    assert!((horizon.get_attribution().carry.amount() - expected).abs() < 1e-5);
    assert_theta_parity("bermudan_equity_option_1d", berm, &berm_market, as_of, "1D");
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
        .insert(flat_disc("USD-OIS", as_of, DF_96))
        .expect("disc")
        .insert(flat_disc("USD-TREASURY", as_of, DF_96))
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
    let mut scenario = roll_scenario("1M", true);
    let OperationSpec::TimeRollForward { policy, .. } = &mut scenario.operations[0] else {
        unreachable!()
    };
    policy
        .hazard_rolls
        .push(finstack_quant_scenarios::HazardRoll {
            hazard_id: "ISSUER-A-CDS".into(),
            discount_curve_id: "USD-OIS".into(),
            end_date: date!(2036 - 06 - 30),
            max_abs_error: 1e-8,
            max_days: 4500,
        });
    let report = ScenarioEngine::default()
        .apply(
            &scenario,
            &mut ExecutionContext {
                market: &mut market,
                as_of,
                instruments: Some(&mut portfolio),
                model: None,
                calendar: None,
            },
        )
        .expect("apply elected replay")
        .time_roll
        .expect("roll report");
    assert_eq!(report.hazard_replays.len(), 1);
    assert_eq!(report.hazard_replays[0].live_count, 5);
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
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("EQUITY-VOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut option = EquityOption::example().expect("option");
    option.strike = 100.0;
    option.expiry = date!(2025 - 01 - 01);
    option.div_yield_id = None;
    let opt_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
            horizon_controls(method.clone(), None),
            Some(FinstackConfig::default()),
        )
        .expect("equity option horizon return");
        // Offline Black-Scholes control at rolled date 2024-02-01 (T = 335/365, S=K=100, q=0, r=-ln(0.96)):
        // 100 * (BS(0.25) - BS(0.20)) = 183.630750805671 USD.
        assert!(
            (res.get_attribution().vol_pnl.amount() - 183.630750805671).abs() < 1e-4,
            "{method:?} vol_pnl under +25% vol shock: expected 183.630750805671, got {}",
            res.get_attribution().vol_pnl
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
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("SPX-VOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let range: Arc<dyn Instrument> = Arc::new(RangeAccrual::example().expect("range"));
    let range_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
            horizon_controls(method.clone(), None),
            Some(FinstackConfig::default()),
        )
        .expect("range accrual horizon return");
        // The same tail integrals on February 1 with one held hit give
        // USD 3135.362428603342 at 20% and 2679.13777538264 at 25%.
        assert!((res.get_initial_value().amount() - 2608.3755386449).abs() < 1e-5);
        assert!((res.get_terminal_value().amount() - 2679.13777538264).abs() < 1e-5);
        assert!(
            (res.get_attribution().vol_pnl.amount() + 456.2246532207022).abs() < 1e-5,
            "{method:?} range vol_pnl {}",
            res.get_attribution().vol_pnl
        );
        assert!(
            res.get_attribution().vol_pnl.amount().abs() > 1.0,
            "{method:?} range vol_pnl must reflect +25% vol shock, got {}",
            res.get_attribution().vol_pnl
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
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: CurveId::new("USD-SWPNVOL"),
                pct: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let swaption = Swaption::example().expect("swaption");
    let swaption_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", swaption_as_of, DF_96))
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
            horizon_controls(method.clone(), None),
            Some(FinstackConfig::default()),
        )
        .expect("swaption horizon return");
        // Offline Black-76 control at rolled date 2026-02-15:
        // 10M * (B76(0.3125) - B76(0.25)) = 17,696.460828 USD (tolerance 1.0 USD covers
        // minor schedule/settlement date conventions).
        assert!(
            (res.get_attribution().vol_pnl.amount() - 17696.460828).abs() < 1.0,
            "{method:?} swaption vol_pnl under +25% vol shock: expected 17696.460828, got {}",
            res.get_attribution().vol_pnl
        );
    }

    // Also verify TimeRollForward + tenor-bucketed VolSurfaceBucketPct on the re-anchored clock.
    // `2024-02-01` -> `2025-02-01` spans 366 days (leap year), so include `366.0 / 365.0`
    // in the test surface grid.
    let bucket_market = MarketContext::new()
        .insert(flat_disc("USD-OIS", as_of, DF_96))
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
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Project,
                    volatility: finstack_quant_scenarios::RollVolatility::ConstantTenor,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: CurveId::new("EQUITY-VOL"),
                expiries: Some(vec!["1Y".into()]),
                secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                    axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    values: vec![100.0],
                }),
                pct: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let bucket_res = compute_horizon_return(
        &opt_arc,
        &bucket_market,
        as_of,
        &bucket_scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        Some(FinstackConfig::default()),
    )
    .expect("equity option bucketed horizon return");
    // Offline Black-Scholes control at T = 335/365 with linear vol interpolation between
    // 0.5 (0.20) and 366/365 (0.25): sigma = 0.241553133515 -> vol_pnl = 152.561119236677 USD.
    assert!(
        (bucket_res.get_attribution().vol_pnl.amount() - 152.561119236677).abs() < 1e-4,
        "bucketed vol_pnl under +25% 1Y ATM vol shock: expected 152.561119236677, got {}",
        bucket_res.get_attribution().vol_pnl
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
            .insert(flat_disc("USD-OIS", start, ZERO_RATES))
            .unwrap()
            .insert(flat_disc("EUR-OIS", start, ZERO_RATES))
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
            let scenario = roll_scenario(period, false);
            let result = compute_horizon_return(
                &instrument,
                &market,
                start,
                &scenario,
                horizon_controls(AttributionMethod::Parallel, None),
                None,
            );
            if close == next {
                use finstack_quant_attribution::{
                    AttributionRequest, ExecutionPolicy, attribute_horizon,
                };
                // With the independent marks above, the annual growth factor
                // is 6.857042242302506e-109 (90-digit Decimal). SCENARIOS-015
                // rejects an annual return that rounds to a false wipeout.
                let error = result.unwrap_err();
                assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Computation);
                assert!(
                    error.to_string().contains("collapsed positive growth"),
                    "{id}: {error}"
                );
                // The same production roll and attribution still admit the
                // two monetary marks, signed cash and P&L without annualization.
                let mut closing = market.clone();
                let (_, pre_shock) = ScenarioEngine::default()
                    .apply_for_attribution(
                        &scenario,
                        &mut ExecutionContext {
                            market: &mut closing,
                            as_of: start,
                            model: None,
                            calendar: None,
                            instruments: None,
                        },
                        Some(instrument.as_ref()),
                    )
                    .unwrap();
                let config = FinstackConfig::default();
                let pricing = PricingOptions::default()
                    .with_config(&config)
                    .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()));
                let gross = attribute_horizon(
                    &AttributionMethod::Parallel,
                    &AttributionRequest {
                        execution_policy: ExecutionPolicy::Parallel,
                        tolerance_abs: Some(1.0),
                        tolerance_pct: Some(0.1),
                        simulated_closing: true,
                        pre_shock: pre_shock.as_ref(),
                        pricing_options: Some(&pricing),
                        ..AttributionRequest::new(
                            &instrument,
                            &market,
                            &closing,
                            start,
                            close,
                            &config,
                        )
                    },
                )
                .unwrap();
                assert!(
                    (gross.attribution.pv_t0.unwrap().amount() - 27715.105937881825).abs() < 1e-5
                );
                assert!((gross.attribution.pv_t1.unwrap().amount() - terminal).abs() < 1e-5);
                assert_eq!(gross.settlement_cash, Money::zero(Currency::USD));
                assert!((gross.attribution.total_pnl.amount() - pnl).abs() < 1e-5);
                assert!((gross.attribution.carry.amount() - pnl).abs() < 1e-5);
                continue;
            }
            let result = result.unwrap();
            assert!((result.get_settlement_cash().amount() - cash).abs() < 1e-7);
            assert!((result.get_initial_value().amount() - 27715.105937881825).abs() < 1e-5);
            assert!(
                (result.get_terminal_value().amount() - terminal).abs() < 1e-5,
                "{id} {period} terminal {:?}",
                result.get_terminal_value()
            );
            assert!(
                (result.get_attribution().total_pnl.amount() - pnl).abs() < 1e-5,
                "{id} {period} pnl {:?}",
                result.get_attribution().total_pnl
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

fn dated_call_market() -> (Arc<dyn Instrument>, MarketContext, Date) {
    call_market_with_short_vol(0.20)
}

fn call_market_with_short_vol(short_vol: f64) -> (Arc<dyn Instrument>, MarketContext, Date) {
    let start = date!(2025 - 01 - 01);
    let mut call = EquityOption::example().unwrap();
    call.strike = 100.0;
    call.expiry = date!(2027 - 01 - 01);
    call.div_yield_id = None;
    let instrument: Arc<dyn Instrument> = Arc::new(call);
    let surface = VolSurface::builder("EQUITY-VOL")
        .expiry_clock(
            VolatilityClock::new(start, DayCount::Act365F, DayCountContextState::default())
                .unwrap(),
        )
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[short_vol; 3])
        .row(&[0.25, 0.25, 0.25])
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(flat_disc("USD-OIS", start, ZERO_RATES))
        .unwrap()
        .insert_surface(surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        );
    (instrument, market, start)
}

#[test]
fn metrics_restore_requires_the_same_move_for_spot_delta_and_gamma() {
    let (instrument, market, start) = dated_call_market();
    let scenario = ScenarioSpec {
        id: "spot-only".into(),
        operations: vec![OperationSpec::EquityPricePct {
            ids: vec!["EQUITY-SPOT".into()],
            pct: 1.0,
        }],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::MetricsBased, None),
        None,
    )
    .expect("spot working");
    // Offline Black-Scholes with NormalDist.cdf at S = 100 and 101,
    // K = 100, T = 2, sigma = 25%, zero carry, 100 shares. Same USD
    // CDF budget as the adjacent pair control.
    assert!((result.get_initial_value().amount() - 1403.1620480133383).abs() < 1e-8);
    assert!((result.get_terminal_value().amount() - 1460.7305044345444).abs() < 1e-8);
    let mut wire = serde_json::to_value(result.report()).expect("metric projection");
    let rows = wire["attribution"]["sensitivity_steps"]
        .as_array_mut()
        .expect("rows");
    let gamma = rows
        .iter_mut()
        .find(|row| row["factor"] == "SpotGamma")
        .expect("spot convexity");
    assert_eq!(gamma["market_move"], serde_json::json!(1.0));
    gamma["market_move"] = serde_json::json!(1234.0);
    assert!(serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(wire).is_err());
}

#[test]
fn metrics_restore_requires_the_declared_sources_of_both_cross_gamma_moves() {
    let (instrument, market, start) = dated_call_market();
    let scenario = ScenarioSpec {
        id: "cross-gamma".into(),
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["EQUITY-SPOT".into()],
                pct: 1.0,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "EQUITY-VOL".into(),
                pct: 4.0,
            },
        ],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::MetricsBased, None),
        None,
    )
    .expect("spot and volatility working");
    // Offline NormalDist.cdf, 100 European calls with K=100, T=2, r=q=0.
    // At (S, sigma) = (101,26%), (101,24%), (99,26%), (99,24%) the four
    // Black-Scholes marks are 1516.4952202088919, 1404.8978112911166,
    // 1401.9138419617802, 1291.4277680582643 USD. The central mixed
    // difference with unit spot-percent and vol-point bumps is one quarter
    // of the signed sum (+,−,−,+). The parallel case below moves both factors by one such unit.
    // Allow 1e-8 USD for the four CDF evaluations and finite differences.
    assert!((result.get_terminal_value().amount() - 1516.4952202088919).abs() < 1e-8);
    // A +4% relative move adds 0.8 and 1.0 vol points to the two rows.
    // ATTRIBUTION-010 §5 requires both complete experiment directions.
    let attribution = result.get_attribution();
    assert!(
        attribution
            .cross_factor_detail
            .as_ref()
            .is_none_or(|detail| !detail.by_pair.contains_key("Spot×Vol"))
    );
    assert!(attribution.meta.notes.iter().any(|note| note ==
        "Spot×Vol cross-gamma left in residual: observed market move did not match the uniform opening-experiment direction"));

    // The same contract and ticket now move both rows by one vol point.
    // The two-year Black-Scholes marks and independent mixed difference above apply.
    let (instrument, parallel_market, start) = call_market_with_short_vol(0.25);
    let result = compute_horizon_return(
        &instrument,
        &parallel_market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::MetricsBased, None),
        None,
    )
    .expect("parallel spot and volatility working");
    assert!((result.get_terminal_value().amount() - 1516.4952202088919).abs() < 1e-8);
    let pair = result
        .get_attribution()
        .cross_factor_detail
        .as_ref()
        .unwrap();
    assert!((pair.by_pair["Spot×Vol"].amount() - 0.27783375356483475).abs() < 1e-8);
    let wire = serde_json::to_value(result.report()).unwrap();
    for label in [
        "Rates×Vol",
        "Credit×Vol",
        "Rates×Credit",
        "Spot×Credit",
        "FX×Vol",
        "FX×Rates",
    ] {
        let mut changed = wire.clone();
        let pairs = changed["attribution"]["cross_factor_detail"]["by_pair"]
            .as_object_mut()
            .expect("metric pair evidence");
        let amount = pairs.remove("Spot×Vol").expect("original interaction");
        pairs.insert(label.to_owned(), amount);
        let error = serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed)
            .expect_err("missing input family");
        assert!(
            error.to_string().contains("unexpected horizon interaction"),
            "{error}"
        );
    }
    // Preserve all row amounts and the headline sum while reassigning the
    // volatility working to a credit curve the instrument does not read.
    let mut changed = wire;
    let pnl = &mut changed["attribution"];
    let vol = pnl["vol_pnl"].take();
    pnl["vol_pnl"] = pnl["credit_curves_pnl"].take();
    pnl["credit_curves_pnl"] = vol;
    for row in pnl["sensitivity_steps"].as_array_mut().unwrap() {
        let name = match row["factor"].as_str() {
            Some("Vol") => "Credit",
            Some("Volga") => "CreditGamma",
            _ => continue,
        };
        row["factor"] = name.into();
        row["move_unit"] = serde_json::json!(finstack_quant_attribution::MoveUnit::BasisPoint);
    }
    let error = serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed)
        .expect_err("missing source for the credit attribution");
    assert!(
        error
            .to_string()
            .contains("sensitivity evidence for Credit"),
        "{error}"
    );
}

#[test]
fn checked_horizon_reconciles_full_cross_election_and_pair_detail() {
    let (instrument, market, start) = dated_call_market();
    let scenario = ScenarioSpec {
        id: "spot-and-volatility".into(),
        operations: vec![
            OperationSpec::EquityPricePct {
                ids: vec!["EQUITY-SPOT".into()],
                pct: 10.0,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "EQUITY-VOL".into(),
                pct: 25.0,
            },
        ],
        ..Default::default()
    };
    let mut controls = horizon_controls(AttributionMethod::Parallel, None);
    controls.full_cross_attribution = true;
    let result = compute_horizon_return(&instrument, &market, start, &scenario, controls, None)
        .expect("full pair attribution");
    // Offline Black-Scholes, libm erfc. Opening and shocked marks are
    // 1403.1620480133383 and 2378.1023073848437. The one-shock marks
    // 2025.9312807045433 and 1748.8488460304993 less both endpoints
    // give the signed additive interaction. Allow 1e-8 USD for four CDF
    // evaluations, 1e-11 after scaling by the USD 1,403 opening mark.
    assert_eq!(
        result.get_attribution().meta.full_cross_attribution,
        Some(true)
    );
    assert!((result.get_terminal_value().amount() - 2378.1023073848437).abs() < 1e-8);
    assert!((result.get_attribution().cross_factor_pnl.amount() + 6.484228663139675).abs() < 1e-8);
    assert!(
        (result.summary().cross_factor_contribution.unwrap() + 0.004621154536156636).abs() < 1e-11
    );
    let text = result.to_string();
    assert!(text.contains("Total P&L: USD 974.94"), "{text}");
    assert!(text.contains("Cross-Factor: USD -6.48"), "{text}");
    assert!(text.contains("Vol×Spot: USD -6.48"), "{text}");
    assert!(!text.contains("Credit Curves:"), "{text}");
    let detail = result
        .get_attribution()
        .cross_factor_detail
        .as_ref()
        .unwrap();
    assert!((detail.by_pair["Vol×Spot"].amount() + 6.484228663139675).abs() < 1e-8);
    let wire = serde_json::to_value(result.report()).unwrap();
    let restored: finstack_quant_scenarios::HorizonResult =
        serde_json::from_value(wire.clone()).expect("checked full pair report");
    assert!(
        (restored.get_attribution().cross_factor_pnl.amount() + 6.484228663139675).abs() < 1e-8
    );
    // Reassigning the spot amount to a different bucket leaves the sum
    // unchanged, but a market-only scenario cannot change model parameters.
    assert_eq!(
        result.get_attribution().model_params_pnl,
        Money::zero(Currency::USD)
    );
    let mut changed = wire.clone();
    let pnl = &mut changed["attribution"];
    let spot = pnl["market_scalars_pnl"].take();
    pnl["market_scalars_pnl"] = pnl["model_params_pnl"].take();
    pnl["model_params_pnl"] = spot;
    let error = serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed)
        .expect_err("model parameters held fixed");
    assert!(
        error
            .to_string()
            .contains("unexpected horizon attribution detail"),
        "{error}"
    );
    // A plain call has no credit dependency. Moving its spot contribution
    // into credit preserves the sum, but cannot come from the active factors.
    let mut changed = wire.clone();
    let pnl = &mut changed["attribution"];
    let spot = pnl["market_scalars_pnl"].take();
    pnl["market_scalars_pnl"] = pnl["credit_curves_pnl"].take();
    pnl["credit_curves_pnl"] = spot;
    let error = serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed)
        .expect_err("credit is inactive on this equity call");
    assert!(
        error
            .to_string()
            .contains("undeclared horizon factor credit_curves"),
        "{error}"
    );
    // Even validly ordered pairs require two active families. In particular
    // Credit×Vol is on both menus, but cannot arise from this instrument.
    for label in [
        "Spot×Spot",
        "Spot×Vol",
        "Rates×Credit",
        "Vol×ModelParameters",
        "Credit×Vol",
        "Discount×Credit",
        "Inflation×Spot",
    ] {
        let mut changed = wire.clone();
        let pairs = changed["attribution"]["cross_factor_detail"]["by_pair"]
            .as_object_mut()
            .expect("pair evidence");
        let amount = pairs.remove("Vol×Spot").expect("original pair");
        pairs.insert(label.to_owned(), amount);
        assert!(
            serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed).is_err(),
            "{label}"
        );
    }
    let default_pair = compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )
    .expect("default pair attribution");
    let default_detail = default_pair
        .get_attribution()
        .cross_factor_detail
        .as_ref()
        .unwrap();
    assert!((default_detail.by_pair["Spot×Vol"].amount() + 6.484228663139675).abs() < 1e-8);
    for label in ["Discount×Forward", "Credit×Vol"] {
        let mut changed = serde_json::to_value(default_pair.report()).unwrap();
        let pairs = changed["attribution"]["cross_factor_detail"]["by_pair"]
            .as_object_mut()
            .expect("default pairs");
        let amount = pairs.remove("Spot×Vol").expect("original pair");
        pairs.insert(label.to_owned(), amount);
        assert!(
            serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed).is_err()
        );
    }
    for (field, tamper) in [
        ("/controls/full_cross_attribution", serde_json::json!(false)),
        (
            "/attribution/cross_factor_detail/total/amount",
            serde_json::json!("0"),
        ),
        (
            "/attribution/cross_factor_detail/by_pair/Vol×Spot/amount",
            serde_json::json!("0"),
        ),
        (
            "/attribution/cross_factor_detail/by_pair/Vol×Spot/currency",
            serde_json::json!("EUR"),
        ),
    ] {
        let mut changed = wire.clone();
        *changed.pointer_mut(field).expect("report field") = tamper;
        assert!(
            serde_json::from_value::<finstack_quant_scenarios::HorizonResult>(changed).is_err(),
            "{field}"
        );
    }
}

#[test]
fn constant_tenor_ages_the_option_without_creating_a_volatility_shock() {
    let (instrument, market, start) = dated_call_market();
    let mut scenario = roll_scenario("1Y", false);
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(Default::default()),
    ] {
        let result = compute_horizon_return(
            &instrument,
            &market,
            start,
            &scenario,
            horizon_controls(method, None),
            None,
        )
        .unwrap();
        // At zero rates and no dividends the ATM call on 100 shares is
        // 10,000 erf(sigma sqrt(T/8)). Offline libm erf at (25%,2y) and
        // (20%,1y). Holding the opening quote gives 994.7644966022577
        // instead. 1e-8 USD covers CDF and binary64 mark subtraction.
        assert!((result.get_initial_value().amount() - 1403.162048013338).abs() < 1e-8);
        assert!((result.get_terminal_value().amount() - 796.5567455405795).abs() < 1e-8);
        assert!((result.get_attribution().carry.amount() + 606.6053024727586).abs() < 1e-8);
        assert_eq!(result.get_attribution().vol_pnl, Money::zero(Currency::USD));
    }
    let OperationSpec::TimeRollForward { policy, .. } = &mut scenario.operations[0] else {
        unreachable!();
    };
    policy.volatility = finstack_quant_scenarios::RollVolatility::Preserve;
    let error = compute_horizon_return(
        &instrument,
        &market,
        start,
        &scenario,
        horizon_controls(AttributionMethod::Parallel, None),
        None,
    )
    .expect_err("dated equity pricing must reject a stale calibration clock");
    assert!(error.to_string().contains("expiry_clock"), "{error}");
}

// Existing method-specific native and percentage budgets in the attribution
// owner, expressed as fractions at the horizon boundary.
fn horizon_controls(
    method: AttributionMethod,
    calendar_id: Option<String>,
) -> finstack_quant_scenarios::HorizonControls {
    let (residual_abs, residual_fraction) = match method {
        AttributionMethod::Parallel => (1.0, 0.001),
        AttributionMethod::Waterfall(_) => (0.01, 0.00001),
        AttributionMethod::MetricsBased => (10.0, 0.01),
        AttributionMethod::Taylor(_) => (10.0, 0.05),
    };
    finstack_quant_scenarios::HorizonControls {
        method,
        model: None,
        execution_policy: finstack_quant_attribution::ExecutionPolicy::Parallel,
        full_cross_attribution: false,
        residual_abs,
        residual_fraction,
        calendar_id,
    }
}
