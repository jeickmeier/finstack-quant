//! Tests for term-loan metrics that are registered but were previously
//! unexercised: `all_in_rate` (borrower all-in cost) and
//! `EmbeddedOptionValue` (callability value).
//!
//! - `all_in_rate` excludes upfront fees. The fee-inclusive EIR captures them.
//! - `EmbeddedOptionValue` = P_callable − P_straight, so it is strictly
//!   negative for a callable loan and exactly zero when there is no call
//!   schedule.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

/// Build a 5Y bullet 6% fixed-rate loan, optionally with an upfront fee and/or
/// a hard call schedule.
fn term_loan(upfront_fee: Option<Money>, callable: bool) -> TermLoan {
    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-REGMETRICS".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(
            upfront_fee.map(finstack_quant_valuations_fixed_income::loan_terms::UpfrontFee::Amount),
        )
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    if callable {
        loan.call_schedule = Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        });
        loan.instrument_pricing_overrides
            .model_config
            .substeps_per_day = Some(1);
    }
    loan
}

fn market() -> MarketContext {
    let as_of = date!(2025 - 01 - 01);
    MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve")
}

fn metric(loan: &TermLoan, id: MetricId, key: &str) -> f64 {
    let as_of = date!(2025 - 01 - 01);
    *loan
        .price_with_metrics(
            &market(),
            as_of,
            std::slice::from_ref(&id),
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get(key)
        .unwrap()
}

#[test]
fn test_all_in_rate_unchanged_by_upfront_fee_oid_eir_captures_it() {
    // `all_in_rate` is a cash running-cost metric: it sums cash interest and
    // *periodic* fees over time-weighted outstanding and intentionally excludes
    // the one-time origination/upfront fee (which is dated at issue). So it is
    // unchanged by an upfront fee...
    let plain = metric(&term_loan(None, false), MetricId::AllInRate, "all_in_rate");
    assert!(
        (plain - 0.06).abs() < 1e-9,
        "all-in rate on the fee-free 6% bullet loan should equal the coupon, got {plain}"
    );
    let with_fee = metric(
        &term_loan(
            Some(Money::new(200_000.0, Currency::USD).expect("valid money fixture")),
            false,
        ),
        MetricId::AllInRate,
        "all_in_rate",
    );
    assert!(
        (with_fee - 0.06).abs() < 1e-9,
        "all_in_rate is a cash running cost and should be unchanged by an upfront fee: plain {plain}, with fee {with_fee}"
    );

    // ...whereas the fee-inclusive effective rate (IFRS-9 EIR, explicit opt-in
    // via `OidEirSpec::upfront_only()`) amortizes the upfront fee into the borrower's
    // effective cost and therefore rises above the 6% coupon.
    let mut eir_loan = term_loan(
        Some(Money::new(200_000.0, Currency::USD).expect("valid money fixture")),
        false,
    );
    eir_loan.oid_eir =
        Some(finstack_quant_valuations_fixed_income::loan_terms::OidEirSpec::upfront_only());
    let eir = metric(
        &eir_loan,
        MetricId::EffectiveInterestAdjustment,
        "oid_eir_rate",
    );
    // Independent ACT/360 XIRR against USD 9.8m net funding.
    assert!((eir - 0.065_714_602_987).abs() < 1e-9, "{eir}");
}

#[test]
fn test_oid_eir_rate_is_requestable_and_equals_the_amortization_side_output() {
    let mut loan = term_loan(
        Some(Money::new(200_000.0, Currency::USD).expect("valid money fixture")),
        false,
    );
    assert!(loan.oid_eir.is_none());
    // Rec 06: `integral_fees` defaults to empty, so an omitted spec excludes the upfront fee.
    let default_total = metric(&loan, MetricId::OidEirRate, "effective_interest_adjustment");
    assert!(
        default_total.abs() < 0.01,
        "default empty integral_fees should exclude upfront fee, got {default_total}"
    );
    loan.oid_eir =
        Some(finstack_quant_valuations_fixed_income::loan_terms::OidEirSpec::upfront_only());
    let direct = metric(&loan, MetricId::OidEirRate, "oid_eir_rate");
    let via_amortization = metric(&loan, MetricId::EffectiveInterestAdjustment, "oid_eir_rate");
    assert!((direct - 0.065_714_602_987).abs() < 1e-9, "{direct}");
    assert!(
        (via_amortization - 0.065_714_602_987).abs() < 1e-9,
        "{via_amortization}"
    );

    // One solve fills both, so the amortization is already there on a
    // rate-only request and the registry does not run its calculator.
    let total_on_rate_request =
        metric(&loan, MetricId::OidEirRate, "effective_interest_adjustment");
    let total_requested = metric(
        &loan,
        MetricId::EffectiveInterestAdjustment,
        "effective_interest_adjustment",
    );
    // The entire USD 200,000 upfront fee amortizes over this bullet loan.
    assert!(
        (total_on_rate_request - 200_000.0).abs() < 0.01,
        "{total_on_rate_request}"
    );
    assert!(
        (total_requested - 200_000.0).abs() < 0.01,
        "{total_requested}"
    );
}

#[test]
fn oid_eir_rows_use_the_act360_clock_and_net_funding() -> finstack_quant_core::Result<()> {
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_valuations_core::metrics::returns::YieldBasis;
    use finstack_quant_valuations_fixed_income::loan_quotes::oid_eir_schedule_from_flows;

    let start = date!(2025 - 01 - 01);
    let first = date!(2025 - 06 - 30);
    let maturity = date!(2025 - 12 - 27);
    let usd = Currency::USD;
    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(first, None, Money::new(1.0, usd)?, CFKind::Fixed, 0.5, None)
                .build()?,
            CashFlowParams::new(
                maturity,
                None,
                Money::new(1.0, usd)?,
                CFKind::Fixed,
                0.5,
                None,
            )
            .build()?,
            CashFlowParams::new(
                maturity,
                None,
                Money::new(108.2, usd)?,
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal(Money::new(-108.2, usd)?, maturity)
            .build()?,
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: start,
            balance: finstack_quant_core::money::Money::new(108.2, usd)?,
            through_date: maturity,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )?;
    // Exact two-period ledger in dollars. Net lender funding 100, interest
    // 5 and 5.20, coupons 1 and 1, principal 108.20. A half-year yield of
    // 5% gives 10.25% effective on the 360-day clock.
    let eir = oid_eir_schedule_from_flows(
        &schedule,
        &[(start, 8.2)],
        Some((start, -108.2)),
        YieldBasis::Act360,
        usd,
        &finstack_quant_valuations_fixed_income::loan_terms::OidEirSpec::upfront_only(),
        finstack_quant_valuations_fixed_income::loan_quotes::DEFAULT_EIR_TERMINAL_TOLERANCE,
    )?;
    assert!((eir.effective_rate - 0.1025).abs() < 1e-10);
    assert_eq!(eir.periods.len(), 2);
    for (row, (date, amortization, balance)) in eir
        .periods
        .iter()
        .zip([(first, 4.0, 104.0), (maturity, 4.2, 0.0)])
    {
        assert_eq!(row.date, date);
        assert_eq!(row.closing_balance.currency(), usd);
        assert!((row.oid_amortization.amount() - amortization).abs() < 1e-8);
        assert!((row.closing_balance.amount() - balance).abs() < 1e-8);
    }
    Ok(())
}

#[test]
fn test_embedded_option_value_zero_for_non_callable() {
    let loan = term_loan(None, false);
    let eov = metric(
        &loan,
        MetricId::EmbeddedOptionValue,
        "embedded_option_value",
    );

    assert_eq!(
        eov, 0.0,
        "a non-callable loan must have zero embedded option value, got {eov}"
    );
}

#[test]
fn test_embedded_option_value_negative_for_callable() {
    let loan = term_loan(None, true);
    let eov = metric(
        &loan,
        MetricId::EmbeddedOptionValue,
        "embedded_option_value",
    );

    // Independent daily ACT/365F Ho-Lee rollback from `as_of` at zero spread.
    assert!((eov - -245_643.809_585).abs() < 0.01, "{eov}");
}

#[test]
fn oas_and_eov_match_independent_callable_loan_values() {
    use finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;

    let as_of = date!(2025 - 01 - 01);
    let mut loan = term_loan(None, true);
    loan.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
    let market = market();
    let pricer = TermLoanTreePricer;
    let oas_bp = pricer
        .calculate_oas(&loan, &market, as_of, 95.0)
        .expect("OAS from discounted quote");
    // Independent daily binomial Ho-Lee grid from `as_of` (1,826 steps), 1%
    // normal volatility, ACT/365F cosh normalization and effective-dated hard
    // call at 101. The 95 clean quote is fitted at `as_of` against DF(as_of, T+2).
    assert!((oas_bp - 199.297_213_719_4).abs() < 1e-5, "{oas_bp}");

    loan.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.005);
    let priced = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Oas, MetricId::EmbeddedOptionValue],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("quoted-OAS metrics");
    let oas_decimal = *priced.get_measures().get("oas").unwrap();
    let eov = *priced.get_measures().get("embedded_option_value").unwrap();
    assert_eq!(oas_decimal, 0.005);
    assert!((eov - -169_493.990_940).abs() < 0.01, "{eov}");

    let pv_callable = pricer
        .price_callable(&loan, &market, as_of)
        .expect("callable at quoted OAS")
        .amount();
    let mut straight = term_loan(None, false);
    straight.instrument_pricing_overrides.model_config =
        loan.instrument_pricing_overrides.model_config;
    straight
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas = Some(0.005);
    let pv_straight = pricer
        .price_callable(&straight, &market, as_of)
        .expect("straight at quoted OAS")
        .amount();
    assert!(
        (pv_callable - 10_017_863.230_517).abs() < 0.01,
        "{pv_callable}"
    );
    assert!(
        (pv_straight - 10_187_357.221_458).abs() < 0.01,
        "{pv_straight}"
    );
}

#[test]
fn tree_only_option_metrics_reject_discounting_model() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let as_of = date!(2025 - 01 - 01);
    let mut loan = term_loan(None, true);
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(95.0);
    let market = market();
    let options = PricingOptions::default().with_model(ModelKey::Discounting);

    for metric in [MetricId::Oas, MetricId::EmbeddedOptionValue] {
        let error = loan
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&metric),
                options.clone(),
            )
            .expect_err("tree-only option metric must reject discounting");
        assert!(
            error.to_string().contains("require the Tree model"),
            "unexpected {metric} error: {error}"
        );
    }
}
