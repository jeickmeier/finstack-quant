//! Independent qualification of the capital contracts.
//!
//! Each case states an agreement and reconciles its fixed control ledger to
//! the evaluator to it period by period. The cases span dated principal and
//! arrears (STATEMENTS-CAPITAL-004), seniority and conservation (006), an
//! agreement-style excess-cash-flow sweep (007), a PIK election (008) and
//! native and consolidated reporting across dated FX (009).

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    EcfSweepSpec, EcfTerm, FacilitySelection, PaymentClassSpec, PaymentPriority, PikElectionSpec,
    PikToggleSpec, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::{
    AmountOrScalar, CapitalFxPolicy, FinancialStatementInstrument,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use time::macros::date;

const QUARTERS: usize = 8;

/// A term loan issued on 1 January 2025 that pays quarterly on the first day
/// of each quarter on 30/360, so every coupon is a quarter of the annual
/// rate on the balance held through the quarter.
fn loan(
    id: &str,
    currency: Currency,
    face: f64,
    rate: f64,
    amortization: AmortizationSpec,
) -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan");
    loan.id = id.into();
    loan.currency = currency;
    loan.notional_limit = Money::new(face, currency).expect("face");
    loan.issue_date = date!(2025 - 01 - 01);
    loan.maturity = date!(2026 - 10 - 01);
    loan.rate = RateSpec::Fixed {
        rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
    };
    loan.frequency = Tenor::quarterly();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.amortization = amortization;
    loan.coupon_type = CouponType::Cash;
    loan
}

fn periods() -> Vec<PeriodId> {
    (2025..=2026)
        .flat_map(|year| {
            (1..=4).map(move |quarter| PeriodId::quarter(year, quarter).expect("quarter"))
        })
        .collect()
}

fn series(values: [f64; QUARTERS]) -> Vec<(PeriodId, AmountOrScalar)> {
    periods()
        .into_iter()
        .zip(values)
        .map(|(period, value)| (period, AmountOrScalar::scalar(value)))
        .collect()
}

fn read(result: &StatementResult, component: &str, scope: &str, period: &PeriodId) -> f64 {
    result
        .cs_cashflows
        .as_ref()
        .expect("capital cash flows")
        .get_component(component, scope, period)
        .unwrap_or_else(|error| panic!("{component} {scope} {period}: {error}"))
}

fn close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{what}: expected {expected:.6}, got {actual:.6}"
    );
}

/// The agreement, in terms a credit agreement would use:
///
/// - Term Loan A: 100 at 8%, 5 of amortization on each payment date, senior.
/// - Term Loan B: 60 at 12%, bullet, junior. In a quarter in which liquidity
///   is below 20 the borrower elects to capitalize half of the next interest
///   period's coupon, for at least one interest period.
/// - Both mature on 1 October 2026.
/// - Each quarter the cash pool pays interest, then scheduled principal,
///   senior before junior, with unpaid amounts carried as arrears; then 50%
///   of excess cash flow, to the cent, prepays the loans at par, senior
///   first; the rest is distributed.
/// - Excess cash flow is EBITDA less cash taxes, less capital expenditure,
///   less cash interest and scheduled principal actually paid in the
///   quarter, plus asset-sale proceeds.
struct Agreement {
    pool: [f64; QUARTERS],
    ebitda: [f64; QUARTERS],
    asset_sale: [f64; QUARTERS],
    liquidity: [f64; QUARTERS],
}

const TAXES: f64 = 2.0;
const CAPEX: f64 = 3.0;
const LIQUIDITY_FLOOR: f64 = 20.0;

impl Agreement {
    fn example() -> Self {
        Self {
            // The third quarter cannot cover the senior coupon and
            // installment; the last quarter funds the maturity.
            pool: [50.0, 50.0, 3.0, 80.0, 50.0, 50.0, 50.0, 500.0],
            ebitda: [0.0, 0.0, 0.0, 60.0, 0.0, 30.0, 0.0, 0.0],
            asset_sale: [0.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0],
            liquidity: [100.0, 10.0, 100.0, 100.0, 100.0, 100.0, 100.0, 100.0],
        }
    }

