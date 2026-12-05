//! Quote-to-rate-instrument construction tests.
#![allow(clippy::unwrap_used, clippy::panic)]

use crate::build::BuildCtx;
use crate::build::rates::build_rate_instrument;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal::Decimal;

use crate::quotes::Pillar;
use crate::quotes::RateQuote;

fn usd_build_ctx(as_of: Date) -> BuildCtx {
    let mut curve_ids = finstack_quant_core::FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("forward".to_string(), "USD-SOFR-3M".to_string());
    BuildCtx::new(as_of, 1_000_000.0, curve_ids)
}

fn eur_build_ctx(as_of: Date) -> BuildCtx {
    let mut curve_ids = finstack_quant_core::FxHashMap::default();
    curve_ids.insert("discount".to_string(), "EUR-OIS".to_string());
    curve_ids.insert("forward".to_string(), "EUR-EURIBOR-3M".to_string());
    BuildCtx::new(as_of, 1_000_000.0, curve_ids)
}

#[test]
fn test_build_deposit() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = usd_build_ctx(as_of);

    let quote = RateQuote::Deposit {
        id: "USD-DEP-3M".into(),
        index: "USD-LIBOR-3M".into(),
        pillar: Pillar::Tenor(Tenor::parse("3M").unwrap()),
        rate: 0.035,
    };

    let instrument = build_rate_instrument(&quote, &ctx).expect("build deposit");
    assert_eq!(instrument.id(), "USD-DEP-3M");

    if let Some(dep) = instrument.as_any().downcast_ref::<Deposit>() {
        assert_eq!(dep.notional.currency(), Currency::USD);
        assert_eq!(
            dep.fixed_rate,
            Some(Decimal::try_from(0.035).expect("valid decimal"))
        );
    } else {
        panic!("Expected Deposit");
    }
}

#[test]
fn test_build_fra() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = usd_build_ctx(as_of);

    let quote = RateQuote::Fra {
        id: "USD-FRA-3x6".into(),
        index: "USD-LIBOR-3M".into(), // Use 3M conventions for FRA
        start: Pillar::Tenor(Tenor::parse("3M").unwrap()),
        end: Pillar::Tenor(Tenor::parse("6M").unwrap()),
        rate: 0.032,
    };

    let instrument = build_rate_instrument(&quote, &ctx).expect("build fra");
    assert_eq!(instrument.id(), "USD-FRA-3x6");

    if let Some(fra) = instrument.as_any().downcast_ref::<ForwardRateAgreement>() {
        assert_eq!(fra.notional.currency(), Currency::USD);
        assert_eq!(
            fra.fixed_rate,
            Decimal::try_from(0.032).expect("valid decimal")
        );
    } else {
        panic!("Expected ForwardRateAgreement");
    }
}

#[test]
fn fra_accrual_must_match_its_fixing_tenor_after_business_day_rolls() {
    use time::macros::date;

    let ctx = usd_build_ctx(date!(2026 - 05 - 08));
    let quote = |start, end| RateQuote::Fra {
        id: "TERM-SOFR-FRA".into(),
        index: "USD-SOFR-3M".into(),
        start,
        end,
        rate: 0.07,
    };
    let start = Pillar::Date(date!(2027 - 05 - 12));
    let six_month_end = Pillar::Date(date!(2027 - 11 - 12));
    let err = build_rate_instrument(&quote(start, six_month_end), &ctx)
        .err()
        .expect("a six-month accrual cannot use one three-month fixing");
    assert!(err.to_string().contains("does not match"));
    assert!(
        build_rate_instrument(
            &quote(
                Pillar::Tenor(Tenor::annual()),
                Pillar::Tenor(Tenor::parse("18M").unwrap())
            ),
            &ctx,
        )
        .is_err()
    );

    // The last calendar days are Sunday Feb 28 and Monday May 31 (Memorial Day).
    // Modified Following gives the last local business day for each date.
    let rolled_start = Pillar::Date(date!(2027 - 02 - 26));
    let rolled_end = Pillar::Date(date!(2027 - 05 - 28));
    assert!(build_rate_instrument(&quote(rolled_start, rolled_end), &ctx).is_ok());
}

