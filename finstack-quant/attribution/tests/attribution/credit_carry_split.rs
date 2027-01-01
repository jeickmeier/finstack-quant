//! Integration harness for the carry/credit audit fixes owned by this
//! session. Kept separate from `tests/attribution.rs` (owned by a different
//! test harness).
//!
//! Covers the spec-level `rate_bump_bp` wiring: `AttributionOptions`'s
//! `rate_bump_bp` is written into the `valuations.sensitivities.v1` config
//! extension by `build_finstack_config`, and `execute()` must pass that
//! config into `price_with_metrics` (via `PricingOptions::with_config`) so
//! the sensitivity calculators actually see it. Before the fix the
//! metrics-based path priced with `PricingOptions::default()` (config =
//! None) and the knob was inert.

use finstack_quant_attribution::{AttributionMethod, AttributionOptions, AttributionSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, create_date};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use time::Month;

/// Flat continuously-compounded discount curve at rate `r`.
fn flat_discount(base: Date, r: f64) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(r, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                30.0,
                finstack_quant_core::cashflow::flat_discount_factor(r, 30.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn spec_with_rate_bump(rate_bump_bp: Option<f64>) -> AttributionSpec {
    let t0 = create_date(2025, Month::January, 1).expect("t0");
    let t1 = create_date(2025, Month::January, 2).expect("t1");
    let bond = {
    let __issue = create_date(2024, Month::January, 1).expect("issue");
    let __maturity = create_date(2034, Month::January, 1).expect("maturity");
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("RATE-BUMP-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond construction");

    let market_t0 = MarketContext::new()
        .insert(flat_discount(t0, 0.03))
        .expect("insert market curve");
    // +10bp parallel move so the rates leg is materially nonzero.
    let market_t1 = MarketContext::new()
        .insert(flat_discount(t1, 0.031))
        .expect("insert market curve");

    AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: (&market_t0).try_into().expect("coherent market snapshot"),
            market_t1: (&market_t1).try_into().expect("coherent market snapshot"),
            options: AttributionOptions {
                rate_bump_bp,
                ..AttributionOptions::new(t0, t1, AttributionMethod::MetricsBased)
            },
        },
    }
}

/// Audit (spec): `rate_bump_bp` must reach the pricer. Observable: DV01 for
/// an instrument with convexity depends on the finite-difference bump size
/// (the O(b²) higher-order terms do not cancel), so the rates leg of a
/// metrics-based attribution computed with a 200bp bump must differ from the
/// default 1bp bump. With the knob inert both runs are bit-identical.
#[test]
fn rate_bump_bp_config_reaches_metrics_based_pricing() {
    let default_run = spec_with_rate_bump(None).execute().expect("default run");

    let bumped_run = spec_with_rate_bump(Some(200.0))
        .execute()
        .expect("bumped run");

    let default_rates = default_run.attribution.rates_curves_pnl.amount();
    let bumped_rates = bumped_run.attribution.rates_curves_pnl.amount();

    // USNY-adjusted semiannual USD 25,000 payments and USD 1m
    // principal. Central key-rate differences on each ACT/365F payment,
    // plus Street convexity 64.56133792 from 3.025961512% T+1 yield.
    // A cent allows for yield and sensitivity solver roundoff.
    assert!(
        (default_rates + 8_619.71000194).abs() < 0.01,
        "{default_rates}, {bumped_rates}"
    );
    assert!(
        (bumped_rates + 8_634.48164741).abs() < 0.01,
        "{bumped_rates}"
    );
}
