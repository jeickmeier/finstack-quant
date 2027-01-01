//! Integration tests for the corporate analysis orchestrator.
#![allow(clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::{MissingValueCheck, NonFiniteCheck};
use finstack_quant_statements::checks::{CheckSuite, PeriodScope};
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::analysis::{
    CorporateAnalysisBuilder, CorporateCreditRequest, CorporateDcfRequest, CreditMeasure,
    CreditMeasureValue, CreditReferenceValue, DcfInputs, DcfOptions, DcfProjection,
    StatementValuationCut, TerminalFcffBasis,
};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;

// ACT/360 discount curves with explicit factors at 0, 1, 5, 10 and
// 30 years from continuous zero rates. Same interpolation for both currencies.
fn discount_curve(base_date: Date, curve_id: &str, factors: [f64; 5]) -> DiscountCurve {
    DiscountCurve::builder(curve_id)
        .base_date(base_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, factors[0]),
            (1.0, factors[1]),
            (5.0, factors[2]),
            (10.0, factors[3]),
            (30.0, factors[4]),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid flat discount curve")
}

fn non_finite_suite() -> CheckSuite {
    CheckSuite::builder("corporate-test")
        .add_check(NonFiniteCheck {
            nodes: finstack_quant_statements::checks::builtins::NodeSelection::all(),
        })
        .build()
        .expect("unique check ids")
}

#[test]
fn corporate_analysis_reuses_verified_statement_run_for_equity_and_credit() {
    // Build a simple LBO model:
    // Revenue -> EBITDA -> UFCF with a bond in capital structure
    let model = {
        let mut model_builder = ModelBuilder::new("lbo-test");
        model_builder.source_snapshot("credit-and-equity-fixture");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value_money(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(10_500_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(11_000_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(11_500_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder
            .compute("ebitda", "revenue * 0.25")
            .expect("ebitda formula");
        model_builder
            .compute("ufcf", "ebitda * 0.6")
            .expect("ufcf formula");
        model_builder.value(
            "cash_observation",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(0.0),
            )],
        );
        model_builder.add_debt(
            "SENIOR-BOND",
            fixed_bond(
                "SENIOR-BOND",
                Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
                0.06,
                time::macros::date!(2025 - 01 - 01),
                time::macros::date!(2030 - 01 - 01),
                "USD-OIS",
            ),
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
    };

    let as_of = time::macros::date!(2025 - 01 - 01);
    let q1 = PeriodId::quarter(2025, 1).expect("first quarter");
    let q2 = PeriodId::quarter(2025, 2).expect("second quarter");
    let cut = StatementValuationCut {
        as_of,
        observed_through: as_of,
        currency: Currency::USD,
    };
    let dcf = CorporateDcfRequest {
        cut: cut.clone(),
        inputs: DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_owned(),
            net_debt_override: Some(20_000_000.0),
        },
        projection: DcfProjection {
            terminal_date: time::macros::date!(2025 - 12 - 31),
            normalized_annual_fcff: Some(TerminalFcffBasis::TrailingAdditive),
            forward_remainder_node: None,
            stable_growth_ceiling: Some(0.05),
        },
        options: DcfOptions::default(),
    };
    let credit = CorporateCreditRequest {
        borrowing_id: "SENIOR-BOND".to_owned(),
        periods: vec![q1, q2],
        measures: vec![CreditMeasure::LoanToValue],
        cfads_node: None,
        earnings_node: None,
        recognized_interest_node: None,
        cash_fees_node: None,
        reference_values: vec![CreditReferenceValue {
            measure: CreditMeasure::LoanToValue,
            date: time::macros::date!(2025 - 03 - 31),
            amount: Money::from((40_000_000_i64, Currency::USD)),
            source_id: "matched-appraisal".to_owned(),
        }],
    };
    let conflict = CorporateAnalysisBuilder::new(model.clone())
        .dcf(dcf.clone())
        .cut(StatementValuationCut {
            observed_through: time::macros::date!(2024 - 12 - 31),
            ..cut
        })
        .analyze()
        .expect_err("different cuts must fail");
    assert!(conflict.to_string().contains("must agree"));
    let unchecked = CorporateAnalysisBuilder::new(model.clone())
        .dcf(dcf.clone())
        .analyze()
        .expect_err("financial checks are required");
    assert!(unchecked.to_string().contains("NonFiniteCheck"));

    let incomplete_suite = CheckSuite::builder("incomplete-corporate-inputs")
        .add_check(NonFiniteCheck {
            nodes: finstack_quant_statements::checks::builtins::NodeSelection::all(),
        })
        .add_check(MissingValueCheck {
            required_nodes: vec!["cash_observation".into()],
            scope: PeriodScope::AllPeriods,
        })
        .build()
        .expect("valid suite");
    let incomplete = CorporateAnalysisBuilder::new(model.clone())
        .dcf(dcf.clone())
        .checks(incomplete_suite)
        .analyze()
        .expect_err("incomplete required checks must block equity valuation");
    assert!(
        incomplete
            .to_string()
            .contains("statement check verdict: Incomplete"),
        "{incomplete}"
    );

    let analysis = CorporateAnalysisBuilder::new(model)
        .market(MarketContext::new())
        .dcf(dcf)
        .credit(credit)
        .checks(non_finite_suite())
        .analyze()
        .expect("analysis should succeed");

    // Statement results populated
    let ebitda_q1 = analysis.statement.get(
        "ebitda",
        &PeriodId::quarter(2025, 1).expect("valid period fixture"),
    );
    assert!(ebitda_q1.is_some());
    assert!(
        (ebitda_q1.unwrap() - 2_500_000.0).abs() < 1.0,
        "EBITDA Q1 should be ~2.5M (25% of 10M), got {}",
        ebitda_q1.unwrap()
    );

    // Equity populated
    let equity = analysis.equity.as_ref().expect("equity result");
    // ACT/365.25 quarter ends, 15% revenue margin and 6.45m annual
    // terminal FCFF. USD tolerances cover reporting to cents.
    assert!((equity.enterprise_value.amount() - 80859691.98580113).abs() < 0.01);
    assert!((equity.equity_value.amount() - 60859691.98580113).abs() < 0.01);
    assert_eq!(equity.equity_value.currency(), Currency::USD);

    let report = analysis
        .credit
        .get("SENIOR-BOND")
        .expect("borrowing credit");
    let run = analysis
        .statement
        .provenance
        .as_ref()
        .expect("statement run");
    assert_eq!(report.run.run_id, run.run_id);
    assert_eq!(report.rows.len(), 2);
    assert_eq!(
        report.rows[0].reference_source_id.as_deref(),
        Some("matched-appraisal")
    );
    assert!(
        matches!(report.rows[0].value, CreditMeasureValue::Measured { ratio, .. } if (ratio - 0.5).abs() < 1e-12)
    );
    assert!(matches!(
        report.rows[1].value,
        CreditMeasureValue::Unavailable { .. }
    ));
    assert_eq!(report.coverage[0].full_path_minimum, None);
    assert_eq!(analysis.to_table().expect("credit rows").get_row_count(), 2);
}

#[test]
fn test_statement_only_no_equity_no_credit() {
    let model = {
        let mut model_builder = ModelBuilder::new("simple");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(105_000.0),
                ),
            ],
        );
        model_builder.build().expect("valid model")
    };

    let analysis = CorporateAnalysisBuilder::new(model)
        .analyze()
        .expect("should succeed");

    assert!(analysis.equity.is_none());
    assert!(analysis.credit.is_empty());
    assert!(
        analysis
            .statement
            .get(
                "revenue",
                &PeriodId::quarter(2025, 1).expect("valid period fixture")
            )
            .is_some()
    );
}

