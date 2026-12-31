//! Clean price a borrower pays to prepay a term loan from its own cash.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::bond::MakeWholeSpec;
use finstack_quant_valuations_fixed_income::loan_terms::PrepaymentPurpose;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 01);

/// USD 10 million, 8% annual coupons on 30/360, due 1 January 2028.
fn loan(calls: &[(Date, f64, LoanCallType)]) -> TermLoan {
    let mut loan = TermLoan::example().expect("term loan example");
    loan.notional_limit =
        Money::from((10_000_000_i64, finstack_quant_core::currency::Currency::USD));
    loan.issue_date = ISSUE;
    loan.maturity = date!(2028 - 01 - 01);
    loan.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(8, 2),
    };
    loan.frequency = Tenor::annual();
    loan.day_count = DayCount::Thirty360;
    loan.business_day_convention = BusinessDayConvention::Unadjusted;
    loan.calendar_id = None;
    loan.amortization = finstack_quant_cashflows::builder::AmortizationSpec::None;
    loan.call_schedule = (!calls.is_empty()).then(|| LoanCallSchedule {
        calls: calls
            .iter()
            .map(|(date, price, call_type)| LoanCall {
                date: *date,
                price_pct_of_par: *price,
                call_type: call_type.clone(),
            })
            .collect(),
    });
    loan
}

/// Flat continuously compounded reference curve on ACT/365F.
fn reference(base: Date, rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-TSY", base, rate, DayCount::Act365F).expect("flat curve"))
        .expect("market")
}

fn price(
    loan: &TermLoan,
    market: &MarketContext,
    exercise: Date,
) -> finstack_quant_core::Result<Option<f64>> {
    let schedule = loan
        .raw_cashflow_schedule(market, ISSUE)
        .expect("fixed-rate schedule");
    loan.prepayment_price(&schedule, market, exercise, PrepaymentPurpose::Ordinary)
}

#[test]
fn the_provision_in_force_on_the_date_sets_the_price() {
    let stepped = loan(&[
        (date!(2025 - 07 - 01), 102.0, LoanCallType::Hard),
        (date!(2026 - 07 - 01), 101.0, LoanCallType::Hard),
        (date!(2027 - 07 - 01), 100.0, LoanCallType::Hard),
    ]);
    let market = MarketContext::new();
    for (exercise, expected) in [
        (date!(2025 - 06 - 30), None),
        (date!(2025 - 07 - 01), Some(1.02)),
        (date!(2026 - 06 - 30), Some(1.02)),
        (date!(2026 - 07 - 01), Some(1.01)),
        (date!(2027 - 07 - 01), Some(1.0)),
    ] {
        assert_eq!(
            price(&stepped, &market, exercise).expect("stated price"),
            expected,
            "{exercise}"
        );
    }
    assert_eq!(
        price(&loan(&[]), &market, ISSUE).expect("no call schedule"),
        Some(1.0)
    );
}

/// A soft-call premium is owed only when the loan is repriced.
#[test]
fn an_ordinary_prepayment_under_a_soft_call_is_at_par() {
    let soft = loan(&[(ISSUE, 101.0, LoanCallType::Soft)]);
    assert_eq!(
        price(&soft, &MarketContext::new(), date!(2025 - 03 - 31)).expect("soft call"),
        Some(1.0)
    );
}

/// References are the remaining coupons and principal discounted at the flat
/// curve plus 50 bp, continuous on ACT/365F, less the 30/360 coupon accrued on
/// the date, divided by principal. They were computed at 40 digits with
/// Python's `decimal`, outside this repository's code. For example on 1 January
/// 2026: `0.08 e^-0.045 + 1.08 e^-0.09`.
#[test]
fn a_make_whole_pays_the_reference_value_or_its_floor() {
    let make_whole = loan(&[(
        ISSUE,
        101.0,
        LoanCallType::MakeWhole(MakeWholeSpec {
            reference_curve_id: CurveId::new("USD-TSY"),
            spread_bp: 50.0,
        }),
    )]);
    let low = reference(ISSUE, 0.04);
    for (exercise, expected) in [
        (date!(2026 - 01 - 01), 1.063_525_478_639_574_4),
        (date!(2025 - 12 - 31), 1.063_384_504_736_668_2),
    ] {
        let actual = price(&make_whole, &low, exercise)
            .expect("make-whole")
            .expect("callable");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{exercise}: {actual} vs {expected}"
        );
    }
    // At 9.5% the remaining payments are worth less than the 101 floor.
    let floored = price(&make_whole, &reference(ISSUE, 0.09), date!(2026 - 01 - 01))
        .expect("floor")
        .expect("callable");
    assert!((floored - 1.01).abs() < 1e-15, "{floored}");
}

#[test]
fn a_make_whole_needs_its_reference_curve_on_the_date() {
    let make_whole = loan(&[(
        ISSUE,
        100.0,
        LoanCallType::MakeWhole(MakeWholeSpec {
            reference_curve_id: CurveId::new("USD-TSY"),
            spread_bp: 50.0,
        }),
    )]);
    let missing = price(&make_whole, &MarketContext::new(), date!(2026 - 01 - 01))
        .expect_err("no curve")
        .to_string();
    assert!(missing.contains("USD-TSY"), "{missing}");
    // A curve that starts later would otherwise be read before its first point.
    let late = price(
        &make_whole,
        &reference(date!(2026 - 06 - 01), 0.04),
        date!(2026 - 01 - 01),
    )
    .expect_err("curve starts after the prepayment")
    .to_string();
    assert!(late.contains("starts on 2026-06-01"), "{late}");
}
