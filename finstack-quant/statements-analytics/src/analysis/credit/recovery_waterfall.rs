//! Enterprise-value-to-tranche absolute-priority (APR) recovery waterfall,
//! fulcrum detection, attachment/detachment multiples, and distressed market
//! creation multiples.
//!
//! [`entity_recovery`] distributes the value. By default the borrower is one
//! company; a [`RecoveryGroup`] states which legal entity owes and owns what.

use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_models::credit::entity_recovery::{
    ClaimLien, ClaimObligor, CollateralPool, EntityClaim, EntityRecovery, IntercompanyClaim,
    RecoveryEntity, RecoveryStructure, entity_recovery,
};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::{Error, Result};
use indexmap::IndexMap;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use super::capital_structure::{
    CapitalStructureSummaryConfig, DebtInstrumentKind, capital_structure_summary, convert_money_at,
};
use crate::analysis::units::finite_ratio;

fn default_true() -> bool {
    true
}

/// How undrawn revolving-credit availability is treated in default claim sizing.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RevolverDefaultDrawPolicy {
    /// Revolver claim equals the period-end drawn balance (plus accrued/arrears
    /// if enabled); undrawn commitment is not drawn at default.
    #[default]
    DrawnOnly,
    /// Revolver is assumed fully drawn up to its undrawn availability right
    /// before default, increasing both the revolver's claim and eligible estate
    /// cash by `undrawn_capacity`.
    FullDrawCashRetained,
    /// Revolver is assumed fully drawn up to its undrawn availability before
    /// default and the cash is burned prior to filing, increasing the revolver's
    /// claim by `undrawn_capacity` with no cash addition to the estate.
    FullDrawCashBurned,
}

/// Valuation input defining reorganization enterprise value for one recovery case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ValuationInput {
    /// Explicit enterprise value in the reporting currency.
    EnterpriseValue {
        /// Reorganization enterprise value (before restructuring fees and cash).
        amount: Money,
    },
    /// Enterprise value sized as a multiple of positive LTM EBITDA.
    EbitdaMultiple {
        /// Non-negative finite EV / LTM EBITDA multiple (`5.0` means 5.0x).
        multiple: f64,
    },
    /// Value of each part of a [`RecoveryGroup`], which every case of a group uses.
    GroupValues {
        /// Value of what each entity itself owns, by entity id, before fees and
        /// cash. Leave out its collateral pools, shares in other entities and
        /// intercompany loans. Every entity needs a value, zero included.
        entities: IndexMap<String, Money>,
        /// Realizable value of each collateral pool, by pool id.
        #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
        pools: IndexMap<String, Money>,
    },
}

/// Legal entities behind a borrower's debt.
///
/// Claim amounts come from the model and values from each case, so the group
/// holds only who owes, owns and secures what.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryGroup {
    /// Legal entities.
    #[schemars(length(min = 1))]
    pub entities: Vec<GroupEntity>,
    /// Collateral pools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<GroupPool>,
    /// Liens and obligors of every tranche of the capital structure, by tranche id.
    pub claims: IndexMap<String, GroupClaim>,
    /// Loans between the entities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intercompany: Vec<IntercompanyClaim>,
    /// Entity that holds the estate cash.
    pub cash_entity: String,
}

/// One legal entity of a [`RecoveryGroup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupEntity {
    /// Identifier.
    pub id: String,
    /// Entity that holds the shares. Without one the surplus leaves the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// One collateral pool of a [`RecoveryGroup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupPool {
    /// Identifier.
    pub id: String,
    /// Entity that owns the assets.
    pub entity: String,
}

/// Who and what stands behind one tranche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupClaim {
    /// Pools pledged to the tranche, in the order they pay it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub liens: Vec<ClaimLien>,
    /// Borrowers and guarantors, in the order they pay it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obligors: Vec<ClaimObligor>,
}

/// One reorganization valuation scenario in a [`RecoveryWaterfallSpec`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryValuationCase {
    /// Unique case label (e.g., `"downside_4x"`, `"base_6x"`).
    pub name: String,
    /// Reorganization enterprise value input for this case.
    pub valuation: ValuationInput,
}

/// Input specification for [`recovery_waterfall`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryWaterfallSpec {
    /// Capital-structure summary configuration defining the reporting period,
    /// EBITDA node, optional cash node, optional reporting currency, and any
    /// off-instrument debt-like claims.
    pub summary_config: CapitalStructureSummaryConfig,
    /// Non-empty list of reorganization enterprise valuation cases to evaluate.
    pub cases: Vec<RecoveryValuationCase>,
    /// Restructuring and professional fees as a decimal fraction of enterprise
    /// value in `[0.0, 1.0)` (default `0.0`, e.g., `0.05` = 5% admin costs).
    #[serde(default)]
    pub admin_cost_fraction: f64,
    /// Whether estate cash (`summary_config.cash_node`) is added to
    /// distributable value (default `true`).
    #[serde(default = "default_true")]
    pub include_cash: bool,
    /// Whether `accrued_interest + interest_arrears` from `cs_cashflows` at the
    /// reporting period are added to each modeled instrument's default claim
    /// (default `false`).
    #[serde(default)]
    pub include_accrued_interest: bool,
    /// Policy governing undrawn revolving-credit draws at default (default
    /// [`RevolverDefaultDrawPolicy::DrawnOnly`]).
    #[serde(default)]
    pub revolver_default_draw: RevolverDefaultDrawPolicy,
    /// Optional secondary-market trading prices by tranche identifier as a
    /// percentage of par (`82.5` means 82.5 cents on the dollar). Used to
    /// compute market values and implied enterprise-value creation multiples.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub market_prices_pct: IndexMap<String, f64>,
    /// Legal entities behind the debt. Without them the borrower is one company
    /// that pays its tranches by payment-class rank. With them every case is
    /// [`ValuationInput::GroupValues`], and ranks come from the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<RecoveryGroup>,
}

