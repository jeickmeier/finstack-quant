//! Pre-built check suites for common financial model patterns.
//!
//! Each factory reads standard taxonomy items from the model by id and
//! returns a ready-to-run [`CheckSuite`]. A check whose items the model
//! lacks stays in the suite as a placeholder that names what is missing and
//! reports `incomplete` for a core check and `unevaluated` for any other, so a report always lists every check of its suite.

use finstack_quant_statements::checks::builtins::{
    BalanceSheetArticulation, CashReconciliation, MissingValueCheck, NodeSelection, NonFiniteCheck,
    RetainedEarningsReconciliation,
};
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckFinding, CheckResult, CheckSuite, CheckSuiteBuilder,
    PeriodScope, Severity, SignConventionPolicy,
};

use finstack_quant_statements::types::{FinancialModelSpec, NodeId};

use super::consistency::{EffectiveTaxRateCheck, GrowthRateConsistency, WorkingCapitalConsistency};
use super::credit::coverage::TtmCoverageFloorCheck;
use super::credit::{
    CoverageFloorCheck, FcfSignCheck, LeverageRangeCheck, LiquidityRunwayCheck, TrendCheck,
};
use super::policy::STANDARD_ITEMS;
use super::reconciliation::{
    CapexReconciliation, DepreciationReconciliation, DividendReconciliation, DividendsPayable,
    InterestExpenseReconciliation,
};
use super::{CreditPolicy, ThreeStatementPolicy, TrendDirection};

/// A check the suite could not run, with one finding saying why. A core
/// check reports `incomplete`, and so does the suite; any other reports
/// `unevaluated` and leaves the suite verdict unaffected.
struct Skipped {
    check: Box<dyn Check>,
    reason: String,
    missing: Vec<NodeId>,
    /// Whether the suite verdict depends on this check.
    core: bool,
}

impl Check for Skipped {
    fn id(&self) -> &str {
        self.check.id()
    }

    fn name(&self) -> &str {
        self.check.name()
    }

    fn category(&self) -> CheckCategory {
        self.check.category()
    }

    fn execute(&self, _context: &CheckContext) -> finstack_quant_statements::Result<CheckResult> {
        // A core check that cannot run is missing coverage: the suite is
        // incomplete. Any other is listed and leaves the verdict alone.
        let finding = CheckFinding {
            check_id: self.id().to_string(),
            severity: if self.core {
                Severity::Warning
            } else {
                Severity::Info
            },
            message: format!("{} skipped: {}", self.name(), self.reason),
            period: None,
            materiality: None,
            nodes: self.missing.clone(),
            comparison: None,
            coverage: self.core,
        };
        Ok(CheckResult::new(self, 0, vec![finding], Vec::new()))
    }
}

/// The standard items a model defines, and the suite under construction.
struct SuiteItems<'a> {
    model: &'a FinancialModelSpec,
    builder: CheckSuiteBuilder,
}

impl SuiteItems<'_> {
    fn has(&self, item: &str) -> bool {
        self.model.nodes.contains_key(item)
    }

    /// `item` as a node id when the model defines it.
    fn optional(&self, item: &str) -> Option<NodeId> {
        self.has(item).then(|| NodeId::new(item))
    }

    /// Add a core check of the suite: one that cannot run makes the suite
    /// incomplete.
    fn add_core(&mut self, check: impl Check + 'static, needs: &[&str], blocked: Option<&str>) {
        self.add_as(check, needs, blocked, true);
    }

    /// Add `check`, or its placeholder when the model lacks one of `needs`
    /// or `blocked` gives another reason it cannot run. The placeholder is
    /// unevaluated and does not change the suite verdict.
    fn add(&mut self, check: impl Check + 'static, needs: &[&str], blocked: Option<&str>) {
        self.add_as(check, needs, blocked, false);
    }

    fn add_as(
        &mut self,
        check: impl Check + 'static,
        needs: &[&str],
        blocked: Option<&str>,
        core: bool,
    ) {
        let missing: Vec<NodeId> = needs
            .iter()
            .filter(|item| !self.has(item))
            .map(|item| NodeId::new(*item))
            .collect();
        let reason = if missing.is_empty() {
            blocked.map(str::to_string)
        } else {
            let ids: Vec<String> = missing.iter().map(|id| format!("'{id}'")).collect();
            Some(format!("the model has no {}", ids.join(", ")))
        };
        let builder = std::mem::replace(&mut self.builder, CheckSuite::builder(""));
        self.builder = match reason {
            None => builder.add_check(check),
            Some(reason) => builder.add_check(Skipped {
                check: Box::new(check),
                reason,
                missing,
                core,
            }),
        };
    }
}

