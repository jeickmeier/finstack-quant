//! Theta calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

#[test]
fn test_theta_finite() {
    let as_of = date!(2025 - 01 - 01);
    let bond = Bond::fixed(
        "THETA1",
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        date!(2030 - 01 - 01),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = *result.measures.get("theta").unwrap();
    assert!(theta.is_finite());
}

#[test]
fn test_theta_sign_diagnostic() {
    use finstack_quant_core::market_data::context::MarketContext;

    let as_of = date!(2025 - 01 - 15);

    let bond = Bond::fixed(
        "THETA_SIGN",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture"),
        date!(2024 - 01 - 15),
        date!(2028 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.9888),
                (0.5, 0.9775),
                (1.0, 0.955),
                (2.0, 0.91),
                (3.0, 0.87),
                (5.0, 0.80),
                (7.0, 0.73),
                (10.0, 0.65),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let base_pv = Instrument::value(&bond, &market, as_of).unwrap();
    let rolled_date = as_of + time::Duration::days(1);
    let rolled_pv = Instrument::value(&bond, &market, rolled_date).unwrap();
    eprintln!("--- Bond theta diagnostic ---");
    eprintln!("as_of = {as_of}");
    eprintln!("rolled_date = {rolled_date}");
    eprintln!("base_pv = {}", base_pv.amount());
    eprintln!("rolled_pv = {}", rolled_pv.amount());
    eprintln!(
        "pv_change (rolled - base) = {}",
        rolled_pv.amount() - base_pv.amount()
    );

    let disc = market.get_discount("USD-OIS").unwrap();
    let df_1d = disc.df_between_dates(as_of, rolled_date).unwrap();
    let df_base_to_rolled = disc.df_on_date(rolled_date).unwrap();
    let df_base_to_as_of = disc.df_on_date(as_of).unwrap();
    eprintln!("df(as_of -> rolled_date) = {df_1d}");
    eprintln!("df_on_curve(rolled_date) = {df_base_to_rolled}");
    eprintln!("df_on_curve(as_of) = {df_base_to_as_of}");

    use finstack_quant_cashflows::CashflowProvider;
    let dated_flows_base = CashflowProvider::dated_cashflows(&bond, &market, as_of).unwrap();
    let dated_flows_rolled =
        CashflowProvider::dated_cashflows(&bond, &market, rolled_date).unwrap();
    eprintln!("dated_flows at as_of: {} items", dated_flows_base.len());
    for (d, m) in &dated_flows_base {
        eprintln!("  {d}: {}", m.amount());
    }
    eprintln!(
        "dated_flows at rolled_date: {} items",
        dated_flows_rolled.len()
    );
    for (d, m) in &dated_flows_rolled {
        eprintln!("  {d}: {}", m.amount());
    }
    eprintln!("---");

    let result = Instrument::price_with_metrics(
        &bond,
        &market,
        as_of,
        &[
            MetricId::Theta,
            MetricId::ThetaCarry,
            MetricId::ThetaRollDown,
        ],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    )
    .unwrap();
    let theta = *result.measures.get("theta").unwrap();
    let carry = result
        .measures
        .get("theta_carry")
        .copied()
        .unwrap_or(f64::NAN);
    let roll_down = result
        .measures
        .get("theta_roll_down")
        .copied()
        .unwrap_or(f64::NAN);
    eprintln!("theta = {theta}");
    eprintln!("theta_carry = {carry}");
    eprintln!("theta_roll_down = {roll_down}");

    assert!(
        theta > 0.0,
        "Bond theta should be positive (carry > 0 for long bond), got {theta}"
    );
}

#[test]
fn theta_receives_coupon_and_redemption_once_at_maturity() {
    use finstack_quant_core::{
        dates::StubKind,
        market_data::{context::MarketContext, term_structures::DiscountCurve},
        types::Rate,
    };
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::collect_period_cash;
    let maturity = date!(2025 - 07 - 02);
    let as_of = date!(2025 - 07 - 01);
    let bond = Bond::fixed(
        "THETA-REDEMPTION",
        Money::from((1_000_000_i64, Currency::USD)),
        Rate::from_decimal(0.04).unwrap(),
        date!(2025 - 01 - 02),
        maturity,
        StubKind::None,
        "USD-OIS",
    )
    .unwrap();
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let metrics = [MetricId::Theta, MetricId::ThetaCarry];
    let result = bond
        .price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
        .unwrap();
    assert!(
        result.value.amount() > 1_000_000.0,
        "coupon plus redemption"
    );
    assert!((result.measures["theta_carry"] - result.value.amount()).abs() < 1e-7);
    assert!(result.measures["theta"].abs() < 1e-7);
    let direct = collect_period_cash(&bond, &market, as_of, maturity, Currency::USD)
        .unwrap()
        .total
        .amount();
    assert_eq!(direct, result.measures["theta_carry"]);
    assert_eq!(
        collect_period_cash(
            &bond,
            &market,
            maturity,
            maturity + time::Duration::days(1),
            Currency::USD
        )
        .unwrap()
        .total
        .amount(),
        0.0
    );
    let settled = bond
        .price_with_metrics(&market, maturity, &metrics, PricingOptions::default())
        .unwrap();
    assert_eq!(settled.measures["theta"], 0.0);
    assert_eq!(settled.measures["theta_carry"], 0.0);
}

/// £100mm 4% semi-annual gilt issued 2024-07-31, maturing 2025-07-31: a
/// £2mm coupon on Fri 2025-01-31 (ex-dividend from Thu 2025-01-23) and
/// £102mm on 2025-07-31. Discount factors are 0.96^(days/365) from the
/// valuation date (log-linear, ACT/365F); theta rolls the base date with the
/// valuation date, so the rolled curve keeps that shape.
fn ex_coupon_gilt_and_market(
    as_of: finstack_quant_core::dates::Date,
) -> (
    Bond,
    finstack_quant_core::market_data::context::MarketContext,
) {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut gilt = Bond::with_convention(
        "GILT-4-2025",
        Money::from((100_000_000_i64, Currency::GBP)),
        finstack_quant_core::types::Rate::from_percent(4.0).expect("coupon"),
        date!(2024 - 07 - 31),
        date!(2025 - 07 - 31),
        finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
        "GBP-SONIA",
    )
    .expect("gilt");
    gilt.metric_pricing_overrides.theta_period = Some(Tenor::parse("1W").expect("1W"));
    let curve = DiscountCurve::builder("GBP-SONIA")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    (gilt, MarketContext::new().insert(curve).expect("market"))
}

fn gilt_df(days: f64) -> f64 {
    0.96_f64.powf(days / 365.0)
}

fn one_week_gilt_theta(as_of: finstack_quant_core::dates::Date) -> f64 {
    let (gilt, market) = ex_coupon_gilt_and_market(as_of);
    gilt.price_with_metrics(&market, as_of, &[MetricId::Theta], Default::default())
        .expect("theta")
        .measures["theta"]
}

#[test]
fn theta_across_the_ex_date_counts_the_coupon_the_holder_is_entitled_to() {
    // 2025-01-20 -> 2025-01-27 crosses the ex-date (23 Jan) but not the
    // payment (31 Jan). The holder on 20 Jan keeps the coupon: it leaves PV
    // on 23 Jan as a receivable, so it is period cash of this window.
    //   PV(20 Jan) = 2mm * df(11) + 102mm * df(192)   (cum: coupon in PV)
    //   PV(27 Jan) =                102mm * df(185)   (ex: coupon out of PV)
    //   theta = PV(27 Jan) - PV(20 Jan) + 2mm
    //         = 102mm * (df(185) - df(192)) + 2mm * (1 - df(11))  = 80,647.65
    // About one week of carry at ~4%; master gives about -1,919,352 (coupon lost).
    let expected =
        102_000_000.0 * (gilt_df(185.0) - gilt_df(192.0)) + 2_000_000.0 * (1.0 - gilt_df(11.0));
    let theta = one_week_gilt_theta(date!(2025 - 01 - 20));
    assert!(
        (theta - expected).abs() < 1e-4,
        "theta {theta}, expected {expected}"
    );
}

#[test]
fn theta_after_the_ex_date_does_not_count_the_coupon_again() {
    // 2025-01-27 -> 2025-02-03 contains the 31 Jan payment, but the coupon
    // was already ex on 27 Jan: neither PV holds it and it belongs to the
    // previous window, so it is not period cash here.
    //   theta = 102mm * (df(178) - df(185))  = 78,249.90
    // Master adds the +2mm payment.
    let expected = 102_000_000.0 * (gilt_df(178.0) - gilt_df(185.0));
    let theta = one_week_gilt_theta(date!(2025 - 01 - 27));
    assert!(
        (theta - expected).abs() < 1e-4,
        "theta {theta}, expected {expected}"
    );
}
