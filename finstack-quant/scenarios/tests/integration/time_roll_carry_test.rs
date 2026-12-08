//! Time-roll carry against hand values.
//!
//! Carry of one instrument over a roll from `t0` to `t1` is
//! `PV(t1) - PV(t0) + period cash`, in the instrument's PV currency. PV(t1)
//! is valued the way theta values it (held observation state, capped at the
//! last payment), and period cash follows the valuations rule
//! (`collect_period_cash`). Every curve below has DF = 0.96^(days/365) from
//! its base date (log-linear, ACT/365F); the roll conditions the base date
//! onto `t1`, which keeps that shape.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, RollForwardReport, ScenarioEngine, ScenarioSpec, TimeRollMode,
};
use finstack_quant_valuations::instruments::Instrument;
use time::macros::date;

fn df(days: f64) -> f64 {
    0.96_f64.powf(days / 365.0)
}

fn curve(id: &str, base: Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve")
}

fn usd_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(curve("USD-OIS", as_of))
        .expect("market")
}

/// Apply a one-week calendar-day roll and return its report.
fn roll_1w(
    market: &mut MarketContext,
    as_of: Date,
    instrument: Box<dyn Instrument>,
) -> RollForwardReport {
    let scenario = ScenarioSpec {
        id: "roll_1w".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1W".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let mut instruments = vec![instrument];
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of,
    };
    ScenarioEngine::new()
        .apply(&scenario, &mut ctx)
        .expect("roll")
        .time_roll
        .expect("time roll report")
}

/// The single carry amount reported for `id`.
fn carry_of(report: &RollForwardReport, id: &str) -> Money {
    assert!(
        report.failed_instruments.is_empty(),
        "failed: {:?}",
        report.failed_instruments
    );
    report
        .instrument_carry
        .iter()
        .find(|(row, _)| row == id)
        .expect("carry row")
        .1
}

fn assert_carry(report: &RollForwardReport, id: &str, currency: Currency, expected: f64) {
    let carry = carry_of(report, id);
    assert_eq!(carry.currency(), currency);
    assert!(
        (carry.amount() - expected).abs() < 1e-6,
        "{id}: carry {}, expected {expected}",
        carry.amount()
    );
    let total = report.total_carry[&currency].amount();
    assert!((total - expected).abs() < 1e-6, "total carry {total}");
}

#[test]
fn fx_forward_settling_on_the_roll_date_carries_only_its_pv_move() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_valuations::instruments::fx::fx_forward::FxForward;
    // Long EUR 1mm against USD 1.12mm, settling Wed 2025-06-18; spot 1.14 and
    // identical USD/EUR curves, so the forward is 1.14. Valued 2025-06-11.
    //   PV(t0) = 1mm * (1.14 - 1.12) * df(7) = 19,984.35 USD
    //   PV(t1) = 20,000.00 USD: settlement on the valuation date is in PV.
    // The settlement is in PV(t1), so it is not period cash:
    //   carry = 20,000 * (1 - df(7)) = 15.65 USD
    // Master reports USD -1,119,984.35 and EUR +1,000,000 (about 20,015.65 USD).
    let as_of = date!(2025 - 06 - 11);
    let provider = std::sync::Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.14)])
        .expect("quote");
    let mut market = usd_market(as_of)
        .insert(curve("EUR-OIS", as_of))
        .expect("market")
        .insert_fx(FxMatrix::new(provider, None));
    let mut forward = FxForward::example().expect("forward");
    forward.maturity = date!(2025 - 06 - 18);
    let report = roll_1w(&mut market, as_of, Box::new(forward));
    let expected = 20_000.0 * (1.0 - df(7.0));
    assert!((expected - 15.65).abs() < 5e-3, "hand value {expected}");
    assert_carry(&report, "EURUSD-FWD-6M", Currency::USD, expected);
}