/// Default claim sizing, attachment/detachment points, and optional market
/// creation metrics for one tranche in a [`RecoveryWaterfallReport`].
///
/// Amounts are rounded to the minor unit. Attachment and creation figures rank the
/// whole debt by payment class; a [`RecoveryGroup`] does not change them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryTrancheClaim {
    /// Tranche identifier.
    pub id: String,
    /// Instrument or claim kind.
    pub kind: DebtInstrumentKind,
    /// Seniority rank (`0` is most senior).
    pub rank: u32,
    /// Optional payment-class label.
    pub payment_class: Option<String>,
    /// Reporting-currency principal balance from [`capital_structure_summary`].
    pub balance: Money,
    /// Accrued interest plus interest arrears added to the claim (zero when
    /// `include_accrued_interest` is `false` or for off-instrument claims).
    pub accrued_claim: Money,
    /// Additional default revolver draw added to the claim per
    /// `revolver_default_draw`.
    pub revolver_draw_claim: Money,
    /// Total default claim (`balance + accrued_claim + revolver_draw_claim`).
    pub total_claim: Money,
    /// Sum of `total_claim` across all ranks strictly senior to `rank`.
    pub attachment_amount: Money,
    /// Sum of `total_claim` across `rank` and all ranks senior to it.
    pub detachment_amount: Money,
    /// `attachment_amount / ltm_ebitda` in turns (`None` if LTM EBITDA is
    /// unavailable or not positive).
    pub attachment_multiple: Option<f64>,
    /// `detachment_amount / ltm_ebitda` in turns (`None` if LTM EBITDA is
    /// unavailable or not positive).
    pub detachment_multiple: Option<f64>,
    /// Supplied secondary-market trading price in `% of par`, if provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_price_pct: Option<f64>,
    /// Implied market value of the claim (`total_claim * market_price_pct / 100`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_value: Option<Money>,
    /// Implied enterprise-value creation multiple when acquiring this class at
    /// market price: `(senior_claims_at_par + class_at_market - estate_cash) / ltm_ebitda`.
    /// `None` without a market price or positive LTM EBITDA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implied_creation_multiple: Option<f64>,
}

/// One tranche's recovery outcome under one valuation case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheRecovery {
    /// Tranche identifier.
    pub id: String,
    /// Instrument or claim kind.
    pub kind: DebtInstrumentKind,
    /// Seniority rank (`0` is most senior).
    pub rank: u32,
    /// Optional payment-class label.
    pub payment_class: Option<String>,
    /// Default claim sized for this tranche.
    pub claim: Money,
    /// Value recovered under strict absolute priority (APR).
    pub recovered: Money,
    /// Unrecovered deficiency (`claim - recovered`).
    pub shortfall: Money,
    /// `recovered / claim` as a decimal in `[0, 1]` (`None` when `claim == 0`).
    pub recovery_fraction: Option<f64>,
    /// `true` when the tranche is partially impaired (`0 < recovered < claim`),
    /// identifying the fulcrum security.
    pub is_fulcrum: bool,
    /// Attachment multiple (`attachment_amount / ltm_ebitda`).
    pub attachment_multiple: Option<f64>,
    /// Detachment multiple (`detachment_amount / ltm_ebitda`).
    pub detachment_multiple: Option<f64>,
    /// Signed value cushion above full recovery of this class
    /// (`distributable_value - detachment_amount`). Positive values indicate
    /// residual value below this class; negative values indicate the value
    /// deficit to par recovery.
    pub equity_cushion_before_impairment: Money,
}

/// Recovery allocation results for a single valuation case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryCaseResult {
    /// Valuation case label.
    pub case_name: String,
    /// Reorganization enterprise value before fees and cash.
    pub enterprise_value: Money,
    /// Restructuring and professional fees deducted (`enterprise_value * admin_cost_fraction`).
    /// In a group each entity bears the fraction of its own value, pools included,
    /// up to the assets it has.
    pub admin_costs: Money,
    /// Estate cash added to distributable value (including retained revolver
    /// draws under `FullDrawCashRetained`).
    pub eligible_cash: Money,
    /// Net value distributed down the waterfall (`max(0, enterprise_value - admin_costs + eligible_cash)`).
    pub distributable_value: Money,
    /// Sum of default claims across all tranches.
    pub total_claims: Money,
    /// Sum of recoveries across all tranches.
    pub total_recovered: Money,
    /// Aggregate debt recovery fraction (`total_recovered / total_claims`);
    /// `None` when `total_claims == 0`.
    pub total_recovery_fraction: Option<f64>,
    /// Residual value left for common equity (`distributable_value - total_recovered`).
    pub residual_equity_value: Money,
    /// Identifiers of all fulcrum tranches (`0 < recovered < claim`).
    pub fulcrum_tranche_ids: Vec<String>,
    /// Per-tranche recoveries in seniority and declaration order.
    pub tranches: Vec<TrancheRecovery>,
    /// Group that was solved, ready for
    /// [`lme_recovery`](finstack_quant_models::credit::lme_recovery::lme_recovery).
    /// Absent for one company.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<RecoveryStructure>,
    /// Payments by pool, entity and intercompany loan. Absent for one company.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_recovery: Option<EntityRecovery>,
}

/// Full EV-to-tranche recovery waterfall report returned by
/// [`recovery_waterfall`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryWaterfallReport {
    /// Reporting period.
    pub as_of: PeriodId,
    /// Reporting currency for every monetary value in the report.
    pub currency: Currency,
    /// LTM EBITDA from the underlying capital-structure summary.
    pub ltm_ebitda: Option<Money>,
    /// Sized default claims and structural attachment/detachment points.
    pub claims: Vec<RecoveryTrancheClaim>,
    /// Evaluated recovery waterfall per valuation case, in input order.
    pub cases: Vec<RecoveryCaseResult>,
}

