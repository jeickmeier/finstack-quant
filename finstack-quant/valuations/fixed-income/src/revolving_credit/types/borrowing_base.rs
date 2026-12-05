//! Corporate asset-based lending (ABL) borrowing-base, overadvance cure, and
//! term-out specifications for [`RevolvingCredit`](super::RevolvingCredit).
//!
//! Unlike structured-credit loan-pool borrowing bases (which aggregate
//! loan-level `AssetPool` positions), a corporate ABL revolver sizes
//! availability from working-capital collateral buckets (eligible accounts
//! receivable, inventory, cash, machinery & equipment) or a dated borrowing
//! base cap schedule, minus availability/dilution reserves.
//!
//! Market ABL convention separates **contractual commitment** from
//! **borrowing-base availability**:
//! - Facility fees and undrawn commitment fees continue accruing on the
//!   contractual commitment.
//! - Borrowing availability, draw validation, overadvance cure, and stochastic
//!   utilization caps use `effective_limit = min(commitment, borrowing_base)`.

use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_cashflows::builder::{AmortizationSpec, Notional};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::validation;
use rust_decimal::Decimal;

/// One collateral bucket contributing to a corporate ABL borrowing base
/// (for example eligible accounts receivable at an 85% advance rate or
/// eligible inventory at a 50% advance rate with a sublimit).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AblCollateralCategory {
    /// Unique identifier for the collateral category (for example `"accounts_receivable"`).
    pub name: String,
    /// Opening eligible collateral balance in force from `issue_date`, in the
    /// facility currency (non-negative).
    pub eligible_balance: Money,
    /// Advance rate applied to eligible collateral, as a decimal in `[0, 1]`
    /// (for example `0.85` for 85%).
    pub advance_rate: f64,
    /// Optional dollar cap on this category's borrowing-base contribution, in
    /// the facility currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sublimit: Option<Money>,
    /// Optional maximum share of the gross borrowing base that this category
    /// may represent, as a decimal in `(0, 1]` (for example `0.35` caps
    /// inventory at 35% of gross borrowing base).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concentration: Option<f64>,
}

/// Availability or dilution reserve deducted from the gross ABL borrowing base
/// (for example landlord rent reserve, dilution reserve, or bank-product reserve).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AblReserve {
    /// Human-readable reserve name (for example `"dilution_reserve"`).
    pub name: String,
    /// Reserve amount deducted from gross borrowing base, in the facility
    /// currency (non-negative).
    pub amount: Money,
}

/// Dated borrowing-base certificate update revising collateral balances and/or
/// availability reserves from `date` onward (piecewise constant).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AblBalanceUpdate {
    /// Effective date of the borrowing-base certificate (strictly after
    /// `issue_date` and on or before `maturity`).
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub date: Date,
    /// Updated eligible balances keyed by [`AblCollateralCategory::name`].
    /// Categories omitted from the map retain their prior balance.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub category_balances: BTreeMap<String, Money>,
    /// Optional replacement reserve schedule effective from `date` onward.
    /// `None` retains the previously active reserves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserves: Option<Vec<AblReserve>>,
}

/// Corporate ABL borrowing-base specification capping drawable availability on a
/// [`RevolvingCredit`](super::RevolvingCredit).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CorporateBorrowingBaseSpec {
    /// Piecewise-constant dated borrowing-base cap schedule `(date, cap)`.
    ///
    /// Before the first scheduled date no borrowing-base cap applies; on and
    /// after each date the corresponding cap remains in force until the next
    /// entry.
    Schedule {
        /// Ordered `(effective_date, borrowing_base_cap)` pairs with strictly
        /// increasing dates and non-negative amounts in the facility currency.
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")
        )]
        caps: Vec<(Date, Money)>,
    },
    /// Collateral-bucket borrowing base with per-category advance rates,
    /// dollar sublimits, concentration caps, availability reserves, and dated
    /// borrowing-base certificate updates.
    Collateral {
        /// Opening collateral buckets and advance-rate rules.
        categories: Vec<AblCollateralCategory>,
        /// Opening availability/dilution reserves deducted from gross
        /// borrowing base.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        reserves: Vec<AblReserve>,
        /// Dated borrowing-base certificate updates, strictly increasing in date.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        balance_updates: Vec<AblBalanceUpdate>,
    },
}

