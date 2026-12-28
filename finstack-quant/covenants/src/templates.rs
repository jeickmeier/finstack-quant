//! Deal-package assembly helpers built exclusively from explicit agreement terms.
//!
//! No cure periods, margin increases, cash-sweep fractions, metric names, or
//! denominators are defaulted by these helpers.

use crate::engine::{
    ComparisonRounding, ConsequenceConflictPolicy, Covenant, CovenantConsequence, CovenantEngine,
    CovenantScope, CovenantSpec, CovenantType, CovenantValue, IndeterminatePolicy,
    SpringingCondition,
};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Shared operative terms explicitly supplied by the credit agreement for one template entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
// `cure_period_days` is mandatory yet nullable: `deserialize_with` makes serde
// reject omitted keys, and listing every mandatory field here keeps the
// `null` branch intact (unlike `#[schemars(required)]`).
#[schemars(extend("required" = [
    "label",
    "scope",
    "test_frequency",
    "is_active",
    "cure_period_days",
    "consequences",
]))]
pub struct TemplateCovenantTerms {
    /// Exact non-blank instance label used in reports, history, and waivers.
    pub label: String,
    /// Maintenance or incurrence scope.
    pub scope: CovenantScope,
    /// Nominal agreement testing frequency (caller owns actual test dates).
    pub test_frequency: Tenor,
    /// Whether the covenant is active in the agreement.
    pub is_active: bool,
    /// Explicit calendar-day cure period, or `None` for no cure period.
    #[serde(deserialize_with = "crate::wire::deserialize_required_option")]
    pub cure_period_days: Option<i32>,
    /// Explicit ordered breach consequences (may be empty `[]`).
    pub consequences: Vec<CovenantConsequence>,
    /// Optional springing activation trigger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub springing_condition: Option<SpringingCondition>,
    /// Policy for invalid ratio domains.
    #[serde(default)]
    pub indeterminate_policy: IndeterminatePolicy,
    /// Optional comparison rounding rule specified by the agreement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison_rounding: Option<ComparisonRounding>,
}

/// Explicit agreement inputs for a built-in ratio covenant inside a template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RatioTemplateTerm {
    /// Operative covenant terms (label, scope, cadence, activation, cure, consequences).
    pub terms: TemplateCovenantTerms,
    /// Finite non-negative ratio threshold (turns or decimal fraction per variant).
    pub threshold: f64,
    /// Exact metric identifier supplying the ratio.
    pub metric_id: String,
    /// Exact metric identifier supplying the same-period denominator.
    pub denominator_metric_id: String,
}

/// Explicit agreement inputs for a monetary covenant (`MaxCapex` / `MinLiquidity`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MonetaryTemplateTerm {
    /// Operative covenant terms.
    pub terms: TemplateCovenantTerms,
    /// Exact non-negative `Money` or `Decimal` threshold.
    pub threshold: CovenantValue,
    /// Exact metric identifier supplying the monetary observation.
    pub metric_id: String,
}

/// Explicit agreement inputs for a qualitative (`Negative` / `Affirmative`) covenant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QualitativeTemplateTerm {
    /// Operative covenant terms.
    pub terms: TemplateCovenantTerms,
    /// Non-blank description of the restriction or requirement.
    pub description: String,
}

/// Paired project-finance DSCR tiers sharing one explicit DSCR definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectFinanceDscrTiers {
    /// Exact metric identifier shared by both default and lock-up DSCR tests.
    pub metric_id: String,
    /// Exact denominator metric identifier shared by both tests.
    pub denominator_metric_id: String,
    /// Minimum default DSCR floor in turns.
    pub default_dscr: f64,
    /// Operative terms for the default DSCR test.
    pub default_terms: TemplateCovenantTerms,
    /// Strictly higher DSCR threshold in turns triggering distribution lock-up.
    pub lockup_dscr: f64,
    /// Operative terms for the distribution lock-up DSCR test.
    pub lockup_terms: TemplateCovenantTerms,
}