impl RecoveryWaterfallReport {
    /// Export one row per valuation case with its value bridge and totals.
    ///
    /// Columns: `case`, `enterprise_value`, `admin_costs`, `eligible_cash`,
    /// `distributable_value`, `total_claims`, `total_recovered`,
    /// `total_recovery_fraction` (null without claims),
    /// `residual_equity_value` (amounts in [`currency`](Self::currency)) and
    /// `fulcrum` (fulcrum tranche ids joined by `", "`, empty when none).
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn cases_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let amount = |name: &str, pick: fn(&RecoveryCaseResult) -> Money| {
            TableColumn::new(
                name,
                TableColumnData::Float64(
                    self.cases.iter().map(|case| pick(case).amount()).collect(),
                ),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "case",
                    TableColumnData::String(
                        self.cases.iter().map(|c| c.case_name.clone()).collect(),
                    ),
                ),
                amount("enterprise_value", |c| c.enterprise_value),
                amount("admin_costs", |c| c.admin_costs),
                amount("eligible_cash", |c| c.eligible_cash),
                amount("distributable_value", |c| c.distributable_value),
                amount("total_claims", |c| c.total_claims),
                amount("total_recovered", |c| c.total_recovered),
                TableColumn::new(
                    "total_recovery_fraction",
                    TableColumnData::NullableFloat64(
                        self.cases
                            .iter()
                            .map(|c| c.total_recovery_fraction)
                            .collect(),
                    ),
                ),
                amount("residual_equity_value", |c| c.residual_equity_value),
                TableColumn::new(
                    "fulcrum",
                    TableColumnData::String(
                        self.cases
                            .iter()
                            .map(|c| c.fulcrum_tranche_ids.join(", "))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }

    /// Export long-form recovery rows across all cases and tranches as a
    /// [`TableEnvelope`].
    ///
    /// Columns: `case`, `id`, `rank`, `payment_class`, `claim`, `recovered`,
    /// `recovery_fraction`, `shortfall`, `is_fulcrum`, `attachment_multiple`,
    /// `detachment_multiple`, and `equity_cushion_before_impairment`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let row_count: usize = self.cases.iter().map(|c| c.tranches.len()).sum();
        let mut cases = Vec::with_capacity(row_count);
        let mut ids = Vec::with_capacity(row_count);
        let mut ranks = Vec::with_capacity(row_count);
        let mut classes = Vec::with_capacity(row_count);
        let mut claims = Vec::with_capacity(row_count);
        let mut recovered = Vec::with_capacity(row_count);
        let mut recovery_fraction = Vec::with_capacity(row_count);
        let mut shortfall = Vec::with_capacity(row_count);
        let mut is_fulcrum = Vec::with_capacity(row_count);
        let mut attachment_multiple = Vec::with_capacity(row_count);
        let mut detachment_multiple = Vec::with_capacity(row_count);
        let mut equity_cushion = Vec::with_capacity(row_count);

        for case in &self.cases {
            for row in &case.tranches {
                cases.push(case.case_name.clone());
                ids.push(row.id.clone());
                ranks.push(i64::from(row.rank));
                classes.push(row.payment_class.clone());
                claims.push(row.claim.amount());
                recovered.push(row.recovered.amount());
                recovery_fraction.push(row.recovery_fraction);
                shortfall.push(row.shortfall.amount());
                is_fulcrum.push(row.is_fulcrum);
                attachment_multiple.push(row.attachment_multiple);
                detachment_multiple.push(row.detachment_multiple);
                equity_cushion.push(row.equity_cushion_before_impairment.amount());
            }
        }

        TableEnvelope::new(
            vec![
                TableColumn::new("case", TableColumnData::String(cases)),
                TableColumn::new("id", TableColumnData::String(ids)),
                TableColumn::new("rank", TableColumnData::Int64(ranks)),
                TableColumn::new("payment_class", TableColumnData::NullableString(classes)),
                TableColumn::new("claim", TableColumnData::Float64(claims)),
                TableColumn::new("recovered", TableColumnData::Float64(recovered)),
                TableColumn::new(
                    "recovery_fraction",
                    TableColumnData::NullableFloat64(recovery_fraction),
                ),
                TableColumn::new("shortfall", TableColumnData::Float64(shortfall)),
                TableColumn::new("is_fulcrum", TableColumnData::Boolean(is_fulcrum)),
                TableColumn::new(
                    "attachment_multiple",
                    TableColumnData::NullableFloat64(attachment_multiple),
                ),
                TableColumn::new(
                    "detachment_multiple",
                    TableColumnData::NullableFloat64(detachment_multiple),
                ),
                TableColumn::new(
                    "equity_cushion_before_impairment",
                    TableColumnData::Float64(equity_cushion),
                ),
            ],
            Default::default(),
        )
    }
}

/// Evaluate an absolute-priority (APR) enterprise-value-to-tranche recovery
/// waterfall across one or more reorganization valuation cases.
///
/// Builds the ordered debt stack via [`capital_structure_summary`], sizes each
/// tranche's default claim (including optional accrued interest/arrears and
/// default revolver draw behavior), computes structural attachment/detachment
/// points and optional distressed market creation multiples, and distributes the
/// value with [`entity_recovery`]: by payment-class rank and pro rata within a
/// class, or by the liens and obligors of `spec.group`.
///
/// # Arguments
///
/// * `results` - Evaluated statement results holding `cs_cashflows` and all
///   nodes referenced by `spec.summary_config`.
/// * `model` - Statement model defining the capital structure, payment-class
///   seniority, and period plan.
/// * `spec` - Recovery waterfall specification including valuation cases,
///   restructuring fee percentage (`admin_cost_fraction`), cash inclusion policy,
///   accrued-interest claim toggle, revolver default draw policy, and optional
///   secondary market prices (`% of par`).
///
/// # Returns
///
/// A [`RecoveryWaterfallReport`] containing per-tranche claim/attachment data
/// and exact per-case APR recoveries with conservation
/// `total_recovered + residual_equity_value == distributable_value`.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `cases` is empty or has duplicate/blank
/// names; `admin_cost_fraction` is outside `[0.0, 1.0)`; a market price is negative,
/// non-finite, or names an unknown tranche; an `EnterpriseValue` case is
/// negative or in the wrong currency; an `EbitdaMultiple` case is negative,
/// non-finite, or lacks positive LTM EBITDA; group values come without a group or
/// a group without them; a group leaves out a tranche, an entity's or a pool's value,
/// or names an unknown one; or the underlying [`capital_structure_summary`] or
/// [`entity_recovery`] fails.
pub fn recovery_waterfall(
    results: &StatementResult,
    model: &FinancialModelSpec,
    spec: &RecoveryWaterfallSpec,
) -> Result<RecoveryWaterfallReport> {
    if spec.cases.is_empty() {
        return Err(Error::invalid_input(
            "Recovery waterfall requires at least one valuation case",
        ));
    }
    if !spec.admin_cost_fraction.is_finite()
        || spec.admin_cost_fraction < 0.0
        || spec.admin_cost_fraction >= 1.0
    {
        return Err(Error::invalid_input(format!(
            "Recovery waterfall admin_cost_fraction must be in [0.0, 1.0), got {}",
            spec.admin_cost_fraction
        )));
    }
    let mut seen_cases = HashSet::new();
    for case in &spec.cases {
        if case.name.trim().is_empty() {
            return Err(Error::invalid_input(
                "Recovery waterfall case name cannot be empty",
            ));
        }
        if !seen_cases.insert(case.name.as_str()) {
            return Err(Error::invalid_input(format!(
                "Recovery waterfall duplicate case name '{}'",
                case.name
            )));
        }
    }

    let summary = capital_structure_summary(results, model, &spec.summary_config)?;
    let currency = summary.currency;
    let period = summary.as_of;
    let cashflows = results.cs_cashflows.as_ref().ok_or_else(|| {
        Error::invalid_input("Recovery waterfall requires results with cs_cashflows")
    })?;

    let known_ids: HashSet<&str> = summary.tranches.iter().map(|t| t.id.as_str()).collect();
    for (tranche_id, &price) in &spec.market_prices_pct {
        if !known_ids.contains(tranche_id.as_str()) {
            return Err(Error::invalid_input(format!(
                "Recovery waterfall market_prices_pct references unknown tranche '{tranche_id}'"
            )));
        }
        if !price.is_finite() || price < 0.0 {
            return Err(Error::invalid_input(format!(
                "Recovery waterfall market price for '{tranche_id}' must be finite and \
                 non-negative, got {price}"
            )));
        }
    }

    let ltm_ebitda = summary.ltm_ebitda;
    let positive_ebitda = ltm_ebitda.map(|m| m.amount()).filter(|a| *a > 0.0);

    // Build raw claims per tranche.
    struct RawClaim {
        id: String,
        kind: DebtInstrumentKind,
        rank: u32,
        payment_class: Option<String>,
        balance: Money,
        accrued_claim: Money,
        revolver_draw_claim: Money,
        total_claim: Money,
    }

    let mut raw_claims = Vec::with_capacity(summary.tranches.len());
    let mut retained_revolver_draw_cash = Money::zero(currency);

    if let Some(group) = &spec.group {
        for id in group.claims.keys() {
            if !known_ids.contains(id.as_str()) {
                return Err(Error::invalid_input(format!(
                    "Recovery waterfall group names an unknown tranche '{id}'"
                )));
            }
        }
    }

    for tranche in &summary.tranches {
        let accrued_claim = if spec.include_accrued_interest {
            if let Some(row) = cashflows
                .by_instrument
                .get(&tranche.id)
                .and_then(|rows| rows.get(&period))
            {
                let mut acc_native = row.accrued_interest;
                if let Some(arrears) = row.interest_arrears {
                    acc_native = acc_native.checked_add(arrears)?;
                }
                let converted = convert_money_at(
                    acc_native,
                    period,
                    currency,
                    cashflows,
                    &format!("tranche '{}' accrued claim", tranche.id),
                    None,
                )?;
                if converted.amount_decimal() > Decimal::ZERO {
                    in_minor_units(converted)
                } else {
                    Money::zero(currency)
                }
            } else {
                Money::zero(currency)
            }
        } else {
            Money::zero(currency)
        };

        let undrawn = tranche
            .undrawn_capacity
            .filter(|m| m.amount_decimal() > Decimal::ZERO)
            .map_or_else(|| Money::zero(currency), in_minor_units);
        let revolver_draw_claim = if tranche.kind == DebtInstrumentKind::RevolvingCredit {
            match spec.revolver_default_draw {
                RevolverDefaultDrawPolicy::DrawnOnly => Money::zero(currency),
                RevolverDefaultDrawPolicy::FullDrawCashRetained => {
                    retained_revolver_draw_cash =
                        retained_revolver_draw_cash.checked_add(undrawn)?;
                    undrawn
                }
                RevolverDefaultDrawPolicy::FullDrawCashBurned => undrawn,
            }
        } else {
            Money::zero(currency)
        };

        let clamped_bal = if tranche.balance.amount_decimal() > Decimal::ZERO {
            in_minor_units(tranche.balance)
        } else {
            Money::zero(currency)
        };
        let total_claim = clamped_bal
            .checked_add(accrued_claim)?
            .checked_add(revolver_draw_claim)?;

        raw_claims.push(RawClaim {
            id: tranche.id.clone(),
            kind: tranche.kind,
            rank: tranche.rank,
            payment_class: tranche.payment_class.clone(),
            balance: clamped_bal,
            accrued_claim,
            revolver_draw_claim,
            total_claim,
        });
    }

    // Eligible estate cash = summary.cash (if include_cash) + retained revolver draw cash.
    let base_cash = if spec.include_cash {
        summary
            .cash
            .filter(|m| m.amount_decimal() > Decimal::ZERO)
            .map_or_else(|| Money::zero(currency), in_minor_units)
    } else {
        Money::zero(currency)
    };
    let eligible_cash = base_cash.checked_add(retained_revolver_draw_cash)?;

    // Compute attachment / detachment amounts and optional market creation multiples by rank.
    let mut claims = Vec::with_capacity(raw_claims.len());
    let mut senior_cumulative = Money::zero(currency);

    for rank_group in raw_claims.chunk_by(|a, b| a.rank == b.rank) {
        let mut class_total = Money::zero(currency);
        for item in rank_group {
            class_total = class_total.checked_add(item.total_claim)?;
        }
        let attachment_amount = senior_cumulative;
        let detachment_amount = senior_cumulative.checked_add(class_total)?;
        let attachment_multiple = positive_ebitda
            .map(|ebitda| finite_ratio(attachment_amount.amount(), ebitda))
            .transpose()?;
        let detachment_multiple = positive_ebitda
            .map(|ebitda| finite_ratio(detachment_amount.amount(), ebitda))
            .transpose()?;

        for item in rank_group {
            let market_price_pct = spec.market_prices_pct.get(&item.id).copied();
            let market_value = market_price_pct
                .map(|price| scale_money(item.total_claim, price / 100.0, currency))
                .transpose()?;
            let implied_creation_multiple = match (market_price_pct, positive_ebitda) {
                (Some(this_price), Some(ebitda)) => {
                    // Creation EV = senior claims at par + pari-passu class at market - estate cash.
                    let mut class_at_market = Money::zero(currency);
                    for sibling in rank_group {
                        let sibling_price = spec
                            .market_prices_pct
                            .get(&sibling.id)
                            .copied()
                            .unwrap_or(this_price);
                        let sibling_mv =
                            scale_money(sibling.total_claim, sibling_price / 100.0, currency)?;
                        class_at_market = class_at_market.checked_add(sibling_mv)?;
                    }
                    let creation_ev = attachment_amount
                        .checked_add(class_at_market)?
                        .checked_sub(eligible_cash)?;
                    Some(finite_ratio(creation_ev.amount(), ebitda)?)
                }
                _ => None,
            };

            claims.push(RecoveryTrancheClaim {
                id: item.id.clone(),
                kind: item.kind,
                rank: item.rank,
                payment_class: item.payment_class.clone(),
                balance: item.balance,
                accrued_claim: item.accrued_claim,
                revolver_draw_claim: item.revolver_draw_claim,
                total_claim: item.total_claim,
                attachment_amount,
                detachment_amount,
                attachment_multiple,
                detachment_multiple,
                market_price_pct,
                market_value,
                implied_creation_multiple,
            });
        }

        senior_cumulative = detachment_amount;
    }

    let total_claims = senior_cumulative;
    let one_company;
    let group = match &spec.group {
        Some(group) => group,
        None => {
            one_company = company_group(&claims);
            &one_company
        }
    };
    let mut case_results = Vec::with_capacity(spec.cases.len());
    for case in &spec.cases {
        let (entity_values, pool_values) = match (&spec.group, &case.valuation) {
            (Some(_), ValuationInput::GroupValues { entities, pools }) => {
                (entities.clone(), pools.clone())
            }
            (Some(_), _) => {
                return Err(Error::invalid_input(format!(
                    "Recovery waterfall case '{}' must use `group_values`, because the spec has \
                     a group",
                    case.name
                )));
            }
            (None, valuation) => {
                let value = enterprise_value(valuation, ltm_ebitda, currency, &case.name)?;
                (
                    IndexMap::from([(COMPANY.to_string(), value)]),
                    IndexMap::new(),
                )
            }
        };
        let values = CaseValues {
            case: &case.name,
            entities: &entity_values,
            pools: &pool_values,
            admin_cost_fraction: spec.admin_cost_fraction,
            cash: eligible_cash,
        };
        let (enterprise_value, structure) = values.apply(group, &claims)?;
        let recovery = entity_recovery(&structure)?;

        let mut admin_costs = Money::zero(currency);
        for entity in &recovery.entities {
            admin_costs = admin_costs.checked_add(entity.administrative_cost)?;
        }
        let distributable_value = recovery.distributable_value.checked_sub(admin_costs)?;

        let mut tranche_recoveries = Vec::with_capacity(claims.len());
        let mut fulcrum_tranche_ids = Vec::new();
        for (claim_row, row) in claims.iter().zip(&recovery.claims) {
            let is_fulcrum = row.recovered.amount_decimal() > Decimal::ZERO
                && row.shortfall.amount_decimal() > Decimal::ZERO;
            if is_fulcrum {
                fulcrum_tranche_ids.push(claim_row.id.clone());
            }
            tranche_recoveries.push(TrancheRecovery {
                id: claim_row.id.clone(),
                kind: claim_row.kind,
                rank: claim_row.rank,
                payment_class: claim_row.payment_class.clone(),
                claim: claim_row.total_claim,
                recovered: row.recovered,
                shortfall: row.shortfall,
                recovery_fraction: row.recovery_rate,
                is_fulcrum,
                attachment_multiple: claim_row.attachment_multiple,
                detachment_multiple: claim_row.detachment_multiple,
                equity_cushion_before_impairment: distributable_value
                    .checked_sub(claim_row.detachment_amount)?,
            });
        }

        let total_recovery_fraction = if total_claims.amount() > 0.0 {
            Some(finite_ratio(
                recovery.total_recovered.amount(),
                total_claims.amount(),
            )?)
        } else {
            None
        };
        let (structure, entity_recovery) = if spec.group.is_some() {
            (Some(structure), Some(recovery.clone()))
        } else {
            (None, None)
        };
        case_results.push(RecoveryCaseResult {
            case_name: case.name.clone(),
            enterprise_value,
            admin_costs,
            eligible_cash,
            distributable_value,
            total_claims,
            total_recovered: recovery.total_recovered,
            total_recovery_fraction,
            residual_equity_value: recovery.outside_equity,
            fulcrum_tranche_ids,
            tranches: tranche_recoveries,
            structure,
            entity_recovery,
        });
    }

    Ok(RecoveryWaterfallReport {
        as_of: period,
        currency,
        ltm_ebitda,
        claims,
        cases: case_results,
    })
}

/// Id of the only entity when the borrower is one company.
const COMPANY: &str = "company";

fn in_minor_units(amount: Money) -> Money {
    amount.round(RoundingMode::Bankers)
}

/// Enterprise value of one company in one case.
fn enterprise_value(
    valuation: &ValuationInput,
    ltm_ebitda: Option<Money>,
    currency: Currency,
    case: &str,
) -> Result<Money> {
    match valuation {
        ValuationInput::EnterpriseValue { amount } => {
            if amount.currency() != currency {
                return Err(Error::invalid_input(format!(
                    "Recovery waterfall case '{case}' enterprise value is in {}, expected \
                     reporting currency {currency}",
                    amount.currency()
                )));
            }
            if amount.amount_decimal() < Decimal::ZERO {
                return Err(Error::invalid_input(format!(
                    "Recovery waterfall case '{case}' enterprise value must be non-negative"
                )));
            }
            Ok(in_minor_units(*amount))
        }
        ValuationInput::EbitdaMultiple { multiple } => {
            if !multiple.is_finite() || *multiple < 0.0 {
                return Err(Error::invalid_input(format!(
                    "Recovery waterfall case '{case}' EBITDA multiple must be finite and \
                     non-negative, got {multiple}"
                )));
            }
            let ebitda = ltm_ebitda
                .filter(|m| m.amount_decimal() > Decimal::ZERO)
                .ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Recovery waterfall case '{case}' uses an EBITDA multiple, which \
                         requires positive full-window LTM EBITDA"
                    ))
                })?;
            scale_money(ebitda, *multiple, currency)
        }
        ValuationInput::GroupValues { .. } => Err(Error::invalid_input(format!(
            "Recovery waterfall case '{case}' has group values, but the spec has no group"
        ))),
    }
}