#[test]
fn forward_start_deposit_carry_counts_the_draw_it_rolls_out_of_pv() {
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    // 100k USD at 4.5% ACT/360, drawn 2024-01-04, repaid 2024-04-04 with
    // 1,137.50 of interest; valued 2024-01-02, rolled to 2024-01-09.
    //   PV(t0) = 101,137.50 * df(93) - 100,000 * df(2) = 113.3642
    //   PV(t1) = 101,137.50 * df(86)                   = 100,169.3891
    //   carry  = PV(t1) - PV(t0) - 100,000             = 56.0250
    let as_of = date!(2024 - 01 - 02);
    let mut deposit = Deposit::example().expect("deposit");
    deposit.start_date = date!(2024 - 01 - 04);
    deposit.maturity = date!(2024 - 04 - 04);
    let mut market = usd_market(as_of);
    let report = roll_1w(&mut market, as_of, Box::new(deposit.clone()));
    let expected = 101_137.5 * df(86.0) - 100_000.0 - (101_137.5 * df(93.0) - 100_000.0 * df(2.0));
    assert!((expected - 56.025).abs() < 1e-3, "hand value {expected}");
    assert_carry(&report, deposit.id.as_str(), Currency::USD, expected);
}

#[test]
fn repo_starting_on_the_valuation_date_carries_its_interest_not_its_notional() {
    use finstack_quant_valuations::instruments::rates::repo::{CollateralSpec, Repo};
    // 1mm USD lent at 5% ACT/360 from Mon 2025-01-06 to Mon 2025-04-07
    // (91 days): repayment 1mm * (1 + 0.05 * 91/360) = 1,012,638.89.
    // The funding leg is due on t0 and still in PV(t0), so it is period cash:
    //   PV(t0) = -1mm + 1,012,638.89 * df(91)
    //   PV(t1) =        1,012,638.89 * df(84)
    //   carry  = PV(t1) - PV(t0) - 1mm = 1,012,638.89 * (df(84) - df(91))
    // Master leaves the funding leg out and books about +1mm.
    let as_of = date!(2025 - 01 - 06);
    let repo = Repo::term(
        "REPO-1W",
        Money::from((1_000_000_i64, Currency::USD)),
        CollateralSpec::new("BOND", 100.0, "BOND-PX"),
        0.05,
        as_of,
        date!(2025 - 04 - 07),
        "USD-OIS",
    )
    .expect("repo");
    let mut market = usd_market(as_of).insert_price(
        "BOND-PX",
        MarketScalar::price(Money::from((11_000_i64, Currency::USD))),
    );
    let report = roll_1w(&mut market, as_of, Box::new(repo));
    let repayment = 1_000_000.0 * (1.0 + 0.05 * 91.0 / 360.0);
    let expected = repayment * (df(84.0) - df(91.0));
    assert_carry(&report, "REPO-1W", Currency::USD, expected);
}

#[test]
fn when_issued_bond_carry_has_no_purchase_draw() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
    // 100 USD 5% annual 30/360 bond issued Mon 2025-01-06, maturing
    // 2027-01-06; valued 2025-01-02 and rolled to 2025-01-09. PV values the
    // coupon (5 on 2026-01-06) and redemption (105 on 2027-01-06), never the
    // purchase draw, so neither PV holds the -100 issue flow and nothing is
    // period cash. Past one year the curve is log-linear from 0.96 to 0.8 at
    // 5y: DF(t) = 0.96 * (0.8 / 0.96)^((t - 1) / 4). The roll conditions the
    // curve, DF_t1(T - 7d) = DF(T) / DF(7d), so
    //   PV(t0) = 5 * DF(369/365) + 105 * DF(734/365)        = 101.0581
    //   carry  = PV(t0) * (1 / df(7) - 1)                   = 0.0791
    // Master books the -100 draw as carry (-99.9209).
    let as_of = date!(2025 - 01 - 02);
    let bond = Bond::builder()
        .id("WI-BOND".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 06))
        .maturity(date!(2027 - 01 - 06))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Thirty360).expect("coupon"),
        )
        .discount_curve_id("USD-OIS".into())
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .build()
        .expect("bond");
    let mut market = usd_market(as_of);
    let report = roll_1w(&mut market, as_of, Box::new(bond));
    let long_df = |years: f64| 0.96 * (0.8_f64 / 0.96).powf((years - 1.0) / 4.0);
    let pv0 = 5.0 * long_df(369.0 / 365.0) + 105.0 * long_df(734.0 / 365.0);
    let expected = pv0 * (1.0 / df(7.0) - 1.0);
    assert_carry(&report, "WI-BOND", Currency::USD, expected);
}

