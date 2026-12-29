//! Corkscrew balance-sheet roll-forward validation extension.

use finstack_quant_core::table::{JsonColumnKind, TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error as TableError, Result as TableResult};
use finstack_quant_statements::Result;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::FinancialModelSpec;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Corkscrew analysis extension for balance sheet roll-forward validation.
///
/// **Features:**
/// - Validates period-to-period balance roll-forwards
/// - Checks balance sheet articulation (Assets = Liabilities + Equity) as
///   [`CorkscrewConfig::articulation`] directs: by default when the
///   configured accounts cover both sides
/// - Configurable tolerance for rounding differences
/// - Detailed validation reports with errors and warnings
pub struct CorkscrewExtension {
    /// Extension configuration
    config: CorkscrewConfig,
}

/// Configuration for corkscrew analysis.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorkscrewConfig {
    /// List of balance sheet accounts to validate
    #[serde(default)]
    pub accounts: Vec<CorkscrewAccount>,

    /// Tolerance for rounding differences (default: 0.01)
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,

    /// Whether to fail on inconsistencies (default: false)
    #[serde(default)]
    pub fail_on_error: bool,

    /// Whether to check balance-sheet articulation over the configured
    /// accounts (default: [`ArticulationCheck::Auto`]).
    #[serde(default)]
    pub articulation: ArticulationCheck,
}

/// Balance-sheet articulation policy for a corkscrew run.
///
/// Articulation sums every configured account by type in each period and
/// requires Assets = Liabilities + Equity within the tolerance. It only
/// means something when the accounts make up the whole balance sheet.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ArticulationCheck {
    /// Check when the accounts cover both sides of the balance sheet (at
    /// least one asset and at least one liability or equity account); skip
    /// a one-sided set such as a single debt roll-forward.
    #[default]
    Auto,
    /// Always check. A one-sided account set is an articulation error:
    /// returned in strict mode, otherwise reported in `errors` with a
    /// `Failed` status.
    Required,
    /// Never check: for a partial set, such as cash and debt only, whose
    /// accounts do not make up the whole balance sheet.
    Skip,
}

impl Default for CorkscrewConfig {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            tolerance: DEFAULT_CORKSCREW_TOLERANCE,
            fail_on_error: false,
            articulation: ArticulationCheck::Auto,
        }
    }
}

/// Configuration for a single corkscrew account.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorkscrewAccount {
    /// Node ID for the balance account
    pub node_id: String,

    /// Account type (asset, liability, equity)
    pub account_type: AccountType,

    /// Node IDs representing increases (or signed net changes) to the balance.
    ///
    /// Each change node is **added** to the prior (or beginning) balance.
    /// Prefer [`Self::decreases`] for positive outflows so roll-forward
    /// decrease nodes do not need to be negated.
    #[serde(default)]
    pub changes: Vec<String>,

    /// Node IDs representing positive decreases (repayments, outflows,
    /// disposals) subtracted from the balance.
    ///
    /// Identity: `expected = prev + Σ changes − Σ decreases`, or
    /// `beginning + Σ changes − Σ decreases` when
    /// [`Self::beginning_balance_node`] is set. Empty by default so existing
    /// configs that store reductions as negative `changes` still parse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decreases: Vec<String>,

    /// Optional node supplying each period's opening balance. When set,
    /// every period is validated, the first included, and a period without
    /// a value is an error. When unset, the opening balance is the previous
    /// period's closing balance and the first period is not validated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beginning_balance_node: Option<String>,
}

/// Type of balance sheet account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    /// Asset account
    Asset,
    /// Liability account
    Liability,
    /// Equity account
    Equity,
}

/// Default absolute tolerance for corkscrew validation.
///
/// Set to 0.01 **currency units** (e.g. 1 cent for USD-denominated models)
/// to accommodate normal rounding differences in financial calculations
/// while catching meaningful discrepancies. This is an absolute amount, not
/// a relative measure such as a basis point.
const DEFAULT_CORKSCREW_TOLERANCE: f64 = 0.01;

fn default_tolerance() -> f64 {
    DEFAULT_CORKSCREW_TOLERANCE
}

/// Status of a corkscrew validation run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CorkscrewStatus {
    /// Validation completed without fatal errors
    Success,
    /// Validation surfaced fatal errors
    Failed,
}

/// Report produced by [`CorkscrewExtension::execute`].
///
/// Uses the extension result shape shared by analytical reports: status,
/// message, structured data, warnings, and errors.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CorkscrewReport {
    /// Overall execution status
    pub status: CorkscrewStatus,

    /// Human-readable summary
    pub message: String,

    /// Structured output (e.g. per-account validations as JSON)
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub data: IndexMap<String, serde_json::Value>,

    /// Warnings (non-fatal)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,

    /// Errors (fatal in strict mode, otherwise reported)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