#[test]
fn test_build_swap() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = usd_build_ctx(as_of);

    // USD-SOFR-3M is a term index and therefore uses simple compounding.
    let quote = RateQuote::Swap {
        id: "USD-SWAP-5Y".into(),
        index: "USD-SOFR-3M".into(),
        pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        rate: 0.030,
        spread_decimal: None,
    };

    let instrument = build_rate_instrument(&quote, &ctx).expect("build swap");
    assert_eq!(instrument.id(), "USD-SWAP-5Y");

    if let Some(swap) = instrument.as_any().downcast_ref::<InterestRateSwap>() {
        assert_eq!(swap.notional.currency(), Currency::USD);
        assert_eq!(
            swap.fixed_leg.rate,
            Decimal::try_from(0.030).expect("valid")
        );
    } else {
        panic!("Expected InterestRateSwap");
    }
}

#[test]
fn test_build_futures() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = usd_build_ctx(as_of);

    let quote = RateQuote::Futures {
        id: "USD-FUT-SEP25".into(),
        contract: "SR3".into(),
        expiry: Date::from_calendar_date(2025, time::Month::September, 16).unwrap(),
        price: 96.50,
        convexity_adjustment: 0.0,
    };

    let instrument = build_rate_instrument(&quote, &ctx).expect("build futures");
    assert_eq!(instrument.id(), "USD-FUT-SEP25");

    if let Some(future) = instrument
        .as_any()
        .downcast_ref::<finstack_quant_valuations_rates::ir_future::InterestRateFuture>(
    ) {
        assert_eq!(future.index_id.as_ref().unwrap().as_str(), "USD-SOFR");
        assert_eq!(
            future.period_start,
            Some(Date::from_calendar_date(2025, time::Month::June, 18).unwrap())
        );
        assert_eq!(
            future.period_end,
            Some(Date::from_calendar_date(2025, time::Month::September, 17).unwrap())
        );
    } else {
        panic!("Expected InterestRateFuture");
    }
}

#[test]
fn test_build_euribor_futures() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 10).unwrap();
    let ctx = eur_build_ctx(as_of);

    let quote = RateQuote::Futures {
        id: "EUR-FUT-SEP25".into(),
        contract: "ICE:ER".into(),
        expiry: Date::from_calendar_date(2025, time::Month::September, 15).unwrap(),
        price: 97.15,
        convexity_adjustment: 0.0,
    };

    let instrument = build_rate_instrument(&quote, &ctx).expect("build euribor futures");
    assert_eq!(instrument.id(), "EUR-FUT-SEP25");

    let future = instrument
        .as_any()
        .downcast_ref::<finstack_quant_valuations_rates::ir_future::InterestRateFuture>()
        .expect("Expected InterestRateFuture");
    assert_eq!(future.terms.currency, Currency::EUR);
    assert_eq!(
        future.day_count,
        finstack_quant_core::dates::DayCount::Act360
    );
}

#[test]
fn month_end_spot_keeps_weekly_and_explicit_swap_maturities() {
    use time::macros::date;
    let ctx = usd_build_ctx(date!(2025 - 01 - 29));
    for pillar in [
        Pillar::Tenor(Tenor::parse("1W").unwrap()),
        Pillar::Date(date!(2025 - 02 - 07)),
    ] {
        let quote = RateQuote::Swap {
            id: "USD-SHORT-OIS".into(),
            index: "USD-SOFR".into(),
            pillar,
            rate: 0.04,
            spread_decimal: None,
        };
        let (instrument, pillar_date) =
            crate::build::rates::build_rate_instrument_with_dates(&quote, &ctx).unwrap();
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .unwrap();
        assert_eq!(swap.float_leg.start, date!(2025 - 01 - 31));
        assert_eq!(swap.float_leg.end, date!(2025 - 02 - 07));
        assert_eq!(pillar_date, date!(2025 - 02 - 11));
    }
}

