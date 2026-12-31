//! End-to-end integration tests for cross-factor P&L attribution.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, PnlAttribution, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::{Instrument, fixed_income::bond::Bond};
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal::Decimal;
use std::sync::Arc;
use time::macros::date;

fn build_discount_curve(id: &str, as_of: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0f64, 1.0f64),
            (
                1.0f64,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                5.0f64,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 5.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0f64,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build")
}

fn risky_zero() -> Arc<dyn Instrument> {
    let mut bond = Bond::zero_coupon(
        "ZERO",
        Money::from((1_000_000_i64, Currency::USD)),
        date!(2024 - 01 - 16),
        date!(2026 - 01 - 16),
        finstack_quant_core::math::Compounding::Continuous,
        "USD-OIS",
    )
    .unwrap();
    bond.credit_curve_id = Some("ACME-HAZ".into());
    Arc::new(bond)
}

fn build_hazard_curve(id: &str, date: Date, h: f64) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(date)
        .day_count(DayCount::Act365F)
        .knots([(1.0, h), (5.0, h)])
        .recovery_rate(0.0)
        .build()
        .unwrap()
}

#[test]
fn convertible_surfaces_credit_vol_cross_factor() {
    use super::convertible_attribution::{convertible_with_credit, market, t0};
    let instrument = convertible_with_credit();
    let opening = market(150.0);
    let closing = market(300.0).insert_price("AAPL-VOL", MarketScalar::unitless(0.26).unwrap());
    let parallel = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest::new(
            &instrument,
            &opening,
            &closing,
            t0(),
            t0(),
            &FinstackConfig::default(),
        ),
    )
    .unwrap();
    // Independent daily CRR ledger in convertible_attribution.
    // 150/300 bp × 25/26% vol gives four USD values 1045.73752242,
    // 1048.87906164, 985.21814452 and 988.64122091.
    let detail = parallel
        .cross_factor_detail
        .as_ref()
        .expect("Credit and vol");
    assert!((detail.by_pair["Credit×Vol"].amount() + 0.28153716442).abs() < 1e-8);
    assert!((detail.total.amount() + 0.28153716442).abs() < 1e-8);
    assert!((parallel.cross_factor_pnl.amount() + 0.28153716442).abs() < 1e-8);
    assert!((parallel.credit_curves_pnl.amount() + 60.23784073343).abs() < 1e-8);
    assert!((parallel.vol_pnl.amount() - 3.42307639287).abs() < 1e-8);
    assert!((parallel.total_pnl.amount() + 57.09630150498).abs() < 1e-8);
    assert!(parallel.residual.amount().abs() < 1e-8);
}

#[test]
fn single_factor_instrument_has_zero_cross_factor() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let market_t0 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t0, 0.03))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t1, 0.031))
        .expect("insert market curve");

    let deposit = Arc::new(
        Deposit::builder()
            .id(InstrumentId::new("DEP-1Y"))
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .start_date(as_of_t0)
            .maturity(as_of_t0.add_months(12).expect("valid date shift"))
            .day_count(DayCount::Act360)
            .fixed_rate_opt(Some(Decimal::ZERO))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit should build"),
    ) as Arc<dyn Instrument>;

    let attr = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &deposit,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("parallel attribution should succeed");

    assert_eq!(attr.cross_factor_pnl.amount(), 0.0);
    assert!(attr.cross_factor_detail.is_none());
}

