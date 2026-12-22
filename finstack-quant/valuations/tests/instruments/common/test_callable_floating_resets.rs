//! Acceptance tests for path-dependent floating resets under the rates-credit
//! model.
//!
//! Stochastic factors are sampled with a deterministic seed so paired cases
//! share random numbers. Two identities anchor the tests:
//!
//! - **Payment timing**: with independent credit, a term fixing has its
//!   forward expectation when paid on index maturity. Paying it earlier
//!   introduces a convexity adjustment even without caps or floors.
//! - **Coupon optionality and correlation**. An all-in cap is
//!   a short caplet strip (PV falls as rate vol rises), an all-in floor is
//!   a long floorlet strip (PV rises), and a non-zero rate/credit
//!   correlation moves PV through the coupon/survival-discount covariance
//!   even without caps or floors.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::bond::{
    Bond, BondSettlementConvention, CallPut, CallPutSchedule, CashflowSpec,
};
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan, TermLoanTreePricer,
};
use finstack_quant_valuations::pricer::ModelKey;
use finstack_quant_valuations::results::ValuationDetails;
use rust_decimal::Decimal;
use time::macros::date;

fn as_of() -> Date {
    date!(2025 - 01 - 01)
}

fn discount_curve() -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of(),
        &[(1.0, 0.04), (5.0, 0.04), (10.0, 0.04)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn index_curve() -> ForwardCurve {
    ForwardCurve::flat(
        "USD-SOFR-3M",
        as_of(),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap()
}

fn hazard_curve() -> HazardCurve {
    HazardCurve::builder("USD-HAZ")
        .base_date(as_of())
        .recovery_rate(0.4)
        .knots([(5.0, 0.03), (10.0, 0.03)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

fn market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve())
        .expect("insert market curve")
        .insert(index_curve())
        .expect("insert market curve")
        .insert(hazard_curve())
        .expect("insert market curve")
}

/// Quarterly USD-SOFR-3M + 200 bp, with US corporate settlement.
fn credit_frn(id: &str, maturity: Date, reset_lag_days: Option<i32>) -> Bond {
    Bond::builder()
        .id(InstrumentId::new(id))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(as_of())
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::floating(
                CurveId::from("USD-SOFR-3M"),
                200.0,
                Tenor::quarterly(),
                DayCount::Act360,
                reset_lag_days,
            )
            .expect("floating coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .settlement_convention(BondSettlementConvention {
            settlement_days: 1,
            ex_coupon_calendar_id: Some("usny".into()),
            ..Default::default()
        })
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::from("USD-HAZ")))
        .build()
        .expect("credit-risky floating note")
}

/// Zero contractual reset lag. January 1 is a holiday, so the opening
/// fixing is on January 2, with the three-month index starting January 6.
fn floating_credit_bond() -> Bond {
    credit_frn("FRN-CREDIT-RESETS", date!(2030 - 01 - 01), Some(0))
}

fn with_all_in_cap(mut bond: Bond, cap_bp: i64) -> Bond {
    match &mut bond.cashflow_spec {
        CashflowSpec::Floating(fc) => {
            fc.rate_spec.all_in_cap_bp = Some(Decimal::from(cap_bp));
        }
        other => panic!("expected floating spec, got {other:?}"),
    }
    bond
}

fn with_all_in_floor(mut bond: Bond, floor_bp: i64) -> Bond {
    match &mut bond.cashflow_spec {
        CashflowSpec::Floating(fc) => {
            fc.rate_spec.all_in_floor_bp = Some(Decimal::from(floor_bp));
        }
        other => panic!("expected floating spec, got {other:?}"),
    }
    bond
}

fn price(bond: &Bond, sigma: Option<f64>, hazard_vol: Option<f64>, rho: Option<f64>) -> f64 {
    valuation(bond, &market(), sigma, hazard_vol, rho)
        .value
        .amount()
}

