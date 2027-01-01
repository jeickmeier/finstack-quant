//! DV01 (interest rate sensitivity) tests.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

#[test]
fn test_dv01_negative_for_asset() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-DV01-001".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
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
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let result = loan.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let result = result.unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();

    // Dated ACT/360 DCF at 4.99% and 5.01%, USD per bp.
    assert!((dv01 - -4529.822216).abs() < 0.01, "{dv01}");
}

#[test]
fn test_dv01_increases_with_maturity() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);

    // Short maturity loan
    let loan_short = TermLoan::builder()
        .id("TL-DV01-SHORT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2027 - 01 - 01)) // 2 years
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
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
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    // Long maturity loan
    let loan_long = TermLoan::builder()
        .id("TL-DV01-LONG".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2035 - 01 - 01)) // 10 years
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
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
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let result_short = loan_short
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_long = loan_long
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_short = *result_short.get_measures().get("dv01").unwrap();
    let dv01_long = *result_long.get_measures().get("dv01").unwrap();

    // Assert
    // Independent central DCF shocks on the two- and ten-year schedules.
    assert!((dv01_short - -1951.385249).abs() < 0.01, "{dv01_short}");
    assert!((dv01_long - -8033.742070).abs() < 0.01, "{dv01_long}");
}

#[test]
fn quoted_callable_dv01_freezes_solved_oas() {
    use finstack_quant_valuations_fixed_income::term_loan::TermLoanTreePricer;
    use finstack_quant_valuations_fixed_income::term_loan::{
        LoanCall, LoanCallSchedule, LoanCallType,
    };

    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-DV01-CALLABLE".into())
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
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .attributes(Default::default())
        .build()
        .unwrap();

    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    loan.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");
    let pricer = TermLoanTreePricer;
    let oas_bp = pricer
        .calculate_oas(&loan, &market, as_of, 90.0)
        .expect("OAS from discounted quote");
    // Independent daily ACT/365F Ho-Lee valuation from `as_of` (1,826 steps),
    // fitting the buyer claim at `as_of` to DF(as_of, T+2) * dirty_90 and
    // holding that spread fixed across central +/-1 bp rate shocks.
    assert!((oas_bp - 331.199_290_781_4).abs() < 1e-5, "{oas_bp}");

    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(90.0);
    let quoted = loan
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01, MetricId::Oas],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("quoted callable metrics");
    let dv01_quoted = *quoted.get_measures().get("dv01").unwrap();
    let oas_decimal = *quoted.get_measures().get("oas").unwrap();
    assert!(
        (oas_decimal - 0.033_119_929_078_14).abs() < 1e-9,
        "{oas_decimal}"
    );
    assert!((dv01_quoted - -3_859.096_310).abs() < 0.01, "{dv01_quoted}");

    let mut pinned = loan.clone();
    pinned
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    pinned.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.033_119_929_078_14);
    let pinned_result = pinned
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("OAS-pinned DV01");
    let dv01_pinned = *pinned_result.get_measures().get("dv01").unwrap();
    assert!((dv01_pinned - -3_859.096_310).abs() < 0.01, "{dv01_pinned}");

    let mut unquoted = loan;
    unquoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    let dv01_zero_oas = *unquoted
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("unquoted DV01")
        .get_measures()
        .get("dv01")
        .unwrap();
    assert!(
        (dv01_zero_oas - -2_916.887_686).abs() < 0.01,
        "{dv01_zero_oas}"
    );
}

#[test]
fn quoted_callable_discounting_dv01_uses_quote_spread_not_tree_oas() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::ModelKey;
    use finstack_quant_valuations_fixed_income::term_loan::{
        LoanCall, LoanCallSchedule, LoanCallType,
    };

    let as_of = date!(2025 - 01 - 01);
    let mut loan = TermLoan::builder()
        .id("TL-DV01-DISCOUNTING-QUOTE".into())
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
        .call_schedule_opt(Some(LoanCallSchedule {
            calls: vec![LoanCall {
                date: date!(2027 - 01 - 01),
                price_pct_of_par: 101.0,
                call_type: LoanCallType::Hard,
            }],
        }))
        .attributes(Default::default())
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");
    let options = PricingOptions::default().with_model(ModelKey::Discounting);

    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(90.0);
    let quoted = loan
        .price_with_metrics(&market, as_of, &[MetricId::Dv01], options.clone())
        .expect("quoted discounting DV01");
    let quoted_dv01 = quoted.get_measures()["dv01"];

    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    let unquoted = loan
        .price_with_metrics(&market, as_of, &[MetricId::Dv01], options)
        .expect("unquoted discounting DV01");
    let unquoted_dv01 = unquoted.get_measures()["dv01"];

    // Independent dated ACT/360 DCF with and without the spread
    // implied by 90 clean (340.23530644 bp added to semiannual zeros).
    // Reprice both with a +/-1 bp parallel move to the continuous curve.
    assert!((quoted_dv01 - -3903.059319).abs() < 0.01, "{quoted_dv01}");
    assert!(
        (unquoted_dv01 - -4648.584311).abs() < 0.01,
        "{unquoted_dv01}"
    );
}
