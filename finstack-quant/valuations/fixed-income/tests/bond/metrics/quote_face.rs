//! A bond price per 100 is on the principal outstanding at settlement
//! (record VALUATIONS-BONDS-02 item 3), so amortization shrinks its money value
//! and capitalized interest grows it.
//!
//! Expected values come from a separate Python ledger: contractual coupons and
//! instalments on weekend-adjusted payment dates, 30/360 Street yields, and a
//! flat 5% continuous ACT/365F discount curve.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::BondQuoteInput;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    WorkoutExitKind, bond_workout_ladder, compute_quotes,
};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, CashflowSpec, FloatingBondParams,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::Date;
use time::macros::date;

/// Coupon and instalment date: 760,000 is outstanding and nothing is accrued.
const COUPON_DATE: Date = date!(2025 - 07 - 15);
/// Mid-period trade date; settles on 2025-03-14 with 840,000 outstanding.
const MID_PERIOD: Date = date!(2025 - 03 - 12);

fn market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act365F))
        .expect("discount curve")
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", as_of, 0.05, DayCount::Act365F)
                .expect("forward curve"),
        )
        .expect("forward curve")
}

/// 1,000,000 at 4%, repaid by 80,000 each half-year from July 2024 down to
/// 200,000 in January 2029. Settles two business days after the trade.
fn amortizing() -> Bond {
    let mut bond = Bond::example_amortizing().expect("amortizing example");
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    bond
}

fn same_day(mut bond: Bond) -> Bond {
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond
}

fn quoted(mut bond: Bond, clean_price_pct: f64) -> Bond {
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(clean_price_pct);
    bond
}

fn measures<const N: usize>(bond: &Bond, as_of: Date, ids: [MetricId; N]) -> [f64; N] {
    let result = bond
        .price_with_metrics(&market(as_of), as_of, &ids, PricingOptions::default())
        .expect("bond metrics");
    ids.map(|id| result.get_measures()[&id])
}

#[track_caller]
fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn par_on_an_amortizing_bond_is_its_outstanding_principal() {
    let bond = quoted(same_day(amortizing()), 100.0);
    let value = bond
        .value(&market(COUPON_DATE), COUPON_DATE)
        .expect("value")
        .amount();
    assert_close(value, 760_000.0, 1e-6);

    let [clean, dirty, clean_pct, dirty_pct, ytm] = measures(
        &bond,
        COUPON_DATE,
        [
            MetricId::CleanPrice,
            MetricId::DirtyPrice,
            MetricId::CleanPricePct,
            MetricId::DirtyPricePct,
            MetricId::Ytm,
        ],
    );
    assert_close(clean, 760_000.0, 1e-6);
    assert_close(dirty, 760_000.0, 1e-6);
    assert_close(clean_pct, 100.0, 1e-9);
    assert_close(dirty_pct, 100.0, 1e-9);
    // Two basis points under the 4% coupon: some payments roll past a weekend.
    assert_close(ytm, 0.039_979_619_024_929_97, 1e-10);
}

#[test]
fn a_model_price_is_shown_per_100_of_outstanding_principal() {
    let bond = same_day(amortizing());
    let [clean, clean_pct] = measures(
        &bond,
        COUPON_DATE,
        [MetricId::CleanPrice, MetricId::CleanPricePct],
    );
    assert_close(clean, 742_015.560_643_786_1, 1e-6);
    assert_close(clean_pct, 97.633_626_400_498_17, 1e-9);

    // Quoting the model's own price leaves no spread over its curve.
    let [z_spread] = measures(
        &quoted(bond, 97.633_626_400_498_17),
        COUPON_DATE,
        [MetricId::ZSpread],
    );
    assert_close(z_spread, 0.0, 1e-9);
}