impl CorporateBorrowingBaseSpec {
    /// Validate borrowing-base terms against the facility currency and horizon.
    ///
    /// # Arguments
    ///
    /// * `currency` - Contractual currency of the enclosing revolving facility.
    /// * `issue_date` - Facility issue/commitment date.
    /// * `maturity` - Facility contractual maturity date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when categories or schedule caps are empty,
    /// dates are out of order or outside `[issue_date, maturity]`, advance
    /// rates or concentration caps fall outside valid bounds, amounts are
    /// negative or mismatched in currency, or an update references an unknown
    /// collateral category.
    pub fn validate(
        &self,
        currency: Currency,
        issue_date: Date,
        maturity: Date,
    ) -> finstack_quant_core::Result<()> {
        match self {
            Self::Schedule { caps } => {
                validation::require_with(!caps.is_empty(), || {
                    "RevolvingCredit borrowing_base.caps must be non-empty".to_string()
                })?;
                let mut prev: Option<Date> = None;
                for (idx, (date, cap)) in caps.iter().enumerate() {
                    validation::require_with(*date >= issue_date && *date <= maturity, || {
                        format!(
                            "RevolvingCredit borrowing_base.caps[{idx}] dated {date} must lie \
                             within [{issue_date}, {maturity}]"
                        )
                    })?;
                    if let Some(p) = prev {
                        validation::require_with(*date > p, || {
                            format!(
                                "RevolvingCredit borrowing_base.caps dates must be strictly \
                                 increasing: [{idx}] {date} <= {p}"
                            )
                        })?;
                    }
                    prev = Some(*date);
                    validation::validate_money_currency(
                        *cap,
                        currency,
                        "RevolvingCredit borrowing_base cap currency",
                    )?;
                    validation::require_with(cap.amount() >= 0.0, || {
                        format!(
                            "RevolvingCredit borrowing_base.caps[{idx}] must be non-negative, got {cap}"
                        )
                    })?;
                }
                Ok(())
            }
            Self::Collateral {
                categories,
                reserves,
                balance_updates,
            } => {
                validation::require_with(!categories.is_empty(), || {
                    "RevolvingCredit borrowing_base.categories must be non-empty".to_string()
                })?;
                let mut names = BTreeSet::new();
                for (idx, cat) in categories.iter().enumerate() {
                    validation::require_with(!cat.name.trim().is_empty(), || {
                        format!(
                            "RevolvingCredit borrowing_base.categories[{idx}].name must be non-empty"
                        )
                    })?;
                    validation::require_with(names.insert(cat.name.as_str()), || {
                        format!(
                            "RevolvingCredit borrowing_base.categories contains duplicate category '{}'",
                            cat.name
                        )
                    })?;
                    validation::validate_money_currency(
                        cat.eligible_balance,
                        currency,
                        "RevolvingCredit borrowing_base category eligible_balance currency",
                    )?;
                    validation::require_with(cat.eligible_balance.amount() >= 0.0, || {
                        format!(
                            "RevolvingCredit borrowing_base category '{}' eligible_balance must be \
                             non-negative, got {}",
                            cat.name, cat.eligible_balance
                        )
                    })?;
                    validation::require_with(
                        cat.advance_rate.is_finite() && (0.0..=1.0).contains(&cat.advance_rate),
                        || {
                            format!(
                                "RevolvingCredit borrowing_base category '{}' advance_rate must be \
                                 a finite decimal in [0, 1], got {}",
                                cat.name, cat.advance_rate
                            )
                        },
                    )?;
                    if let Some(sublimit) = cat.sublimit {
                        validation::validate_money_currency(
                            sublimit,
                            currency,
                            "RevolvingCredit borrowing_base category sublimit currency",
                        )?;
                        validation::require_with(sublimit.amount() >= 0.0, || {
                            format!(
                                "RevolvingCredit borrowing_base category '{}' sublimit must be \
                                 non-negative, got {sublimit}",
                                cat.name
                            )
                        })?;
                    }
                    if let Some(max_conc) = cat.max_concentration {
                        validation::require_with(
                            max_conc.is_finite() && max_conc > 0.0 && max_conc <= 1.0,
                            || {
                                format!(
                                    "RevolvingCredit borrowing_base category '{}' max_concentration \
                                     must be a finite decimal in (0, 1], got {max_conc}",
                                    cat.name
                                )
                            },
                        )?;
                    }
                }
                validate_reserves(reserves, currency, "borrowing_base.reserves")?;
                let mut prev: Option<Date> = None;
                for (idx, update) in balance_updates.iter().enumerate() {
                    validation::require_with(
                        update.date > issue_date && update.date <= maturity,
                        || {
                            format!(
                                "RevolvingCredit borrowing_base.balance_updates[{idx}] dated {} \
                                 must lie after issue_date ({issue_date}) and on or before maturity ({maturity})",
                                update.date
                            )
                        },
                    )?;
                    if let Some(p) = prev {
                        validation::require_with(update.date > p, || {
                            format!(
                                "RevolvingCredit borrowing_base.balance_updates dates must be \
                                 strictly increasing: [{idx}] {} <= {p}",
                                update.date
                            )
                        })?;
                    }
                    prev = Some(update.date);
                    for (cat_name, balance) in &update.category_balances {
                        validation::require_with(names.contains(cat_name.as_str()), || {
                            format!(
                                "RevolvingCredit borrowing_base.balance_updates[{idx}] references \
                                 unknown collateral category '{cat_name}'"
                            )
                        })?;
                        validation::validate_money_currency(
                            *balance,
                            currency,
                            "RevolvingCredit borrowing_base update balance currency",
                        )?;
                        validation::require_with(balance.amount() >= 0.0, || {
                            format!(
                                "RevolvingCredit borrowing_base.balance_updates[{idx}] category \
                                 '{cat_name}' balance must be non-negative, got {balance}"
                            )
                        })?;
                    }
                    if let Some(updated_reserves) = &update.reserves {
                        validate_reserves(
                            updated_reserves,
                            currency,
                            &format!("borrowing_base.balance_updates[{idx}].reserves"),
                        )?;
                    }
                }
                Ok(())
            }
        }
    }

