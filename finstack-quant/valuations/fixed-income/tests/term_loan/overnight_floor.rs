//! A floored SOFR term loan and a fully drawn revolver on the same spec pay
//! the same coupons: both honor the spec's overnight index-floor application
//! (daily by default, or once per period), and a daily floor pays at least
//! the period floor when the overnight fixings straddle zero.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;
use time::macros::date;

const ISSUE: Date = date!(2025 - 01 - 02);
const MATURITY: Date = date!(2025 - 07 - 02);
const NOTIONAL: f64 = 10_000_000.0;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

/// SOFR forwards at -1% for the first ~2.4 months, then +2%: the first
/// quarter's daily fixings straddle zero.
fn market() -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(ISSUE)
        .knots([(0.0, 1.0), (5.0, 0.860_707_976_425_057_8)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    // Kink placed on Monday 2025-03-17 (74 Act/360 days after ISSUE) so no
    // weekend observation window straddles the regime change; continuous rates
    // yield exact -1% and +2% daily simple fixings.
    let fwd = ForwardCurve::builder("USD-SOFR-OIS")
        .base_date(ISSUE)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.205_555_555_555_555_55, 1.002_057_698_266_835_2),
            (2.0, 0.966_733_604_627_493_2),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

fn spec(application: OvernightIndexConstraintApplication) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR-OIS".into(),
        forward_curve_id: "USD-SOFR-OIS".into(),
        spread_bp: Decimal::from(200),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: Some(Decimal::ZERO),
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: application,
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("usny".into()),
        compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

fn term_loan(application: OvernightIndexConstraintApplication) -> TermLoan {
    TermLoan::builder()
        .id("TL-SOFR".into())
        .currency(Currency::USD)
        .notional_limit(usd(NOTIONAL))
        .issue_date(ISSUE)
        .maturity(MATURITY)
        .rate(RateSpec::Floating(spec(application)))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(Some("usny".into()))
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .expect("term loan")
}

fn revolver(application: OvernightIndexConstraintApplication) -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("RC-SOFR".into())
        .commitment(usd(NOTIONAL))
        .drawn(usd(NOTIONAL))
        .issue_date(ISSUE)
        .maturity(MATURITY)
        .rate(RateSpec::Floating(spec(application)))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .calendar_id_opt(Some("usny".into()))
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .build()
        .expect("revolver")
}

fn coupons<T: CashflowProvider>(instrument: &T) -> Vec<(Date, f64)> {
    instrument
        .cashflow_schedule(&market(), ISSUE)
        .expect("schedule")
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect()
}

#[test]
fn term_loan_and_revolver_match_independent_floored_sofr_coupons() {
    // Independent ACT/360 compounded SOFR reference. The first 74 days
    // are negative. Daily flooring retains 16 positive days, while the
    // period floor pays only the 200 bp margin. All 91 days of Q2 are
    // positive under both conventions.
    for (application, april) in [
        (OvernightIndexConstraintApplication::Daily, 58_892.593_553),
        (OvernightIndexConstraintApplication::Period, 50_000.0),
    ] {
        for rows in [
            coupons(&term_loan(application)),
            coupons(&revolver(application)),
        ] {
            assert_eq!(rows.len(), 2, "{application:?}: {rows:?}");
            assert_eq!(rows[0].0, date!(2025 - 04 - 02));
            assert_eq!(rows[1].0, date!(2025 - 07 - 02));
            assert!(
                (rows[0].1 - april).abs() < 1e-5,
                "{application:?}: {rows:?}"
            );
            assert!(
                (rows[1].1 - 101_237.708_562).abs() < 1e-5,
                "{application:?}: {rows:?}"
            );
        }
    }
}

/// The revolver projects from the forward curve and has no fallback path:
/// an `index_tenor` or a non-default `fallback` would be silently ignored,
/// so validation rejects them.
#[test]
fn revolver_rejects_unsupported_floating_spec_fields() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let with_spec = |spec: FloatingRateSpec| {
        let mut facility = revolver(OvernightIndexConstraintApplication::Daily);
        facility.rate = RateSpec::Floating(spec);
        facility
    };
    let mut tenor = spec(OvernightIndexConstraintApplication::Daily);
    tenor.index_tenor = Some(Tenor::quarterly());
    let err = with_spec(tenor)
        .validate_invariants()
        .expect_err("index_tenor");
    assert!(err.to_string().contains("index_tenor"), "{err}");

    // The supported spec validates.
    revolver(OvernightIndexConstraintApplication::Period)
        .validate_invariants()
        .expect("supported spec");
}
