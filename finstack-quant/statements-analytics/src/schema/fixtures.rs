//! Small statement models and inputs shared by the schema examples.
//!
//! Every example is produced by running the crate's public API on one of
//! these fixtures, so a published payload is one the contract itself emitted.

use crate::analysis::{
    CorporateDcfRequest, CovenantCushionBinding, CreditMeasure, CreditReferenceValue, DcfInputs,
    DcfOptions, DcfProjection, StatementCovenantSpec, StatementValuationCut, TerminalFcffBasis,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_covenants::{
    Covenant, CovenantEngine, CovenantScope, CovenantSpec, CovenantType,
};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{
    CovenantObservationBinding, CovenantStatementUnit,
};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::{FinancialModelSpec, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use std::collections::BTreeMap;

/// A calendar date from its year, month number and day.
pub(super) fn date(year: i32, month: u8, day: u8) -> Result<Date> {
    let month = time::Month::try_from(month)
        .map_err(|error| Error::Internal(format!("example month: {error}")))?;
    Date::from_calendar_date(year, month, day)
        .map_err(|error| Error::Internal(format!("example date: {error}")))
}

/// A US dollar amount.
pub(super) fn usd(amount: f64) -> Result<Money> {
    Money::new(amount, Currency::USD)
}

/// The four quarters of 2025.
pub(super) fn quarters() -> Result<[PeriodId; 4]> {
    Ok([
        PeriodId::quarter(2025, 1)?,
        PeriodId::quarter(2025, 2)?,
        PeriodId::quarter(2025, 3)?,
        PeriodId::quarter(2025, 4)?,
    ])
}

/// Pair each 2025 quarter with a dollar amount.
pub(super) fn quarterly_usd(values: [f64; 4]) -> Result<Vec<(PeriodId, Money)>> {
    quarters()?
        .into_iter()
        .zip(values)
        .map(|(period, amount)| Ok((period, usd(amount)?)))
        .collect()
}

/// Remove the wall-clock evaluation time so the published example is stable.
pub(super) fn without_timing(mut result: StatementResult) -> StatementResult {
    result.meta.eval_time_ms = None;
    result
}

// ---------------------------------------------------------------------------
// Annual DCF: one forecast year of 100 USD free cash flow valued at 2024-12-31.
// ---------------------------------------------------------------------------

/// A one-year USD forecast of unlevered free cash flow.
pub(super) fn dcf_model() -> Result<FinancialModelSpec> {
    let forecast = PeriodId::annual(2025)?;
    let mut builder = ModelBuilder::new("dcf-example");
    builder.periods("2025..2025", None)?;
    builder.value_money("ufcf", &[(forecast, Money::from((100_i64, Currency::USD)))]);
    builder.with_meta("currency", serde_json::json!("USD"));
    builder.source_snapshot("authored-forecast-2024-12-31");
    Ok(builder.build()?)
}

/// The valuation cut shared by every DCF example.
pub(super) fn dcf_cut() -> Result<StatementValuationCut> {
    let as_of = date(2024, 12, 31)?;
    Ok(StatementValuationCut {
        as_of,
        observed_through: as_of,
        currency: Currency::USD,
    })
}

/// A 10% WACC Gordon-growth DCF with 50 USD of net debt.
pub(super) fn dcf_inputs() -> DcfInputs {
    DcfInputs {
        wacc: 0.10,
        terminal_value: TerminalValueSpec::GordonGrowth {
            stable_growth_rate: 0.02,
        },
        ufcf_node: "ufcf".to_string(),
        net_debt_override: Some(50.0),
    }
}

/// Terminal horizon at the start of 2026 with an authored 100 USD annual FCFF.
pub(super) fn dcf_projection() -> Result<DcfProjection> {
    Ok(DcfProjection {
        terminal_date: date(2026, 1, 1)?,
        normalized_annual_fcff: Some(TerminalFcffBasis::Authored {
            amount: Money::from((100_i64, Currency::USD)),
        }),
        forward_remainder_node: None,
        stable_growth_ceiling: Some(0.025),
    })
}

/// The complete corporate DCF request on [`dcf_model`].
pub(super) fn dcf_request() -> Result<CorporateDcfRequest> {
    Ok(CorporateDcfRequest {
        cut: dcf_cut()?,
        inputs: dcf_inputs(),
        projection: dcf_projection()?,
        options: DcfOptions::default(),
    })
}

/// [`dcf_model`] evaluated at the request's cut with an empty market.
pub(super) fn dcf_run() -> Result<(FinancialModelSpec, StatementResult, CorporateDcfRequest)> {
    let model = dcf_model()?;
    let request = dcf_request()?;
    let results = request.cut.evaluate(&model, None)?;
    Ok((model, results, request))
}

// ---------------------------------------------------------------------------
// Corporate borrower: quarterly revenue, EBITDA and UFCF with one senior bond.
// ---------------------------------------------------------------------------

/// Borrowing identifier of the corporate fixture's senior bond.
pub(super) const SENIOR_BOND: &str = "SENIOR-BOND";

/// A 2025 quarterly borrower with a 20m 6% senior bond maturing in 2030.
pub(super) fn corporate_model() -> Result<FinancialModelSpec> {
    let mut builder = ModelBuilder::new("corporate-example");
    builder.source_snapshot("credit-and-equity-fixture");
    builder.periods("2025Q1..Q4", None)?;
    builder.value_money(
        "revenue",
        &quarterly_usd([10_000_000.0, 10_500_000.0, 11_000_000.0, 11_500_000.0])?,
    );
    builder.compute("ebitda", "revenue * 0.25")?;
    builder.compute("ufcf", "ebitda * 0.6")?;
    let bond = Bond::builder()
        .id(InstrumentId::new(SENIOR_BOND))
        .notional(usd(20_000_000.0)?)
        .issue_date(date(2025, 1, 1)?)
        .maturity(date(2030, 1, 1)?)
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                0.06,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )?,
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            },
        )
        .build()?;
    builder.add_debt(SENIOR_BOND, FinancialStatementInstrument::Bond(bond));
    builder.with_meta("currency", serde_json::json!("USD"));
    Ok(builder.build()?)
}