#[test]
fn test_mixed_currency_capital_structure_requires_reporting_fx() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let model = {
        let mut model_builder = ModelBuilder::new("mixed-currency");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_100_000.0),
                ),
            ],
        );
        model_builder.add_debt(
            "USD-BOND",
            fixed_bond(
                "USD-BOND",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                0.05,
                as_of,
                time::macros::date!(2030 - 01 - 01),
                "USD-OIS",
            ),
        );
        model_builder.add_debt(
            "EUR-BOND",
            fixed_bond(
                "EUR-BOND",
                Money::new(8_000_000.0, Currency::EUR).expect("valid money fixture"),
                0.04,
                as_of,
                time::macros::date!(2030 - 01 - 01),
                "EUR-OIS",
            ),
        );
        model_builder.fx_policy(finstack_quant_statements::types::CapitalFxPolicy::PeriodEnd);
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
    };

    let market = MarketContext::new()
        .insert(discount_curve(
            as_of,
            "USD-OIS",
            [
                1.0,
                0.951229424500714,
                0.7788007830714049,
                0.6065306597126334,
                0.22313016014842982,
            ],
        ))
        .expect("insert market curve")
        .insert(discount_curve(
            as_of,
            "EUR-OIS",
            [
                1.0,
                0.9704455335485082,
                0.8607079764250578,
                0.7408182206817179,
                0.4065696597405991,
            ],
        ))
        .expect("insert market curve");
    let mut evaluator = Evaluator::new();
    let result = evaluator
        .evaluate_with_market(
            &model,
            &market,
            as_of,
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("native values do not need FX");
    // Reporting currency is explicit through metadata. Without an FX matrix
    // the consolidated total is unavailable, with its reason, and unlike
    // currencies are never summed; each native total is still reported.
    let cashflows = result.cs_cashflows.as_ref().expect("capital cash flows");
    assert!(cashflows.totals.is_empty());
    for quarter in 1..=2 {
        let period = PeriodId::quarter(2025, quarter).expect("valid period fixture");
        let reason = &cashflows.consolidation_unavailable[&period];
        assert!(reason.contains("no FX matrix"), "{reason}");
        assert!(reason.contains("EUR") && reason.contains("USD"), "{reason}");
        assert!(cashflows.totals_by_currency[&Currency::EUR].contains_key(&period));
        assert!(cashflows.totals_by_currency[&Currency::USD].contains_key(&period));
    }
}

/// A fixed-rate bond from the canonical Valuations constructor (US corporate
/// conventions: semi-annual 30/360), ready to attach with `add_debt`.
fn fixed_bond(
    id: &str,
    notional: finstack_quant_core::money::Money,
    coupon_rate: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
    curve: &str,
) -> finstack_quant_statements::types::FinancialStatementInstrument {
    use finstack_quant_core::types::{CurveId, InstrumentId};
    finstack_quant_statements::types::FinancialStatementInstrument::Bond(
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new(id))
            .notional(notional)
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                    coupon_rate,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("valid cashflow spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new(curve))
            .settlement_convention(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                },
            )
            .build()
            .expect("valid bond"),
    )
}
