//! CDS pricing engine tests.
//!
//! Tests core pricing logic including protection leg, premium leg,
//! NPV calculations, par spreads, and schedule generation.

use crate::instruments::test_support::credit as test_utils;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::credit_derivatives::cds::{
    CdsTradeParams, CreditDefaultSwap, IsdaCdsSchedule,
};
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexParams, CdsIndexSettlement,
};
use finstack_quant_valuations::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal::Decimal;
use time::macros::date;

/// Build flat discount curve for testing
fn build_discount_curve(rate: f64, base_date: Date, id: &str) -> DiscountCurve {
    DiscountCurve::flat(id, base_date, rate, DayCount::Act360).unwrap()
}

/// Build flat hazard curve for testing
fn build_hazard_curve(hazard_rate: f64, recovery: f64, base_date: Date, id: &str) -> HazardCurve {
    HazardCurve::flat(id, base_date, hazard_rate, recovery, DayCount::Act365F).unwrap()
}

fn metric_value<I: Instrument>(
    instrument: &I,
    market: &MarketContext,
    as_of: Date,
    metric: MetricId,
) -> f64 {
    let result = instrument
        .price_with_metrics(
            market,
            as_of,
            std::slice::from_ref(&metric),
            PricingOptions::default(),
        )
        .expect("metric should compute");
    result.get_measures()[&metric]
}

#[test]
fn single_name_and_index_share_immediate_protection_and_regional_cash_settlement() {
    let as_of = date!(2025 - 07 - 02);
    let start = date!(2025 - 06 - 20);
    let end = date!(2026 - 06 - 20);
    let face = 3_700_000.0;
    let coupon_bp = 237.0;
    let recovery = 0.35;
    let rate = 0.072;
    let hazard = 0.045;

    let expected = test_utils::schedule_reference("spot_protection");
    // Three business days from Wednesday. July 4 delays USD settlement only.
    for (currency, preset, settlement) in [
        (
            Currency::USD,
            CdsIndexParams::cdx_na_ig(44, 1, coupon_bp),
            date!(2025 - 07 - 08),
        ),
        (
            Currency::EUR,
            CdsIndexParams::itraxx_europe(43, 1, coupon_bp),
            date!(2025 - 07 - 07),
        ),
    ] {
        let trade = CdsTradeParams {
            id: "SPOT".into(),
            notional: Money::new(face, currency).unwrap(),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: recovery,
            discount_curve_id: "OIS".into(),
            credit_curve_id: "HAZARD".into(),
        };
        let cds = CreditDefaultSwap::from_convention(
            preset.convention,
            Decimal::try_from(coupon_bp).unwrap(),
            trade.clone(),
        )
        .unwrap();
        let mut index = CdsIndex::from_preset(&preset, trade).unwrap();
        index.settlement = Some(CdsIndexSettlement {
            as_of,
            events: vec![],
            earned: vec![],
        });
        assert_eq!(cds.protection_leg.settlement_delay, 0);
        assert_eq!(index.protection_leg.settlement_delay, 0);

        let calendar =
            calendar_by_id_strict(cds.premium_leg.calendar_id.as_deref().unwrap()).unwrap();
        assert_eq!(
            IsdaCdsSchedule::spot_settlement(as_of, calendar).unwrap(),
            settlement
        );
        let market = MarketContext::new()
            .insert(build_discount_curve(rate, as_of, "OIS"))
            .unwrap()
            .insert(build_hazard_curve(hazard, recovery, as_of, "HAZARD"))
            .unwrap();
        let metrics = [
            MetricId::ProtectionLegPv,
            MetricId::PremiumLegPv,
            MetricId::ParSpread,
            MetricId::RiskyPv01,
        ];
        let single = cds
            .price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
            .unwrap();
        let basket = index
            .price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
            .unwrap();
        for metric in &metrics {
            let diff = single.get_measures()[metric] - basket.get_measures()[metric];
            assert!(diff.abs() < 1e-6, "{currency} {metric:?} difference {diff}");
        }
        assert!((single.get_measures()[&MetricId::ProtectionLegPv] - expected["pv"]).abs() < 1e-6);
        assert!((single.value.amount() - basket.value.amount()).abs() < 1e-6);
        let par = single.get_measures()[&MetricId::ParSpread];
        assert!((par - cds.zero_upfront_spread(&market, as_of).unwrap()).abs() < 1e-9);
    }
}

#[test]
fn test_protection_leg_positive_pv() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");

    let cds = test_utils::cds_buy_protection(
        "PROT_LEG_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let protection_pv = metric_value(&cds, &market, as_of, MetricId::ProtectionLegPv);

    assert!(protection_pv > 0.0, "Protection leg PV should be positive");
}