    /// Evaluate the borrowing-base cap in force on `date`.
    ///
    /// Returns `None` only for [`Self::Schedule`] when `date` precedes the
    /// earliest scheduled cap entry.
    ///
    /// # Arguments
    ///
    /// * `date` - Date on which to evaluate eligible collateral and reserves.
    /// * `currency` - Facility currency used for zero/floored monetary output.
    #[must_use]
    pub fn borrowing_base_at(&self, date: Date, currency: Currency) -> Option<Money> {
        match self {
            Self::Schedule { caps } => caps
                .iter()
                .rev()
                .find(|(d, _)| *d <= date)
                .map(|(_, cap)| *cap),
            Self::Collateral {
                categories,
                reserves,
                balance_updates,
            } => {
                let mut balances: Vec<f64> = categories
                    .iter()
                    .map(|cat| cat.eligible_balance.amount())
                    .collect();
                let mut active_reserves: &[AblReserve] = reserves;
                for update in balance_updates {
                    if update.date > date {
                        break;
                    }
                    for (idx, cat) in categories.iter().enumerate() {
                        if let Some(updated) = update.category_balances.get(&cat.name) {
                            balances[idx] = updated.amount();
                        }
                    }
                    if let Some(updated_reserves) = &update.reserves {
                        active_reserves = updated_reserves;
                    }
                }

                // 1. Raw advance * sublimit cap per category.
                let mut contributions: Vec<f64> = categories
                    .iter()
                    .enumerate()
                    .map(|(idx, cat)| {
                        let raw = balances[idx] * cat.advance_rate;
                        match cat.sublimit {
                            Some(sub) => raw.min(sub.amount()),
                            None => raw,
                        }
                        .max(0.0)
                    })
                    .collect();

                // 2. Enforce concentration caps as maximum share of total gross borrowing base.
                //    If every category carries a cap summing below 100%, no positive vector can
                //    satisfy all shares simultaneously, so gross borrowing base is zero.
                let all_capped = categories.iter().all(|c| c.max_concentration.is_some());
                let cap_sum: f64 = categories.iter().filter_map(|c| c.max_concentration).sum();
                if all_capped && cap_sum < 1.0 - 1e-12 {
                    contributions.fill(0.0);
                } else if categories.iter().any(|c| c.max_concentration.is_some()) {
                    for _ in 0..64 {
                        let mut max_delta = 0.0_f64;
                        for (idx, cat) in categories.iter().enumerate() {
                            let Some(max_share) = cat.max_concentration else {
                                continue;
                            };
                            if max_share >= 1.0 {
                                continue;
                            }
                            let others: f64 = contributions
                                .iter()
                                .enumerate()
                                .filter(|&(j, _)| j != idx)
                                .map(|(_, &v)| v)
                                .sum();
                            let cap = (max_share / (1.0 - max_share)) * others;
                            let next = contributions[idx].min(cap).max(0.0);
                            let delta = (contributions[idx] - next).abs();
                            if delta > max_delta {
                                max_delta = delta;
                            }
                            contributions[idx] = next;
                        }
                        if max_delta <= 1e-12 {
                            break;
                        }
                    }
                }

                let gross: f64 = contributions.into_iter().sum();
                let total_reserves: f64 = active_reserves.iter().map(|r| r.amount.amount()).sum();
                let net = (gross - total_reserves).max(0.0);
                Some(Money::new(net, currency).unwrap_or_else(|_| Money::from((0_i64, currency))))
            }
        }
    }