/// Named covenant package assembled solely from explicit agreement terms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CovenantTemplate {
    /// Leveraged buyout package: debt/EBITDA, interest coverage, FCC, and capex.
    LboStandard {
        /// Maximum debt-to-EBITDA covenant.
        debt_to_ebitda: RatioTemplateTerm,
        /// Minimum interest-coverage covenant.
        interest_coverage: RatioTemplateTerm,
        /// Minimum fixed-charge-coverage covenant.
        fixed_charge_coverage: RatioTemplateTerm,
        /// Maximum capital-expenditure covenant (exact `Money`/`Decimal`).
        max_capex: MonetaryTemplateTerm,
        /// Explicit agreement conflict policy for competing actions.
        conflict_policy: ConsequenceConflictPolicy,
    },
    /// Covenant-lite package: total leverage, senior leverage, and qualitative negative restriction.
    CovLite {
        /// Maximum total leverage covenant.
        total_leverage: RatioTemplateTerm,
        /// Maximum senior leverage covenant.
        senior_leverage: RatioTemplateTerm,
        /// Qualitative restriction requiring external assessment.
        negative_restriction: QualitativeTemplateTerm,
        /// Explicit agreement conflict policy for competing actions.
        conflict_policy: ConsequenceConflictPolicy,
    },
    /// Commercial real-estate package: DSCR, debt yield, and LTV.
    RealEstate {
        /// Minimum DSCR covenant.
        min_dscr: RatioTemplateTerm,
        /// Minimum debt-yield covenant.
        min_debt_yield: RatioTemplateTerm,
        /// Maximum LTV covenant.
        max_ltv: RatioTemplateTerm,
        /// Explicit agreement conflict policy governing competing sweeps/actions.
        conflict_policy: ConsequenceConflictPolicy,
    },
    /// Project-finance package: paired DSCR default/lock-up tiers, liquidity, and net leverage.
    ProjectFinance {
        /// Shared DSCR default and strictly higher lock-up tiers.
        dscr_tiers: ProjectFinanceDscrTiers,
        /// Minimum liquidity reserve covenant (exact `Money`/`Decimal`).
        min_liquidity: MonetaryTemplateTerm,
        /// Maximum net debt-to-EBITDA covenant.
        max_net_leverage: RatioTemplateTerm,
        /// Explicit agreement conflict policy for competing actions.
        conflict_policy: ConsequenceConflictPolicy,
    },
}

impl CovenantTemplate {
    /// Return the canonical serde kind of this lending covenant package.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::LboStandard { .. } => "lbo_standard",
            Self::CovLite { .. } => "cov_lite",
            Self::RealEstate { .. } => "real_estate",
            Self::ProjectFinance { .. } => "project_finance",
        }
    }

    /// Return the agreement conflict policy carried by this template.
    #[must_use]
    pub const fn conflict_policy(&self) -> ConsequenceConflictPolicy {
        match *self {
            Self::LboStandard {
                conflict_policy, ..
            }
            | Self::CovLite {
                conflict_policy, ..
            }
            | Self::RealEstate {
                conflict_policy, ..
            }
            | Self::ProjectFinance {
                conflict_policy, ..
            } => conflict_policy,
        }
    }

    /// Parse and validate a `CovenantTemplate` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the template.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, missing
    /// operative terms, or invalid specs.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantTemplate")?;
        let _ = covenant_template(&value)?;
        Ok(value)
    }

    /// Serialize this validated template to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        let _ = covenant_template(self)?;
        to_canonical_json_string(self)
    }
}