    fn evaluate(&self) -> StatementResult {
        let mut builder = ModelBuilder::new("independent-ledger");
        builder.periods("2025Q1..2026Q4", None).expect("periods");
        builder.value("pool", &series(self.pool));
        builder.value("ebitda", &series(self.ebitda));
        builder.value("asset_sale", &series(self.asset_sale));
        builder.value("liquidity", &series(self.liquidity));
        builder.value("taxes", &series([TAXES; QUARTERS]));
        builder.value("capex", &series([CAPEX; QUARTERS]));
        builder.add_debt(
            "TL-A",
            FinancialStatementInstrument::TermLoan(loan(
                "TL-A",
                Currency::USD,
                100.0,
                0.08,
                AmortizationSpec::PercentOfOriginalPerPeriod {
                    fraction: Decimal::new(5, 2),
                },
            )),
        );
        builder.add_debt(
            "TL-B",
            FinancialStatementInstrument::TermLoan(loan(
                "TL-B",
                Currency::USD,
                60.0,
                0.12,
                AmortizationSpec::None,
            )),
        );
        let input = |expression: &str| EcfTerm::Input {
            expression: expression.to_string(),
        };
        builder.waterfall(WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::Sweep,
                PaymentPriority::Equity,
            ],
            available_cash_node: "pool".into(),
            payment_classes: vec![
                PaymentClassSpec {
                    id: "senior".into(),
                    rank: 0,
                    instrument_ids: vec!["TL-A".into()],
                },
                PaymentClassSpec {
                    id: "junior".into(),
                    rank: 1,
                    instrument_ids: vec!["TL-B".into()],
                },
            ],
            ecf_sweep: Some(EcfSweepSpec {
                cash_measure: "ebitda".into(),
                deductions: vec![
                    input("taxes"),
                    input("capex"),
                    EcfTerm::PaidCashInterest,
                    EcfTerm::PaidScheduledPrincipal,
                ],
                credits: vec![input("asset_sale")],
                sweep_fraction: 0.5,
                facilities: FacilitySelection::AllEligible,
                payment_lag_days: None,
                step_down: None,
                price: None,
            }),
            pik_toggle: Some(PikToggleSpec {
                liquidity_metric: "liquidity".into(),
                threshold: LIQUIDITY_FLOOR,
                elections: vec![PikElectionSpec {
                    instrument_id: "TL-B".into(),
                    pik_fraction: Decimal::new(5, 1),
                    min_coupon_periods: 1,
                    notice_days: 0,
                    pik_margin_step_bp: Decimal::ZERO,
                }],
            }),
            ..Default::default()
        });
        let model = builder.build().expect("model");
        Evaluator::new()
            .evaluate_with_market(
                &model,
                &MarketContext::new(),
                date!(2025 - 01 - 01),
                ObservationCutoff::FullSnapshot,
            )
            .expect("evaluation")
    }
}

/// A two-tranche agreement over eight quarters, with a cash shortfall, a
/// PIK election, an agreement-defined sweep and a maturity, reconciled
/// quarter by quarter to a ledger computed by hand.
#[test]
fn the_evaluator_reconciles_to_an_independent_debt_ledger() {
    let agreement = Agreement::example();
    let result = agreement.evaluate();
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    // Independently balanced USD ledger, 30/360. TL-A pays 2% and TL-B
    // pays 3% of the balance held through the prior quarter. End-of-quarter
    // sweeps affect the next accrual. Q3 2025 carries 5 of A principal
    // and 0.70 of B interest. Half the next B coupon capitalizes.
    // Sweep requests round to cents (20.80 and 12.49). The final payments
    // retire the remaining 36.71 of A and 60.90 of B, including PIK.
    // Columns below are in the same order as COMPONENTS. 1e-9 permits
    // binary conversion noise but is far below a cent.
    const COMPONENTS: [&str; 8] = [
        "interest_expense_cash",
        "interest_expense_pik",
        "interest_arrears",
        "scheduled_principal_due",
        "scheduled_principal",
        "principal_arrears",
        "sweep_prepayment",
        "debt_balance",
    ];
    #[rustfmt::skip]
    let ledger = [
        // year, quarter, loan A, loan B, cash pool, equity distribution
        (2025,1,[0.,0.,0.,0.,0.,0.,0.,100.], [0.,0.,0.,0.,0.,0.,0.,60.],50.,50.),
        (2025,2,[2.,0.,0.,5.,5.,0.,0.,95.], [1.8,0.,0.,0.,0.,0.,0.,60.],50.,41.2),
        (2025,3,[1.9,0.,0.,5.,0.,5.,0.,90.], [1.1,0.,0.7,0.,0.,0.,0.,60.],3.,0.),
        (2025,4,[1.8,0.,0.,5.,10.,0.,20.8,64.2], [1.6,0.9,0.,0.,0.,0.,0.,60.9],80.,45.8),
        (2026,1,[1.7,0.,0.,5.,5.,0.,0.,59.2], [1.827,0.,0.,0.,0.,0.,0.,60.9],50.,41.473),
        (2026,2,[1.184,0.,0.,5.,5.,0.,12.49,41.71], [1.827,0.,0.,0.,0.,0.,0.,60.9],50.,29.499),
        (2026,3,[1.084,0.,0.,5.,5.,0.,0.,36.71], [1.827,0.,0.,0.,0.,0.,0.,60.9],50.,42.089),
        (2026,4,[0.7342,0.,0.,36.71,36.71,0.,0.,0.], [1.827,0.,0.,60.9,60.9,0.,0.,0.],500.,399.8288),
    ];
    assert_eq!(cashflows.equity_distribution.len(), QUARTERS);
    assert_eq!(cashflows.available_cash.len(), QUARTERS);
    for (year, quarter, a, b, pool, distributed) in ledger {
        let period = PeriodId::quarter(year, quarter).expect("quarter");
        for (id, row) in [("TL-A", a), ("TL-B", b)] {
            for (component, expected) in COMPONENTS.into_iter().zip(row) {
                close(
                    read(&result, component, id, &period),
                    expected,
                    &format!("{period} {id} {component}"),
                );
            }
        }
        close(
            cashflows.equity_distribution[&period].amount(),
            distributed,
            &format!("{period} distribution"),
        );
        close(
            cashflows.available_cash[&period].amount(),
            pool,
            &format!("{period} available"),
        );
    }
}