fn valuation(
    bond: &Bond,
    market: &MarketContext,
    sigma: Option<f64>,
    hazard_vol: Option<f64>,
    rho: Option<f64>,
) -> finstack_quant_valuations::results::ValuationResult {
    let mut bond = bond.clone();
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = sigma;
    bond.instrument_pricing_overrides.model_config.hazard_sigma = hazard_vol;
    bond.instrument_pricing_overrides
        .model_config
        .rate_credit_correlation = rho;
    finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .price_with_metrics(
            &bond,
            ModelKey::RatesCredit,
            market,
            as_of(),
            &[],
            Default::default(),
        )
        .unwrap()
}

fn check_frn_prices(
    bond: &Bond,
    market: &MarketContext,
    flat_rate_pv: f64,
    volatile_rate_pv: f64,
    max_rate_only_se: f64,
    max_credit_se: f64,
) {
    let deterministic = valuation(bond, market, Some(0.0), None, None);
    assert!(
        (deterministic.value.amount() - flat_rate_pv).abs() <= 1e-6,
        "deterministic PV {:?}, expected {flat_rate_pv}",
        deterministic.value
    );

    // Independent credit leaves the same marginal discount and survival
    // curves. Check every sampled route against its own reference and bound
    // reported MC standard error against the 20,000-path regression pin.
    for (sigma, hazard_vol, expected, max_se) in [
        (0.012, None, volatile_rate_pv, max_rate_only_se),
        (0.0, Some(0.02), flat_rate_pv, max_credit_se),
        (0.012, Some(0.02), volatile_rate_pv, max_credit_se),
    ] {
        let result = valuation(bond, market, Some(sigma), hazard_vol, None);
        let Some(ValuationDetails::MonteCarlo(details)) = &result.details else {
            panic!("stochastic floater must report Monte Carlo diagnostics");
        };
        let standard_error = details.standard_error.expect("sampling error");
        assert!(
            standard_error.is_finite() && standard_error >= 0.0 && standard_error <= max_se,
            "MC standard_error out of offline budget for sigma={sigma}, hazard_vol={hazard_vol:?}: \
             SE={standard_error} > max_se={max_se}"
        );
        let tolerance = (4.0 * standard_error).min(4.0 * max_se).max(0.05);
        assert!(
            (result.value.amount() - expected).abs() <= tolerance,
            "sigma={sigma}, hazard_vol={hazard_vol:?}, PV={:?}, expected={expected}, SE={standard_error}",
            result.value
        );
    }
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn frn_pv_reflects_term_sofr_payment_timing() {
    // SOFR and Federal Reserve dates, ACT/360 coupons.
    // The 20 payments precede their T+2 index maturities by 1 to 6 days.
    // Independent flat-rate USD PV components: coupons 252999.55412734,
    // principal 704417.85022669 and continuous recovery 50671.22567542.
    // Under the Ho-Lee payment measure the index growth factor is tilted
    // by exp(sigma² * fixing_time * index_tenor * (index_end - payment)),
    // with ACT/365F times. At 1.2% this adds USD 11.21776035 in aggregate.
    check_frn_prices(
        &floating_credit_bond(),
        &market(),
        1_008_088.630_029_46,
        1_008_099.847_789_81,
        10.0,
        350.0,
    );
}

#[test]
fn frn_pv_invariant_to_rate_vol_without_correlation() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };

    // Standard two-business-day reset lag. The first rate is known and the
    // March 28 fixing covers April 1 to July 1, paid exactly on July 1.
    let bond = credit_frn("FRN-ALIGNED", date!(2025 - 07 - 01), None);
    let market = market().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(date!(2024 - 12 - 30), 0.04)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("published term fixing"),
    );
    // Same calculation with no payment adjustment: USD 29306.95354883
    // coupons, 965883.23311618 principal, 5848.58860866 recovery.
    let reference = 1_001_038.775_273_66;
    check_frn_prices(&bond, &market, reference, reference, 1.0, 10.0);
}

/// An all-in cap makes the holder short a caplet strip: rate volatility
/// must strictly cheapen the bond. This is the coupon-level optionality the
/// deterministic projection cannot see.
#[test]
fn capped_frn_loses_value_under_rate_vol() {
    let bond = with_all_in_cap(floating_credit_bond(), 650);
    let flat = price(&bond, Some(0.0), None, None);
    let vol = price(&bond, Some(0.012), None, None);
    assert!(
        vol < flat - 50.0,
        "near-the-money all-in cap must cheapen the floater under rate vol: \
         sigma=0 -> {flat:.4}, sigma=0.012 -> {vol:.4}"
    );
}

