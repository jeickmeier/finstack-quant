//! Discount and upfront fees amortized and written off in `cs.*`.
//!
//! The term-loan amounts were computed at 40 digits with Python's `decimal`,
//! outside this repository's code: the effective-interest path of the loan
//! (present values at the yields of the loan funded at face and funded net, on
//! ACT/365F), spread by days between coupon dates.

use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, PeriodId, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, FacilitySelection, PaymentPriority, PrepaymentSpec, WaterfallSpec,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff};
use finstack_quant_statements::types::{AmountOrScalar, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::UpfrontFee;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations::metrics::returns::YieldBasis;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

/// Quarter `n` counted from 2025Q1 as 0.
fn quarter(n: usize) -> PeriodId {
    let year = 2025 + i32::try_from(n / 4).expect("year");
    PeriodId::quarter(year, u8::try_from(n % 4 + 1).expect("quarter")).expect("quarter")
}

/// USD 10 million, 8% annual coupons on 30/360, 2% upfront fee, due 1 January
/// 2028.
fn loan() -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.id = "TL".into();
    loan.notional_limit = usd(10_000_000);
    loan.issue_date = ISSUE;
    loan.maturity = date!(2028 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.yield_basis = YieldBasis::Act365F;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.amortization = AmortizationSpec::None;
    loan.upfront_fee = Some(UpfrontFee::Amount(usd(200_000)));
    loan.oid_eir = Some(
        finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec {
            include_fees: true,
        },
    );
    loan
}

/// Evaluate `periods` with a voluntary prepayment of each `(quarter, amount)`,
/// or without a waterfall when there is none.
fn run(
    id: &str,
    debt: FinancialStatementInstrument,
    (periods, first, count): (&str, usize, usize),
    prepayments: &[(usize, f64)],
) -> CapitalStructureCashflows {
    let mut builder = ModelBuilder::new("oid");
    builder.periods(periods, None).expect("quarters");
    let node = |amount: &dyn Fn(usize) -> f64| -> Vec<_> {
        (first..first + count)
            .map(|q| (quarter(q), AmountOrScalar::scalar(amount(q))))
            .collect()
    };
    builder.value("cash", &node(&|_| 20_000_000.0));
    builder.value(
        "request",
        &node(&|q| {
            prepayments
                .iter()
                .find(|(at, _)| *at == q)
                .map_or(0.0, |(_, amount)| *amount)
        }),
    );
    builder.add_debt(id, debt);
    if !prepayments.is_empty() {
        builder.waterfall(WaterfallSpec {
            available_cash_node: "cash".into(),
            priority_of_payments: vec![
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Amortization,
                PaymentPriority::VoluntaryPrepayment,
                PaymentPriority::Equity,
            ],
            voluntary_prepayment: Some(PrepaymentSpec {
                amount: "request".into(),
                facilities: FacilitySelection::AllEligible,
                price: None,
            }),
            ..WaterfallSpec::default()
        });
    }
    Evaluator::new()
        .evaluate_with_market(
            &builder.build().expect("model"),
            &MarketContext::new(),
            if first == 0 {
                ISSUE
            } else {
                date!(2026 - 01 - 01)
            },
            ObservationCutoff::FullSnapshot,
        )
        .expect("evaluation")
        .cs_cashflows
        .expect("capital cashflows")
}

fn read(cs: &CapitalStructureCashflows, id: &str, q: usize) -> [Money; 3] {
    let row = &cs.by_instrument[id][&quarter(q)];
    [row.oid_amortization, row.oid_write_off, row.unamortized_oid]
        .map(|amount| amount.expect("recorded"))
}

fn assert_rows(cs: &CapitalStructureCashflows, id: &str, first: usize, rows: &[[f64; 3]]) {
    for (offset, expected) in rows.iter().enumerate() {
        let actual = read(cs, id, first + offset);
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(
                (actual.amount() - expected).abs() < 0.005,
                "{}: {actual} against {expected}",
                quarter(first + offset)
            );
        }
    }
}

/// 2.5 million repaid at the close of 2025Q2 writes off a quarter of what is
/// left, and the payoff at the close of 2026Q2 writes off the rest.
#[test]
fn amortization_and_write_offs_sum_to_the_fee_after_a_part_prepayment_and_a_payoff() {
    let cs = run(
        "TL",
        FinancialStatementInstrument::TermLoan(loan()),
        ("2025Q1..2027Q4", 0, 12),
        &[(1, 2_500_000.0), (5, 7_500_000.0)],
    );
    assert_rows(
        &cs,
        "TL",
        0,
        &[
            [15_074.907_456_38, 0.0, 184_925.092_543_62],
            [15_242.406_428_11, 42_420.671_528_88, 127_262.014_586_63],
            [11_557.429_049_89, 0.0, 115_704.585_536_74],
            [11_557.429_049_89, 0.0, 104_147.156_486_86],
            [12_299.667_515_38, 0.0, 91_847.488_971_47],
            [12_436.330_487_78, 79_411.158_483_70, 0.0],
            [0.0, 0.0, 0.0],
        ],
    );
    let mut recognized = usd(0);
    for q in 0..12 {
        let [amortized, written_off, _] = read(&cs, "TL", q);
        recognized = recognized.checked_add(amortized).expect("same currency");
        recognized = recognized.checked_add(written_off).expect("same currency");
    }
    assert_eq!(recognized, usd(200_000));
}

