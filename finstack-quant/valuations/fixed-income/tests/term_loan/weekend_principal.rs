//! Calls between the due date of an instalment and its payment.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use finstack_quant_valuations_test_support::test_helpers::flat_discount_curve_with_day_count;
use rust_decimal::Decimal;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 06);

/// USD 100 two-year 8% loan that repays 10% of its balance each quarter. It is
/// callable at par from Saturday 4 October, when an instalment falls due that is
/// payable on Monday.
fn loan() -> TermLoan {
    let mut loan = TermLoan::builder()
        .id("TL-WEEKEND".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 04))
        .maturity(date!(2027 - 01 - 04))
        .rate(RateSpec::Fixed { rate: 0.08 })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(Some("weekends_only".into()))
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(None)
        .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: Decimal::new(1, 1),
        })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .oid_eir_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2025 - 10 - 04),
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(0)
        .attributes(Default::default())
        .build()
        .expect("loan fixture");
    let model = &mut loan.instrument_pricing_overrides.model_config;
    // One step per day.
    model.tree_steps = Some(728);
    model.hw1f_sigma = Some(0.0);
    loan
}

fn market() -> MarketContext {
    MarketContext::new()
        .insert(flat_discount_curve_with_day_count(
            0.03,
            AS_OF,
            "USD-OIS",
            DayCount::Act365F,
        ))
        .expect("market")
}

/// Independent program: 12 on 4 April, 10.82 on 4 July and 82.656 on 4 October,
/// which is the coupon, the instalment due that day and the rest of the
/// principal. Without the instalment the price would be 95.49.
#[test]
fn a_call_still_pays_an_instalment_that_is_due() {
    let price = loan()
        .price_with_metrics(
            &market(),
            AS_OF,
            &[],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("tree price")
        .value
        .amount();
    assert!((price - 103.410_771_684_4).abs() < 1e-8, "{price}");
}

/// The same cash bought at 100 plus two days of interest.
#[test]
fn the_yield_to_call_counts_an_instalment_that_is_due() {
    let mut quoted = loan();
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let result = quoted
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::Ytc],
            PricingOptions::default(),
        )
        .expect("yield to call");
    let ytc = result.measures[&MetricId::Ytc];
    assert!((ytc - 0.082_416_467_801).abs() < 1e-8, "{ytc}");
}
