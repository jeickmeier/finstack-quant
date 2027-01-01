//! Bucketed DV01 tests for bond instruments.
//!
//! Covers the fix for plain (non-callable) bonds with a `quoted_clean_price_pct`
//! override returning all-zero bucketed DV01 values. The engine must calibrate
//! a Z-spread from the quoted price and reprice the spread-pinned clone through
//! the curve-bump loop so that key-rate buckets are non-zero and reconcile with
//! the aggregate.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

/// Build a realistic multi-tenor discount curve for bucketed DV01 tests.
fn build_multi_tenor_curve(as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (0.25, 0.989),
            (0.5, 0.978),
            (1.0, 0.956),
            (2.0, 0.912),
            (3.0, 0.868),
            (5.0, 0.790),
            (7.0, 0.715),
            (10.0, 0.640),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("multi-tenor discount curve should build")
}

/// A plain fixed-rate 10Y bond (no call/put schedule).
fn build_plain_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    {
        let __issue = as_of;
        let __maturity = date!(2034 - 03 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0425).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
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
                .id("BDKR-PLAIN".into())
                .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: None,
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("plain fixed bond should build")
}

// Offline ACT/365F discounting of twenty Federal Reserve calendar coupons.
// Columns show USD per basis point for a quoted bond with its settlement
// Z-spread held fixed and an unquoted bond. Apply triangular zero-rate
// weights to the market discount factors at each cash date. Both totals
// are fixed independently of the buckets reported by the engine.
const BUCKETS: [(&str, f64, f64); 11] = [
    ("3m", 0.009851899929344654, 0.0),
    ("6m", -10.411112603731453, -10.386098358780146),
    ("1y", -35.39941977802664, -35.25441597402096),
    ("2y", -77.80805984511971, -77.33229545876384),
    ("3y", -182.42291609290987, -180.71423881873488),
    ("5y", -337.7070935377851, -333.1970366174355),
    ("7y", -558.7516981689259, -548.2040344281122),
    ("10y", -7019.7674642317, -6845.3629685090855),
    ("15y", -7.348850659094751, -7.165366504341364),
    ("20y", 0.0, 0.0),
    ("30y", 0.0, 0.0),
];

#[test]
fn test_plain_bond_quoted_price_bucketed_dv01_nonzero() {
    let as_of = date!(2024 - 03 - 15);
    let mut bond = build_plain_bond(as_of);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.5);

    let market = MarketContext::new()
        .insert(build_multi_tenor_curve(as_of))
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::ZSpread, MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("quoted-price bond bucketed DV01 should compute");

    // March 18 settlement. After retiring bond_risk_basis (VALUATIONS-BONDS-15),
    // both scalar DV01 (parallel central FD) and bucketed DV01 (sum of triangular
    // key-rate shocks) shock the discount curve directly. The ~6.33e-5 difference
    // is the central-FD cubic term t³h³(1 - Σwᵢ³)/6, matching the unquoted bond below.
    assert!((result.get_measures()["z_spread"] + 0.0024615594980830213).abs() < 1e-11);
    let dv01 = result.get_measures()["dv01"];
    let bdv01 = result.get_measures()["bucketed_dv01"];
    assert!((dv01 + 8229.606826347299).abs() < 1e-6, "dv01={dv01}");
    assert!(
        (bdv01 + 8229.606763017364).abs() < 1e-6,
        "bucketed_dv01={bdv01}"
    );
    for (tenor, expected, _) in BUCKETS {
        let actual = result.get_measures()[format!("bucketed_dv01::USD-OIS::{tenor}").as_str()];
        assert!((actual - expected).abs() < 1e-6, "{tenor} {actual}");
    }
}

/// The unquoted scalar is a central parallel rate shock.
#[test]
fn fixed_bond_dv01_matches_full_repricing_in_every_bucket() {
    let as_of = date!(2024 - 03 - 15);
    let bond = build_plain_bond(date!(2022 - 12 - 01));

    let market = MarketContext::new()
        .insert(build_multi_tenor_curve(as_of))
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("no-quote bond bucketed DV01 should compute");

    assert!((result.get_measures()["dv01"] + 8037.616516574286).abs() < 1e-6);
    assert!((result.get_measures()["bucketed_dv01"] + 8037.616454669274).abs() < 1e-6);
    for (tenor, _, expected) in BUCKETS {
        let actual = result.get_measures()[format!("bucketed_dv01::USD-OIS::{tenor}").as_str()];
        assert!((actual - expected).abs() < 1e-6, "{tenor} {actual}");
    }
}

#[test]
fn bond_reports_the_selected_scalar_and_bucket_shocks() {
    use finstack_quant_valuations_core::metrics::ShockBasis;

    let mut bond = build_plain_bond(date!(2024 - 03 - 15));
    let registry = bond.family().metrics();
    let shock = |bond: &Bond, id: &MetricId| registry.metric_basis(id, bond).unwrap().shock;
    let bucket = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "5y"]);
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::DirectRate);
    assert_eq!(shock(&bond, &MetricId::Cs01), ShockBasis::ZSpread);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.5);
    // Direct curve shock always applies after retiring bond_risk_basis.
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::DirectRate);
    assert_eq!(shock(&bond, &bucket), ShockBasis::DirectRate);
    bond.credit_curve_id = Some("ACME-HZD".into());
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::CallableOas);
    assert_eq!(shock(&bond, &bucket), ShockBasis::CallableOas);
    assert_eq!(shock(&bond, &MetricId::Cs01), ShockBasis::ParSpread);

    let callable = Bond::example_callable().unwrap();
    assert_eq!(shock(&callable, &MetricId::Dv01), ShockBasis::CallableOas);
    assert_eq!(registry.metric_basis(&MetricId::Cs01, &callable), None);
}