/// A euro loan and a dollar loan reported in dollars while the period-close
/// rate moves: each native total stays in its own currency, and the
/// consolidated balance is the dollar balance plus the euro balance at that
/// quarter's own close.
#[test]
fn native_and_consolidated_balances_reconcile_across_dated_fx() {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
    use std::sync::Arc;

    let mut builder = ModelBuilder::new("independent-fx");
    builder.periods("2025Q1..2025Q4", None).expect("periods");
    let quarters: Vec<PeriodId> = (1..=4)
        .map(|quarter| PeriodId::quarter(2025, quarter).expect("quarter"))
        .collect();
    builder.value(
        "pool",
        &quarters
            .iter()
            .map(|period| (*period, AmountOrScalar::scalar(1_000.0)))
            .collect::<Vec<_>>(),
    );
    builder.add_debt(
        "EUR-TL",
        FinancialStatementInstrument::TermLoan(loan(
            "EUR-TL",
            Currency::EUR,
            200.0,
            0.04,
            AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(1, 1),
            },
        )),
    );
    builder.add_debt(
        "USD-TL",
        FinancialStatementInstrument::TermLoan(loan(
            "USD-TL",
            Currency::USD,
            300.0,
            0.08,
            AmortizationSpec::None,
        )),
    );
    builder.reporting_currency(Currency::USD);
    builder.fx_policy(CapitalFxPolicy::PeriodEnd);
    let model = builder.build().expect("model");

    // A different rate at each quarter's close.
    let closes = [
        (date!(2025 - 03 - 31), 1.10),
        (date!(2025 - 06 - 30), 1.20),
        (date!(2025 - 09 - 30), 1.05),
        (date!(2025 - 12 - 31), 1.15),
    ];
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 9.99)])
        .expect("fallback quote");
    let matrix = FxMatrix::new(Arc::new(provider), None);
    for (on, rate) in closes {
        matrix
            .set_quote_on(
                Currency::EUR,
                Currency::USD,
                on,
                FxConversionPolicy::PeriodEnd,
                rate,
            )
            .expect("dated quote");
    }
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new().insert_fx(Arc::new(matrix)),
            date!(2025 - 01 - 01),
            ObservationCutoff::FullSnapshot,
        )
        .expect("evaluation");
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");

    // By hand: the euro loan repays 20 on each payment date from 1 April.
    let references = [
        // EUR principal, EUR interest, USD interest, USD consolidated principal and interest
        (200.0, 0.0, 0.0, 520.0, 0.0),
        (180.0, 2.0, 6.0, 516.0, 8.4),
        (160.0, 1.8, 6.0, 468.0, 7.89),
        (140.0, 1.6, 6.0, 461.0, 7.84),
    ];
    assert_eq!(quarters.len(), references.len());
    for (index, period) in quarters.iter().enumerate() {
        let (on, rate) = closes[index];
        let (eur_balance, eur_interest, usd_interest, total_balance, total_interest) =
            references[index];
        close(
            read(&result, "interest_expense_cash", "total.EUR", period),
            eur_interest,
            "EUR interest",
        );
        close(
            read(&result, "interest_expense_cash", "total.USD", period),
            usd_interest,
            "USD interest",
        );
        close(
            read(&result, "debt_balance", "total.EUR", period),
            eur_balance,
            "EUR balance",
        );
        close(
            read(&result, "debt_balance", "total.USD", period),
            300.0,
            "USD balance",
        );
        close(
            read(&result, "debt_balance", "total", period),
            total_balance,
            "consolidated balance",
        );
        close(
            read(&result, "interest_expense_cash", "total", period),
            total_interest,
            "consolidated interest",
        );
        let record = &cashflows.fx_conversions[period][0];
        assert_eq!(
            (record.from, record.to, record.date),
            (Currency::EUR, Currency::USD, on)
        );
        close(record.rate, rate, "recorded rate");
    }
}
