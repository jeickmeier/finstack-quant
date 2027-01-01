//! Risky-callable (callable + credit curve) quoted-bond risk coverage.
//!
//! A callable bond that also carries a `credit_curve_id`, priced against a
//! `quoted_clean_price_pct`, must produce non-zero, call-aware CS01/DV01: the OAS
//! clone retains the credit tag and reprices on the two-factor `RatesCreditTree`,
//! so CS01 bumps the hazard and DV01 bumps the discount curve, both at the
//! constant calibrated OAS. This locks that (previously untested) path.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::ModelKey;
use time::macros::date;

fn build_callable_credit_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CALL-CREDIT".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("callable credit bond should build");
    bond.settlement_convention = Some(
        finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("bond_hazard_lsmc".to_string());
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 01),
            end: date!(2026 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond
}

fn build_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.91), (5.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let source = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        as_of,
        "USD-CREDIT",
        "USD-CREDIT-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    source.insert(hazard).expect("insert market curve")
}

#[test]
fn test_quoted_callable_credit_bond_risk_nonzero_and_call_aware() {
    let as_of = date!(2025 - 01 - 01);
    let market = build_market(as_of);

    // Unquoted reference: callable + credit prices on the two-factor tree at OAS=0;
    // CS01 bumps the hazard and reprices through the same tree.
    let mut unquoted = build_callable_credit_bond(as_of);
    unquoted.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.0)
        .with_hw1f_mean_reversion(0.0);
    unquoted
        .instrument_pricing_overrides
        .model_config
        .hazard_sigma = Some(0.0);
    unquoted
        .instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    let base = unquoted
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("unquoted callable-credit bond should price");
    let base_cs01 = *base.get_measures().get("cs01").unwrap();
    assert!(
        base_cs01.abs() > 1e-3,
        "sanity: unquoted callable-credit CS01 non-zero, got {base_cs01}"
    );

    // Independent dealer quote fixture, per 100 of par. The bond pays 10%
    // and is callable at par in a year. Exercise remains in the money.
    let mut quoted = build_callable_credit_bond(as_of);
    quoted.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(105.0)
        .with_hw1f_sigma(0.0)
        .with_hw1f_mean_reversion(0.0);
    quoted
        .instrument_pricing_overrides
        .model_config
        .hazard_sigma = Some(0.0);
    quoted
        .instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    let result = quoted
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Cs01,
                MetricId::BucketedCs01,
                MetricId::Dv01,
                MetricId::BucketedDv01,
                MetricId::EmbeddedOptionValue,
                MetricId::CleanPrice,
            ],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("quoted callable-credit bond should price");

    let cs01 = *result.get_measures().get("cs01").unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();
    let eov = *result.get_measures().get("embedded_option_value").unwrap();

    // Production clean prices are monetary amounts on USD 1M face.
    assert!((result.get_measures()["clean_price"] - 1_050_000.0).abs() < 0.01);

    // The embedded call is live → the option-adjusted two-factor tree is active.
    assert!(
        eov < -1e-3,
        "embedded call should be live (EmbeddedOptionValue < 0), got {eov}"
    );

    // Non-zero, correct sign (long bond: wider spread & higher rates both lower PV).
    assert!(
        cs01.abs() > 1e-3,
        "callable-credit CS01 must be non-zero, got {cs01}"
    );
    assert!(
        dv01.abs() > 1e-3,
        "callable-credit DV01 must be non-zero, got {dv01}"
    );
    assert!(cs01 < 0.0, "long-bond CS01 should be negative, got {cs01}");
    assert!(dv01 < 0.0, "long-bond DV01 should be negative, got {dv01}");

    // Bucketed metrics populated.
    let bcs = result
        .get_measures()
        .iter()
        .filter(|(k, v)| k.as_str().starts_with("bucketed_cs01::USD-CREDIT::") && v.abs() > 1e-6)
        .count();
    let bdv = result
        .get_measures()
        .iter()
        .filter(|(k, v)| k.as_str().starts_with("bucketed_dv01") && v.abs() > 1e-6)
        .count();
    assert!(bcs >= 1, "bucketed_cs01 must be populated, got {bcs}");
    assert!(bdv >= 1, "bucketed_dv01 must be populated, got {bdv}");

    // The small premium to par leaves both trades exposed to the same
    // call date and comparable credit risk.
    assert!(
        (cs01 - base_cs01).abs() < (base_cs01.abs() * 0.05 + 1.0),
        "quoted callable-credit CS01 ({cs01:.4}) should reconcile with unquoted ({base_cs01:.4})"
    );
}

#[test]
fn test_unquoted_callable_explicit_models_skip_quote_spread_dependencies() {
    let as_of = date!(2025 - 01 - 01);
    let market = build_market(as_of);
    let mut bond = build_callable_credit_bond(as_of);
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.0)
        .with_hw1f_mean_reversion(0.0);
    bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);

    let rates_credit = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Cs01,
                MetricId::BucketedCs01,
                MetricId::BucketedDv01,
            ],
            crate::instruments::test_support::credit::pricing_options()
                .with_model(ModelKey::RatesCredit),
        )
        .expect("unquoted callable RatesCredit risk should not require Z-spread");
    for metric in ["cs01", "bucketed_cs01", "bucketed_dv01"] {
        let value = rates_credit.get_measures()[metric];
        assert!(
            value.is_finite() && value.abs() > 1e-6,
            "{metric} should be finite and non-zero, got {value}"
        );
    }
    assert!(rates_credit.get_measures().iter().any(|(key, value)| {
        key.as_str().starts_with("bucketed_cs01::USD-CREDIT::") && value.abs() > 1e-6
    }));
    assert!(
        rates_credit.get_measures().iter().any(|(key, value)| {
            key.as_str().starts_with("bucketed_dv01::") && value.abs() > 1e-6
        })
    );

    // The rates-only tree requires an explicit model and a positive Hull-White pair.
    let mut tree_bond = bond;
    tree_bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03)
        .with_tree_steps(100);
    tree_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(
        finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    let tree = tree_bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("unquoted callable Tree risk should not require Z-spread");
    for metric in [MetricId::Cs01, MetricId::BucketedCs01] {
        let expected = format!("Metric '{metric}' is not applicable to instrument type 'bond'");
        let unavailable = tree_bond
            .price_with_metrics(
                &market,
                as_of,
                &[metric],
                PricingOptions::default().with_model(ModelKey::Tree),
            )
            .expect_err("the rates-only tree has no active hazard CS01 or OAS substitution");
        assert!(unavailable.to_string().contains(&expected), "{unavailable}");
    }
    let bucketed_dv01 = tree.get_measures()["bucketed_dv01"];
    assert!(bucketed_dv01.is_finite() && bucketed_dv01.abs() > 1e-6);
    assert!(
        tree.get_measures()
            .iter()
            .any(|(key, value)| key.as_str().starts_with("bucketed_dv01::") && value.abs() > 1e-6)
    );
}
