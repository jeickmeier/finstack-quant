//! Lifecycle tests for `CashflowScheduleSource` implementations across `valuations/exotics`.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_valuations_core::instruments::{Monitoring, PaymentDisposition, SettlementType};
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::CommodityAsianOption;
use finstack_quant_valuations_exotics::commodity::commodity_spot_option::{
    CommoditySpotOption, CommoditySpotOptionExercise,
};
use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadOption;
use finstack_quant_valuations_exotics::commodity::commodity_swaption::CommoditySwaption;
use finstack_quant_valuations_exotics::exotics::asian_option::AsianOption;
use finstack_quant_valuations_exotics::exotics::barrier_option::BarrierOption;
use finstack_quant_valuations_exotics::exotics::callable_range_accrual::{
    CallableRangeAccrual, IssuerCallState,
};
use finstack_quant_valuations_exotics::exotics::lookback_option::LookbackOption;
use finstack_quant_valuations_exotics::exotics::range_accrual::RangeAccrual;
use finstack_quant_valuations_exotics::exotics::snowball::{Snowball, SnowballState};
use finstack_quant_valuations_exotics::exotics::tarn::{Tarn, TarnState};
use rust_decimal::Decimal;
use time::macros::date;

#[test]
fn asian_option_cashflow_schedule_covers_lifecycle() {
    let market = MarketContext::new();
    let d1 = date!(2024 - 03 - 31);
    let d2 = date!(2024 - 06 - 30);
    let mut opt = AsianOption::example().expect("example");
    opt.fixing_dates = vec![d1, d2];
    opt.expiry = d2;
    opt.strike = 4500.0;
    opt.quantity = 10.0;
    opt.averaging_method = AveragingMethod::Arithmetic;
    opt.past_fixings = vec![];

    // Pre-expiry with pending fixings is contingent.
    assert!(opt.raw_cashflow_schedule(&market, d1).is_err());

    // Post-expiry discharged claim returns NoResidual (must not fail missing fixing).
    opt.payment_status = Some(PaymentDisposition::Discharged);
    let post = opt
        .raw_cashflow_schedule(&market, date!(2024 - 07 - 01))
        .expect("post-expiry schedule");
    assert_eq!(
        post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(post.get_flows().is_empty());

    // Fully fixed ITM: average = (4600 + 4800) / 2 = 4700, payoff = (4700 - 4500) * 10 = 2000 USD.
    opt.past_fixings = vec![(d1, 4600.0), (d2, 4800.0)];
    opt.payment_status = Some(PaymentDisposition::Pending);
    let itm = opt
        .raw_cashflow_schedule(&market, d2)
        .expect("itm expiry schedule");
    assert_eq!(
        itm.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = itm.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
    assert_eq!(flows[0].get_amount().currency(), Currency::USD);
    assert!((flows[0].get_amount().amount() - 2_000.0).abs() < 1e-9);

    // Retained post-expiry claim through payment_date stays Contractual.
    opt.payment_date = Some(date!(2024 - 07 - 02));
    let retained = opt
        .raw_cashflow_schedule(&market, date!(2024 - 07 - 01))
        .expect("retained post-expiry schedule");
    assert_eq!(
        retained.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    assert_eq!(retained.get_flows().len(), 1);
    assert!((retained.get_flows()[0].get_amount().amount() - 2_000.0).abs() < 1e-9);

    // Fully fixed OTM returns NoResidual.
    opt.payment_date = None;
    opt.past_fixings = vec![(d1, 4400.0), (d2, 4450.0)];
    let otm = opt
        .raw_cashflow_schedule(&market, d2)
        .expect("otm expiry schedule");
    assert_eq!(
        otm.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(otm.get_flows().is_empty());
}

#[test]
fn commodity_asian_option_cashflow_schedule_covers_lifecycle() {
    let market = MarketContext::new();
    let d1 = date!(2025 - 03 - 31);
    let d2 = date!(2025 - 06 - 30);
    let mut opt = CommodityAsianOption::example().expect("example");
    opt.fixing_dates = vec![d1, d2];
    opt.expiry = d2;
    opt.strike = 70.0;
    opt.quantity = 100.0;
    opt.averaging_method = AveragingMethod::Arithmetic;
    opt.past_fixings = vec![];

    assert!(opt.raw_cashflow_schedule(&market, d1).is_err());

    let post = opt
        .raw_cashflow_schedule(&market, date!(2025 - 07 - 01))
        .expect("post-expiry schedule");
    assert_eq!(
        post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(post.get_flows().is_empty());

    // Average = (72 + 78) / 2 = 75, payoff = (75 - 70) * 100 = 500 USD.
    opt.past_fixings = vec![(d1, 72.0), (d2, 78.0)];
    let itm = opt
        .raw_cashflow_schedule(&market, d2)
        .expect("itm expiry schedule");
    let flows = itm.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
    assert!((flows[0].get_amount().amount() - 500.0).abs() < 1e-9);

    opt.past_fixings = vec![(d1, 65.0), (d2, 68.0)];
    let otm = opt
        .raw_cashflow_schedule(&market, d2)
        .expect("otm expiry schedule");
    assert_eq!(
        otm.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(otm.get_flows().is_empty());
}

#[test]
fn commodity_spot_option_cashflow_schedule_covers_lifecycle() {
    let market = MarketContext::new();
    let mut opt = CommoditySpotOption::example().expect("example");
    opt.strike = 70.0;
    opt.quantity = 10.0;
    opt.multiplier = 100.0;
    opt.settlement = SettlementType::Cash;
    let expiry = opt.expiry;
    let settle = expiry + time::Duration::days(2);

    // Live before expiry is contingent.
    assert!(
        opt.raw_cashflow_schedule(&market, expiry - time::Duration::days(1))
            .is_err()
    );
    // Missing expiry observation after expiry errors.
    assert!(
        opt.raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
            .is_err()
    );

    // Expiry-day cash settlement via quoted forward: (75 - 70) * 10 * 100 = 5000 USD.
    opt.quoted_forward = Some(75.0);
    let expiry_cash = opt
        .raw_cashflow_schedule(&market, expiry)
        .expect("expiry cash");
    assert_eq!(expiry_cash.get_flows().len(), 1);
    assert_eq!(
        expiry_cash.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((expiry_cash.get_flows()[0].get_amount().amount() - 5_000.0).abs() < 1e-9);

    // Expiry-day OTM returns NoResidual.
    opt.quoted_forward = Some(70.0);
    let expiry_otm = opt
        .raw_cashflow_schedule(&market, expiry)
        .expect("expiry otm");
    assert_eq!(
        expiry_otm.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(expiry_otm.get_flows().is_empty());

    // Recorded exercised cash claim stays Contractual until settlement date.
    opt.exercise = Some(CommoditySpotOptionExercise {
        date: expiry,
        spot: 75.0,
        settlement_date: settle,
        exercised: true,
    });
    let recorded_cash = opt
        .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
        .expect("recorded cash");
    assert_eq!(recorded_cash.get_flows().len(), 1);
    assert_eq!(
        recorded_cash.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((recorded_cash.get_flows()[0].get_amount().amount() - 5_000.0).abs() < 1e-9);

    // Past settlement date is NoResidual.
    let settled = opt
        .raw_cashflow_schedule(&market, settle + time::Duration::days(1))
        .expect("post settlement");
    assert_eq!(
        settled.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(settled.get_flows().is_empty());

    // Physical exercise rejects cash-only schedule.
    opt.settlement = SettlementType::Physical;
    let phys_err = opt
        .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
        .expect_err("physical exercise rejected");
    assert!(phys_err.to_string().contains("physical exercise"));

    // Unexercised record returns NoResidual.
    opt.exercise = Some(CommoditySpotOptionExercise {
        date: expiry,
        spot: 65.0,
        settlement_date: settle,
        exercised: false,
    });
    let unexercised = opt
        .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
        .expect("unexercised");
    assert_eq!(
        unexercised.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(unexercised.get_flows().is_empty());
}

#[test]
fn lookback_option_cashflow_schedule_covers_lifecycle() {
    let market = MarketContext::new();
    let mut opt = LookbackOption::example().expect("example");
    opt.strike = Some(4500.0);
    opt.quantity = 10.0;
    let expiry = opt.expiry;

    assert!(
        opt.raw_cashflow_schedule(&market, expiry - time::Duration::days(1))
            .is_err()
    );

    // Post-expiry discharged is NoResidual.
    opt.payment_status = Some(PaymentDisposition::Discharged);
    let post = opt
        .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
        .expect("post-expiry");
    assert_eq!(
        post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(post.get_flows().is_empty());

    // Expiry ITM fixed call: max = max(4700, 4650) = 4700, payoff = (4700 - 4500) * 10 = 2000 USD.
    opt.observed_max = Some(4700.0);
    opt.expiry_fixing = Some(4650.0);
    opt.payment_status = Some(PaymentDisposition::Pending);
    let itm = opt.raw_cashflow_schedule(&market, expiry).expect("itm");
    assert_eq!(itm.get_flows().len(), 1);
    assert_eq!(itm.get_flows()[0].get_kind(), CFKind::DerivativeSettlement);
    assert!((itm.get_flows()[0].get_amount().amount() - 2_000.0).abs() < 1e-9);

    // Expiry OTM returns NoResidual.
    opt.observed_max = Some(4400.0);
    opt.expiry_fixing = Some(4450.0);
    let otm = opt.raw_cashflow_schedule(&market, expiry).expect("otm");
    assert_eq!(
        otm.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(otm.get_flows().is_empty());
}

#[test]
fn range_accrual_cashflow_schedule_covers_lifecycle() {
    let market = MarketContext::new();
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.start_date = date!(2024 - 01 - 01);
    inst.terms.observation_dates = vec![date!(2024 - 07 - 01), date!(2024 - 12 - 31)];
    inst.terms.payment_date = Some(date!(2025 - 01 - 02));
    inst.terms.day_count = DayCount::Act365F;
    inst.terms.coupon_rate = 0.08;
    inst.terms.notional = Money::from((100_000_i64, Currency::USD));

    // Pending observations remain contingent.
    assert!(
        inst.raw_cashflow_schedule(&market, date!(2024 - 08 - 01))
            .is_err()
    );

    // Fully observed unpaid: 100_000 * 0.08 * (365/365) * (1/2) = 4_000 USD Floating coupon.
    inst.terms.past_observations_in_range = Some(1);
    inst.terms.total_past_observations = Some(2);
    inst.payment_status = Some(PaymentDisposition::Pending);
    let due = inst
        .raw_cashflow_schedule(&market, date!(2025 - 01 - 01))
        .expect("fully observed unpaid");
    assert_eq!(
        due.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = due.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_kind(), CFKind::Floating);
    assert!(
        flows[0].get_accrual().is_some(),
        "Floating range-accrual coupon must carry CashFlowAccrual"
    );
    assert!((flows[0].get_amount().amount() - 4_000.0).abs() < 1e-9);

    // Zero hits returns NoResidual.
    inst.terms.past_observations_in_range = Some(0);
    let zero = inst
        .raw_cashflow_schedule(&market, date!(2025 - 01 - 01))
        .expect("zero hits");
    assert_eq!(
        zero.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(zero.get_flows().is_empty());

    // Discharged payment returns NoResidual.
    inst.terms.past_observations_in_range = Some(1);
    inst.payment_status = Some(PaymentDisposition::Discharged);
    let paid = inst
        .raw_cashflow_schedule(&market, date!(2025 - 01 - 03))
        .expect("discharged");
    assert_eq!(
        paid.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(paid.get_flows().is_empty());
}

#[test]
fn barrier_option_cashflow_schedule_covers_deferred_and_closed_discrete_knock_in() {
    let market = MarketContext::new();
    let mut ko = BarrierOption::example().expect("example");
    ko.rebate = Some(Money::from((50_i64, Currency::USD)));
    ko.rebate_timing = Some(PayoutTiming::AtExpiry);
    ko.at_hit_payment = None;
    ko.observed_barrier_breached = None;

    // Live unresolved barrier is contingent.
    assert!(
        ko.raw_cashflow_schedule(&market, date!(2023 - 12 - 28))
            .is_err()
    );

    // Confirmed knockout with deferred AtExpiry rebate emits DerivativeSettlement.
    ko.observed_barrier_breached = Some(true);
    let ko_sched = ko
        .raw_cashflow_schedule(&market, date!(2024 - 06 - 01))
        .expect("confirmed knockout rebate");
    assert_eq!(ko_sched.get_flows().len(), 1);
    assert_eq!(
        ko_sched.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((ko_sched.get_flows()[0].get_amount().amount() - 50.0).abs() < 1e-9);

    // Closed discrete knock-in before expiry emits deferred AtExpiry rebate.
    let mut ki = BarrierOption::example().expect("example");
    ki.barrier_type = BarrierType::UpAndIn;
    ki.rebate = Some(Money::from((50_i64, Currency::USD)));
    ki.rebate_timing = Some(PayoutTiming::AtExpiry);
    ki.at_hit_payment = None;
    ki.expiry = date!(2024 - 12 - 20);
    ki.monitoring_start_date = None;
    ki.monitoring = Monitoring::Discrete {
        observation_dates: vec![date!(2024 - 03 - 01), date!(2024 - 06 - 01)],
    };
    ki.observed_barrier_breached = Some(false);
    let ki_sched = ki
        .raw_cashflow_schedule(&market, date!(2024 - 07 - 01))
        .expect("closed discrete knock-in rebate before expiry");
    assert_eq!(ki_sched.get_flows().len(), 1);
    assert_eq!(
        ki_sched.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((ki_sched.get_flows()[0].get_amount().amount() - 50.0).abs() < 1e-9);

    // Post-expiry discharged returns NoResidual.
    ki.payment_status = Some(PaymentDisposition::Discharged);
    let post = ki
        .raw_cashflow_schedule(&market, date!(2024 - 12 - 21))
        .expect("post expiry");
    assert_eq!(
        post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(post.get_flows().is_empty());
}

#[test]
fn contingent_commodity_and_rate_exotics_cover_live_and_settled_schedules() {
    let market = MarketContext::new();

    let spread = CommoditySpreadOption::example().expect("spread");
    assert!(
        spread
            .raw_cashflow_schedule(&market, spread.expiry)
            .is_err()
    );
    let spread_post = spread
        .raw_cashflow_schedule(&market, spread.expiry + time::Duration::days(1))
        .expect("spread post");
    assert_eq!(
        spread_post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(spread_post.get_flows().is_empty());

    let swaption = CommoditySwaption::example().expect("swaption");
    assert!(
        swaption
            .raw_cashflow_schedule(&market, swaption.expiry)
            .is_err()
    );
    let swaption_post = swaption
        .raw_cashflow_schedule(&market, swaption.expiry + time::Duration::days(1))
        .expect("swaption post");
    assert_eq!(
        swaption_post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(swaption_post.get_flows().is_empty());

    let mut cra = CallableRangeAccrual::example().expect("callable range");
    let cra_end = cra
        .range_accrual
        .payment_date
        .or_else(|| cra.range_accrual.observation_dates.last().copied())
        .expect("cra end");
    assert!(cra.raw_cashflow_schedule(&market, cra_end).is_err());
    cra.call_state = Some(IssuerCallState::NotCalled {
        through_date: cra_end,
    });
    cra.payment_status = Some(PaymentDisposition::Discharged);
    let cra_post = cra
        .raw_cashflow_schedule(&market, cra_end + time::Duration::days(1))
        .expect("cra post");
    assert_eq!(
        cra_post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(cra_post.get_flows().is_empty());

    let mut snowball = Snowball::example().expect("snowball");
    let sb_end = *snowball.payment_dates.last().expect("snowball end");
    assert!(
        snowball
            .raw_cashflow_schedule(&market, sb_end - time::Duration::days(1))
            .is_err()
    );
    snowball.seasoned_state = Some(SnowballState::Snapshot {
        processed_periods: snowball.payment_dates.len(),
        last_applied_coupon: Some(Decimal::ZERO),
        pending_coupons: vec![],
    });
    snowball.principal_status = Some(PaymentDisposition::Discharged);
    let sb_post = snowball
        .raw_cashflow_schedule(&market, sb_end)
        .expect("snowball settled");
    assert_eq!(
        sb_post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(sb_post.get_flows().is_empty());

    let mut tarn = Tarn::example().expect("tarn");
    let tarn_end = *tarn.payment_dates.last().expect("tarn end");
    assert!(
        tarn.raw_cashflow_schedule(&market, tarn_end - time::Duration::days(1))
            .is_err()
    );
    tarn.seasoned_state = Some(TarnState::Snapshot {
        processed_periods: tarn.payment_dates.len(),
        remaining_target: Decimal::ZERO,
        triggered_period: Some(tarn.payment_dates.len() - 1),
        pending_coupons: vec![],
    });
    tarn.principal_status = Some(PaymentDisposition::Discharged);
    let tarn_post = tarn
        .raw_cashflow_schedule(&market, tarn_end)
        .expect("tarn settled");
    assert_eq!(
        tarn_post.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(tarn_post.get_flows().is_empty());
}