const VALIDATIONS: &str = "validations";

impl CorkscrewReport {
    /// Export a single summary row of the result and its account coverage.
    ///
    /// Counts reflect the account validation records, warnings, and errors
    /// retained by the report.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a count exceeds the signed 64-bit range.
    pub fn to_table(&self) -> TableResult<TableEnvelope> {
        let text = |name, value| {
            TableColumn::new(name, TableColumnData::NullableString(vec![Some(value)]))
        };
        let mut columns = vec![
            text("status", serde_label(&self.status)?),
            text("message", self.message.clone()),
        ];
        for (name, count) in [
            ("account_count", self.validations().len()),
            ("warning_count", self.warnings.len()),
            ("error_count", self.errors.len()),
        ] {
            let count = i64::try_from(count).map_err(|_| {
                TableError::Validation(format!("column '{name}' count exceeds int64"))
            })?;
            columns.push(TableColumn::new(
                name,
                TableColumnData::NullableInt64(vec![Some(count)]),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }

    /// Export the balance validation rows in configured account order.
    ///
    /// Maximum error is in the account's monetary units. Validation flags
    /// remain boolean, and missing values remain null.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed rows or values incompatible
    /// with the declared column types.
    pub fn to_validations_table(&self) -> TableResult<TableEnvelope> {
        TableEnvelope::from_json_rows(
            self.validations(),
            &[
                ("account", JsonColumnKind::Utf8),
                ("type", JsonColumnKind::Utf8),
                ("periods_validated", JsonColumnKind::Int64),
                ("max_error", JsonColumnKind::Float64),
                ("is_valid", JsonColumnKind::Boolean),
            ],
        )
    }

    fn validations(&self) -> &[serde_json::Value] {
        self.data
            .get(VALIDATIONS)
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

impl CorkscrewExtension {
    /// Create a new corkscrew extension with the given configuration.
    ///
    /// # Arguments
    /// * `config` - Pre-built [`CorkscrewConfig`] driving the analysis
    pub fn new(config: CorkscrewConfig) -> Self {
        Self { config }
    }

    /// Get the current configuration.
    pub fn config(&self) -> &CorkscrewConfig {
        &self.config
    }

    /// Run corkscrew validation against the provided model and evaluation results.
    ///
    ///
    /// # Arguments
    /// * `model` - The evaluated financial model
    /// * `results` - Evaluation output to inspect
    ///
    /// With `fail_on_error = false`, account and articulation failures are
    /// retained in the report. With it enabled, the first such data failure is
    /// returned instead.
    ///
    /// # Errors
    ///
    /// Returns an error when no configuration is supplied, or when strict mode
    /// encounters a missing/invalid account, period value, change node, or
    /// balance-sheet articulation input.
    pub fn execute(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
    ) -> Result<CorkscrewReport> {
        let _span = tracing::info_span!("statements_analytics.corkscrew.execute").entered();

        let config = &self.config;
        if !config.tolerance.is_finite() || config.tolerance < 0.0 {
            return Err(finstack_quant_statements::Error::invalid_input(
                "Corkscrew tolerance must be finite and non-negative",
            ));
        }

        let mut validations = Vec::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut failed_identities = 0;

        for account in &config.accounts {
            match self.validate_account(account, model, results, config.tolerance) {
                Ok(validation) => {
                    // A failed roll-forward identity must surface in the
                    // report (and fail it in strict mode), not just sit in
                    // `data.validations[].is_valid`.
                    if !validation.is_valid {
                        failed_identities += 1;
                        let msg = format!(
                            "Account '{}': roll-forward identity failed (max error {:.6} > tolerance {:.6})",
                            account.node_id, validation.max_error, config.tolerance
                        );
                        if config.fail_on_error {
                            errors.push(msg);
                        } else {
                            warnings.push(msg);
                        }
                    }
                    if validation.periods_validated == 0 {
                        warnings.push(format!(
                            "Account '{}': single-period model — no roll-forward transitions to validate",
                            account.node_id
                        ));
                    }
                    validations.push(validation);
                }
                Err(e) => {
                    if config.fail_on_error {
                        return Err(e);
                    } else {
                        errors.push(format!("Account '{}': {}", account.node_id, e));
                    }
                }
            }
        }

        match self.check_articulation(model, results, config, config.tolerance) {
            Ok(Some(articulation_result)) => {
                if !articulation_result.is_balanced {
                    failed_identities += 1;
                    let msg = format!(
                        "Balance sheet not articulated. Total imbalance: {:.2}",
                        articulation_result.total_imbalance
                    );
                    if config.fail_on_error {
                        errors.push(msg);
                    } else {
                        warnings.push(msg);
                    }
                }
            }
            Ok(None) => {}
            Err(e) => {
                if config.fail_on_error {
                    return Err(e);
                }
                errors.push(format!("Articulation: {e}"));
            }
        }

        let (status, message) = if errors.is_empty() && failed_identities == 0 {
            (
                CorkscrewStatus::Success,
                format!(
                    "Corkscrew validation complete. {} accounts validated.",
                    validations.len()
                ),
            )
        } else {
            (
                CorkscrewStatus::Failed,
                "Corkscrew validation failed; see errors and warnings for details".into(),
            )
        };

        let mut data = IndexMap::new();
        data.insert(
            VALIDATIONS.into(),
            serde_json::Value::Array(
                validations
                    .iter()
                    .map(|v| {
                        serde_json::json!({
                            "account": v.account_id,
                            "type": v.account_type,
                            "periods_validated": v.periods_validated,
                            "max_error": v.max_error,
                            "is_valid": v.is_valid,
                        })
                    })
                    .collect::<Vec<_>>(),
            ),
        );

        Ok(CorkscrewReport {
            status,
            message,
            data,
            warnings,
            errors,
        })
    }

    /// Validate a single account's roll-forward schedule.
    pub(super) fn validate_account(
        &self,
        account: &CorkscrewAccount,
        model: &FinancialModelSpec,
        results: &StatementResult,
        tolerance: f64,
    ) -> Result<AccountValidation> {
        let mut validation = AccountValidation {
            account_id: account.node_id.clone(),
            account_type: account.account_type,
            periods_validated: 0,
            max_error: 0.0,
            is_valid: true,
        };

        let balance_values = results.numeric_series(&account.node_id).ok_or_else(|| {
            finstack_quant_statements::Error::missing_data(format!(
                "Balance account '{}' not found in results",
                account.node_id
            ))
        })?;

        let periods: Vec<_> = model.periods.iter().collect();
        // A beginning-balance node states every period's opening balance,
        // the first period's included, so every period is validated. Without
        // one the opening balance is the previous period's closing balance,
        // which the first period does not have.
        let beginning = account
            .beginning_balance_node
            .as_ref()
            .map(|beginning_node| {
                results
                    .numeric_series(beginning_node)
                    .map(|values| (beginning_node, values))
                    .ok_or_else(|| {
                        finstack_quant_statements::Error::missing_data(format!(
                            "Beginning-balance node '{beginning_node}' for account '{}' not found in results",
                            account.node_id
                        ))
                    })
            })
            .transpose()?;
        let first = if beginning.is_some() { 0 } else { 1 };

        for i in first..periods.len() {
            let curr_period = &periods[i].get_id();

            // A missing value means the balance node was not evaluated for
            // that period — a genuine modeling error, not a zero balance.
            // Treating it as zero would let an incomplete model pass
            // roll-forward validation.
            let balance_at = |period: &finstack_quant_core::dates::PeriodId| {
                balance_values.get(period).copied().ok_or_else(|| {
                    finstack_quant_statements::Error::missing_data(format!(
                        "Balance account '{}' has no value for period '{period}'",
                        account.node_id
                    ))
                })
            };
            let curr_balance = balance_at(curr_period)?;

            // A missing beginning-balance period value is a hard error,
            // consistent with the other missing-value checks above —
            // silently falling back to the previous closing balance could
            // mask a real roll-forward break.
            let mut expected_balance = match &beginning {
                Some((beginning_node, values)) => {
                    values.get(curr_period).copied().ok_or_else(|| {
                        finstack_quant_statements::Error::missing_data(format!(
                            "Beginning-balance node '{beginning_node}' has no value for period '{curr_period}'"
                        ))
                    })?
                }
                None => balance_at(&periods[i - 1].get_id())?,
            };

            if beginning.is_some() && i > 0 {
                let prior_close = balance_at(&periods[i - 1].get_id())?;
                let discontinuity = (expected_balance - prior_close).abs();
                require_finite(discontinuity)?;
                validation.max_error = validation.max_error.max(discontinuity);
                validation.is_valid &= discontinuity <= tolerance;
            }

            // A missing change/decrease node or value is a configuration
            // error: silently skipping it understates the expected balance
            // and can mask a real roll-forward break.
            apply_flow_nodes(
                &mut expected_balance,
                &account.changes,
                1.0,
                "Change",
                &account.node_id,
                curr_period,
                results,
            )?;
            apply_flow_nodes(
                &mut expected_balance,
                &account.decreases,
                -1.0,
                "Decrease",
                &account.node_id,
                curr_period,
                results,
            )?;
            let error = (curr_balance - expected_balance).abs();
            require_finite(error)?;
            validation.max_error = validation.max_error.max(error);
            validation.periods_validated += 1;

            if error > tolerance {
                validation.is_valid = false;
            }
        }

        Ok(validation)
    }

    /// Check balance sheet articulation (A = L + E) using actual balances.
    ///
    /// Checks every model period: for each period, sums the configured
    /// accounts grouped by account type and verifies
    /// Assets = Liabilities + Equity. Reports the worst (maximum absolute)
    /// imbalance across periods. Uses an absolute tolerance matching the
    /// configured rounding threshold.
    ///
    /// Returns `None` (no articulation check) under
    /// [`ArticulationCheck::Skip`], for a model without periods, and under
    /// [`ArticulationCheck::Auto`] when the configured accounts sit on one
    /// side of the balance sheet only, such as a single debt or cash
    /// roll-forward: such a set cannot balance, so the check would only
    /// report the accounts' own total.
    ///
    /// # Errors
    ///
    /// Under [`ArticulationCheck::Required`], a one-sided account set is an
    /// error rather than a skipped check.
    fn check_articulation(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
        config: &CorkscrewConfig,
        tolerance: f64,
    ) -> Result<Option<ArticulationResult>> {
        let has_assets = config
            .accounts
            .iter()
            .any(|account| account.account_type == AccountType::Asset);
        let has_claims = config
            .accounts
            .iter()
            .any(|account| account.account_type != AccountType::Asset);
        let two_sided = has_assets && has_claims;
        match config.articulation {
            ArticulationCheck::Skip => return Ok(None),
            ArticulationCheck::Auto if !two_sided => return Ok(None),
            ArticulationCheck::Required if !two_sided => {
                return Err(finstack_quant_statements::Error::invalid_input(
                    "articulation is required but the accounts cover one side of the \
                     balance sheet only: configure at least one asset and at least one \
                     liability or equity account, or set articulation to 'auto' or 'skip'",
                ));
            }
            ArticulationCheck::Auto | ArticulationCheck::Required => {}
        }
        if model.periods.is_empty() {
            return Ok(None);
        }

        let mut max_imbalance = 0.0f64;

        for period in &model.periods {
            let period_id = &period.get_id();
            let mut assets = 0.0;
            let mut liabilities = 0.0;
            let mut equity = 0.0_f64;

            for account in &config.accounts {
                let node_values = results.numeric_series(&account.node_id).ok_or_else(|| {
                    finstack_quant_statements::Error::missing_data(format!(
                        "Articulation account '{}' not found in results",
                        account.node_id
                    ))
                })?;
                let balance = node_values.get(period_id).ok_or_else(|| {
                    finstack_quant_statements::Error::missing_data(format!(
                        "Articulation account '{}' has no value for period '{period_id}'",
                        account.node_id
                    ))
                })?;
                match account.account_type {
                    AccountType::Asset => assets += balance,
                    AccountType::Liability => liabilities += balance,
                    AccountType::Equity => equity += balance,
                }
            }

            let imbalance = (assets - (liabilities + equity)).abs();
            require_finite(imbalance)?;
            max_imbalance = max_imbalance.max(imbalance);
        }

        Ok(Some(ArticulationResult {
            total_imbalance: max_imbalance,
            is_balanced: max_imbalance <= tolerance,
        }))
    }
}

fn require_finite(value: f64) -> Result<()> {
    if !value.is_finite() {
        return Err(finstack_quant_statements::Error::invalid_input(
            "Corkscrew balances, changes, and reconciliation errors must be finite",
        ));
    }
    Ok(())
}

/// Add signed flow-node values for the current period into `expected_balance`.
fn apply_flow_nodes(
    expected_balance: &mut f64,
    node_ids: &[String],
    sign: f64,
    role: &str,
    account_id: &str,
    curr_period: &finstack_quant_core::dates::PeriodId,
    results: &StatementResult,
) -> Result<()> {
    for node_id in node_ids {
        let values = results.numeric_series(node_id).ok_or_else(|| {
            finstack_quant_statements::Error::missing_data(format!(
                "{role} node '{node_id}' for account '{account_id}' not found in results"
            ))
        })?;
        let value = values.get(curr_period).ok_or_else(|| {
            finstack_quant_statements::Error::missing_data(format!(
                "{role} node '{node_id}' has no value for period '{curr_period}'"
            ))
        })?;
        *expected_balance += sign * value;
    }
    Ok(())
}

/// Result of validating a single account.
pub(super) struct AccountValidation {
    pub(super) account_id: String,
    pub(super) account_type: AccountType,
    pub(super) periods_validated: usize,
    pub(super) max_error: f64,
    pub(super) is_valid: bool,
}

/// Result of checking balance sheet articulation.
struct ArticulationResult {
    total_imbalance: f64,
    is_balanced: bool,
}