/// An all-in floor is a long floorlet strip: rate volatility must strictly
/// richen the bond.
#[test]
fn floored_frn_gains_value_under_rate_vol() {
    let bond = with_all_in_floor(floating_credit_bond(), 600);
    let flat = price(&bond, Some(0.0), None, None);
    let vol = price(&bond, Some(0.012), None, None);
    assert!(
        vol > flat + 50.0,
        "near-the-money all-in floor must richen the floater under rate vol: \
         sigma=0 -> {flat:.4}, sigma=0.012 -> {vol:.4}"
    );
}

/// Rate/credit correlation affects both survival-weighted discounting
/// and the conditional coupon fixing. With the same reset and payment
/// dates in each scenario, reversing the correlation should put the two
/// values on opposite sides of the independent-factors price.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn correlation_moves_floating_pv() {
    let bond = floating_credit_bond();
    let independent = price(&bond, Some(0.012), Some(0.02), None);
    let positive = price(&bond, Some(0.012), Some(0.02), Some(0.4));
    let negative = price(&bond, Some(0.012), Some(0.02), Some(-0.4));

    assert!(
        (positive - independent).abs() > 1.0,
        "rho = 0.4 must move the floater: rho=0 -> {independent:.4}, \
         rho=0.4 -> {positive:.4}"
    );
    assert!(
        (negative - independent).abs() > 1.0,
        "rho = -0.4 must move the floater: rho=0 -> {independent:.4}, \
         rho=-0.4 -> {negative:.4}"
    );
    assert!(
        (positive < independent && independent < negative)
            || (negative < independent && independent < positive),
        "opposite correlations must move the floater in opposite directions: \
         rho=-0.4 -> {negative:.4}, rho=0 -> {independent:.4}, \
         rho=0.4 -> {positive:.4}"
    );
}

/// A call date strictly inside a future floating coupon period retains the
/// simulated fixing state and is exercisable under stochastic rates.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn mid_period_call_prices_with_stochastic_rates() {
    let mut bond = floating_credit_bond();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 02 - 15),
            end: date!(2027 - 02 - 15),
            price_pct_of_par: 95.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    // Deterministic rates: today's behavior, prices fine.
    let deterministic = price(&bond, Some(0.0), Some(0.02), None);
    assert!(deterministic.is_finite() && deterministic > 0.0);

    let uncallable = price(&floating_credit_bond(), Some(0.012), Some(0.02), None);
    let stochastic = price(&bond, Some(0.012), Some(0.02), None);
    assert!(
        stochastic.is_finite() && stochastic > 0.0,
        "between-reset stochastic call must produce a finite positive value: {stochastic}"
    );
    assert!(
        stochastic < uncallable - 1_000.0,
        "a binding issuer call must reduce holder value: callable={stochastic}, bullet={uncallable}"
    );
}