#[test]
fn test_premium_leg_positive_pv() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");

    let cds = test_utils::cds_buy_protection(
        "PREM_LEG_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let premium_pv = metric_value(&cds, &market, as_of, MetricId::PremiumLegPv);

    assert!(
        premium_pv > 0.0,
        "Premium leg PV should be positive for positive spread"
    );
}

#[test]
fn test_npv_calculation_buyer() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds = test_utils::cds_buy_protection(
        "NPV_BUYER",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let npv = cds.value(&market, as_of).unwrap();

    // NPV should be finite
    assert!(npv.amount().is_finite());
}

#[test]
fn test_par_spread_increases_with_hazard() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.03, as_of, "USD_OIS");
    let hazard_low = build_hazard_curve(0.01, 0.40, as_of, "CORP");
    let hazard_high = build_hazard_curve(0.04, 0.40, as_of, "CORP");

    let cds = test_utils::cds_buy_protection(
        "PAR_SPREAD_HAZARD",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let market_low = MarketContext::new()
        .insert(disc.clone())
        .expect("insert market curve")
        .insert(hazard_low)
        .expect("insert market curve");
    let market_high = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard_high)
        .expect("insert market curve");

    let par_low = metric_value(&cds, &market_low, as_of, MetricId::ParSpread);
    let par_high = metric_value(&cds, &market_high, as_of, MetricId::ParSpread);

    assert!(
        par_high > par_low,
        "Higher hazard should imply higher par spread; low={par_low}, high={par_high}"
    );
}

/// Premium payment dates from the CDS's live cashflow schedule.
fn premium_payment_dates(cds: &CreditDefaultSwap) -> Vec<Date> {
    cds.get_settlements(
        &MarketContext::new(),
        cds.premium_leg.start,
        cds.premium_leg.start,
        true,
    )
    .expect("premium schedule")
    .into_iter()
    .map(|(date, _)| date)
    .collect()
}

#[test]
fn test_par_spread_distinguishes_pending_coupon_from_fully_settled_cds() {
    let as_of = date!(2029 - 01 - 01);
    let start = date!(2024 - 01 - 01);
    let end = as_of; // Protection expires on the New Year holiday.
    let disc = build_discount_curve(0.03, start, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, start, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds = test_utils::cds_buy_protection(
        "EXPIRED_PAR",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        start,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    // Protection has ended, but the final coupon pays on the next business
    // day. A zero coupon is therefore the unique par spread while that
    // premium annuity remains positive; the existing 100bp coupon still has PV.
    let result = cds
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            PricingOptions::default(),
        )
        .expect("pending premium remains priceable after protection expires");
    assert_eq!(result.get_measures()[&MetricId::ParSpread], 0.0);
    let payment_date = date!(2029 - 01 - 02);
    assert_eq!(premium_payment_dates(&cds).last(), Some(&payment_date));
    let expected = test_utils::schedule_reference("pending_coupon")["npv"];
    assert!((result.value.amount() - expected).abs() < 1e-8);

    // The same-day settled policy drops that coupon on its payment date.
    // NPV is then zero, but par spread is undefined because its annuity is zero.
    assert_eq!(
        cds.value(&market, payment_date)
            .expect("settled value")
            .amount(),
        0.0
    );
    let err = cds
        .par_spread(&market, payment_date)
        .expect_err("a fully settled CDS has no premium annuity");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(ref message)
        if message.contains("denominator is non-positive or too small"))
    );
}