/// A 40m USD appraisal matched to the Q1 close, for senior-bond loan-to-value.
pub(super) fn appraisal() -> Result<CreditReferenceValue> {
    Ok(CreditReferenceValue {
        measure: CreditMeasure::LoanToValue,
        date: date(2025, 3, 31)?,
        amount: Money::from((40_000_000_i64, Currency::USD)),
        source_id: "matched-appraisal".to_owned(),
    })
}

/// The corporate fixture's valuation cut at the start of 2025.
pub(super) fn corporate_cut() -> Result<StatementValuationCut> {
    let as_of = date(2025, 1, 1)?;
    Ok(StatementValuationCut {
        as_of,
        observed_through: as_of,
        currency: Currency::USD,
    })
}

/// A Gordon-growth DCF of the borrower's 2025 UFCF on its trailing year.
pub(super) fn corporate_dcf_request() -> Result<CorporateDcfRequest> {
    Ok(CorporateDcfRequest {
        cut: corporate_cut()?,
        inputs: DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_owned(),
            net_debt_override: Some(20_000_000.0),
        },
        projection: DcfProjection {
            terminal_date: date(2025, 12, 31)?,
            normalized_annual_fcff: Some(TerminalFcffBasis::TrailingAdditive),
            forward_remainder_node: None,
            stable_growth_ceiling: Some(0.05),
        },
        options: DcfOptions::default(),
    })
}

/// [`corporate_model`] evaluated at its cut, with capital-structure cashflows.
pub(super) fn corporate_run() -> Result<(FinancialModelSpec, StatementResult)> {
    let model = corporate_model()?;
    let cut = corporate_cut()?;
    let results = Evaluator::new().evaluate_with_market(
        &model,
        &finstack_quant_core::market_data::context::MarketContext::new(),
        cut.as_of,
        ObservationCutoff::Through(cut.observed_through),
    )?;
    Ok((model, without_timing(results)))
}

// ---------------------------------------------------------------------------
// Covenant borrower: debt, EBITDA and debt service with leverage and DSCR.
// ---------------------------------------------------------------------------

