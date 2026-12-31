//! OAS of loans with a credit curve, and the metrics held at it.

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, FloatingRateSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::CallRateModel;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;
use rust_decimal::Decimal;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

/// One-year quarterly loan at 900 bp over a zero index, callable at par, settled
/// seven business days after trade, on a tree with one step per day.
pub(super) fn loan(quote: f64) -> TermLoan {
    let mut loan = TermLoan::builder()
        .id("TL-OAS".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(AS_OF)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::from(900),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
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
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: AS_OF,
                price_pct_of_par: 100.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .settlement_days(7)
        .attributes(Default::default())
        .build()
        .expect("loan fixture");
    let overrides = &mut loan.instrument_pricing_overrides;
    overrides.market_quotes.quoted_clean_price_pct = Some(quote);
    overrides.model_config.tree_steps = Some(356);
    overrides.model_config.hw1f_sigma = Some(0.0);
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hazard_sigma = Some(0.0);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    loan
}

/// A yearly chance of a call that does not depend on the loan's value.
pub(super) fn value_blind(mut loan: TermLoan) -> TermLoan {
    loan.instrument_pricing_overrides.model_config.call_rate = Some(CallRateModel {
        base_rate: 0.22,
        premium_scale_points: 1e12,
        discount_halving_points: 1e12,
        maturity_refinanced_share: 0.9,
    });
    loan
}

/// Flat 5% discounting, a zero index and a flat default rate with its recovery.
pub(super) fn market(hazard: f64, recovery: f64, discount_day_count: DayCount) -> MarketContext {
    let hazard = HazardCurve::flat("USD-HAZ", AS_OF, hazard, recovery, DayCount::Act365F)
        .expect("hazard curve");
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.05, discount_day_count))
        .and_then(|m| m.insert(flat_forward_curve(0.0, AS_OF, "USD-SOFR-3M")))
        .and_then(|m| m.insert(hazard))
        .expect("market")
}

pub(super) fn metrics_on(
    loan: &TermLoan,
    ids: &[MetricId],
    market: &MarketContext,
) -> Result<Vec<f64>, PricingError> {
    let result = loan.price_with_metrics(market, AS_OF, ids, PricingOptions::default())?;
    Ok(ids.iter().map(|id| result.get_measures()[id]).collect())
}

/// Metrics at a 2% default rate without recovery.
pub(super) fn metrics(loan: &TermLoan, ids: &[MetricId]) -> Result<Vec<f64>, PricingError> {
    metrics_on(loan, ids, &market(0.02, 0.0, DayCount::Act365F))
}

/// Independent day-by-day program: promised cash discounted at 5% plus the
/// quarterly spread, and a constant chance of a par call. The spread is the whole spread,
/// so neither the level of the hazard curve nor its recovery may move it. A
/// moving spread averages out here because the call ignores the loan's value.
fn assert_whole_spread(quote: f64, credit: (f64, f64, f64), oas: f64, option_value: f64) {
    let (hazard, recovery, hazard_sigma) = credit;
    let mut loan = value_blind(loan(quote));
    loan.instrument_pricing_overrides.model_config.hazard_sigma = Some(hazard_sigma);
    let solved = metrics_on(
        &loan,
        &[MetricId::Oas, MetricId::EmbeddedOptionValue],
        &market(hazard, recovery, DayCount::Act365F),
    )
    .expect("metrics");
    assert!((solved[0] - oas).abs() < 1e-9, "{solved:?}");
    assert!((solved[1] - option_value).abs() < 1e-2, "{solved:?}");
}

#[test]
fn is_the_whole_spread_at_a_fixed_default_rate() {
    assert_whole_spread(99.0, (0.02, 0.0, 0.0), 0.070_375_821_457, 167_194.347_666);
}

#[test]
fn is_the_whole_spread_at_a_moving_default_rate() {
    assert_whole_spread(
        101.0,
        (0.08, 0.4, 0.03),
        0.012_304_775_430,
        -168_497.522_898,
    );
}