#[test]
fn test_premium_leg_metric_positive() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2026 - 01 - 01);
    let disc = build_discount_curve(0.02, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.05, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds = test_utils::cds_buy_protection(
        "PREM_METRIC",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        500.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let premium_pv = metric_value(&cds, &market, as_of, MetricId::PremiumLegPv);
    assert!(
        premium_pv > 0.0,
        "Premium leg PV should be positive for positive spread"
    );
}

#[test]
fn test_npv_buyer_seller_opposite() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.015, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let buyer = test_utils::cds_buy_protection(
        "BUYER",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let seller = test_utils::cds_sell_protection(
        "SELLER",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let npv_buyer = buyer.value(&market, as_of).unwrap();
    let npv_seller = seller.value(&market, as_of).unwrap();

    // Independent 12-point quadrature over each quarterly ACT/360
    // coupon, QuantLib 1.43 US Settlement dates and ACT/365F hazard.
    assert!((npv_buyer.amount() + 45_825.092_253_6).abs() < 1e-6);
    assert!((npv_seller.amount() - 45_825.092_253_6).abs() < 1e-6);
}

#[test]
fn test_par_spread_positive() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.015, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds = test_utils::cds_buy_protection(
        "PAR_SPREAD_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let par_spread = metric_value(&cds, &market, as_of, MetricId::ParSpread);

    assert!(par_spread > 0.0, "Par spread should be positive");
    assert!(
        par_spread < 1000.0,
        "Par spread should be reasonable (<1000 bp)"
    );
}

#[test]
fn test_par_spread_gives_zero_npv() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.01, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let mut cds = test_utils::cds_buy_protection(
        "PAR_NPV_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    // Get par spread
    let par_spread = metric_value(&cds, &market, as_of, MetricId::ParSpread);

    // Set spread to par (convert f64 to Decimal)
    cds.premium_leg.coupon_bp = Decimal::try_from(par_spread).expect("valid par_spread");

    let npv = cds.value_raw(&market, as_of).unwrap();
    assert!(
        npv.abs() < 1e-6,
        "NPV at par spread should be zero, got {npv}"
    );
}

#[test]
fn test_risky_annuity_positive() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.01, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds = test_utils::cds_buy_protection(
        "RISKY_ANN_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let risky_annuity = metric_value(&cds, &market, as_of, MetricId::RiskyAnnuity);

    assert!(risky_annuity > 0.0);
    assert!(risky_annuity < 10.0, "Risky annuity for 5Y should be < 10");
}

#[test]
fn test_risky_pv01_scales_with_notional() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.01, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds1 = test_utils::cds_buy_protection(
        "PV01_1MM",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let cds10 = test_utils::cds_buy_protection(
        "PV01_10MM",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let pv01_1 = metric_value(&cds1, &market, as_of, MetricId::RiskyPv01);
    let pv01_10 = metric_value(&cds10, &market, as_of, MetricId::RiskyPv01);

    // Same coupon quadrature at 1% hazard, including the T+3 accrued
    // rebate. USD per bp on USD 1M and USD 10M.
    assert!((pv01_1 - 434.864_142_693).abs() < 1e-6);
    assert!((pv01_10 - 4_348.641_426_927).abs() < 1e-6);
}

#[test]
fn test_schedule_generation_isda() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let cds = test_utils::cds_buy_protection(
        "SCHEDULE_TEST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let schedule_dates = premium_payment_dates(&cds);

    // Premium payment dates only: the accrual start is not a payment row.
    assert!(
        schedule_dates.len() >= 2,
        "Five-year schedule should have several coupon payments"
    );
    assert!(schedule_dates[0] > cds.premium_leg.start);

    // The maturity date may be adjusted to a business day via Modified Following
    // so we just check it's on or after the original maturity
    let last_date = schedule_dates[schedule_dates.len() - 1];
    assert!(
        last_date >= cds.premium_leg.end.saturating_sub(time::Duration::days(3))
            && last_date <= cds.premium_leg.end.saturating_add(time::Duration::days(3)),
        "Last date should be near maturity date (got {} vs expected ~{})",
        last_date,
        cds.premium_leg.end
    );

    // Interior dates should be near the 20th (ISDA standard)
    // Business day adjustment per ISDA 2014 (Modified Following) may move dates
    // forward if the 20th falls on a weekend or holiday.
    for &date in schedule_dates
        .iter()
        .take(schedule_dates.len().saturating_sub(1))
    {
        let day = date.day();
        assert!(
            (18..=23).contains(&day),
            "ISDA coupon dates should be near 20th (got day {})",
            day
        );
    }
}

#[test]
fn test_cdsw_final_coupon_cashflow_accrual_matches_pricer_premium_pv() {
    let as_of = date!(2025 - 03 - 20);
    let maturity = date!(2025 - 06 - 20);
    let notional = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let spread_bp = 100.0;

    let disc = build_discount_curve(0.0, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.0, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let mut cds = test_utils::cds_buy_protection(
        "CDSW_FINAL_COUPON_CASHFLOW",
        notional,
        spread_bp,
        as_of,
        maturity,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    for (day_count, key) in [
        (DayCount::Act360, "final_act_360"),
        (DayCount::Act365F, "final_act_365f"),
    ] {
        let expected = test_utils::schedule_reference(key);
        cds.premium_leg.day_count = day_count;
        let schedule = cds
            .cashflow_schedule(&market, as_of)
            .expect("cashflow schedule should build");
        let final_coupon = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_date() == maturity)
            .expect("final coupon should be exported");

        let expected_accrual = expected["accrual"];
        assert!(
            (final_coupon.get_accrual_factor() - expected_accrual).abs() < 1e-12,
            "exported final coupon accrual should use the inclusive final day on {day_count:?}"
        );

        let expected_coupon = expected["payment"];
        assert!(
            (final_coupon.get_amount().amount() - expected_coupon).abs() < 1e-8,
            "protection-buyer exported premium cashflow should match signed CDSW coupon"
        );

        let premium_pv = metric_value(&cds, &market, as_of, MetricId::PremiumLegPv);
        assert!(
            (premium_pv - expected["premium_pv"]).abs() < 1e-8,
            "premium PV explain should use the same final coupon accrual"
        );
    }
}

#[test]
fn test_higher_hazard_increases_protection_value() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let mut protection_pvs = Vec::new();

    for hazard_rate in [0.005, 0.010, 0.020, 0.030] {
        let disc_local = build_discount_curve(0.05, as_of, "USD_OIS");
        let hazard = build_hazard_curve(hazard_rate, 0.40, as_of, "CORP");
        let market = MarketContext::new()
            .insert(disc_local)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");

        let cds = test_utils::cds_buy_protection(
            "HAZARD_SENS",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            100.0,
            as_of,
            end,
            "USD_OIS",
            "CORP",
        )
        .expect("CDS construction should succeed");

        let protection_pv = metric_value(&cds, &market, as_of, MetricId::ProtectionLegPv);
        protection_pvs.push((hazard_rate, protection_pv));
    }

    // Protection value should increase with hazard rate
    for i in 1..protection_pvs.len() {
        assert!(
            protection_pvs[i].1 > protection_pvs[i - 1].1,
            "Protection PV should increase with hazard rate"
        );
    }
}

#[test]
fn test_higher_recovery_decreases_protection_value() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let mut protection_pvs = Vec::new();

    for recovery in [0.20, 0.40, 0.60] {
        let disc_local = build_discount_curve(0.05, as_of, "USD_OIS");
        let hazard = build_hazard_curve(0.015, recovery, as_of, "CORP");
        let market = MarketContext::new()
            .insert(disc_local)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");

        let mut cds = test_utils::cds_buy_protection(
            "RECOVERY_SENS",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            100.0,
            as_of,
            end,
            "USD_OIS",
            "CORP",
        )
        .expect("CDS construction should succeed");
        cds.protection_leg.recovery_rate = recovery;

        let protection_pv = metric_value(&cds, &market, as_of, MetricId::ProtectionLegPv);
        protection_pvs.push((recovery, protection_pv));
    }

    // Protection value should decrease with recovery rate
    for i in 1..protection_pvs.len() {
        assert!(
            protection_pvs[i].1 < protection_pvs[i - 1].1,
            "Protection PV should decrease with recovery rate"
        );
    }
}

#[test]
fn test_premium_leg_increases_with_spread() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds_low = test_utils::cds_buy_protection(
        "PREM_LOW",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");
    let cds_high = test_utils::cds_buy_protection(
        "PREM_HIGH",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        200.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let pv_low = metric_value(&cds_low, &market, as_of, MetricId::PremiumLegPv);
    let pv_high = metric_value(&cds_high, &market, as_of, MetricId::PremiumLegPv);

    assert!(
        pv_high > pv_low,
        "Higher spread should increase premium leg PV"
    );
}

#[test]
fn test_settlement_delay_reduces_protection_pv() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds_no_delay = test_utils::cds_buy_protection(
        "NO_DELAY",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");
    assert_eq!(cds_no_delay.protection_leg.settlement_delay, 0);

    let mut cds_with_delay = cds_no_delay.clone();
    cds_with_delay.protection_leg.settlement_delay = 20;

    let pv_no_delay = metric_value(&cds_no_delay, &market, as_of, MetricId::ProtectionLegPv);
    let pv_with_delay = metric_value(&cds_with_delay, &market, as_of, MetricId::ProtectionLegPv);

    assert!(
        pv_with_delay < pv_no_delay,
        "Settlement delay should reduce protection PV"
    );
}

#[test]
fn test_aod_uses_default_settlement_timing() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.30, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let cds_no_delay = test_utils::cds_buy_protection(
        "AOD_NO_DELAY",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        1000.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");
    assert_eq!(cds_no_delay.protection_leg.settlement_delay, 0);

    let mut cds_with_delay = cds_no_delay.clone();
    cds_with_delay.protection_leg.settlement_delay = 60;

    let pv_no_delay = metric_value(&cds_no_delay, &market, as_of, MetricId::PremiumLegPv);
    let pv_with_delay = metric_value(&cds_with_delay, &market, as_of, MetricId::PremiumLegPv);

    assert!(
        pv_with_delay < pv_no_delay,
        "Premium leg PV should fall when default settlement is delayed; no_delay={pv_no_delay}, with_delay={pv_with_delay}"
    );
}
