//! Student-t tranche price on four names, each large enough to exhaust the tranche.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_credit::cds_tranche::{
    CdsTranche, CdsTrancheParams, CdsTranchePricer, TrancheCopula, TrancheSchedule,
    TrancheSettlement, TrancheTerms,
};
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);
const START: Date = date!(2024 - 12 - 20);
const MATURITY: Date = date!(2029 - 12 - 31);
const INDEX: &str = "CDX.NA.IG.42";

fn hazard(id: &str, levels: [f64; 5]) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(AS_OF)
        .recovery_rate(0.40)
        .knots([1.0, 3.0, 5.0, 7.0, 10.0].into_iter().zip(levels))
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve")
}

fn market(copula: &CopulaSpec) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95),
            (3.0, 0.87),
            (5.0, 0.78),
            (7.0, 0.70),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let index_hazard = hazard(INDEX, [0.0108, 0.0133, 0.0158, 0.0192, 0.0225]);
    let correlation = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots([3.0, 7.0, 10.0, 15.0, 30.0].map(|strike| (strike, 0.25)))
        .build()
        .expect("base correlation");
    let issuers = [
        ("ISSUER-001", [0.012, 0.016, 0.020, 0.024, 0.030]),
        ("ISSUER-002", [0.01275, 0.01675, 0.02075, 0.02475, 0.03075]),
        ("ISSUER-003", [0.0135, 0.0175, 0.0215, 0.0255, 0.0315]),
        ("ISSUER-004", [0.01425, 0.01825, 0.02225, 0.02625, 0.03225]),
    ]
    .map(|(id, levels)| (id.to_string(), Arc::new(hazard(id, levels))));
    let index = CreditIndexData::builder()
        .index_credit_curve(Arc::new(index_hazard.clone()))
        .base_correlation_curve(Arc::new(correlation))
        .numeric_tranche(
            42,
            1,
            MATURITY,
            AS_OF,
            copula.fingerprint().expect("Student-t law"),
        )
        .equal_weighted(issuers.clone(), 0.40)
        .build()
        .expect("credit index");
    let named = issuers
        .into_iter()
        .try_fold(MarketContext::new(), |market, (_, curve)| {
            market.insert(curve)
        });
    named
        .and_then(|m| m.insert(discount))
        .and_then(|m| m.insert(index_hazard))
        .and_then(|m| m.insert(Arc::clone(index.base_correlation_curve())))
        .and_then(|m| m.insert_credit_index(INDEX, index))
        .expect("market")
}

/// Offline SciPy integration of the four conditional survivals gave 1,975,252.567649
/// of premium and 2,352,729.759879 of protection. Laguerre 80 by Hermite 96 and
/// Laguerre 112 by Legendre 192 on [-11, 11] agreed within 0.000001. A loss error of
/// 1e-8 on 10 million, with 1,838 days of premium at 500 bp, stays below USD 0.13.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn four_name_student_t_price_matches_an_independent_integral() {
    let copula = CopulaSpec::student_t(48.0).expect("Student-t copula");
    let notional = Money::new(10_000_000.0, Currency::USD).expect("notional");
    let params = CdsTrancheParams::gaussian(INDEX, 42, 3.0, 7.0, notional, MATURITY, 500.0)
        .and_then(|params| {
            params.with_copula(TrancheCopula::Explicit {
                spec: copula.clone(),
            })
        })
        .expect("tranche parameters");
    let mut tranche = CdsTranche::new(
        "CDX_IG42_3_7_5",
        &params,
        TrancheSchedule::Quarterly {
            first_accrual_day: START,
            calendar_id: "weekends_only".into(),
        },
        TrancheTerms {
            first_covered_day: START,
            settlement: TrancheSettlement::same_day(),
        },
        "USD-OIS",
        INDEX,
        PayReceive::Receive,
    )
    .expect("tranche");
    let market = market(&copula);
    let pricer = CdsTranchePricer::with_copula(copula).expect("pricer");

    // The daily integral needs more factor evaluations than the default limit.
    let refused = pricer
        .price_tranche(&tranche, &market, AS_OF)
        .expect_err("work above the default limit");
    assert!(
        matches!(&refused, Error::Input(InputError::SolverConvergenceFailed { reason, .. })
            if reason.contains("evaluation limit")),
        "{refused}"
    );

    tranche.settlement.limits.max_factor_evaluations = 300_000_000;
    let value = pricer
        .price_tranche(&tranche, &market, AS_OF)
        .expect("Student-t price")
        .amount();
    assert!((value + 377_477.192_230).abs() <= 0.13, "{value}");
}