/// The borrower as one company that owes every tranche by payment-class rank.
fn company_group(claims: &[RecoveryTrancheClaim]) -> RecoveryGroup {
    RecoveryGroup {
        entities: vec![GroupEntity {
            id: COMPANY.to_string(),
            owner: None,
        }],
        pools: Vec::new(),
        claims: claims
            .iter()
            .map(|claim| {
                let obligor = ClaimObligor {
                    entity: COMPANY.to_string(),
                    rank: claim.rank,
                    cap: None,
                };
                let terms = GroupClaim {
                    liens: Vec::new(),
                    obligors: vec![obligor],
                };
                (claim.id.clone(), terms)
            })
            .collect(),
        intercompany: Vec::new(),
        cash_entity: COMPANY.to_string(),
    }
}

/// What the parts of a group are worth in one case.
struct CaseValues<'a> {
    case: &'a str,
    entities: &'a IndexMap<String, Money>,
    pools: &'a IndexMap<String, Money>,
    admin_cost_fraction: f64,
    cash: Money,
}

impl CaseValues<'_> {
    /// Total value before fees and cash, and the group with its amounts.
    fn apply(
        &self,
        group: &RecoveryGroup,
        claims: &[RecoveryTrancheClaim],
    ) -> Result<(Money, RecoveryStructure)> {
        let currency = self.cash.currency();
        let error = |what: String| {
            Error::invalid_input(format!("Recovery waterfall case '{}' {what}", self.case))
        };
        let value = |kind: &str, id: &str, values: &IndexMap<String, Money>| -> Result<Money> {
            let value = *values
                .get(id)
                .ok_or_else(|| error(format!("has no value for {kind} '{id}'")))?;
            if value.currency() != currency || value.amount_decimal() < Decimal::ZERO {
                return Err(error(format!(
                    "needs a non-negative {currency} value for {kind} '{id}', got {value}"
                )));
            }
            Ok(in_minor_units(value))
        };
        let unknown =
            |kind: &str, id: &String| Err(error(format!("values an unknown {kind} '{id}'")));
        for id in self.entities.keys() {
            if group.entities.iter().all(|entity| entity.id != *id) {
                return unknown("entity", id);
            }
        }
        for id in self.pools.keys() {
            if group.pools.iter().all(|pool| pool.id != *id) {
                return unknown("pool", id);
            }
        }
        if group
            .entities
            .iter()
            .all(|entity| entity.id != group.cash_entity)
        {
            return Err(Error::invalid_input(format!(
                "Recovery waterfall group names an unknown cash_entity '{}'",
                group.cash_entity
            )));
        }

        let mut total = Money::zero(currency);
        // Value of each entity with its pools, which its fees are a fraction of.
        let mut with_pools: HashMap<&str, Money> = HashMap::new();
        let mut pools = Vec::with_capacity(group.pools.len());
        for pool in &group.pools {
            let worth = value("pool", &pool.id, self.pools)?;
            total = total.checked_add(worth)?;
            let sum = with_pools
                .entry(pool.entity.as_str())
                .or_insert_with(|| Money::zero(currency));
            *sum = sum.checked_add(worth)?;
            pools.push(CollateralPool {
                id: pool.id.clone(),
                entity: pool.entity.clone(),
                value: worth,
                haircut: 0.0,
            });
        }
        let mut entities = Vec::with_capacity(group.entities.len());
        for entity in &group.entities {
            let worth = value("entity", &entity.id, self.entities)?;
            total = total.checked_add(worth)?;
            let base = match with_pools.get(entity.id.as_str()) {
                Some(pools) => worth.checked_add(*pools)?,
                None => worth,
            };
            let cash = if entity.id == group.cash_entity {
                self.cash
            } else {
                Money::zero(currency)
            };
            entities.push(RecoveryEntity {
                id: entity.id.clone(),
                assets: worth.checked_add(cash)?,
                administrative_cost: Some(scale_money(base, self.admin_cost_fraction, currency)?),
                owner: entity.owner.clone(),
            });
        }
        let claims = claims
            .iter()
            .map(|claim| {
                let terms = group.claims.get(&claim.id).ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Recovery waterfall group has no liens or obligors for tranche '{}'",
                        claim.id
                    ))
                })?;
                Ok(EntityClaim {
                    id: claim.id.clone(),
                    amount: claim.total_claim,
                    liens: terms.liens.clone(),
                    obligors: terms.obligors.clone(),
                })
            })
            .collect::<Result<_>>()?;
        let structure = RecoveryStructure {
            entities,
            pools,
            claims,
            intercompany: group.intercompany.clone(),
        };
        Ok((total, structure))
    }
}