/// An optimal call can only cost the lender, so it leaves less spread than the
/// 518.107399 bp of the same loan without a call at this quote.
#[test]
fn an_optimal_call_lowers_the_oas() {
    let mut callable = loan(99.0);
    let model = &mut callable.instrument_pricing_overrides.model_config;
    model.hazard_sigma = Some(0.03);
    model.tree_steps = Some(28);
    let mut never_callable = callable.clone();
    never_callable.call_schedule = None;
    let without_a_call = metrics(&never_callable, &[MetricId::Oas]).expect("OAS")[0];
    assert!(
        (without_a_call - 0.051_810_739_933).abs() < 1e-9,
        "{without_a_call}"
    );

    let with_a_call = metrics(&callable, &[MetricId::Oas]).expect("OAS")[0];
    assert!(with_a_call < without_a_call - 1e-4, "{with_a_call}");
}

/// DV01 reprices on the default model, where 40% of par is paid at default and
/// loses less to a rate rise than the promised cash. Closed form at an 8%
/// default rate. Discounting the promised cash at the whole spread instead
/// would give -918.764419.
#[test]
fn rate_risk_of_a_quoted_loan_keeps_its_default_losses() {
    let mut fixed = loan(95.0);
    fixed.call_schedule = None;
    fixed.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(9, 2),
    };
    let dv01 = metrics_on(
        &fixed,
        &[MetricId::Dv01],
        &market(0.08, 0.4, DayCount::Act365F),
    )
    .expect("DV01")[0];
    assert!((dv01 - -904.802_231_097).abs() < 1e-3, "{dv01}");
}

/// A price and the OAS solved from it are the same quote.
#[test]
fn a_price_and_its_oas_give_the_same_risk() {
    let ids = [
        MetricId::Dv01,
        MetricId::EmbeddedOptionValue,
        MetricId::CallProbability,
        MetricId::DefaultProbability,
        MetricId::ExpectedLife,
    ];
    let market = market(0.03, 0.4, DayCount::Act365F);
    let mut by_price = loan(99.0);
    let model = &mut by_price.instrument_pricing_overrides.model_config;
    model.tree_steps = Some(28);
    model.hazard_sigma = Some(0.02);
    model.call_rate = Some(CallRateModel {
        base_rate: 0.22,
        premium_scale_points: 0.5,
        discount_halving_points: 1.25,
        maturity_refinanced_share: 0.9,
    });
    let mut by_oas = by_price.clone();
    let quotes = &mut by_oas.instrument_pricing_overrides.market_quotes;
    quotes.quoted_clean_price_pct = None;
    quotes.quoted_oas = Some(metrics_on(&by_price, &[MetricId::Oas], &market).expect("OAS")[0]);

    let from_price = metrics_on(&by_price, &ids, &market).expect("risk from the price");
    let from_oas = metrics_on(&by_oas, &ids, &market).expect("risk from the OAS");
    for ((id, a), b) in ids.iter().zip(&from_price).zip(&from_oas) {
        assert!((a - b).abs() < 1e-6 * a.abs().max(1.0), "{id}: {a} vs {b}");
    }
}

/// At an OAS of 1% the loan is worth more than par if held, so the borrower
/// calls it at once whatever small rate move follows.
#[test]
fn a_loan_called_at_settlement_at_its_quoted_oas_has_no_rate_risk() {
    let mut called = loan(99.0);
    let quotes = &mut called.instrument_pricing_overrides.market_quotes;
    quotes.quoted_clean_price_pct = None;
    quotes.quoted_oas = Some(0.01);
    called.instrument_pricing_overrides.model_config.tree_steps = Some(28);
    called.settlement_days = 0;
    let dv01 = metrics(&called, &[MetricId::Dv01]).expect("DV01")[0];
    assert_eq!(dv01, 0.0);
}
