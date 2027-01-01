//! Collateral hazard sensitivities of the lender cashflows.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_structured_credit::asset_backed_facility::AssetBackedFacility;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, InstrumentCollateral,
};
use time::macros::date;

const CURVES: [&str; 2] = ["A-HZ", "B-HZ"];
const INTENSITIES: [[f64; 2]; 2] = [[0.10, 0.15], [0.12, 0.17]];
const MENU: [MetricId; 4] = [
    MetricId::Hazard01,
    MetricId::BucketedHazard01,
    MetricId::Cs01,
    MetricId::BucketedCs01,
];

fn facility() -> AssetBackedFacility {
    let mut facility = AssetBackedFacility::example().expect("facility");
    let bond = |id: &str, face: i64, curve_id: &str| {
        let mut bond = {
    let __issue = facility.closing_date;
    let __maturity = date!(2029 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(7.0).expect("coupon");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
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
            .id((id).into())
            .notional(Money::from((face, Currency::USD)))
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
        .expect("bond");
        bond.credit_curve_id = Some(curve_id.into());
        bond
    };
    let instruments = InstrumentCollateral {
        bonds: vec![
            bond("A1", 25_000_000, CURVES[0]),
            bond("A2", 25_000_000, CURVES[0]),
            bond("B", 50_000_000, CURVES[1]),
        ],
        ..Default::default()
    };
    facility.collateral =
        AssetPool::new("POOL", DealType::Clo, Currency::USD).with_instruments(instruments);
    facility
}

fn market(as_of: Date, intensities: [[f64; 2]; 2]) -> MarketContext {
    let discount =
        DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("discount");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert discount");
    for (id, [first, last]) in CURVES.into_iter().zip(intensities) {
        let hazard = HazardCurve::builder(id)
            .base_date(as_of)
            .recovery_rate(0.4)
            .day_count(DayCount::Act365F)
            .knots([(1.0, first), (5.0, last)])
            .build()
            .expect("hazard");
        market.insert_mut(hazard).expect("insert hazard");
    }
    market
}

#[test]
fn shared_and_distinct_collateral_curves_reprice_lender_flows_independently() {
    let facility = facility();
    let as_of = facility.closing_date;
    let deps = facility.market_dependencies().expect("dependencies").curves;
    assert_eq!(deps.credit_curves.len(), 2);
    let deal = facility.synthesized_deal().expect("deal");
    assert_eq!(
        deal.market_dependencies()
            .expect("deal dependencies")
            .curves
            .credit_curves,
        deps.credit_curves
    );

    assert_eq!(
        facility.applicable_metrics(&MENU, facility.family().metrics()),
        MENU
    );
    let result = facility
        .price_with_metrics(
            &market(as_of, INTENSITIES),
            as_of,
            &MENU,
            PricingOptions::default(),
        )
        .expect("direct hazard and lender z-spread risk");
    let assert_measure = |key: &str, expected: f64| {
        let actual = result.get_measures()[key];
        assert!(
            (actual - expected).abs() < 1e-6,
            "{key}: {actual} != {expected}"
        );
    };
    // Offline 16-quarter lender ledger. Each curve covers USD 50M at
    // piecewise constant Act/365F intensities. Apply 20% CPR after defaults,
    // recover 40% four quarters later and redeem the note at the term-out.
    // Between semiannual bond coupons, principal funds note interest.
    // USD changes per symmetric 1 bp shock include the undrawn fees for
    // two years and 4% continuous discounting on NYSE following dates.
    // The microdollar tolerance covers subtraction of two USD 70M PVs.
    for (key, expected) in [
        ("hazard01::A-HZ", 12.762_672_469),
        ("bucketed_hazard01::A-HZ::1y", 7.865_173_258),
        ("bucketed_hazard01::A-HZ::5y", 4.897_499_107),
        ("hazard01::B-HZ", 12.202_508_382),
        ("bucketed_hazard01::B-HZ::1y", 7.665_236_071),
        ("bucketed_hazard01::B-HZ::5y", 4.537_272_215),
        ("hazard01", 24.965_180_852),
        ("bucketed_hazard01", 24.965_180_65),
    ] {
        assert_measure(key, expected);
    }
    assert_measure(
        &format!("cs01::{}", facility.id),
        result.get_measures()["cs01"],
    );
    assert!(result.get_measures()["cs01"] < 0.0);
    assert!(result.get_measures().keys().any(|key| {
        key.as_str()
            .starts_with(&format!("bucketed_cs01::{}::", facility.id))
    }));
}

#[test]
fn assumed_default_rates_do_not_gain_hazard_exposure_from_unrelated_market_curves() {
    let facility = AssetBackedFacility::example().expect("facility");
    let as_of = facility.closing_date;
    let market = market(as_of, INTENSITIES);
    assert_eq!(
        facility.applicable_metrics(&MENU, facility.family().metrics()),
        [MetricId::Cs01, MetricId::BucketedCs01]
    );
    for id in [MetricId::Hazard01, MetricId::BucketedHazard01] {
        let err = facility
            .price_with_metrics(&market, as_of, &[id], PricingOptions::default())
            .expect_err("assumed defaults have no market hazard exposure");
        assert!(
            err.to_string().contains("no credit curve dependencies"),
            "{err}"
        );
    }
}

/// The borrowing base counts instrument collateral through the rows it
/// normalizes to. Without concentration limits the example's 80% advance
/// on the USD 100M of bonds is USD 80M; against USD 70M drawn the cushion is
/// (80 − 70) / 80 = 12.5% and utilization 70 / 80 = 0.875.
#[test]
fn borrowing_base_counts_instrument_collateral() {
    let mut facility = facility();
    facility.borrowing_base_rules.concentration_limits.clear();
    let report = facility.borrowing_base().expect("borrowing base");
    assert!((report.borrowing_base.amount() - 80_000_000.0).abs() < 1e-6);

    let as_of = facility.closing_date;
    let result = facility
        .price_with_metrics(
            &market(as_of, INTENSITIES),
            as_of,
            &[
                MetricId::AbfBorrowingBaseCushion,
                MetricId::AbfAdvanceRateUtilization,
            ],
            PricingOptions::default(),
        )
        .expect("borrowing-base metrics");
    assert!((result.get_measures()["abf_borrowing_base_cushion"] - 12.5).abs() < 1e-12);
    assert!((result.get_measures()["abf_advance_rate_utilization"] - 0.875).abs() < 1e-12);
}

/// Instrument collateral cannot buy new collateral, so a scheduled draw's
/// cash would repay the facility in the period it funds: draws and
/// re-advances are refused instead of round-tripping.
#[test]
fn draws_on_instrument_collateral_are_rejected() {
    use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;

    let mut drawn = facility();
    drawn.draws = vec![DrawEvent {
        date: date!(2024 - 06 - 03),
        amount: Money::from((4_000_000_i64, Currency::USD)),
    }];
    let err = drawn
        .validate()
        .expect_err("draws on instrument collateral");
    assert!(err.to_string().contains("instrument collateral"), "{err}");

    let mut readvance = facility();
    readvance.readvance_to_borrowing_base = true;
    assert!(readvance.validate().is_err());
}