    /// Return all dated change points strictly after `issue_date` where the
    /// borrowing base may change.
    ///
    /// # Arguments
    ///
    /// * `issue_date` - Facility origination date; entries on `issue_date` are
    ///   opening values rather than intra-life steps.
    #[must_use]
    pub fn step_dates(&self, issue_date: Date) -> Vec<Date> {
        match self {
            Self::Schedule { caps } => caps
                .iter()
                .map(|(d, _)| *d)
                .filter(|d| *d > issue_date)
                .collect(),
            Self::Collateral {
                balance_updates, ..
            } => balance_updates
                .iter()
                .map(|u| u.date)
                .filter(|d| *d > issue_date)
                .collect(),
        }
    }
}

fn validate_reserves(
    reserves: &[AblReserve],
    currency: Currency,
    context: &str,
) -> finstack_quant_core::Result<()> {
    for (idx, reserve) in reserves.iter().enumerate() {
        validation::require_with(!reserve.name.trim().is_empty(), || {
            format!("RevolvingCredit {context}[{idx}].name must be non-empty")
        })?;
        validation::validate_money_currency(
            reserve.amount,
            currency,
            &format!("RevolvingCredit {context}[{idx}] currency"),
        )?;
        validation::require_with(reserve.amount.amount() >= 0.0, || {
            format!(
                "RevolvingCredit {context}[{idx}] ('{}') must be non-negative, got {}",
                reserve.name, reserve.amount
            )
        })?;
    }
    Ok(())
}

/// Policy applied when a commitment step-down, borrowing-base contraction, or
/// letter-of-credit issuance causes `drawn + lc_outstanding` to exceed the
/// facility's effective limit `min(commitment, borrowing_base)`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OveradvancePolicy {
    /// Reject any commitment step-down or borrowing-base contraction that
    /// leaves `drawn + lc_outstanding > effective_limit`.
    #[default]
    Error,
    /// Automatically emit a mandatory `CFKind::PrePayment` on the overadvance
    /// date equal to `drawn + lc_outstanding - effective_limit` to restore
    /// compliance. Still returns an error if `lc_outstanding` alone exceeds
    /// `effective_limit`.
    AutoPaydown,
}

/// Term-out conversion specification turning a revolving credit facility into
/// an amortizing term loan on [`conversion_date`](Self::conversion_date).
///
/// On `conversion_date`:
/// - Revolving availability terminates (no further draws; undrawn commitment
///   and facility fees cease).
/// - A one-off conversion fee (`term_out_fee_bp` × converted balance) is
///   emitted if positive.
/// - `term_out_margin_step_bp` is added cumulatively to the coupon margin for
///   the post-conversion amortizing leg.
/// - Remaining drawn balance amortizes from `conversion_date` to `maturity`
///   under [`amortization`](Self::amortization) through `CashFlowBuilder`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RevolverTermOutSpec {
    /// Date the revolving period ends and the drawn balance converts to an
    /// amortizing term loan (strictly inside `(issue_date, maturity)`).
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub conversion_date: Date,
    /// Amortization schedule applied to the converted balance over
    /// `[conversion_date, maturity]`.
    pub amortization: AmortizationSpec,
    /// One-off term-out conversion fee in basis points of the converted drawn
    /// balance (non-negative; `50` = 0.50%). Defaults to zero.
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub term_out_fee_bp: Decimal,
    /// Cumulative margin step in basis points applied from `conversion_date`
    /// onward (`100` = +1.00%). Defaults to zero.
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub term_out_margin_step_bp: Decimal,
}

impl RevolverTermOutSpec {
    /// Validate the term-out conversion parameters against the facility horizon.
    ///
    /// # Arguments
    ///
    /// * `commitment` - Facility opening commitment (currency and ceiling for amortization check).
    /// * `issue_date` - Facility issue/commitment date.
    /// * `maturity` - Facility contractual maturity date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `conversion_date` is outside
    /// `(issue_date, maturity)`, `term_out_fee_bp` is negative, or
    /// `amortization` fails structural validation.
    pub fn validate(
        &self,
        commitment: Money,
        issue_date: Date,
        maturity: Date,
    ) -> finstack_quant_core::Result<()> {
        validation::require_with(
            self.conversion_date > issue_date && self.conversion_date < maturity,
            || {
                format!(
                    "RevolvingCredit term_out.conversion_date ({}) must lie strictly between \
                     issue_date ({issue_date}) and maturity ({maturity})",
                    self.conversion_date
                )
            },
        )?;
        validation::require_with(self.term_out_fee_bp >= Decimal::ZERO, || {
            format!(
                "RevolvingCredit term_out.term_out_fee_bp must be non-negative, got {}",
                self.term_out_fee_bp
            )
        })?;
        Notional {
            initial: commitment,
            amort: self.amortization.clone(),
        }
        .validate()?;
        Ok(())
    }
}
