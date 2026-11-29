//! Corporate analysis on one evaluated statement run.

use crate::analysis::credit::{
    CreditContextReport, CreditContextSpec, CreditMeasure, CreditReferenceValue, credit_rows_table,
    evaluate_credit_context,
};
use crate::analysis::{
    CorporateDcfRequest, CorporateValuationResult, StatementValuationCut, evaluate_dcf_from_results,
};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_statements::checks::{CheckSuite, CheckSuiteSpec};
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff, StatementResult};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::{Error, Result};
use indexmap::IndexMap;

/// Evaluated statements and the requested valuation and credit context.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CorporateAnalysis {
    /// Statement evaluation used by every reported result.
    pub statement: StatementResult,
    /// Equity valuation when requested.
    pub equity: Option<CorporateValuationResult>,
    /// Verified credit reports in requested borrowing order.
    pub credit: IndexMap<String, CreditContextReport>,
}

impl CorporateAnalysis {
    /// Export the elected period and measure rows for every borrowing.
    ///
    /// The table includes the borrowing identifier, period, measure, status,
    /// and nullable ratio, reference source and unavailable reason.
    ///
    /// # Errors
    ///
    /// Returns an error if the export columns are inconsistent.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut borrowing_ids = Vec::new();
        let mut rows = Vec::new();
        for (borrowing_id, report) in &self.credit {
            for row in &report.rows {
                borrowing_ids.push(borrowing_id.clone());
                rows.push(row);
            }
        }
        credit_rows_table(Some(borrowing_ids), rows)
    }
}

/// One borrowing's elected periods, credit measures and source evidence.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CorporateCreditRequest {
    /// Identifier of the borrowing in the model's capital structure.
    pub borrowing_id: String,
    /// Unique reporting periods in the statement run, in display order.
    pub periods: Vec<PeriodId>,
    /// Unique verified credit measures in report order.
    pub measures: Vec<CreditMeasure>,
    /// Same-currency CFADS numerator required by each requested DSCR.
    pub cfads_node: Option<String>,
    /// Same-currency earnings numerator required for interest coverage.
    pub earnings_node: Option<String>,
    /// Borrowing-scoped recognized interest including PIK for interest coverage.
    pub recognized_interest_node: Option<String>,
    /// Borrowing-scoped cash fees for the fee-inclusive DSCR.
    pub cash_fees_node: Option<String>,
    /// Dated, borrowing-scoped valuations for the elected collateral or enterprise basis.
    #[serde(default)]
    pub reference_values: Vec<CreditReferenceValue>,
}

/// Authored requests for a single corporate statement analysis.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct CorporateAnalysisOptions {
    /// Optional dated equity valuation request. Its cut applies to the entire run.
    pub dcf: Option<CorporateDcfRequest>,
    /// Optional explicit cut for statement and credit analysis. If a DCF is also
    /// supplied, this cut must equal the DCF request's cut.
    pub cut: Option<StatementValuationCut>,
    /// Explicit borrowing-scoped credit requests. Empty omits credit analysis.
    pub credit: Vec<CorporateCreditRequest>,
    /// Checks used by the statement evaluator. DCF, credit, and capital-structure
    /// evaluation require a suite including the built-in non-finite check.
    pub check_suite: Option<CheckSuiteSpec>,
}

/// Builder for an analysis whose requested outputs share one statement run.
pub struct CorporateAnalysisBuilder {
    model: FinancialModelSpec,
    market: Option<MarketContext>,
    options: CorporateAnalysisOptions,
    check_suite: Option<CheckSuite>,
}

impl CorporateAnalysisBuilder {
    /// Evaluate only the supplied model until additional outputs are requested.
    ///
    /// # Arguments
    ///
    /// * `model` - Statement model whose values feed every requested output.
    pub fn new(model: FinancialModelSpec) -> Self {
        Self {
            model,
            market: None,
            options: CorporateAnalysisOptions::default(),
            check_suite: None,
        }
    }

    /// Supply shared market data for the statement run.
    ///
    /// # Arguments
    ///
    /// * `market` - Curves, fixings, and FX used with the elected cut.
    pub fn market(mut self, market: MarketContext) -> Self {
        self.market = Some(market);
        self
    }

    /// Set the date, visibility cutoff, and reporting currency of the run.
    ///
    /// # Arguments
    ///
    /// * `cut` - Explicit dated valuation policy, inclusive of observations
    ///   published through its observation date.
    pub fn cut(mut self, cut: StatementValuationCut) -> Self {
        self.options.cut = Some(cut);
        self
    }

    /// Include a verified DCF valuation in the analysis.
    ///
    /// # Arguments
    ///
    /// * `request` - Complete DCF assumptions, projection, and dated cut.
    pub fn dcf(mut self, request: CorporateDcfRequest) -> Self {
        self.options.dcf = Some(request);
        self
    }

    /// Include one borrowing's credit context in the analysis.
    ///
    /// # Arguments
    ///
    /// * `request` - Borrowing identity, measures, periods, and same-scope financing evidence.
    pub fn credit(mut self, request: CorporateCreditRequest) -> Self {
        self.options.credit.push(request);
        self
    }