/// Expand a named template into validated [`CovenantSpec`]s matching individual construction.
///
/// # Arguments
///
/// * `template` - Package carrying all explicit agreement terms.
///
/// # Errors
///
/// Returns [`Error::Validation`] when any operative field, threshold, metric or
/// denominator binding, duplicate label, or project-finance DSCR tier ordering
/// (`lockup_dscr > default_dscr`) is invalid.
pub fn covenant_template(template: &CovenantTemplate) -> Result<Vec<CovenantSpec>> {
    let specs = match template {
        CovenantTemplate::LboStandard {
            debt_to_ebitda,
            interest_coverage,
            fixed_charge_coverage,
            max_capex,
            ..
        } => vec![
            build_ratio(
                CovenantType::MaxDebtToEbitda {
                    threshold: debt_to_ebitda.threshold,
                },
                debt_to_ebitda,
            ),
            build_ratio(
                CovenantType::MinInterestCoverage {
                    threshold: interest_coverage.threshold,
                },
                interest_coverage,
            ),
            build_ratio(
                CovenantType::MinFixedChargeCoverage {
                    threshold: fixed_charge_coverage.threshold,
                },
                fixed_charge_coverage,
            ),
            build_monetary(
                CovenantType::MaxCapex {
                    threshold: max_capex.threshold,
                },
                max_capex,
            ),
        ],
        CovenantTemplate::CovLite {
            total_leverage,
            senior_leverage,
            negative_restriction,
            ..
        } => vec![
            build_ratio(
                CovenantType::MaxTotalLeverage {
                    threshold: total_leverage.threshold,
                },
                total_leverage,
            ),
            build_ratio(
                CovenantType::MaxSeniorLeverage {
                    threshold: senior_leverage.threshold,
                },
                senior_leverage,
            ),
            CovenantSpec::qualitative(build_covenant(
                CovenantType::Negative {
                    restriction: negative_restriction.description.clone(),
                },
                &negative_restriction.terms,
            )),
        ],
        CovenantTemplate::RealEstate {
            min_dscr,
            min_debt_yield,
            max_ltv,
            ..
        } => vec![
            build_ratio(
                CovenantType::MinDscr {
                    threshold: min_dscr.threshold,
                },
                min_dscr,
            ),
            build_ratio(
                CovenantType::MinDebtYield {
                    threshold: min_debt_yield.threshold,
                },
                min_debt_yield,
            ),
            build_ratio(
                CovenantType::MaxLtv {
                    threshold: max_ltv.threshold,
                },
                max_ltv,
            ),
        ],
        CovenantTemplate::ProjectFinance {
            dscr_tiers,
            min_liquidity,
            max_net_leverage,
            ..
        } => {
            if !dscr_tiers.default_dscr.is_finite()
                || !dscr_tiers.lockup_dscr.is_finite()
                || dscr_tiers.default_dscr < 0.0
                || dscr_tiers.lockup_dscr < 0.0
            {
                return Err(Error::Validation(
                    "project finance DSCR thresholds must be finite and non-negative".into(),
                ));
            }
            if dscr_tiers.lockup_dscr <= dscr_tiers.default_dscr {
                return Err(Error::Validation(format!(
                    "project finance `lockup_dscr` ({}) must be strictly greater than `default_dscr` ({})",
                    dscr_tiers.lockup_dscr, dscr_tiers.default_dscr
                )));
            }
            vec![
                CovenantSpec::with_metric(
                    build_covenant(
                        CovenantType::MinDscr {
                            threshold: dscr_tiers.default_dscr,
                        },
                        &dscr_tiers.default_terms,
                    ),
                    dscr_tiers.metric_id.clone(),
                )
                .with_denominator_metric(dscr_tiers.denominator_metric_id.clone()),
                CovenantSpec::with_metric(
                    build_covenant(
                        CovenantType::MinDscr {
                            threshold: dscr_tiers.lockup_dscr,
                        },
                        &dscr_tiers.lockup_terms,
                    ),
                    dscr_tiers.metric_id.clone(),
                )
                .with_denominator_metric(dscr_tiers.denominator_metric_id.clone()),
                build_monetary(
                    CovenantType::MinLiquidity {
                        threshold: min_liquidity.threshold,
                    },
                    min_liquidity,
                ),
                build_ratio(
                    CovenantType::MaxNetDebtToEbitda {
                        threshold: max_net_leverage.threshold,
                    },
                    max_net_leverage,
                ),
            ]
        }
    };
    CovenantEngine::new(specs.clone()).validate()?;
    Ok(specs)
}

fn build_covenant(cov_type: CovenantType, terms: &TemplateCovenantTerms) -> Covenant {
    let mut cov = Covenant::new(
        cov_type,
        terms.label.clone(),
        terms.scope,
        terms.test_frequency,
        terms.is_active,
        terms.cure_period_days,
    )
    .with_consequences(terms.consequences.clone())
    .with_indeterminate_policy(terms.indeterminate_policy);
    if let Some(cond) = &terms.springing_condition {
        cov = cov.with_springing_condition(cond.clone());
    }
    if let Some(rounding) = terms.comparison_rounding {
        cov = cov.with_comparison_rounding(rounding);
    }
    cov
}

fn build_ratio(cov_type: CovenantType, term: &RatioTemplateTerm) -> CovenantSpec {
    CovenantSpec::with_metric(
        build_covenant(cov_type, &term.terms),
        term.metric_id.clone(),
    )
    .with_denominator_metric(term.denominator_metric_id.clone())
}

fn build_monetary(cov_type: CovenantType, term: &MonetaryTemplateTerm) -> CovenantSpec {
    CovenantSpec::with_metric(
        build_covenant(cov_type, &term.terms),
        term.metric_id.clone(),
    )
}