#[test]
fn a_price_per_100_is_refused_without_a_tracked_principal() {
    let market = market(COUPON_DATE);
    let tracked = same_day(amortizing())
        .cashflow_schedule(&market, COUPON_DATE)
        .expect("contractual schedule");
    let untracked = CashFlowSchedule::from_flows(
        tracked.get_flows().to_vec(),
        None,
        CashFlowMeta {
            ..tracked.get_meta().clone()
        },
    )
    .expect("untracked schedule");
    {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = untracked.clone();
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match None {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("UNTRACKED".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .expect_err("a schedule alone cannot supply face without tracked principal");
    let mut bond = same_day(amortizing());
    bond.cashflow_spec =
        finstack_quant_valuations_fixed_income::bond::CashflowSpec::custom(untracked);

    let error = quoted(bond.clone(), 100.0)
        .value(&market, COUPON_DATE)
        .expect_err("no principal to quote on")
        .to_string();
    assert!(error.contains("tracks no principal"), "{error}");

    // An amount in currency needs no unit of par.
    let mut by_amount = bond;
    by_amount.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(760_000.0);
    let value = by_amount
        .value(&market, COUPON_DATE)
        .expect("value")
        .amount();
    assert_close(value, 760_000.0, 1e-6);
}

#[test]
fn every_quote_kind_converts_on_the_outstanding_principal() {
    let bond = amortizing();
    let market = market(MID_PERIOD);
    let quotes = |input| {
        compute_quotes(&bond, &market, MID_PERIOD, input, PricingOptions::default())
            .expect("quote set")
    };
    let clean = quotes(BondQuoteInput::CleanPricePct(98.25));
    // 98.25% of 840,000, plus 59 days of 4% on 840,000.
    assert_close(clean.clean_price_currency, 825_300.0, 1e-6);
    assert_close(clean.dirty_price_currency, 830_806.666_666_666_6, 1e-6);
    let ytm = clean.ytm.expect("yield");
    assert_close(ytm, 0.047_561_844_604_613_546, 1e-10);
    let z_spread = clean.z_spread.expect("z-spread");
    assert_close(z_spread, -0.003_156_739_605_173_899_3, 1e-9);

    for input in [
        BondQuoteInput::DirtyPriceCurrency(830_806.666_666_666_6),
        BondQuoteInput::Ytm(0.047_561_844_604_613_546),
        BondQuoteInput::ZSpread(-0.003_156_739_605_173_899_3),
        BondQuoteInput::ISpread(clean.i_spread.expect("i-spread")),
    ] {
        let set = quotes(input);
        assert_close(set.clean_price_pct, 98.25, 1e-6);
        assert_close(set.dirty_price_currency, 830_806.666_666_666_6, 1e-2);
    }

    // The quote's value today is the settlement amount discounted two days.
    let value = quoted(bond.clone(), 98.25)
        .value(&market, MID_PERIOD)
        .expect("value")
        .amount();
    assert_close(value, 830_579.079_579_563_3, 1e-6);
}

#[test]
fn workout_yields_start_from_the_outstanding_principal() {
    let call = date!(2027 - 01 - 15);
    let mut bond = quoted(amortizing(), 98.25);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call,
            end: call,
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let ladder = bond_workout_ladder(&bond, &market(MID_PERIOD), MID_PERIOD).expect("ladder");
    assert_close(ladder.clean_price_pct, 98.25, 1e-12);
    assert_close(ladder.dirty_price.amount(), 830_806.666_666_666_6, 1e-2);
    let [called, held] = ladder.rows.as_slice() else {
        panic!("one call and maturity: {ladder:?}");
    };
    assert_eq!(called.kind, WorkoutExitKind::Call);
    // 101% of the 520,000 left after the January 2027 instalment.
    assert_close(called.redemption_amount.amount(), 525_200.0, 1e-6);
    assert_close(
        called.yield_rate.expect("yield to call"),
        0.055_783_928_813_646_58,
        1e-8,
    );
    assert_close(
        held.yield_rate.expect("yield to maturity"),
        0.047_561_844_604_613_546,
        1e-8,
    );
    assert!(held.is_worst);
    let [ytw] = measures(&bond, MID_PERIOD, [MetricId::Ytw]);
    assert_close(ytw, 0.047_561_844_604_613_546, 1e-8);
}

#[test]
fn an_instalment_still_unpaid_at_settlement_stays_in_the_quoted_principal() {
    // Saturday 2028-01-15 instalment rolls ModifiedFollowing to Monday 2028-01-17.
    // On Friday 2028-01-14 (T+0 business day), the rolled instalment is still unpaid,
    // so quoted principal stays 440,000. On Sunday 2028-01-16, zero-lag settlement
    // still applies ModifiedFollowing per VALUATIONS-BONDS-02 §1, rolling settlement
    // to Monday 2028-01-17 when the 80,000 instalment pays (leaving 360,000).
    let bond = quoted(same_day(amortizing()), 100.0);
    let [clean_friday] = measures(&bond, date!(2028 - 01 - 14), [MetricId::CleanPrice]);
    assert_close(clean_friday, 440_000.0, 1e-6);

    let [clean_sunday] = measures(&bond, date!(2028 - 01 - 16), [MetricId::CleanPrice]);
    assert_close(clean_sunday, 360_000.0, 1e-6);
}

#[test]
fn par_on_a_pik_bond_is_its_accreted_principal() {
    let mut bond = same_day(
        {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2029 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.08).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("PIK-8".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond"),
    );
    let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec else {
        panic!("fixed coupon bond");
    };
    spec.coupon_type = CouponType::Pik;
    let [clean, ytm] = measures(
        &quoted(bond, 100.0),
        COUPON_DATE,
        [MetricId::CleanPrice, MetricId::Ytm],
    );
    // Three capitalized coupons: 1,000,000 x 1.04^3. The yield is just under the
    // 8% PIK rate: maturity is a holiday and pays on the 16th.
    assert_close(clean, 1_124_864.0, 0.01);
    assert_close(ytm, 0.079_935_307_046_232_97, 1e-8);
}

#[test]
fn discount_margin_of_an_amortizing_floater_uses_the_outstanding_principal() {
    let mut bond = same_day(
        finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
            FloatingBondParams {
                id: "FRN-AMORT".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 100.into(),
                issue_date: date!(2025 - 01 - 15),
                maturity: date!(2027 - 01 - 15),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
        )
        .expect("floater"),
    );
    // 62,500 a quarter: 875,000 is outstanding after two instalments.
    bond.cashflow_spec = CashflowSpec::Amortizing {
        base: Box::new(bond.cashflow_spec),
        schedule: AmortizationSpec::LinearTo {
            final_notional: Money::from((500_000_i64, Currency::USD)),
        },
    };
    let market = market(COUPON_DATE)
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", COUPON_DATE, 0.04, DayCount::Act360)
                .expect("forward curve"),
        )
        .expect("forward curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![
                    (date!(2025 - 01 - 13), 0.043),
                    (date!(2025 - 04 - 11), 0.042),
                    (date!(2025 - 07 - 11), 0.041),
                ],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    let result = quoted(bond, 99.0)
        .price_with_metrics(
            &market,
            COUPON_DATE,
            &[MetricId::CleanPrice, MetricId::DiscountMargin],
            PricingOptions::default(),
        )
        .expect("floater metrics");
    assert_close(
        result.get_measures()[&MetricId::CleanPrice],
        866_250.0,
        1e-6,
    );
    assert_close(
        result.get_measures()[&MetricId::DiscountMargin],
        0.009_246_854_581_927_696,
        1e-9,
    );
}
