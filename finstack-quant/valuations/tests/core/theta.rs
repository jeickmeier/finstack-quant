//! Period cash collection over built-in money-market instruments.

use finstack_quant_core::currency::Currency;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::metrics::collect_period_cash;
use time::macros::date;

/// Deposit of 100k USD at 4.5% ACT/360 starting on `start`, repaid
/// 2024-04-04, with a one-week theta horizon. Discount factors are
/// 0.96^(days/365) from the curve base date (log-linear, ACT/365F); theta
/// keeps that shape and rolls the base date with the valuation date.
fn deposit_and_market(
    start: finstack_quant_core::dates::Date,
) -> (
    Deposit,
    finstack_quant_core::market_data::context::MarketContext,
) {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;

    let mut deposit = Deposit::builder()
        .id("DEP-FWD".into())
        .notional(Money::from((100_000_i64, Currency::USD)))
        .start_date(start)
        .maturity(date!(2024 - 04 - 04))
        .fixed_rate_opt(Some(rust_decimal::Decimal::new(45, 3)))
        .day_count(DayCount::Act360)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("deposit");
    deposit.metric_pricing_overrides.theta_period = Some(Tenor::parse("1W").expect("1W"));
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2024 - 01 - 02))
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    (deposit, MarketContext::new().insert(curve).expect("market"))
}

fn one_week_theta(
    deposit: &Deposit,
    market: &finstack_quant_core::market_data::context::MarketContext,
) -> f64 {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;
    deposit
        .price_with_metrics(
            market,
            date!(2024 - 01 - 02),
            &[MetricId::Theta],
            Default::default(),
        )
        .expect("theta")
        .measures["theta"]
}

fn df(days: f64) -> f64 {
    0.96_f64.powf(days / 365.0)
}

#[test]
fn forward_start_deposit_theta_counts_the_draw_it_rolls_out_of_pv() {
    // Valued 2024-01-02, drawn 2024-01-04, 91 days to 2024-04-04:
    //   interest = 100,000 * 4.5% * 91/360 = 1,137.50
    //   PV(t0) = 101,137.50 * 0.96^(93/365) - 100,000 * 0.96^(2/365) = 113.3642
    //   PV(t1) = 101,137.50 * 0.96^(86/365)                         = 100,169.3891
    // The draw is in PV(t0) and paid inside the week, so it is period cash:
    //   theta = PV(t1) - PV(t0) - 100,000 = 56.0250
    let (deposit, market) = deposit_and_market(date!(2024 - 01 - 04));
    let expected = 101_137.5 * df(86.0) - (101_137.5 * df(93.0) - 100_000.0 * df(2.0)) - 100_000.0;
    assert!((expected - 56.025).abs() < 1e-3, "hand value {expected}");
    let theta = one_week_theta(&deposit, &market);
    assert!(
        (theta - expected).abs() < 1e-6,
        "theta {theta}, expected {expected}"
    );
}

#[test]
fn spot_start_deposit_theta_has_no_draw_in_period_cash() {
    // Drawn on the valuation date: holder-view PV(t0) already excludes the
    // draw, and the period window excludes t0. Interest over 93 days is
    // 100,000 * 4.5% * 93/360 = 1,162.50, so
    //   theta = 101,162.50 * (0.96^(86/365) - 0.96^(93/365)).
    let (deposit, market) = deposit_and_market(date!(2024 - 01 - 02));
    let expected = 101_162.5 * (df(86.0) - df(93.0));
    let theta = one_week_theta(&deposit, &market);
    assert!(
        (theta - expected).abs() < 1e-6,
        "theta {theta}, expected {expected}"
    );
}

#[test]
fn money_market_maturity_separates_principal_from_interest_income() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::rates::repo::{CollateralSpec, Repo};

    let principal = Money::from((1_000_000_i64, Currency::USD));
    let start = date!(2025 - 01 - 06);
    let maturity = date!(2025 - 04 - 07);
    let market = MarketContext::new();
    for rate in [0.0, 0.05] {
        let deposit = Deposit::builder()
            .id("DEPOSIT-INCOME".into())
            .notional(principal)
            .start_date(start)
            .maturity(maturity)
            .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(rate).expect("rate")))
            .day_count(DayCount::Act360)
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("deposit");
        let repo = Repo::term(
            "REPO-INCOME",
            principal,
            CollateralSpec::new("BOND", 100.0, "BOND-PX"),
            rate,
            start,
            maturity,
            "USD-OIS",
        )
        .expect("repo");
        let expected_interest = principal.amount() * rate * (91.0 / 360.0);
        for instrument in [&deposit as &dyn Instrument, &repo as &dyn Instrument] {
            let cash = collect_period_cash(
                instrument,
                &market,
                date!(2025 - 04 - 06),
                date!(2025 - 04 - 08),
                Currency::USD,
            )
            .expect("maturity cash");
            assert!((cash.income.amount() - expected_interest).abs() < 1e-8);
            assert_eq!(
                cash.total.checked_sub(cash.income).expect("principal"),
                principal
            );
            assert!((cash.total.amount() - principal.amount() - expected_interest).abs() < 1e-8);
            if rate == 0.0 {
                assert_eq!(cash.income.amount(), 0.0);
            }
        }
    }
}

#[test]
fn dated_curve_carry_plus_funding_matches_theta_on_sloped_curve() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let as_of = date!(2024 - 02 - 01);
    let mut deposit = Deposit::example().expect("deposit");
    deposit.metric_pricing_overrides.theta_period = Some(Tenor::parse("1M").expect("horizon"));
    let curve = DiscountCurve::builder(deposit.discount_curve_id.clone())
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.1, 0.997), (0.5, 0.975), (1.0, 0.938)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("sloped discount curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let result = deposit
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CarryTotal, MetricId::FundingCost, MetricId::Theta],
            Default::default(),
        )
        .expect("carry and theta");
    let carry_before_funding = result.measures["carry_total"] + result.measures["funding_cost"];
    let theta = result.measures["theta"];
    assert!(theta.abs() > 1.0, "fixture must have a nonzero roll");
    assert!(
        (carry_before_funding - theta).abs() < 1e-8,
        "carry before funding {carry_before_funding} versus theta {theta}"
    );
}