/// Quarterly floating term loan (SOFR + 400 bp) on the rates-credit path.
fn floating_credit_loan(coupon_type: CouponType) -> TermLoan {
    TermLoan::builder()
        .id(InstrumentId::new("TL-FLOATING-CREDIT-RESETS"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of())
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: Decimal::new(400, 0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::quarterly(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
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
        .coupon_type(coupon_type)
        .build()
        .unwrap()
}

fn price_loan(loan: &TermLoan, sigma: Option<f64>) -> finstack_quant_core::Result<f64> {
    let mut loan = loan.clone();
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = sigma;
    TermLoanTreePricer
        .price_callable(&loan, &market(), as_of())
        .map(|m| m.amount())
}

/// The term-loan tree folds projected coupons at the coupon-period
/// boundary. Its independent-factor price should be invariant to rate vol.
#[test]
fn floating_loan_pv_invariant_to_rate_vol_without_correlation() {
    let loan = floating_credit_loan(CouponType::Cash);
    let deterministic = price_loan(&loan, None).unwrap();
    let stochastic = price_loan(&loan, Some(0.012)).unwrap();
    assert!(
        (stochastic - deterministic).abs() < 0.5,
        "option-free floating loan PV must not move with rate vol at rho = 0: \
         sigma=0 -> {deterministic:.6}, sigma=0.012 -> {stochastic:.6}"
    );
}

/// A standing (effective-dated) loan call provision stays priceable under
/// stochastic rates: exercise is discretized to the floating periods'
/// reset/payment slices, and the call can only cheapen the loan relative
/// to its non-callable twin.
#[test]
fn floating_loan_standing_call_prices_under_stochastic_rates() {
    let mut callable = floating_credit_loan(CouponType::Cash);
    callable.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2027 - 01 - 01),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::Hard,
        }],
    });
    let non_callable = floating_credit_loan(CouponType::Cash);

    let callable_pv = price_loan(&callable, Some(0.012)).unwrap();
    let non_callable_pv = price_loan(&non_callable, Some(0.012)).unwrap();
    assert!(
        callable_pv.is_finite() && callable_pv > 0.0,
        "callable floating loan must price under stochastic rates"
    );
    assert!(
        callable_pv <= non_callable_pv + 1e-6,
        "the borrower's call cannot make the loan worth more to the holder: \
         callable={callable_pv:.4}, non-callable={non_callable_pv:.4}"
    );
}

/// A future floating PIK coupon capitalizes a node-dependent amount into
/// principal — path-dependent outstanding the lattice cannot carry. It must
/// fail loudly in stochastic-rate mode while deterministic-rate PIK keeps
/// pricing exactly as today.
#[test]
fn floating_pik_loan_rejected_only_under_stochastic_rates() {
    let loan = floating_credit_loan(CouponType::Pik);

    let deterministic = price_loan(&loan, None).unwrap();
    assert!(
        deterministic.is_finite() && deterministic > 0.0,
        "deterministic-rate floating PIK must keep pricing"
    );

    let err = price_loan(&loan, Some(0.012)).expect_err("stochastic-rate floating PIK");
    let msg = err.to_string();
    assert!(
        msg.contains("PIK") && msg.contains("path-dependent"),
        "error must name the PIK path-dependence: {msg}"
    );
}

/// A loan paying 400 bp over an index projected and discounted at 4% continuous,
/// quoted at 109.3, has a continuous whole spread of 186.870949 bp: the constant spread at
/// which its projected coupons and par are worth the quote at settlement.
/// Without a call neither rate volatility nor the 3% hazard curve changes it.
/// The independent program starts each index period two SOFR business days after
/// the reset date and rolls both ends over weekends, Good Friday and 4 July.
#[test]
fn floating_loan_oas_solves_under_stochastic_rates() {
    let mut loan = floating_credit_loan(CouponType::Cash);
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.012);
    model.oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
    let market = market();
    let pricer = TermLoanTreePricer;

    let clean_px = 109.3;
    let oas_bp = pricer
        .calculate_oas(&loan, &market, as_of(), clean_px)
        .unwrap();
    assert!(
        (oas_bp - 186.870_949_495).abs() < 1e-6,
        "whole spread at the quote: {oas_bp} bp"
    );
}

/// Every volatility regime prices the callable floater finitely through the
/// public config alone — including the correlated regime, whose coupons,
/// discounting, and survival all interact on the lattice.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn callable_floater_prices_in_all_regimes() {
    let mut bond = floating_credit_bond();
    // A live call struck at par-ish, on coupon dates only.
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2029 - 01 - 01),
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    for (label, sigma, hazard_vol, rho) in [
        ("zero/zero", None, None, None),
        ("nonzero/zero", Some(0.012), None, None),
        ("zero/nonzero", None, Some(0.02), None),
        ("correlated", Some(0.012), Some(0.02), Some(-0.3)),
    ] {
        let pv = price(&bond, sigma, hazard_vol, rho);
        assert!(
            pv.is_finite() && pv > 0.0,
            "{label}: callable floater must price, got {pv}"
        );
    }
}