    /// Attach the validation suite run before producing analysis results.
    ///
    /// # Arguments
    ///
    /// * `suite` - Accounting and financial checks including the built-in
    ///   non-finite check for any valuation or capital-structure analysis.
    pub fn checks(mut self, suite: CheckSuite) -> Self {
        self.check_suite = Some(suite);
        self
    }

    /// Evaluate the model once and produce each elected output.
    ///
    /// # Errors
    ///
    /// Rejects incompatible cuts, unidentified dated statement runs, duplicate
    /// borrowings, an absent required check suite, or any failed evaluation.
    pub fn analyze(self) -> Result<CorporateAnalysis> {
        let Self {
            model,
            market,
            options,
            check_suite,
        } = self;
        let CorporateAnalysisOptions {
            dcf,
            cut,
            credit,
            check_suite: check_suite_spec,
        } = options;
        let dcf_cut = dcf.as_ref().map(|request| &request.cut);
        let cut = match (cut.as_ref(), dcf_cut) {
            (Some(cut), Some(dcf_cut)) if cut != dcf_cut => {
                return Err(Error::invalid_input(
                    "Corporate analysis and DCF cuts must agree",
                ));
            }
            (cut, dcf_cut) => cut.or(dcf_cut),
        };
        if cut.is_none() && (market.is_some() || !credit.is_empty()) {
            return Err(Error::invalid_input(
                "Corporate analysis requires a dated cut for market data or credit requests",
            ));
        }
        let needs_checks = dcf.is_some() || !credit.is_empty() || model.capital_structure.is_some();
        let suite = match (check_suite, check_suite_spec) {
            (Some(suite), _) => Some(suite),
            (None, Some(spec)) => Some(spec.resolve()?),
            (None, None) => None,
        };
        if needs_checks
            && !suite
                .as_ref()
                .is_some_and(|suite| suite.check_ids().contains(&"non_finite"))
        {
            return Err(Error::invalid_input(
                "Corporate valuation and credit analysis require a CheckSuite including NonFiniteCheck",
            ));
        }
        let evaluator = Evaluator::new();
        let mut evaluator = match suite {
            Some(suite) => evaluator.with_checks(suite),
            None => evaluator,
        };
        let statement = if let Some(cut) = cut {
            let empty_market = MarketContext::new();
            let result = evaluator.evaluate_with_market(
                &model,
                market.as_ref().unwrap_or(&empty_market),
                cut.as_of,
                ObservationCutoff::Through(cut.observed_through),
            )?;
            cut.check_result(&model, &result)?;
            result
        } else {
            evaluator.evaluate(&model)?
        };
        if statement
            .check_report
            .as_ref()
            .is_some_and(|report| report.has_errors())
        {
            return Err(Error::eval(
                "Corporate analysis blocked by error-severity statement checks".to_string(),
            ));
        }

        let equity = dcf
            .as_ref()
            .map(|request| evaluate_dcf_from_results(&model, &statement, request))
            .transpose()?;
        let mut credit_reports = IndexMap::with_capacity(credit.len());
        if !credit.is_empty() {
            let (Some(cut), Some(run)) = (cut, statement.provenance.as_ref()) else {
                return Err(Error::invalid_input(
                    "Credit context requires an identified dated statement run",
                ));
            };
            for request in credit {
                let spec = CreditContextSpec {
                    borrowing_id: request.borrowing_id,
                    run_id: run.run_id.clone(),
                    currency: cut.currency,
                    periods: request.periods,
                    measures: request.measures,
                    cfads_node: request.cfads_node,
                    earnings_node: request.earnings_node,
                    recognized_interest_node: request.recognized_interest_node,
                    cash_fees_node: request.cash_fees_node,
                    reference_values: request.reference_values,
                };
                if credit_reports.contains_key(&spec.borrowing_id) {
                    return Err(Error::invalid_input(format!(
                        "Duplicate corporate credit request for borrowing '{}'",
                        spec.borrowing_id
                    )));
                }
                let report = evaluate_credit_context(&statement, &spec)?;
                credit_reports.insert(spec.borrowing_id, report);
            }
        }
        Ok(CorporateAnalysis {
            statement,
            equity,
            credit: credit_reports,
        })
    }
}

/// Evaluate one model and compute its elected DCF and borrowing reports.
///
/// # Arguments
///
/// * `model` - Statement model. Dated analysis requires an identified source snapshot.
/// * `options` - The dated cut, valuation and credit requests, and financial checks.
/// * `market` - Optional market state. A dated cut must be supplied with market data.
///
/// # Errors
///
/// Returns an error for a malformed request, mismatched cut or provenance,
/// failed financial checks, or an invalid valuation or borrowing report.
pub fn run_corporate_analysis(
    model: FinancialModelSpec,
    options: CorporateAnalysisOptions,
    market: Option<MarketContext>,
) -> Result<CorporateAnalysis> {
    CorporateAnalysisBuilder {
        model,
        market,
        options,
        check_suite: None,
    }
    .analyze()
}