fn node(item: &str) -> NodeId {
    NodeId::new(item)
}

/// Effective-tax-rate band outside which the suite raises an informational
/// finding. Widened beyond any single jurisdiction's statutory rate so that it
/// flags model errors — a negative provision on positive pre-tax income, or a
/// rate no jurisdiction levies — rather than opining on tax planning.
const ETR_PLAUSIBLE_RANGE: (f64, f64) = (0.0, 0.50);

/// Period-over-period growth bounds for the plausibility sweep.
///
/// Deliberately wide: the purpose is catching mechanical model faults (unit
/// errors, dropped links, sign flips), not judging whether a forecast is
/// ambitious. A doubling or a halving in one period clears the bar for review.
const MAX_PERIOD_GROWTH: f64 = 1.00;
const MAX_PERIOD_DECLINE: f64 = -0.50;

/// Liquidity-runway thresholds in months. The warning level matches the
/// twelve-month horizon over which going-concern is conventionally assessed;
/// the error level marks runway short enough to be an immediate credit event.
const RUNWAY_WARN_MONTHS: f64 = 12.0;
const RUNWAY_ERROR_MONTHS: f64 = 6.0;

// Three-statement suite

/// Build a check suite for a three-statement financial model.
///
/// The suite reads standard taxonomy items from the model by id. Every
/// check below is always in the suite. The first three are the core of a
/// three-statement review: one that cannot run, for a missing item or a
/// missing dated opening, makes the suite `incomplete`. Any other check
/// that cannot run reports `unevaluated` with an informational finding
/// saying why, and does not change the suite verdict.
///
/// - **BalanceSheetArticulation**: `total_assets`, `total_liabilities`,
///   `total_equity`.
/// - **RetainedEarningsReconciliation**: `retained_earnings`, `net_income`
///   and `policy.opening_retained_earnings`; less `dividends_declared`.
///   When the model reports cash `dividends`, the declared figure is required.
/// - **CashReconciliation**: `cash`, `net_change_in_cash` and
///   `policy.opening_cash`; `cfo`, `cfi` and `cff` when the model has all
///   three.
/// - **DepreciationReconciliation**: `ppe`, `depreciation` and
///   `ppe_additions`. Total CapEx is not a substitute for PP&E additions.
/// - **CapexReconciliation**: `capex` and at least one of `ppe_additions`
///   and `intangible_additions`.
/// - **DividendReconciliation**: `dividends` against `dividends_declared`,
///   bridged by the movement in `dividends_payable` when the model has it;
///   its first period also needs `policy.opening_dividends_payable`.
/// - **InterestExpenseReconciliation**: `interest_expense` against the
///   interest the model's capital structure earned in the period
///   (`cs.interest_expense.total` plus the change in interest earned and
///   unpaid); needs a capital structure.
/// - **WorkingCapitalConsistency**: `change_in_working_capital` against the
///   movement in `accounts_receivable` plus `inventory` (when the model has
///   it) less `accounts_payable`.
/// - **EffectiveTaxRateCheck**: `tax_expense`, `ebt`; informational only.
/// - **GrowthRateConsistency** and **NonFiniteCheck** over every standard
///   item the model defines.
/// - **MissingValueCheck** over `cash`, `retained_earnings` and
///   `net_income`, those the model defines.
///
/// # Arguments
///
/// * `model` - The model the suite will run on. A standard item is read
///   when the model has a node of its id, whether imported through a source
///   mapping, derived from the taxonomy or defined directly.
/// * `policy` - Dated opening balances for the two roll-forwards and the
///   comparison policy. Nothing in it names a node.
pub fn three_statement_checks(
    model: &FinancialModelSpec,
    policy: ThreeStatementPolicy,
) -> finstack_quant_statements::Result<CheckSuite> {
    let mut suite = SuiteItems {
        model,
        builder: CheckSuite::builder("Three-Statement Checks")
            .description("Structural and data-quality checks for a three-statement model"),
    };

    suite.add_core(
        BalanceSheetArticulation {
            assets_nodes: vec![node("total_assets")],
            liabilities_nodes: vec![node("total_liabilities")],
            equity_nodes: vec![node("total_equity")],
            tolerance: None,
        },
        &["total_assets", "total_liabilities", "total_equity"],
        None,
    );

    // A placeholder check needs a typed opening to exist; the stated one is
    // used when there is one.
    let no_opening = |name: &str| format!("the policy states no {name}");
    let zero_opening = finstack_quant_statements::checks::DatedOpening {
        date: model
            .periods
            .first()
            .map(|period| period.get_start())
            .unwrap_or(finstack_quant_core::dates::Date::MIN),
        value: finstack_quant_statements::types::AmountOrScalar::scalar(0.0),
    };

    let blocked = policy
        .opening_retained_earnings
        .is_none()
        .then(|| no_opening("opening_retained_earnings"));
    let retained_earnings_items: &[&str] = if suite.has("dividends") {
        &["retained_earnings", "net_income", "dividends_declared"]
    } else {
        &["retained_earnings", "net_income"]
    };
    suite.add_core(
        RetainedEarningsReconciliation {
            retained_earnings_node: node("retained_earnings"),
            net_income_node: node("net_income"),
            opening_balance: policy
                .opening_retained_earnings
                .clone()
                .unwrap_or_else(|| zero_opening.clone()),
            dividends_node: suite.optional("dividends_declared"),
            other_adjustments: vec![],
            tolerance: None,
            dividends_sign_convention: SignConventionPolicy::default(),
        },
        retained_earnings_items,
        blocked.as_deref(),
    );

    // The check rejects a partial set of CFO, CFI and CFF.
    let sections = ["cfo", "cfi", "cff"].iter().all(|item| suite.has(item));
    let section = |item: &str| sections.then(|| node(item));
    let blocked = policy
        .opening_cash
        .is_none()
        .then(|| no_opening("opening_cash"));
    suite.add_core(
        CashReconciliation {
            cash_balance_node: node("cash"),
            total_cash_flow_node: node("net_change_in_cash"),
            opening_balance: policy.opening_cash.clone().unwrap_or(zero_opening),
            adjustment_nodes: vec![],
            cfo_node: section("cfo"),
            cfi_node: section("cfi"),
            cff_node: section("cff"),
            tolerance: None,
        },
        &["cash", "net_change_in_cash"],
        blocked.as_deref(),
    );

    suite.add(
        DepreciationReconciliation {
            depreciation_expense_node: node("depreciation"),
            ppe_node: node("ppe"),
            capex_node: node("ppe_additions"),
            disposals_node: None,
            tolerance: None,
            sign_convention: SignConventionPolicy::default(),
        },
        &["ppe", "depreciation", "ppe_additions"],
        None,
    );

    // The check is inert without a component to reconcile against.
    let no_additions = !suite.has("ppe_additions") && !suite.has("intangible_additions");
    suite.add(
        CapexReconciliation {
            capex_cf_node: node("capex"),
            ppe_additions_node: suite.optional("ppe_additions"),
            intangible_additions_node: suite.optional("intangible_additions"),
            tolerance: None,
            sign_convention: SignConventionPolicy::default(),
        },
        &["capex"],
        no_additions.then_some("the model has neither 'ppe_additions' nor 'intangible_additions'"),
    );

    suite.add(
        DividendReconciliation {
            dividends_cf_node: node("dividends"),
            dividends_equity_node: node("dividends_declared"),
            dividends_payable: suite
                .optional("dividends_payable")
                .map(|node| DividendsPayable {
                    node,
                    opening: policy.opening_dividends_payable.clone(),
                }),
            tolerance: None,
            sign_convention: SignConventionPolicy::default(),
        },
        &["dividends", "dividends_declared"],
        None,
    );

    suite.add(
        InterestExpenseReconciliation {
            interest_expense_node: node("interest_expense"),
            debt_balance_nodes: vec![],
            cs_interest_node: None,
            tolerance_fraction: None,
        },
        &["interest_expense"],
        model
            .capital_structure
            .is_none()
            .then_some("the model has no capital structure"),
    );

    // Operating working capital: the totals `current_assets` and
    // `current_liabilities` hold cash and debt, whose movements are not in
    // the operating section of the cash flow statement.
    suite.add(
        WorkingCapitalConsistency {
            wc_change_cf_node: node("change_in_working_capital"),
            current_assets_nodes: [
                Some(node("accounts_receivable")),
                suite.optional("inventory"),
            ]
            .into_iter()
            .flatten()
            .collect(),
            current_liabilities_nodes: vec![node("accounts_payable")],
            tolerance: None,
        },
        &[
            "change_in_working_capital",
            "accounts_receivable",
            "accounts_payable",
        ],
        None,
    );

    suite.add(
        EffectiveTaxRateCheck {
            tax_expense_node: node("tax_expense"),
            pretax_income_node: node("ebt"),
            expected_range: ETR_PLAUSIBLE_RANGE,
        },
        &["tax_expense", "ebt"],
        None,
    );

    // Growth plausibility and NaN/Inf detection over every standard item
    // the model defines.
    let defined: Vec<NodeId> = STANDARD_ITEMS
        .iter()
        .filter_map(|item| suite.optional(item))
        .collect();
    suite.add(
        GrowthRateConsistency {
            nodes: defined.clone(),
            max_period_growth_fraction: MAX_PERIOD_GROWTH,
            max_decline_fraction: MAX_PERIOD_DECLINE,
            scope: PeriodScope::AllPeriods,
        },
        &[],
        None,
    );
    suite.add(
        NonFiniteCheck {
            nodes: NodeSelection::named(defined),
        },
        &[],
        None,
    );
    suite.add(
        MissingValueCheck {
            required_nodes: ["cash", "retained_earnings", "net_income"]
                .iter()
                .filter_map(|item| suite.optional(item))
                .collect(),
            scope: PeriodScope::AllPeriods,
        },
        &[],
        None,
    );

    suite.builder.config(policy.config).build()
}