/// Publication cutoff of the covenant fixture's approved forecast.
pub(super) fn covenant_cutoff() -> Result<Date> {
    date(2024, 12, 31)
}

/// A 2025 quarterly forecast that breaches 4.0x leverage and 2.0x DSCR in Q2.
pub(super) fn covenant_model() -> Result<FinancialModelSpec> {
    let mut builder = ModelBuilder::new("covenant-example");
    builder.periods("2025Q1..Q4", None)?;
    builder.source_snapshot("approved-forecast");
    builder.value_money("debt", &quarterly_usd([300.0, 500.0, 450.0, 400.0])?);
    builder.value_money("ebitda", &quarterly_usd([100.0, 100.0, 110.0, 120.0])?);
    builder.value_money("service", &quarterly_usd([25.0, 60.0, 40.0, 35.0])?);
    builder.value_money("net_borrowing", &quarterly_usd([0.0, 200.0, -50.0, -50.0])?);
    builder.compute("leverage", "ratio(debt, ebitda)")?;
    builder.compute("dscr", "ratio(ebitda, service)")?;
    Ok(builder.build()?)
}

/// [`covenant_model`] evaluated through its publication cutoff.
pub(super) fn covenant_run() -> Result<(FinancialModelSpec, StatementResult)> {
    let model = covenant_model()?;
    let cutoff = covenant_cutoff()?;
    let results = Evaluator::new().evaluate_with_market(
        &model,
        &finstack_quant_core::market_data::context::MarketContext::new(),
        cutoff,
        ObservationCutoff::Through(cutoff),
    )?;
    Ok((model, without_timing(results)))
}

/// Quarterly maximum 4.0x leverage and minimum 2.0x DSCR maintenance tests.
pub(super) fn covenant_engine() -> CovenantEngine {
    let mut engine = CovenantEngine::default();
    engine.add_spec(
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxTotalLeverage { threshold: 4.0 },
                "max_lev",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "lev_metric",
        )
        .with_denominator_metric("ebitda_metric"),
    );
    engine.add_spec(
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinDscr { threshold: 2.0 },
                "min_dscr",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "dscr_metric",
        )
        .with_denominator_metric("service_metric"),
    );
    engine
}

/// Both maintenance covenants over Q1 (passing) and Q2 (breaching), bound to ratio and denominator nodes.
pub(super) fn covenant_spec() -> Result<StatementCovenantSpec> {
    let ratio = |node: &str| CovenantObservationBinding {
        node: node.into(),
        unit: CovenantStatementUnit::Ratio,
    };
    let money = |node: &str| CovenantObservationBinding {
        node: node.into(),
        unit: CovenantStatementUnit::Money {
            currency: Currency::USD,
        },
    };
    let [q1, q2, ..] = quarters()?;
    Ok(StatementCovenantSpec {
        scope: CovenantScope::Maintenance,
        covenant_ids: vec!["max_lev".into(), "min_dscr".into()],
        periods: vec![q1, q2],
        observed_through: covenant_cutoff()?,
        bindings: BTreeMap::from([
            ("lev_metric".into(), ratio("leverage")),
            ("ebitda_metric".into(), money("ebitda")),
            ("dscr_metric".into(), ratio("dscr")),
            ("service_metric".into(), money("service")),
        ]),
    })
}

/// Numerator and denominator nodes behind each covenant ratio.
pub(super) fn cushion_bindings() -> Vec<CovenantCushionBinding> {
    vec![
        CovenantCushionBinding {
            covenant_id: "max_lev".into(),
            numerator_node: Some("debt".into()),
            denominator_node: Some("ebitda".into()),
        },
        CovenantCushionBinding {
            covenant_id: "min_dscr".into(),
            numerator_node: Some("ebitda".into()),
            denominator_node: Some("service".into()),
        },
    ]
}

/// Take the first entry of a computed list as a component example.
pub(super) fn first<T: serde::Serialize>(
    items: &[T],
    what: &str,
) -> Result<Vec<serde_json::Value>> {
    let item = items
        .first()
        .ok_or_else(|| Error::Internal(format!("{what} example is empty")))?;
    finstack_quant_core::schema::example(item)
}