/// Call on 100 shares, struck at 100, on spot 100 with no dividends and a
/// zero-rate USD curve. Vol is quoted by time to expiry and does not depend
/// on strike: 20% at the first knot and 30% at the option's expiry.
fn option_and_market(
    as_of: Date,
    expiry: Date,
    spot: f64,
) -> (
    finstack_quant_valuations::instruments::equity::equity_option::EquityOption,
    MarketContext,
) {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    let expiry_years = (expiry - as_of).whole_days() as f64 / 365.0;
    let mut option = EquityOption::example().expect("option");
    option.strike = 100.0;
    option.expiry = expiry;
    option.div_yield_id = None;
    let clock = finstack_quant_core::dates::VolatilityClock::new(
        as_of,
        DayCount::Act365F,
        finstack_quant_core::dates::DayCountContextState::default(),
    )
    .expect("clock");
    let surface = VolSurface::builder("EQUITY-VOL")
        .expiry_clock(clock)
        .expiries(&[0.25_f64.min(expiry_years / 2.0), expiry_years])
        .secondary_values(&[50.0, 150.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20])
        .row(&[0.30, 0.30])
        .build()
        .expect("surface");
    let zero_rate = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(zero_rate)
        .expect("market")
        .insert_surface(surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("spot")),
        );
    (option, market)
}

/// Black-Scholes call on 100 shares, struck at 100, zero rates and dividends.
fn call_100(spot: f64, years: f64, vol: f64) -> f64 {
    use finstack_quant_core::math::special_functions::norm_cdf_unchecked as n;
    let d1 = ((spot / 100.0).ln() + 0.5 * vol * vol * years) / (vol * years.sqrt());
    let d2 = d1 - vol * years.sqrt();
    100.0 * (spot * n(d1) - 100.0 * n(d2))
}

#[test]
fn equity_option_carry_holds_the_opening_vol() {
    // Expiry 182 days out, at the 30% knot. A week later 175 days remain,
    // and the roll reprices with the opening 30% held, as theta does:
    //   carry = C(175d, 30%) - C(182d, 30%)
    // Master values t1 on the unrolled surface, whose clock is anchored on
    // t0, so the option fails at t1 and lands in `failed_instruments`.
    let as_of = date!(2025 - 01 - 01);
    let (mut option, mut market) = option_and_market(as_of, date!(2025 - 07 - 02), 100.0);
    option.metric_pricing_overrides.theta_period =
        Some(finstack_quant_core::dates::Tenor::parse("1W").expect("1W"));
    let theta = option
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations::metrics::MetricId::Theta],
            Default::default(),
        )
        .expect("theta")
        .measures["theta"];
    let report = roll_1w(&mut market, as_of, Box::new(option));
    let expected = call_100(100.0, 175.0 / 365.0, 0.30) - call_100(100.0, 182.0 / 365.0, 0.30);
    assert_carry(&report, "SPX-CALL-4500", Currency::USD, expected);
    assert!((theta - expected).abs() < 1e-6, "theta {theta}");
}

#[test]
fn option_expiring_inside_the_roll_is_valued_at_expiry() {
    // In-the-money call (spot 110) expiring 3 days into the week. It is
    // valued at expiry on the held spot, worth its payoff 100 * 10 = 1,000,
    // and the roll ends its life there:
    //   carry = 1,000 - C(3d, 30%)
    let as_of = date!(2025 - 01 - 01);
    let (option, mut market) = option_and_market(as_of, date!(2025 - 01 - 04), 110.0);
    let report = roll_1w(&mut market, as_of, Box::new(option));
    let expected = 1_000.0 - call_100(110.0, 3.0 / 365.0, 0.30);
    assert_carry(&report, "SPX-CALL-4500", Currency::USD, expected);
}