// Credit underwriting suite

/// The non-finite data-quality check scoped to the credit ratio inputs.
///
/// It has its own identifier so the credit suite can be merged with a suite
/// that runs the general `non_finite` check over other nodes: a check
/// identifier names exactly one check of a suite.
struct CreditInputsFinite(NonFiniteCheck);

impl Check for CreditInputsFinite {
    fn id(&self) -> &str {
        "credit_inputs_non_finite"
    }

    fn name(&self) -> &str {
        "Credit Inputs Non-Finite"
    }

    fn category(&self) -> CheckCategory {
        CheckCategory::DataQuality
    }

    fn execute(&self, context: &CheckContext) -> finstack_quant_statements::Result<CheckResult> {
        let inner = self.0.execute(context)?;
        let findings = inner
            .findings
            .into_iter()
            .map(|mut finding| {
                finding.check_id = self.id().to_string();
                finding
            })
            .collect();
        Ok(CheckResult::new(
            self,
            inner.evaluated,
            findings,
            inner.comparisons,
        ))
    }
}

/// Build a check suite for credit underwriting analysis.
///
/// The suite reads standard taxonomy items from the model by id. Every
/// check below is always in the suite. Leverage and coverage are its core:
/// one whose items the model lacks makes the suite `incomplete`. Any other
/// check whose items the model lacks reports `unevaluated` with an
/// informational finding naming them, and does not change the suite
/// verdict.
///
/// - **NonFiniteCheck** over `total_debt`, `ebitda`, `interest_expense` and
///   `free_cash_flow`, those the model defines, under the identifier
///   `credit_inputs_non_finite`.
/// - **LeverageRangeCheck**: `total_debt`, `ebitda`.
/// - **CoverageFloorCheck**: aligned trailing-year `ebitda` and `interest_expense`.
/// - **FcfSignCheck**: `free_cash_flow`.
/// - **LiquidityRunwayCheck**: `cash`, `cash_burn`.
/// - **TrendCheck** on `ebitda` (increasing is good) and on `total_debt`
///   (decreasing is good), both with 3-period lookback.
///
/// # Arguments
///
/// * `model` - The model the suite will run on. A standard item is read
///   when the model has a node of its id.
/// * `policy` - Leverage and coverage warning thresholds and the comparison
///   policy. Nothing in it names a node.
pub fn credit_underwriting_checks(
    model: &FinancialModelSpec,
    policy: CreditPolicy,
) -> finstack_quant_statements::Result<CheckSuite> {
    let warn = policy.leverage_warn.unwrap_or((0.0, 6.0));
    let cov_warn = policy.coverage_min_warn.unwrap_or(1.5);

    let mut suite = SuiteItems {
        model,
        builder: CheckSuite::builder("Credit Underwriting Checks")
            .description("Leverage, coverage, cash-flow, and trend checks for credit analysis"),
    };

    // A divide-by-zero in a covenant ratio (EBITDA / 0 interest) yields NaN
    // that would otherwise pass silently through leverage and coverage.
    let inputs: Vec<NodeId> = ["total_debt", "ebitda", "interest_expense", "free_cash_flow"]
        .iter()
        .filter_map(|item| suite.optional(item))
        .collect();
    suite.add(
        CreditInputsFinite(NonFiniteCheck {
            nodes: NodeSelection::named(inputs),
        }),
        &[],
        None,
    );

    suite.add_core(
        LeverageRangeCheck {
            debt_node: node("total_debt"),
            ebitda_node: node("ebitda"),
            warn_range: warn,
            error_range: (0.0, 10.0),
        },
        &["total_debt", "ebitda"],
        None,
    );

    suite.add_core(
        TtmCoverageFloorCheck(CoverageFloorCheck {
            numerator_node: node("ebitda"),
            denominator_node: node("interest_expense"),
            min_warning: cov_warn,
            min_error: 1.0,
        }),
        &["ebitda", "interest_expense"],
        None,
    );

    suite.add(
        FcfSignCheck {
            fcf_node: node("free_cash_flow"),
            consecutive_negative_warning: 2,
            consecutive_negative_error: 4,
        },
        &["free_cash_flow"],
        None,
    );

    suite.add(
        LiquidityRunwayCheck {
            cash_node: node("cash"),
            cash_burn_node: node("cash_burn"),
            min_months_warning: RUNWAY_WARN_MONTHS,
            min_months_error: RUNWAY_ERROR_MONTHS,
        },
        &["cash", "cash_burn"],
        None,
    );

    suite.add(
        TrendCheck {
            id: "trend_ebitda".to_string(),
            node: node("ebitda"),
            direction: TrendDirection::IncreasingIsGood,
            lookback_periods: 3,
            severity: Severity::Warning,
        },
        &["ebitda"],
        None,
    );

    suite.add(
        TrendCheck {
            id: "trend_total_debt".to_string(),
            node: node("total_debt"),
            direction: TrendDirection::DecreasingIsGood,
            lookback_periods: 3,
            severity: Severity::Warning,
        },
        &["total_debt"],
        None,
    );

    suite.builder.config(policy.config).build()
}

// LBO suite

/// Build a combined check suite for an LBO model.
///
/// Merges [`three_statement_checks`] and [`credit_underwriting_checks`],
/// overriding the leverage warning range to `(0.0, 8.0)` to accommodate
/// the higher leverage typical in buyouts.
///
/// # Arguments
///
/// * `model` - The model the suite will run on; both suites read their
///   standard items from it by id.
/// * `policy` - Policy of the three-statement checks.
/// * `credit` - Policy of the credit-underwriting checks; its leverage
///   warning range is replaced with the LBO-specific range. Its `config`
///   must equal `policy.config`: the two suites merge only under one policy.
pub fn lbo_model_checks(
    model: &FinancialModelSpec,
    policy: ThreeStatementPolicy,
    credit: CreditPolicy,
) -> finstack_quant_statements::Result<CheckSuite> {
    let ts_suite = three_statement_checks(model, policy)?;

    let credit_override = CreditPolicy {
        leverage_warn: Some((0.0, 8.0)),
        ..credit
    };
    let credit_suite = credit_underwriting_checks(model, credit_override)?;

    ts_suite.merge(credit_suite)
}