/// Without a waterfall, a model that starts a year after issue opens on the
/// contractual balance of that date.
#[test]
fn a_seasoned_loan_opens_on_its_contractual_unamortized_balance() {
    let cs = run(
        "TL",
        FinancialStatementInstrument::TermLoan(loan()),
        ("2026Q1..2026Q4", 4, 4),
        &[],
    );
    assert_rows(
        &cs,
        "TL",
        4,
        &[
            [16_399.556_687_18, 0.0, 122_463.318_628_63],
            [16_581.773_983_70, 0.0, 105_881.544_644_93],
            [16_763.991_280_23, 0.0, 89_117.553_364_70],
            [16_763.991_280_23, 0.0, 72_353.562_084_47],
        ],
    );
}

/// The prepayment retires the balloon, so the 5 million instalment of 1 January
/// 2026 ends the loan two years early and the rest is written off with it.
#[test]
fn a_loan_that_ends_early_on_its_schedule_writes_off_the_rest() {
    let mut loan = loan();
    loan.amortization = AmortizationSpec::CustomPrincipal {
        items: vec![(date!(2026 - 01 - 01), usd(5_000_000))],
    };
    let cs = run(
        "TL",
        FinancialStatementInstrument::TermLoan(loan),
        ("2025Q1..2026Q2", 0, 6),
        &[(1, 5_000_000.0)],
    );
    let mut recognized = usd(0);
    for q in 0..6 {
        let [amortized, written_off, _] = read(&cs, "TL", q);
        recognized = recognized.checked_add(amortized).expect("same currency");
        recognized = recognized.checked_add(written_off).expect("same currency");
    }
    assert_eq!(recognized, usd(200_000));
    let [_, before, carried] = read(&cs, "TL", 3);
    assert_eq!(before, usd(0));
    assert!(carried.amount() > 0.0);
    let [amortized, written_off, left] = read(&cs, "TL", 4);
    assert_eq!((amortized, written_off, left), (usd(0), carried, usd(0)));
}

/// A 100,000 fee for a two-year commitment: 730 days, 90 of them in the first
/// quarter. Repaying the drawing leaves the commitment and its fee in place.
#[test]
fn a_revolver_spreads_its_fee_evenly_and_a_repayment_writes_nothing_off() {
    let mut revolver = RevolvingCredit::example().expect("revolver example");
    revolver.id = "RCF".into();
    revolver.commitment = usd(10_000_000);
    revolver.drawn = usd(4_000_000);
    revolver.issue_date = ISSUE;
    revolver.maturity = date!(2027 - 01 - 01);
    revolver.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(5, 2),
    };
    revolver.draw_repay_spec = DrawRepaySpec::Deterministic(Vec::new());
    revolver.fees = RevolvingCreditFees {
        upfront_fee: Some(UpfrontFee::Amount(usd(100_000))),
        ..RevolvingCreditFees::flat(0.0, 0.0, 0.0).expect("no running fees")
    };
    revolver.oid_eir = Some(
        finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec {
            include_fees: true,
        },
    );
    revolver.lc = None;
    let cs = run(
        "RCF",
        FinancialStatementInstrument::RevolvingCredit(revolver),
        ("2025Q1..2027Q1", 0, 9),
        &[(0, 4_000_000.0)],
    );
    assert_rows(
        &cs,
        "RCF",
        0,
        &[
            [12_328.767_123_29, 0.0, 87_671.232_876_71],
            [12_465.753_424_66, 0.0, 75_205.479_452_05],
        ],
    );
    assert_eq!(cs.by_instrument["RCF"][&quarter(0)].debt_balance, usd(0));
    let [_, written_off, left] = read(&cs, "RCF", 8);
    assert_eq!((written_off, left), (usd(0), usd(0)));
}

/// Discount is tracked for term loans and revolvers only; a bond reports the
/// components as not recorded rather than as zero.
#[test]
fn a_bond_does_not_record_discount_components() {
    let mut bond = Bond::example().expect("bond example");
    bond.id = "NOTES".into();
    let cs = run(
        "NOTES",
        FinancialStatementInstrument::Bond(bond),
        ("2026Q1..2026Q1", 4, 1),
        &[],
    );
    let row = &cs.by_instrument["NOTES"][&quarter(4)];
    assert_eq!(row.oid_amortization, None);
    assert_eq!(row.unamortized_oid, None);
}
