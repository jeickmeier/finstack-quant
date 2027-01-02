//! Time-roll carry against hand values.
//!
//! Carry of one instrument over a roll from `t0` to `t1` is
//! `PV(t1) - PV(t0) + period cash`, with native FX legs. The discount curve helper
//! uses DF = 0.96^(days/365) through year one and log-linear interpolation
//! thereafter. Conditioning divides each payment's DF by the horizon DF.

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
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: true,
                hazard_rolls: vec![],
            },
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut instruments = vec![instrument];
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    ScenarioEngine::default()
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
    // The ordinary clean close instead delivers both native principals.
    // The USD leg pays 1,120,000 and loses the opening mark 19,984.3483762074.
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
    let settled = roll_1w(&mut market.clone(), as_of, Box::new(forward.clone()));
    assert!(settled.failed_instruments.is_empty());
    let row = &settled.coverage.rows[0];
    assert_eq!(row.cash.len(), 2);
    assert_eq!(
        row.cash[&Currency::EUR],
        Money::from((1_000_000_i64, Currency::EUR))
    );
    assert_eq!(
        row.cash[&Currency::USD],
        Money::from((-1_120_000_i64, Currency::USD))
    );
    assert_eq!(row.closing, Some(Money::zero(Currency::USD)));
    assert_eq!(
        settled.total_carry[&Currency::EUR],
        Money::from((1_000_000_i64, Currency::EUR))
    );
    assert!((settled.total_carry[&Currency::USD].amount() + 1_139_984.348_376_207_4).abs() < 1e-6);

    forward.payment_status =
        Some(finstack_quant_valuations::instruments::PaymentDisposition::Pending);
    let report = roll_1w(&mut market, as_of, Box::new(forward));
    let expected = 15.651623792585223;
    assert_carry(&report, "EURUSD-FWD-6M", Currency::USD, expected);
    assert!(report.coverage.rows[0].cash.is_empty());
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
    let expected = 56.02496502593567;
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
        finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
            id: "REPO-1W".into(),
            cash_amount: Money::from((1_000_000_i64, Currency::USD)),
            collateral: CollateralSpec::new("BOND", 100.0, "BOND-PX"),
            repo_rate: 0.05,
            start_date: as_of,
            maturity: date!(2025 - 04 - 07),
            haircut: 0.02,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
            calendar_id: "usny".into(),
            discount_curve_id: "USD-OIS".into(),
        },
    )
    .expect("repo");
    let mut market = usd_market(as_of).insert_price(
        "BOND-PX",
        MarketScalar::price(Money::from((11_000_i64, Currency::USD))),
    );
    let report = roll_1w(&mut market, as_of, Box::new(repo));
    let expected = 785.0620095776533;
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
    let expected = 0.07914814019190906;
    assert_carry(&report, "WI-BOND", Currency::USD, expected);
}

