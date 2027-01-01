//! OAS of loans the borrower can call on the settlement date.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan, TermLoanTreePricer,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

const AS_OF: Date = date!(2025 - 06 - 02);

/// USD 10 million annual 8% loan on a tree with 28 steps, callable at par.
fn loan(maturity: Date, calls: Vec<LoanCall>, friction_cents: Option<f64>) -> TermLoan {
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-LIVE-CALL"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(maturity)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        })
        .frequency(Tenor::annual())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Thirty360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::from("USD-HAZ")))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule { calls }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .expect("loan fixture");
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = Some(1);
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.04);
    model.hazard_mean_reversion = Some(0.15);
    model.call_friction_cents = friction_cents;
    loan
}

fn call(date: Date, price_pct_of_par: f64) -> LoanCall {
    LoanCall {
        date,
        price_pct_of_par,
        call_type: LoanCallType::Hard,
    }
}

fn market(rate: f64, hazard: f64, recovery: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, rate, DayCount::Act365F))
        .expect("discount curve")
        .insert(
            HazardCurve::builder("USD-HAZ")
                .base_date(AS_OF)
                .recovery_rate(recovery)
                .knots([(5.0, hazard)])
                .day_count(DayCount::Act365F)
                .build()
                .expect("hazard curve"),
        )
        .expect("hazard curve")
}

fn oas_bp(loan: &TermLoan, market: &MarketContext, quote: f64) -> finstack_quant_core::Result<f64> {
    TermLoanTreePricer.calculate_oas(loan, market, AS_OF, quote)
}

fn price_at(loan: &TermLoan, market: &MarketContext, oas_bp: f64) -> f64 {
    let mut pinned = loan.clone();
    pinned.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas_bp / 10_000.0);
    TermLoanTreePricer
        .price_callable(&pinned, market, AS_OF)
        .expect("price")
        .amount()
        / 100_000.0
}

/// The par call lapses tomorrow into a call at 200, which is never used, so
/// the held loan is a plain two-year 8% annual loan. At a quote of 100 it
/// yields its coupon, so its quarterly OAS is `4 * (1.08^0.25 - exp(0.0125))`,
/// whatever the hazard curve.
#[test]
fn a_quote_at_todays_call_price_has_the_oas_of_the_loan_held() {
    let calls = vec![call(AS_OF, 100.0), call(date!(2025 - 06 - 03), 200.0)];
    let loan = loan(date!(2027 - 06 - 02), calls, None);
    let solved = oas_bp(&loan, &market(0.05, 0.02, 0.0), 100.0).expect("OAS at the call price");
    assert!((solved - 273.923_814_706).abs() < 1e-5, "{solved}");
}

#[test]
fn oas_is_continuous_as_the_quote_reaches_a_standing_call_price() {
    let mut loan = loan(date!(2027 - 06 - 02), vec![call(AS_OF, 100.0)], None);
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = None;
    model.tree_steps = Some(28);
    let market = market(0.04, 0.08, 0.65);
    let [below, at] = [99.99, 100.0].map(|quote| oas_bp(&loan, &market, quote).expect("OAS"));
    assert!(at < below && below - at < 5.0, "{below} then {at}");
    assert!((price_at(&loan, &market, below) - 99.99).abs() < 1e-6);
    assert!((price_at(&loan, &market, at) - 100.0).abs() < 1e-6);

    let error = oas_bp(&loan, &market, 100.25)
        .expect_err("the borrower would call")
        .to_string();
    assert!(
        error.contains("needs call_rate or call_friction_cents"),
        "{error}"
    );
    assert!(error.contains("exercised today for 10000000.00"), "{error}");
}

/// Friction makes the price jump, so its OAS reproduces a quote to 5 cents.
#[test]
fn friction_reaches_quotes_above_the_call_price() {
    let mut loan = loan(date!(2027 - 06 - 02), vec![call(AS_OF, 100.0)], Some(100.0));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = None;
    model.tree_steps = Some(28);
    let market = market(0.04, 0.08, 0.65);
    for quote in [99.5, 100.0, 100.25, 100.6] {
        let solved = oas_bp(&loan, &market, quote).expect("OAS with friction");
        let repriced = price_at(&loan, &market, solved);
        assert!((repriced - quote).abs() < 0.05, "{quote}: {repriced}");
    }
    let error = oas_bp(&loan, &market, 101.5)
        .expect_err("above the call price plus friction")
        .to_string();
    assert!(error.contains("exercised today"), "{error}");
}