fn scale_money(amount: Money, factor: f64, currency: Currency) -> Result<Money> {
    let factor_dec = Decimal::try_from(factor).map_err(|_| {
        Error::invalid_input(format!(
            "Recovery waterfall scale factor {factor} cannot be represented as Decimal"
        ))
    })?;
    let scaled = amount
        .amount_decimal()
        .checked_mul(factor_dec)
        .ok_or_else(|| Error::eval("Recovery waterfall scaled amount overflowed"))?
        .round_dp(u32::from(currency.decimals()));
    Ok(Money::from_decimal(scaled, currency))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HandSetResult;
    use finstack_quant_core::dates::build_periods;
    use finstack_quant_statements::capital_structure::{
        CapitalStructureCashflows, CashflowBreakdown, PaymentClassSpec, WaterfallSpec,
    };
    use finstack_quant_statements::types::{
        CapitalStructureSpec, DebtInstrumentSpec, FinancialStatementInstrument,
    };
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use time::macros::date;

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("usd")
    }

    fn q(quarter: u8) -> PeriodId {
        PeriodId::quarter(2025, quarter).expect("q")
    }

    /// Stack:
    /// - 1L (rank 0): RCF (100 drawn, 200 commitment, 100 undrawn, 5 accrued), TL (300, 10 accrued)
    /// - 2L (rank 1): SUB (200, 0 accrued)
    ///
    /// LTM EBITDA = 100 (25/q); Cash = 50.
    fn recovery_fixture() -> (StatementResult, FinancialModelSpec) {
        let mut rcf = RevolvingCredit::example().expect("rcf");
        rcf.maturity = date!(2029 - 01 - 15);
        let mut tl = TermLoan::example().expect("tl");
        tl.maturity = date!(2030 - 06 - 30);
        let mut sub = Bond::example().expect("sub");
        sub.maturity = date!(2032 - 03 - 15);

        let mut model = FinancialModelSpec::new(
            "distressed",
            build_periods("2025Q1..2025Q4", None).expect("periods"),
        );
        model.capital_structure = Some(CapitalStructureSpec {
            debt_instruments: vec![
                DebtInstrumentSpec {
                    id: "RCF".into(),
                    spec: FinancialStatementInstrument::RevolvingCredit(rcf),
                },
                DebtInstrumentSpec {
                    id: "TL".into(),
                    spec: FinancialStatementInstrument::TermLoan(tl),
                },
                DebtInstrumentSpec {
                    id: "SUB".into(),
                    spec: FinancialStatementInstrument::Bond(sub),
                },
            ],
            meta: IndexMap::new(),
            reporting_currency: None,
            fx_policy: None,
            waterfall: Some(WaterfallSpec {
                payment_classes: vec![
                    PaymentClassSpec {
                        id: "1L".into(),
                        rank: 0,
                        instrument_ids: vec!["RCF".into(), "TL".into()],
                    },
                    PaymentClassSpec {
                        id: "2L".into(),
                        rank: 1,
                        instrument_ids: vec!["SUB".into()],
                    },
                ],
                ..WaterfallSpec::default()
            }),
            covenants: None,
            pricing_grids: Vec::new(),
            default_rate: None,
            refinancings: Vec::new(),
        });

        let qs = [q(1), q(2), q(3), q(4)];
        let make_rows = |bal: f64, acc: f64, comm: Option<f64>, undrawn: Option<f64>| {
            qs.iter()
                .map(|&p| {
                    (
                        p,
                        CashflowBreakdown {
                            interest_expense_cash: usd(2.0),
                            debt_balance: usd(bal),
                            accrued_interest: usd(acc),
                            commitment: comm.map(usd),
                            undrawn_capacity: undrawn.map(usd),
                            ..CashflowBreakdown::with_currency(Currency::USD)
                        },
                    )
                })
                .collect::<IndexMap<_, _>>()
        };

        let mut cs = CapitalStructureCashflows::new();
        cs.by_instrument.insert(
            "RCF".into(),
            make_rows(100.0, 5.0, Some(200.0), Some(100.0)),
        );
        cs.by_instrument
            .insert("TL".into(), make_rows(300.0, 10.0, None, None));
        cs.by_instrument
            .insert("SUB".into(), make_rows(200.0, 0.0, None, None));

        let mut results = StatementResult::new();
        results.cs_cashflows = Some(cs);
        results
            .set_series("ebitda", qs.iter().map(|&p| (p, 25.0)).collect())
            .expect("ebitda");
        results
            .set_series("cash", qs.iter().map(|&p| (p, 50.0)).collect())
            .expect("cash");
        (results, model)
    }

    #[test]
    fn apr_waterfall_conservation_fulcrum_and_creation_multiples() {
        let (results, model) = recovery_fixture();
        let mut summary_config = CapitalStructureSummaryConfig::new(q(4), "ebitda");
        summary_config.cash_node = Some("cash".into());

        // Claims (DrawnOnly, no accrued): RCF 100, TL 300 (1L = 400 -> 0x-4x), SUB 200 (2L = 4x-6x).
        // Estate cash = 50, admin_cost_fraction = 5%.
        // Case 1 ("3x"): EV = 300, admin = 15, cash = 50 -> distributable = 335.
        //   1L (400 total) gets 335 pro rata: RCF = 83.75, TL = 251.25; both fulcrum; SUB = 0; equity = 0.
        // Case 2 ("5x"): EV = 500, admin = 25, cash = 50 -> distributable = 525.
        //   1L paid in full (400); SUB gets 125/200 (62.5%, fulcrum); equity = 0.
        // Case 3 ("7x"): EV = 700, admin = 35, cash = 50 -> distributable = 715.
        //   All debt paid in full (600); residual equity = 115; no fulcrum.
        let spec = RecoveryWaterfallSpec {
            summary_config,
            cases: vec![
                RecoveryValuationCase {
                    name: "3x".into(),
                    valuation: ValuationInput::EbitdaMultiple { multiple: 3.0 },
                },
                RecoveryValuationCase {
                    name: "5x".into(),
                    valuation: ValuationInput::EbitdaMultiple { multiple: 5.0 },
                },
                RecoveryValuationCase {
                    name: "7x".into(),
                    valuation: ValuationInput::EbitdaMultiple { multiple: 7.0 },
                },
            ],
            admin_cost_fraction: 0.05,
            include_cash: true,
            include_accrued_interest: false,
            revolver_default_draw: RevolverDefaultDrawPolicy::DrawnOnly,
            market_prices_pct: IndexMap::from([("SUB".into(), 60.0)]),
            group: None,
        };

        let report = recovery_waterfall(&results, &model, &spec).expect("waterfall");
        assert_eq!(report.claims.len(), 3);
        assert_eq!(report.claims[0].attachment_multiple, Some(0.0));
        assert_eq!(report.claims[0].detachment_multiple, Some(4.0));
        assert_eq!(report.claims[2].attachment_multiple, Some(4.0));
        assert_eq!(report.claims[2].detachment_multiple, Some(6.0));
        // SUB market value = 200 * 0.60 = 120; creation EV = 400 + 120 - 50 = 470 -> 4.7x.
        assert_eq!(report.claims[2].market_value, Some(usd(120.0)));
        assert!((report.claims[2].implied_creation_multiple.unwrap() - 4.7).abs() < 1e-12);

        // Case 3x
        let c3 = &report.cases[0];
        assert_eq!(c3.distributable_value, usd(335.0));
        assert_eq!(c3.tranches[0].recovered, usd(83.75));
        assert_eq!(c3.tranches[1].recovered, usd(251.25));
        assert_eq!(c3.tranches[2].recovered, usd(0.0));
        assert_eq!(c3.fulcrum_tranche_ids, vec!["RCF", "TL"]);
        assert_eq!(c3.residual_equity_value, usd(0.0));
        assert_eq!(
            c3.total_recovered
                .checked_add(c3.residual_equity_value)
                .unwrap(),
            c3.distributable_value
        );

        // Case 5x
        let c5 = &report.cases[1];
        assert_eq!(c5.distributable_value, usd(525.0));
        assert_eq!(c5.tranches[0].recovered, usd(100.0));
        assert_eq!(c5.tranches[1].recovered, usd(300.0));
        assert_eq!(c5.tranches[2].recovered, usd(125.0));
        assert_eq!(c5.fulcrum_tranche_ids, vec!["SUB"]);
        assert_eq!(c5.residual_equity_value, usd(0.0));
        assert_eq!(c5.tranches[0].equity_cushion_before_impairment, usd(125.0));
        assert_eq!(c5.tranches[2].equity_cushion_before_impairment, usd(-75.0));

        // Case 7x
        let c7 = &report.cases[2];
        assert_eq!(c7.distributable_value, usd(715.0));
        assert_eq!(c7.total_recovered, usd(600.0));
        assert_eq!(c7.residual_equity_value, usd(115.0));
        assert!(c7.fulcrum_tranche_ids.is_empty());

        let table = report.to_table().expect("valid table");
        assert_eq!(table.get_row_count(), 9);
        assert_eq!(table.get_columns().len(), 12);
    }

    #[test]
    fn revolver_default_draw_policies_and_accrued_claims_shift_recoveries() {
        let (results, model) = recovery_fixture();
        let mut summary_config = CapitalStructureSummaryConfig::new(q(4), "ebitda");
        summary_config.cash_node = Some("cash".into());

        let base_spec =
            |policy: RevolverDefaultDrawPolicy, include_accrued: bool| RecoveryWaterfallSpec {
                summary_config: summary_config.clone(),
                cases: vec![RecoveryValuationCase {
                    name: "ev_450".into(),
                    valuation: ValuationInput::EnterpriseValue { amount: usd(450.0) },
                }],
                admin_cost_fraction: 0.0,
                include_cash: true,
                include_accrued_interest: include_accrued,
                revolver_default_draw: policy,
                market_prices_pct: IndexMap::new(),
                group: None,
            };

        // FullDrawCashBurned + accrued:
        // RCF claim = 100 + 5 + 100 = 205; TL claim = 300 + 10 = 310; 1L total = 515.
        // Distributable = 450 + 50 = 500 -> 1L impaired (500/515), SUB gets 0.
        let burned = recovery_waterfall(
            &results,
            &model,
            &base_spec(RevolverDefaultDrawPolicy::FullDrawCashBurned, true),
        )
        .expect("burned");
        assert_eq!(burned.claims[0].total_claim, usd(205.0));
        assert_eq!(burned.claims[1].total_claim, usd(310.0));
        assert_eq!(burned.cases[0].distributable_value, usd(500.0));
        assert_eq!(burned.cases[0].tranches[2].recovered, usd(0.0));
        assert_eq!(burned.cases[0].total_recovered, usd(500.0));

        // FullDrawCashRetained + no accrued:
        // RCF claim = 200, TL = 300 (1L = 500), SUB = 200; cash = 50 + 100 = 150 -> distributable = 600.
        // 1L paid in full (500), SUB gets 100 (50% recovery).
        let retained = recovery_waterfall(
            &results,
            &model,
            &base_spec(RevolverDefaultDrawPolicy::FullDrawCashRetained, false),
        )
        .expect("retained");
        assert_eq!(retained.cases[0].eligible_cash, usd(150.0));
        assert_eq!(retained.cases[0].distributable_value, usd(600.0));
        assert_eq!(retained.cases[0].tranches[0].recovered, usd(200.0));
        assert_eq!(retained.cases[0].tranches[1].recovered, usd(300.0));
        assert_eq!(retained.cases[0].tranches[2].recovered, usd(100.0));
    }

    /// The term loan and revolver share OpCo's plant; the holding company
    /// guarantees the term loan up to 60, and owes the subordinated bond alone.
    fn group_spec() -> RecoveryWaterfallSpec {
        let owes = |entity: &str, cap: Option<f64>| ClaimObligor {
            entity: entity.into(),
            rank: 1,
            cap: cap.map(usd),
        };
        let secured = |obligors: Vec<ClaimObligor>| GroupClaim {
            liens: vec![ClaimLien {
                pool: "plant".into(),
                rank: 1,
            }],
            obligors,
        };
        let mut summary_config = CapitalStructureSummaryConfig::new(q(4), "ebitda");
        summary_config.cash_node = Some("cash".into());
        RecoveryWaterfallSpec {
            summary_config,
            cases: vec![RecoveryValuationCase {
                name: "downside".into(),
                valuation: ValuationInput::GroupValues {
                    entities: IndexMap::from([
                        ("HoldCo".to_string(), usd(100.0)),
                        ("OpCo".to_string(), usd(40.0)),
                    ]),
                    pools: IndexMap::from([("plant".to_string(), usd(200.0))]),
                },
            }],
            admin_cost_fraction: 0.05,
            include_cash: true,
            include_accrued_interest: false,
            revolver_default_draw: RevolverDefaultDrawPolicy::DrawnOnly,
            market_prices_pct: IndexMap::new(),
            group: Some(RecoveryGroup {
                entities: vec![
                    GroupEntity {
                        id: "HoldCo".into(),
                        owner: None,
                    },
                    GroupEntity {
                        id: "OpCo".into(),
                        owner: Some("HoldCo".into()),
                    },
                ],
                pools: vec![GroupPool {
                    id: "plant".into(),
                    entity: "OpCo".into(),
                }],
                claims: IndexMap::from([
                    ("RCF".to_string(), secured(vec![owes("OpCo", None)])),
                    (
                        "TL".to_string(),
                        secured(vec![owes("OpCo", None), owes("HoldCo", Some(60.0))]),
                    ),
                    (
                        "SUB".to_string(),
                        GroupClaim {
                            liens: vec![],
                            obligors: vec![owes("HoldCo", None)],
                        },
                    ),
                ]),
                intercompany: vec![],
                cash_entity: "OpCo".into(),
            }),
        }
    }

    /// The plant pays 50 and 150. OpCo has 40 + 50 of cash less 5% of 240 = 78 for
    /// deficiencies of 50 and 150: 19.50 and 58.50. HoldCo has 100 less 5 = 95 for the
    /// guarantee, which counts at 60, and the bond of 200: 21.92 and 73.08.
    #[test]
    fn a_group_pays_each_tranche_from_its_own_entities() {
        let (results, model) = recovery_fixture();
        let report = recovery_waterfall(&results, &model, &group_spec()).expect("group");
        let case = &report.cases[0];
        assert_eq!(case.enterprise_value, usd(340.0));
        assert_eq!(case.admin_costs, usd(17.0));
        assert_eq!(case.distributable_value, usd(373.0));
        let recovered: Vec<Money> = case.tranches.iter().map(|row| row.recovered).collect();
        assert_eq!(recovered, [usd(69.5), usd(230.42), usd(73.08)]);
        assert_eq!(case.total_recovered, usd(373.0));
        assert_eq!(case.residual_equity_value, usd(0.0));
        let sources = &case.entity_recovery.as_ref().expect("sources").claims[1].sources;
        let paid: Vec<Money> = sources.iter().map(|source| source.amount).collect();
        assert_eq!(paid, [usd(150.0), usd(58.5), usd(21.92)]);
    }

    #[test]
    fn a_group_and_its_values_must_fit_each_other() {
        let (results, model) = recovery_fixture();
        let error = |edit: fn(&mut RecoveryWaterfallSpec)| {
            let mut spec = group_spec();
            edit(&mut spec);
            recovery_waterfall(&results, &model, &spec)
                .expect_err("invalid group")
                .to_string()
        };
        type Change = fn(&mut RecoveryWaterfallSpec);
        let cases: [(Change, &str); 5] = [
            (|spec| spec.group = None, "no group"),
            (
                |spec| {
                    spec.cases[0].valuation = ValuationInput::EbitdaMultiple { multiple: 3.0 };
                },
                "group_values",
            ),
            (
                |spec| {
                    let group = spec.group.as_mut().expect("group");
                    group.claims.shift_remove("SUB");
                },
                "'SUB'",
            ),
            (
                |spec| spec.group.as_mut().expect("group").cash_entity = "Other".into(),
                "'Other'",
            ),
            (
                |spec| {
                    let ValuationInput::GroupValues { pools, .. } = &mut spec.cases[0].valuation
                    else {
                        panic!("group values");
                    };
                    pools.clear();
                },
                "'plant'",
            ),
        ];
        for (edit, expected) in cases {
            let message = error(edit);
            assert!(message.contains(expected), "{expected}: {message}");
        }
    }
}