/// Call on 100 shares, struck at 100, on spot 100 with no dividends and a
/// zero-rate USD curve. Vol is quoted by time to expiry and does not depend
/// on strike: 20% at the first knot and 30% at the option's expiry.
fn option_and_market(
    as_of: Date,
    expiry: Date,
    spot: f64,
    expiries: [f64; 2],
) -> (
    finstack_quant_valuations::instruments::equity::equity_option::EquityOption,
    MarketContext,
) {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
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
        .expiries(&expiries)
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

// Fixed Black-Scholes controls computed offline with the standard normal CDF,
// 100 shares, strike 100, zero rates and dividends, ACT/365F.
#[test]
fn equity_option_carry_holds_the_opening_vol() {
    // Expiry 182 days out, at the 30% knot. A week later 175 days remain,
    // and the roll reprices with the opening 30% held, as theta does:
    //   carry = C(175d, 30%) - C(182d, 30%)
    // Master values t1 on the unrolled surface, whose clock is anchored on
    // t0, so the option fails at t1 and lands in `failed_instruments`.
    let as_of = date!(2025 - 01 - 01);
    let (mut option, mut market) = option_and_market(
        as_of,
        date!(2025 - 07 - 02),
        100.0,
        [0.25, 0.4986301369863014],
    );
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
        .get_measures()["theta"];
    let report = roll_1w(&mut market, as_of, Box::new(option));
    let expected = -16.32170362855163;
    assert_carry(&report, "SPX-CALL-4500", Currency::USD, expected);
    assert!((theta - expected).abs() < 1e-6, "theta {theta}");
}

#[test]
fn option_expiring_inside_the_roll_is_valued_at_expiry() {
    // Per VALUATIONS-EQUITY-06 §6, rolling an EquityOption across expiry must
    // not synthesize a held-spot exercise decision; the future recorded exercise
    // is stripped from held-market carry and horizon valuation fails closed.
    let as_of = date!(2025 - 01 - 01);
    let (mut option, mut market) = option_and_market(
        as_of,
        date!(2025 - 01 - 04),
        110.0,
        [0.00410958904109589, 0.00821917808219178],
    );
    option.exercise = Some(
        finstack_quant_valuations::instruments::equity::equity_option::EquityOptionExercise::new(
            date!(2025 - 01 - 04),
            120.0,
            date!(2025 - 01 - 04),
            true,
        )
        .with_discharged(true),
    );
    let report = roll_1w(&mut market, as_of, Box::new(option));
    assert_eq!(report.failed_instruments.len(), 1);
    assert_eq!(report.failed_instruments[0].0, "SPX-CALL-4500");
    assert!(
        report.failed_instruments[0]
            .1
            .contains("requires an exercise/expiry observation"),
        "unexpected error: {:?}",
        report.failed_instruments[0]
    );
}

#[test]
fn carry_publication_requires_explicit_inventory_and_preserves_occurrences() {
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_scenarios::{CarryStage, CarryStatus, apply_scenario};
    use finstack_quant_valuations::pricer::parse_boxed_instruments_from_json;
    let case: serde_json::Value = serde_json::from_str(include_str!("../data/roll_inventory.json"))
        .expect("shared carry inputs");
    let scenario: ScenarioSpec = serde_json::from_value(case["scenario"].clone()).expect("roll");
    let state: MarketContextState = serde_json::from_value(case["market"].clone()).expect("market");
    let market = MarketContext::try_from(state).expect("qualified market");
    let opening =
        finstack_quant_core::dates::parse_iso_date(case["as_of"].as_str().expect("ISO date"))
            .expect("opening date");
    let error = apply_scenario(&scenario, market.clone(), opening, None, None, None, None)
        .err()
        .expect("missing inventory");
    assert!(error.to_string().contains("requires inventory"), "{error}");
    let empty = apply_scenario(
        &scenario,
        market.clone(),
        opening,
        None,
        Some(vec![]),
        None,
        None,
    )
    .expect("explicit empty inventory")
    .report
    .time_roll
    .expect("roll");
    assert_eq!(empty.coverage.status, CarryStatus::Complete);
    assert_eq!(empty.coverage.requested, 0);
    assert!(empty.coverage.rows.is_empty());
    let inventory = parse_boxed_instruments_from_json(
        &serde_json::json!([case["deposit"], case["unpriced"], case["deposit"]]).to_string(),
    )
    .expect("embedded deposits");
    let result = apply_scenario(
        &scenario,
        market,
        opening,
        None,
        Some(inventory),
        None,
        None,
    )
    .expect("optional failure retains the two successful rows");
    assert!(matches!(
        result.report.warnings.as_slice(),
        [finstack_quant_scenarios::Warning::TimeRollInstrumentFailed { instrument_id, .. }]
            if instrument_id == "DEP-B"
    ));
    let mut wire = serde_json::to_value(&result.report).expect("roll report");
    wire["warnings"][0]["instrument_id"] = serde_json::json!("DEP-A");
    let error = serde_json::from_value::<finstack_quant_scenarios::ApplicationReport>(wire)
        .expect_err("a failure cannot be moved to a successful inventory slot");
    assert!(error.to_string().contains("action evidence"), "{error}");
    let roll = result.report.time_roll.expect("roll");
    assert_eq!(roll.coverage.status, CarryStatus::Incomplete);
    assert_eq!(roll.coverage.requested, 3);
    assert_eq!(roll.coverage.successful, 2);
    assert_eq!(roll.coverage.failed, 1);
    let [first, failed, last] = roll.coverage.rows.as_slice() else {
        panic!("expected three slots")
    };
    assert_eq!((first.slot, failed.slot, last.slot), (0, 1, 2));
    assert_eq!(failed.failure, Some(CarryStage::OpeningPrice));
    assert_eq!(failed.instrument_id, "DEP-B");
    assert!(failed.carry.is_empty());
    // Deposit control above. 1e-8 USD covers discounting and cancellation on two six-figure lots.
    for row in [first, last] {
        assert_eq!(row.instrument_id, "DEP-A");
        assert_eq!(
            row.cash[&Currency::USD],
            Money::from((-100000_i64, Currency::USD))
        );
        assert!((row.opening.unwrap().amount() - 113.36415558389296).abs() < 1e-8);
        assert!((row.closing.unwrap().amount() - 100169.38912060982).abs() < 1e-8);
        assert!((row.carry[&Currency::USD].amount() - 56.02496502591942).abs() < 1e-8);
    }
    assert_eq!(roll.total_carry.len(), 1);
    assert!((roll.total_carry[&Currency::USD].amount() - 112.04993005183884).abs() < 1e-8);
}
