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
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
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
        .get_measures()["theta"]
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
    let expected = 56.024_965_025_935_67;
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
    let expected = 78.410_056_956_112_03;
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
    // USD 1M principal with 91 days of ACT/360 interest.
    for (rate, expected_interest, expected_total) in [
        (0.0, 0.0, 1_000_000.0),
        (0.05, 12_638.888_888_888_889, 1_012_638.888_888_888_9),
    ] {
        let deposit = Deposit::builder()
            .id("DEPOSIT-INCOME".into())
            .notional(principal)
            .start_date(start)
            .maturity(maturity)
            .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(rate).expect("rate")))
            .day_count(DayCount::Act360)
            .discount_curve_id("USD-OIS".into())
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit");
        let repo = Repo::term(
            finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
                id: "REPO-INCOME".into(),
                cash_amount: principal,
                collateral: CollateralSpec::new("BOND", 100.0, "BOND-PX"),
                repo_rate: rate,
                start_date: start,
                maturity,
                haircut: 0.02,
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::Following,
                calendar_id: "usny".into(),
                discount_curve_id: "USD-OIS".into(),
            },
        )
        .expect("repo");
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
            assert_eq!(cash.total.currency(), Currency::USD);
            assert!((cash.total.amount() - expected_total).abs() < 1e-8);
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
    // The deposit has no repo funding. Offline USD carry and theta
    // over February's 29 days on the log-linear ACT/365F curve, using
    // a USD 102,250 maturity payment on July 1.
    assert_eq!(result.get_measures()["funding_cost"], 0.0);
    for key in ["carry_total", "theta"] {
        assert!(
            (result.get_measures()[key] - 239.417_455_396_169).abs() < 1e-8,
            "{key}"
        );
    }
}
