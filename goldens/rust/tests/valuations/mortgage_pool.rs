//! A 360-month mortgage pool at 150 PSA and 100 SDA against a Decimal ledger.

use finstack_quant_cashflows::aggregation::repayment_life;
use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_goldens::data_path;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, AssetType, DealType, NonWaterfallSource, RepLine, StandardDealParams,
    StructuredCredit, Tranche, TrancheStructure,
};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use serde::Deserialize;
use time::macros::date;

const CLOSE: Date = date!(2024 - 01 - 01);
const MATURITY: Date = date!(2054 - 01 - 01);
/// Accumulated binary64 error over 360 periods on USD 10m.
const USD_TOLERANCE: f64 = 1e-6;

#[derive(Deserialize)]
struct Ledger {
    periods: Vec<Period>,
    terminal_recoveries: Vec<Recovery>,
    principal_life_years: f64,
}

#[derive(Deserialize)]
struct Period {
    payment_date: Date,
    interest: f64,
    principal: f64,
    defaults: f64,
    recoveries: f64,
    balance: f64,
}

#[derive(Deserialize)]
struct Recovery {
    payment_date: Date,
    amount: f64,
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn tranche(id: &str, points: (f64, f64), seniority: TrancheSeniority, balance: f64) -> Tranche {
    let rate = if seniority == TrancheSeniority::Senior {
        0.05
    } else {
        0.0
    };
    Tranche::new(
        id,
        points.0,
        points.1,
        seniority,
        usd(balance),
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
        },
        MATURITY,
    )
    .expect("tranche")
}

#[test]
fn mortgage_pool_follows_the_psa_sda_ledger() {
    let json = std::fs::read_to_string(data_path("valuations/mortgage_pool.json")).expect("file");
    let ledger: Ledger = serde_json::from_str(&json).expect("valid fixture");

    let mut line = RepLine::new(
        "MORTGAGES",
        usd(10_000_000.0),
        0.06,
        MATURITY,
        DayCount::Thirty360,
        AssetType::SingleFamilyMortgage { ltv: None },
    );
    line.amortization_term_months = Some(360);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    pool.rep_lines = Some(vec![line]);
    let mut deal = StructuredCredit::new_standard(
        DealType::Rmbs,
        StandardDealParams {
            id: "MORTGAGE-TERM".into(),
            pool,
            tranches: TrancheStructure::new(vec![
                tranche("A", (0.0, 90.0), TrancheSeniority::Senior, 9_000_000.0),
                tranche("E", (90.0, 100.0), TrancheSeniority::Equity, 1_000_000.0),
            ])
            .expect("structure"),
            closing_date: CLOSE,
            maturity: MATURITY,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("deal");
    deal.fees = None;
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::psa(1.5).expect("PSA");
    deal.credit_model.default_spec = DefaultModelSpec::sda_age(1.0).expect("SDA");
    deal.credit_model.recovery_spec =
        RecoveryModelSpec::vector(vec![0.45, 0.50, 0.55, 0.60], 12).expect("severities");
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", CLOSE, 0.05, DayCount::Act365F).expect("curve"))
        .expect("market");
    let run = deal.run_simulation(&market, CLOSE).expect("simulation");

    let periods = &run.diagnostics.periods;
    assert_eq!(ledger.periods.len(), 360);
    assert_eq!(periods.len(), 360);
    for (period, row) in periods.iter().zip(&ledger.periods) {
        assert_eq!(period.payment_date, row.payment_date);
        for (field, actual, expected) in [
            ("interest", period.interest_collections, row.interest),
            ("principal", period.principal_collections, row.principal),
            ("defaults", period.defaults, row.defaults),
            ("recoveries", period.recoveries, row.recoveries),
            ("balance", period.pool_balance, row.balance),
        ] {
            assert_eq!(actual.currency(), Currency::USD);
            assert!(
                (actual.amount() - expected).abs() < USD_TOLERANCE,
                "{} {field} {actual:?} vs {expected}",
                row.payment_date
            );
        }
    }

    let last = periods.last().expect("final distribution");
    assert_eq!(last.pool_balance, usd(0.0));
    let releases: Vec<_> = last
        .non_waterfall_payments
        .iter()
        .filter(|p| p.source == NonWaterfallSource::RecoveryRelease)
        .collect();
    assert_eq!(releases.len(), ledger.terminal_recoveries.len());
    for (payment, row) in releases.into_iter().zip(&ledger.terminal_recoveries) {
        assert_eq!(payment.payment_date, row.payment_date);
        assert_eq!(payment.principal.currency(), Currency::USD);
        assert!(
            (payment.principal.amount() - row.amount).abs() < USD_TOLERANCE,
            "{} terminal recovery {payment:?} vs {}",
            row.payment_date,
            row.amount
        );
    }

    let principal = periods
        .iter()
        .map(|p| (p.payment_date, p.principal_collections));
    let life = repayment_life(principal, CLOSE, Currency::USD, false)
        .expect("valid principal ledger")
        .expect("positive repayments");
    // Sub-second differences from the Decimal ledger's cash weights.
    assert!(
        (life - ledger.principal_life_years).abs() < 1e-10,
        "principal life {life} vs {}",
        ledger.principal_life_years
    );
}