#[test]
fn risky_zero_surfaces_rates_credit_cross_factor() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let market_t0 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t0, 0.01))
        .expect("insert market curve")
        .insert(build_hazard_curve("ACME-HAZ", as_of_t0, 0.01))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t1, 0.02))
        .expect("insert market curve")
        .insert(build_hazard_curve("ACME-HAZ", as_of_t1, 0.02))
        .expect("insert market curve");

    let instrument = risky_zero();

    let parallel = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("parallel attribution should succeed");

    let parallel_detail = parallel
        .cross_factor_detail
        .as_ref()
        .expect("parallel cross-factor detail should be present");
    // One-year zero with zero recovery. The additive interaction is
    // minus USD 1m times the product of DF and survival changes.
    assert!((parallel_detail.by_pair["Rates×Credit"].amount() + 97.04536206216).abs() < 1e-6);
    assert!((parallel_detail.total.amount() + 97.04536206216).abs() < 1e-6);
    assert!((parallel.cross_factor_pnl.amount() + 97.04536206216).abs() < 1e-6);
    assert!(parallel.residual.amount().abs() < 1e-6);
}

fn assert_policy_equivalent(left: &PnlAttribution, right: &PnlAttribution) {
    assert_eq!(left.total_pnl, right.total_pnl);
    assert_eq!(left.rates_curves_pnl, right.rates_curves_pnl);
    assert_eq!(left.credit_curves_pnl, right.credit_curves_pnl);
    assert_eq!(left.cross_factor_pnl, right.cross_factor_pnl);
    assert_eq!(left.residual, right.residual);
    assert_eq!(left.meta.num_repricings, right.meta.num_repricings);
    assert_eq!(
        left.cross_factor_detail
            .as_ref()
            .map(|detail| &detail.by_pair),
        right
            .cross_factor_detail
            .as_ref()
            .map(|detail| &detail.by_pair)
    );
}

#[test]
fn serial_execution_policy_matches_parallel_cross_factor_attribution() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let market_t0 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t0, 0.01))
        .expect("insert market curve")
        .insert(build_hazard_curve("ACME-HAZ", as_of_t0, 0.01))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(build_discount_curve("USD-OIS", as_of_t1, 0.02))
        .expect("insert market curve")
        .insert(build_hazard_curve("ACME-HAZ", as_of_t1, 0.02))
        .expect("insert market curve");

    let instrument = risky_zero();

    let parallel = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("parallel policy attribution should succeed");

    let serial = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("serial policy attribution should succeed");

    assert_policy_equivalent(&parallel, &serial);
}

#[test]
fn metrics_based_risky_zero_surfaces_rates_credit_cross_factor() {
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    let date = date!(2025 - 01 - 16);
    let market = |rate, spread| {
        let discount = build_discount_curve("USD-OIS", date, rate);
        let hazard = super::attribution_support::calibrated_hazard_curve(
            &discount,
            date,
            "ACME-HAZ",
            "ACME",
            0.0,
            CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
            &[(1, spread), (5, spread)],
        )
        .unwrap();
        MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert(hazard)
            .unwrap()
    };
    let opening = market(0.01, 100.0);
    let closing = market(0.0101, 110.0);
    let instrument = risky_zero();
    let config = FinstackConfig::default();
    let result = attribute_pnl(
        &AttributionMethod::MetricsBased,
        &AttributionRequest {
            metrics: Some(&[
                MetricId::Dv01,
                MetricId::Cs01,
                MetricId::CrossGammaRatesCredit,
            ]),
            ..AttributionRequest::new(&instrument, &opening, &closing, date, date, &config)
        },
    )
    .unwrap();
    // Independent quarterly CDS integration on ACT/360 with US
    // settlement T+3 and accrued on default. Refit zero recovery 1y
    // and 5y at each of 99/101 bp × 0.99/1.01% risk-free, then
    // mark the USD 1m claim with 338 and 27 hazard days. One bp
    // rates × ten bp credit. A microdollar covers solver roundoff.
    let detail = result
        .cross_factor_detail
        .as_ref()
        .expect("rates and credit cross-gamma");
    assert!(
        (detail.by_pair["Rates×Credit"].amount() - 0.11244236055).abs() < 1e-6,
        "{detail:?}"
    );
    assert!((detail.total.amount() - 0.11244236055).abs() < 1e-6);
    assert!((result.cross_factor_pnl.amount() - 0.11244236055).abs() < 1e-6);
}