#[test]
fn weekend_maturity_keeps_the_contractual_coupon_roll() {
    use time::macros::date;

    let ctx = usd_build_ctx(date!(2026 - 04 - 30));
    for pillar in [
        Pillar::Tenor(Tenor::parse("5Y").unwrap()),
        Pillar::Date(date!(2031 - 05 - 04)),
    ] {
        let quote = RateQuote::Swap {
            id: "USD-SOFR-5Y".into(),
            index: "USD-SOFR".into(),
            pillar,
            rate: 0.035,
            spread_decimal: None,
        };
        let (instrument, pillar_date) =
            crate::build::rates::build_rate_instrument_with_dates(&quote, &ctx).unwrap();
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .unwrap();
        let periods = finstack_quant_cashflows::builder::build_periods(
            swap.fixed_leg
                .schedule_params(swap.adjust_fixed_accrual_dates),
        )
        .unwrap();
        assert_eq!(periods.len(), 5);
        assert_eq!(periods[0].unadjusted_start, date!(2026 - 05 - 04));
        assert!(
            periods
                .iter()
                .all(|period| period.unadjusted_end.day() == 4)
        );
        assert_eq!(periods[3].accrual_end, date!(2030 - 05 - 06));
        assert_eq!(periods[4].accrual_end, date!(2031 - 05 - 05));
        assert!(swap.adjust_float_accrual_dates);
        assert_eq!(pillar_date, date!(2031 - 05 - 07));
    }
}

#[test]
fn partially_realized_sr3_reads_overnight_sofr_fixings() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_rates::ir_future::InterestRateFuture;
    use time::macros::date;
    let as_of = date!(2025 - 04 - 21);
    let build = BuildCtx::new(
        as_of,
        1_000_000.0,
        [
            ("discount".into(), "USD-OIS".into()),
            ("forward".into(), "USD-SOFR".into()),
        ]
        .into_iter()
        .collect(),
    );
    let quote = RateQuote::Futures {
        id: "SR3-M25".into(),
        contract: "SR3".into(),
        expiry: date!(2025 - 06 - 17),
        price: 96.5,
        convexity_adjustment: 0.0,
    };
    let instrument = build_rate_instrument(&quote, &build).unwrap();
    let future = instrument
        .as_any()
        .downcast_ref::<InterestRateFuture>()
        .unwrap();
    let start = date!(2025 - 03 - 19);
    let good_friday = date!(2025 - 04 - 18);
    // Every daily SOFR value date before Easter Monday. There was no
    // Good Friday fixing; Thursday's observation accrues through the weekend.
    let fixing = |id: &str, value| {
        let observations = (0..(as_of - start).whole_days())
            .map(|day| start + time::Duration::days(day))
            .filter(|day| day.weekday().number_days_from_monday() < 5 && *day != good_friday)
            .map(|day| (day, value))
            .collect();
        ScalarTimeSeries::new(
            format!("FIXING:{id}"),
            observations,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
    };
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.035, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR", as_of, 0.035, DayCount::Act365F).unwrap())
        .unwrap()
        .insert_series(fixing("USD-SOFR-3M", 0.50));
    let missing = future.model_settlement_rate(&market, as_of).unwrap_err();
    assert!(missing.to_string().contains("USD-SOFR"), "{missing}");
    let low = future
        .model_settlement_rate(
            &market.clone().insert_series(fixing("USD-SOFR", 0.02)),
            as_of,
        )
        .unwrap();
    let high = future
        .model_settlement_rate(&market.insert_series(fixing("USD-SOFR", 0.08)), as_of)
        .unwrap();
    assert!(high > low + 0.0005);
}
