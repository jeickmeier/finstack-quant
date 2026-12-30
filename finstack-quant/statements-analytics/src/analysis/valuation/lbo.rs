//! Dated source and use reconciliation for a single-currency LBO transaction.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_statements::checks::CheckReport;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::FinancialModelSpec;

use crate::analysis::checks::{CreditPolicy, ThreeStatementPolicy, lbo_model_checks};
use finstack_quant_core::money::Money;
use finstack_quant_statements::{Error, Result};
use serde::{Deserialize, Serialize};

/// Economic form of the seller consideration at close.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LboAcquisition {
    /// The agreed cash-free, debt-free purchase uses the entry enterprise value.
    CashFreeDebtFree,
    /// The seller is paid separately from the refinancing and closing reserves.
    SellerAndRefinancing {
        /// Agreed nonnegative purchase consideration paid to the seller.
        seller_consideration: Money,
        /// Cash required at close to refinance resolved obligations.
        refinancing: Money,
        /// Cash contributed to transaction reserves at close.
        closing_reserves: Money,
    },
}

/// Cash proceeds and opening contractual face of one named debt source.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboDebtFunding {
    /// Unique identity matching the source debt instrument.
    pub name: String,
    /// Actual cash proceeds credited at closing, in transaction currency.
    pub cash_proceeds: Money,
    /// Contractual face outstanding immediately after closing.
    pub opening_face: Money,
}

/// Dated transaction funding assumptions authored on one currency basis.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboFunding {
    /// Effective investment and refinancing date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Purchase consideration and refinancing election.
    pub acquisition: LboAcquisition,
    /// Nonnegative adviser, financing, and transaction expenses paid at close.
    pub transaction_fees: Money,
    /// Separate nonnegative credit against otherwise required closing uses.
    pub closing_credits: Money,
    /// Admitted cash debt sources and their separately identified opening face.
    pub debt: Vec<LboDebtFunding>,
    /// Actual sponsor cash committed at entry, or absent for a sizing case.
    pub sponsor_commitment: Option<Money>,
}

/// Reconciled signed funding residual and its separately reported cash and face.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LboFundingResult {
    /// Total transaction cash uses after separately authored credits.
    pub cash_uses: Money,
    /// Cash proceeds from all admitted debt sources.
    pub debt_cash_proceeds: Money,
    /// Contractual face outstanding at entry, separate from proceeds.
    pub opening_debt_face: Money,
    /// Uses less debt cash proceeds, before applying sponsor cash.
    pub required_sponsor_cash: Money,
    /// Total explicitly committed cash sources when a sponsor commitment is supplied.
    pub committed_cash_sources: Option<Money>,
    /// Uses less committed cash sources. A positive amount is a shortage.
    pub funding_gap: Option<Money>,
}

impl LboFunding {
    /// Reconcile entry proceeds and uses without rounding away a funding gap.
    ///
    /// # Arguments
    /// * `entry_enterprise_value` - Nonnegative appraised EV in transaction
    ///   currency, used as payment only for a declared cash-free, debt-free sale.
    ///
    /// # Errors
    /// Rejects negative amounts, mismatched currencies, duplicate source identities,
    /// a negative net cash use, or an amount outside the checked Money domain.
    pub fn reconcile(&self, entry_enterprise_value: Money) -> Result<LboFundingResult> {
        let currency = entry_enterprise_value.currency();
        let check = |name, amount| validate_amount(name, amount, currency);
        check("entry enterprise value", entry_enterprise_value)?;
        check("transaction fees", self.transaction_fees)?;
        check("closing credits", self.closing_credits)?;
        let purchase_uses = match self.acquisition {
            LboAcquisition::CashFreeDebtFree => entry_enterprise_value,
            LboAcquisition::SellerAndRefinancing {
                seller_consideration,
                refinancing,
                closing_reserves,
            } => {
                check("seller consideration", seller_consideration)?;
                check("refinancing", refinancing)?;
                check("closing reserves", closing_reserves)?;
                seller_consideration
                    .checked_add(refinancing)?
                    .checked_add(closing_reserves)?
            }
        };
        let cash_uses = purchase_uses
            .checked_add(self.transaction_fees)?
            .checked_sub(self.closing_credits)?;
        check("net cash uses", cash_uses)?;

        let mut names = std::collections::HashSet::new();
        let mut proceeds = Money::zero(currency);
        let mut face = Money::zero(currency);
        for debt in &self.debt {
            if debt.name.trim().is_empty() || !names.insert(debt.name.as_str()) {
                return Err(Error::invalid_input(
                    "LBO debt source identities must be nonempty and unique",
                ));
            }
            check("debt cash proceeds", debt.cash_proceeds)?;
            check("opening debt face", debt.opening_face)?;
            proceeds = proceeds.checked_add(debt.cash_proceeds)?;
            face = face.checked_add(debt.opening_face)?;
        }
        let committed_cash_sources = self
            .sponsor_commitment
            .map(|commitment| -> Result<Money> {
                check("sponsor cash commitment", commitment)?;
                Ok(proceeds.checked_add(commitment)?)
            })
            .transpose()?;
        Ok(LboFundingResult {
            cash_uses,
            debt_cash_proceeds: proceeds,
            opening_debt_face: face,
            required_sponsor_cash: cash_uses.checked_sub(proceeds)?,
            committed_cash_sources,
            funding_gap: committed_cash_sources
                .map(|sources| cash_uses.checked_sub(sources))
                .transpose()?,
        })
    }
}

fn validate_amount(label: &str, amount: Money, currency: Currency) -> Result<()> {
    if amount.currency() != currency || amount.amount_decimal() < rust_decimal::Decimal::ZERO {
        return Err(Error::invalid_input(format!(
            "LBO {label} must be nonnegative in {currency}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn dated_entry_proceeds_and_commitment_do_not_hide_shortfall() {
        let usd = |amount| Money::from((amount, Currency::USD));
        let funding = LboFunding {
            date: date!(2025 - 12 - 31),
            acquisition: LboAcquisition::SellerAndRefinancing {
                seller_consideration: usd(620_i64),
                refinancing: usd(150),
                closing_reserves: usd(20),
            },
            transaction_fees: usd(30),
            closing_credits: usd(0),
            debt: vec![LboDebtFunding {
                name: "term".into(),
                cash_proceeds: usd(500),
                opening_face: usd(520),
            }],
            sponsor_commitment: Some(usd(300)),
        };
        let result = funding.reconcile(usd(800)).unwrap();
        assert_eq!(result.cash_uses, usd(820));
        assert_eq!(result.opening_debt_face, usd(520));
        assert_eq!(result.required_sponsor_cash, usd(320));
        assert_eq!(result.funding_gap, Some(usd(20)));
    }
}

/// Dated and reconciled sponsor economics on the same numeraire as entry.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboExitBridge {
    /// Enterprise value at the elected exit date.
    pub enterprise_value: Money,
    /// Debt less admitted cash at exit, which may be negative.
    pub net_debt: Money,
    /// Other signed claims deducted ahead of common equity.
    pub other_claims: Money,
    /// Enterprise value less debt and claims, before the equity option floor.
    pub common_equity_residual: Money,
    /// Common equity distribution floored at zero.
    pub sponsor_proceeds: Money,
    /// Proceeds (including any elected interim distributions) over implied
    /// required cash, when required cash is positive.
    pub sized_moic: Option<f64>,
    /// Proceeds (including any elected interim distributions) over actual cash
    /// only when the commitment reconciles the uses.
    pub funded_moic: Option<f64>,
    /// Annualized ACT/365F sponsor XIRR on implied required sponsor cash
    /// (including dated interim distributions and exit proceeds), or `None` on
    /// nonpositive required cash, total wipeout with no inflows, or undated bridges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sized_irr: Option<f64>,
    /// Annualized ACT/365F sponsor XIRR on actual funded sponsor cash when the
    /// commitment reconciles transaction uses (`funding_gap == 0`), or `None`
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub funded_irr: Option<f64>,
}

impl LboFundingResult {
    fn allocate_exit_with_schedule(
        &self,
        enterprise_value: Money,
        net_debt: Money,
        other_claims: Money,
        dates: Option<(Date, Date)>,
        interim_distributions: &[(Date, Money)],
    ) -> Result<LboExitBridge> {
        let currency = self.cash_uses.currency();
        validate_amount("exit enterprise value", enterprise_value, currency)?;
        let common_equity_residual = enterprise_value
            .checked_sub(net_debt)?
            .checked_sub(other_claims)?;
        let sponsor_proceeds =
            if common_equity_residual.amount_decimal() < rust_decimal::Decimal::ZERO {
                Money::zero(currency)
            } else {
                common_equity_residual
            };
        let mut total_interim = Money::zero(currency);
        for &(_, amount) in interim_distributions {
            validate_amount("interim sponsor distribution", amount, currency)?;
            total_interim = total_interim.checked_add(amount)?;
        }
        let total_distributions = sponsor_proceeds.checked_add(total_interim)?;
        let moic = |sponsor_cash: Money| -> Result<Option<f64>> {
            if sponsor_cash.amount_decimal() <= rust_decimal::Decimal::ZERO {
                return Ok(None);
            }
            let multiple = total_distributions.amount() / sponsor_cash.amount();
            if !multiple.is_finite() {
                return Err(Error::invalid_input(
                    "LBO multiple on invested capital cannot be represented",
                ));
            }
            Ok(Some(multiple))
        };
        let compute_irr = |sponsor_cash: Money| -> Option<f64> {
            let (entry_date, exit_date) = dates?;
            if sponsor_cash.amount_decimal() <= rust_decimal::Decimal::ZERO
                || total_distributions.amount_decimal() <= rust_decimal::Decimal::ZERO
            {
                return None;
            }
            let mut flows = Vec::with_capacity(interim_distributions.len() + 2);
            flows.push((entry_date, -sponsor_cash.amount()));
            for &(date, amount) in interim_distributions {
                if amount.amount_decimal() > rust_decimal::Decimal::ZERO {
                    flows.push((date, amount.amount()));
                }
            }
            if sponsor_proceeds.amount_decimal() > rust_decimal::Decimal::ZERO {
                flows.push((exit_date, sponsor_proceeds.amount()));
            }
            finstack_quant_core::cashflow::xirr(&flows)
                .ok()
                .filter(|rate| rate.is_finite())
        };
        let sized_moic = moic(self.required_sponsor_cash)?;
        let sized_irr = compute_irr(self.required_sponsor_cash);
        let funded_cash = match (self.funding_gap, self.committed_cash_sources) {
            (Some(gap), Some(sources)) if gap.amount_decimal().is_zero() => {
                Some(sources.checked_sub(self.debt_cash_proceeds)?)
            }
            _ => None,
        };
        let funded_moic = funded_cash.map(moic).transpose()?.flatten();
        let funded_irr = funded_cash.and_then(compute_irr);
        Ok(LboExitBridge {
            enterprise_value,
            net_debt,
            other_claims,
            common_equity_residual,
            sponsor_proceeds,
            sized_moic,
            funded_moic,
            sized_irr,
            funded_irr,
        })
    }
}

/// Authored earnings observation and timing for one transaction multiple.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboEarnings {
    /// Exact node name supplying the elected earnings amount in transaction currency.
    pub node: String,
    /// Statement period the earnings are read from. At entry, an actual
    /// period whose last day is on or before the entry date: the deal may
    /// close any time after the accounts it is priced on, and no limit is
    /// set on that gap. At exit, the projected period whose last day is the
    /// exit date.
    pub period: PeriodId,
    /// Price divided by earnings, in positive multiple turns.
    pub multiple: DecimalWire,
    /// Earnings dimension matched to the multiple's convention.
    pub basis: LboEarningsBasis,
}

/// How a matched earnings observation is read.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LboEarningsBasis {
    /// Use one authored observation that already reflects the multiple's basis.
    AsObserved,
    /// Sum twelve contiguous months of additive statement earnings ending
    /// at the close of the selected period, not at the entry date.
    TrailingAdditive,
}

impl LboEarnings {
    fn value(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
        date: Date,
        currency: Currency,
        entry: bool,
    ) -> Result<Money> {
        if self.multiple.0 <= rust_decimal::Decimal::ZERO {
            return Err(Error::invalid_input(
                "LBO earnings valuation multiples must be positive exact decimals",
            ));
        }
        let period = results
            .get_periods()
            .iter()
            .find(|period| period.get_id() == self.period)
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "LBO selected earnings period {} is absent",
                    self.period
                ))
            })?;
        let close = period.get_end().previous_day();
        if entry {
            // A deal closes on or after the last day of the accounts it is
            // priced on: those accounts are published after their close.
            if !period.is_actual() || !close.is_some_and(|close| close <= date) {
                return Err(Error::invalid_input(
                    "LBO entry earnings period must be an actual period that closed on or before the entry date",
                ));
            }
        } else if period.is_actual() || close != Some(date) {
            return Err(Error::invalid_input(
                "LBO exit earnings period must be a projected period that closes on the exit date",
            ));
        }
        let earnings = match self.basis {
            LboEarningsBasis::AsObserved => {
                super::corporate::monetary_node_money(results, &self.node, &self.period, currency)?
            }
            LboEarningsBasis::TrailingAdditive => super::corporate::trailing_year_metric(
                model,
                results,
                &self.node,
                period.get_end(),
                currency,
            )?,
        };
        if earnings.amount_decimal() < rust_decimal::Decimal::ZERO
            || (entry && earnings.amount_decimal().is_zero())
        {
            return Err(Error::invalid_input(
                "LBO entry earnings must be positive and exit earnings nonnegative",
            ));
        }
        Ok(earnings)
    }
}

/// Policy of the LBO model check suite.
///
/// The suite reads standard taxonomy items from the model by id and runs
/// against the same evaluated statement results used for the transaction
/// arithmetic, so the report and the returns describe one evaluation.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboCheckPolicies {
    /// Policy of the three-statement checks: dated openings and comparison
    /// policy.
    #[serde(default)]
    pub three_statement: ThreeStatementPolicy,
    /// Policy of the leverage and coverage checks. Its `config` must equal
    /// the three-statement policy's.
    #[serde(default)]
    pub credit: CreditPolicy,
}

/// The check suite a dated LBO runs on its own statement result.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LboCheckSuite {
    /// An explicit suite of built-in and formula checks.
    Spec {
        /// Built-in and formula checks to resolve and run.
        spec: finstack_quant_statements::checks::CheckSuiteSpec,
    },
    /// The LBO model suite: the three-statement and credit-underwriting
    /// checks merged by [`lbo_model_checks`], which replaces the credit
    /// policy's leverage warning range with 0 to 8. Both read standard
    /// taxonomy items from the model by id.
    Lbo {
        /// Openings, thresholds and comparison policy of the two suites.
        #[serde(default)]
        policies: Box<LboCheckPolicies>,
    },
}

impl LboCheckSuite {
    /// Build the runnable suite.
    fn resolve(
        &self,
        model: &FinancialModelSpec,
    ) -> Result<finstack_quant_statements::checks::CheckSuite> {
        match self {
            Self::Spec { spec } => spec.resolve(),
            Self::Lbo { policies } => lbo_model_checks(
                model,
                policies.three_statement.clone(),
                policies.credit.clone(),
            ),
        }
    }
}

/// Optional statement check suite and its effect on the LBO qualification.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboQualification {
    /// Checks run on the same statement result used for the transaction.
    pub suite: LboCheckSuite,
    /// Require a passing suite before publishing a funded return.
    pub required: bool,
}

/// Point-in-time acquisition, recognized cash sources and projected exit plan.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboRequest {
    /// Valuation date, reporting currency and entry observation cut.
    pub cut: super::corporate::StatementValuationCut,
    /// Exit date in the verified projected statement.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub exit_valuation_date: Date,
    /// Earnings basis and matching purchase multiple at entry. The period
    /// is the latest actual accounts the deal is priced on: it closed on or
    /// before the entry date (`cut.as_of`) and its figures were published
    /// by `cut.observed_through`.
    pub entry: LboEarnings,
    /// Date, actual closing uses and named admissible cash sources.
    pub funding: LboFunding,
    /// Projected earnings basis and exit multiple at the elected exit date.
    /// The exit equity bridge reads the projected closing debt, measured as
    /// financing face, from the standard item `total_debt` and the eligible
    /// cash from `cash`, both at the exit period.
    pub exit: LboEarnings,
    /// Exact projected non-debt claims or selling costs payable ahead of equity.
    pub exit_claims_node: Option<String>,
    /// Optional statement node holding dated interim sponsor equity distributions
    /// (nonnegative monetary inflows between `entry_date` and `exit_valuation_date`).
    /// Each period's amount is one flow dated at the period's last day; a
    /// period that closes after `cut.as_of` and on or before the exit date
    /// counts in full, so the node must hold only what the sponsor receives
    /// after entry.
    /// Mutually exclusive with `include_waterfall_equity_distributions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interim_distributions_node: Option<String>,
    /// When `true`, read dated interim sponsor equity distributions from the
    /// evaluated capital-structure waterfall (`cs_cashflows.equity_distribution`).
    /// The entry date must then be the last day of a period, because a
    /// waterfall distribution is a whole period's cash.
    /// Mutually exclusive with `interim_distributions_node`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_waterfall_equity_distributions: bool,
    /// Optional report and decision policy for statement checks.
    pub checks: Option<LboQualification>,
}

/// Dated, qualified reconstruction of closing sources and prospective returns.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LboResult {
    /// Accepted statement run for all financial inputs and checks.
    pub run: finstack_quant_statements::evaluator::RunProvenance,
    /// Effective closing date used for the initial funding bridge.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub entry_date: Date,
    /// Projected exit date used for the common-equity bridge.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub exit_valuation_date: Date,
    /// Resolved reported entry earnings in the transaction currency.
    pub entry_earnings: Money,
    /// Entry enterprise value from the elected purchase multiple.
    pub entry_enterprise_value: Money,
    /// Reconciled initial uses, cash proceeds, opening face and funding gap.
    pub funding: LboFundingResult,
    /// Projected earnings in the same currency.
    pub exit_earnings: Money,
    /// Signed exit residual and applicable sponsor returns.
    pub exit: LboExitBridge,
    /// Verdict and evidence from the elected statement checks.
    pub checks: Option<CheckReport>,
}

impl LboResult {
    /// Export the dated entry funding and exit value bridge as one row per measure.
    ///
    /// Monetary columns keep exact decimal text and currency. Exit multiples
    /// are reported in turns under `multiple`, and annualized decimal XIRRs
    /// under `rate`. An unavailable amount, multiple, or rate is null.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table columns have inconsistent lengths
    /// or invalid names.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let entry = self.entry_date.to_string();
        let exit = self.exit_valuation_date.to_string();
        let rows = [
            (
                &entry,
                "entry_earnings",
                Some(self.entry_earnings),
                None,
                None,
            ),
            (
                &entry,
                "entry_enterprise_value",
                Some(self.entry_enterprise_value),
                None,
                None,
            ),
            (
                &entry,
                "cash_uses",
                Some(self.funding.cash_uses),
                None,
                None,
            ),
            (
                &entry,
                "debt_cash_proceeds",
                Some(self.funding.debt_cash_proceeds),
                None,
                None,
            ),
            (
                &entry,
                "opening_debt_face",
                Some(self.funding.opening_debt_face),
                None,
                None,
            ),
            (
                &entry,
                "required_sponsor_cash",
                Some(self.funding.required_sponsor_cash),
                None,
                None,
            ),
            (
                &entry,
                "committed_cash_sources",
                self.funding.committed_cash_sources,
                None,
                None,
            ),
            (&entry, "funding_gap", self.funding.funding_gap, None, None),
            (&exit, "exit_earnings", Some(self.exit_earnings), None, None),
            (
                &exit,
                "exit_enterprise_value",
                Some(self.exit.enterprise_value),
                None,
                None,
            ),
            (&exit, "net_debt", Some(self.exit.net_debt), None, None),
            (
                &exit,
                "other_claims",
                Some(self.exit.other_claims),
                None,
                None,
            ),
            (
                &exit,
                "common_equity_residual",
                Some(self.exit.common_equity_residual),
                None,
                None,
            ),
            (
                &exit,
                "sponsor_proceeds",
                Some(self.exit.sponsor_proceeds),
                None,
                None,
            ),
            (&exit, "sized_moic", None, self.exit.sized_moic, None),
            (&exit, "funded_moic", None, self.exit.funded_moic, None),
            (&exit, "sized_irr", None, None, self.exit.sized_irr),
            (&exit, "funded_irr", None, None, self.exit.funded_irr),
        ];
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "date",
                    TableColumnData::String(
                        rows.iter()
                            .map(|(date, _, _, _, _)| (*date).clone())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "measure",
                    TableColumnData::String(
                        rows.iter()
                            .map(|(_, measure, _, _, _)| (*measure).to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "amount",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|(_, _, amount, _, _)| {
                                amount.map(|money| money.amount_decimal().to_string())
                            })
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "currency",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|(_, _, amount, _, _)| {
                                amount.map(|money| money.currency().to_string())
                            })
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "multiple",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|(_, _, _, multiple, _)| *multiple)
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "rate",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|(_, _, _, _, rate)| *rate).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

/// Evaluate dated LBO acquisition and exit economics on one verified statement cut.
///
/// # Arguments
/// * `model` - Identified statement model holding matched actual and projected
///   periods. It must hold the standard items `total_debt` and `cash` at the
///   exit period, both nonnegative.
/// * `request` - Authoritative closing dates, same-currency funding and exit assumptions.
/// * `market` - Market inputs required by any linked capital-structure observations.
///
/// # Errors
/// Rejects incompatible dates, incomplete statement evidence, wrong units or
/// currency, invalid funding, or a failed or incomplete required check suite.
/// Among them: an entry period that is not an actual period closed on or
/// before the entry date, an exit period that does not close on the exit
/// date, a missing or negative `total_debt` or `cash` at the exit period,
/// waterfall distributions with an entry date that is not a period's last
/// day, and an LBO check suite whose two policies state different `config`
/// values.
pub fn evaluate_lbo(
    model: &FinancialModelSpec,
    request: &LboRequest,
    market: Option<&MarketContext>,
) -> Result<LboResult> {
    if request.interim_distributions_node.is_some()
        && request.include_waterfall_equity_distributions
    {
        return Err(Error::invalid_input(
            "LBO cannot specify both interim_distributions_node and include_waterfall_equity_distributions",
        ));
    }
    let entry_date = request.cut.as_of;
    if request.funding.date != entry_date || request.exit_valuation_date <= entry_date {
        return Err(Error::invalid_input(
            "LBO requires matching entry and funding dates before the exit date",
        ));
    }
    let results = request.cut.evaluate(model, market)?;
    // A waterfall distribution is a whole period's cash; inside the period
    // that contains the entry date, part of it went to the seller.
    if request.include_waterfall_equity_distributions
        && !results
            .get_periods()
            .iter()
            .any(|period| period.get_end().previous_day() == Some(entry_date))
    {
        return Err(Error::invalid_input(
            "LBO include_waterfall_equity_distributions requires an entry date on a period's last day",
        ));
    }
    let run = request.cut.check_result(model, &results)?.clone();
    let currency = request.cut.currency;
    let entry_earnings = request
        .entry
        .value(model, &results, entry_date, currency, true)?;
    let entry_enterprise_value = entry_earnings.checked_mul(request.entry.multiple.0)?;
    let funding = request.funding.reconcile(entry_enterprise_value)?;

    let exit_earnings = request.exit.value(
        model,
        &results,
        request.exit_valuation_date,
        currency,
        false,
    )?;
    let exit_enterprise_value = exit_earnings.checked_mul(request.exit.multiple.0)?;
    let amount = |node| {
        super::corporate::monetary_node_money(&results, node, &request.exit.period, currency)
    };
    let debt = amount("total_debt")?;
    let cash = amount("cash")?;
    if debt.amount_decimal() < rust_decimal::Decimal::ZERO
        || cash.amount_decimal() < rust_decimal::Decimal::ZERO
    {
        return Err(Error::invalid_input(
            "LBO closing debt face and eligible cash must be nonnegative",
        ));
    }
    let other_claims = request
        .exit_claims_node
        .as_deref()
        .map(amount)
        .transpose()?
        .unwrap_or_else(|| Money::zero(currency));
    let interim_distributions = collect_interim_distributions(
        &results,
        request,
        entry_date,
        request.exit_valuation_date,
        currency,
    )?;
    let exit = funding.allocate_exit_with_schedule(
        exit_enterprise_value,
        debt.checked_sub(cash)?,
        other_claims,
        Some((entry_date, request.exit_valuation_date)),
        &interim_distributions,
    )?;

    let checks = request
        .checks
        .as_ref()
        .map(|check| {
            let suite = check.suite.resolve(model)?;
            let report = suite.run(model, &results)?;
            if check.required
                && report.outcome != finstack_quant_statements::checks::CheckOutcome::Pass
            {
                return Err(Error::eval(format!(
                    "Required LBO check suite returned {:?}",
                    report.outcome
                )));
            }
            Ok(report)
        })
        .transpose()?;
    Ok(LboResult {
        run,
        entry_date,
        exit_valuation_date: request.exit_valuation_date,
        entry_earnings,
        entry_enterprise_value,
        funding,
        exit_earnings,
        exit,
        checks,
    })
}

fn collect_interim_distributions(
    results: &StatementResult,
    request: &LboRequest,
    entry_date: Date,
    exit_date: Date,
    currency: Currency,
) -> Result<Vec<(Date, Money)>> {
    let mut flows = Vec::new();
    if let Some(node) = request.interim_distributions_node.as_deref() {
        let Some(node_cells) = results.cells.get(node) else {
            return Err(Error::invalid_input(format!(
                "LBO interim distributions node '{node}' is not present in statement results"
            )));
        };
        for period in results.get_periods() {
            let Some(close) = period.get_end().previous_day() else {
                continue;
            };
            if close <= entry_date || close > exit_date {
                continue;
            }
            if let Some(cell) = node_cells.get(&period.get_id()) {
                if cell.status == finstack_quant_statements::evaluator::CellStatus::Missing {
                    continue;
                }
                let dist = super::corporate::monetary_node_money(
                    results,
                    node,
                    &period.get_id(),
                    currency,
                )?;
                validate_amount("interim sponsor distribution", dist, currency)?;
                if dist.amount_decimal() > rust_decimal::Decimal::ZERO {
                    flows.push((close, dist));
                }
            }
        }
    } else if request.include_waterfall_equity_distributions {
        let cs = results.cs_cashflows.as_ref().ok_or_else(|| {
            Error::invalid_input(
                "LBO include_waterfall_equity_distributions requires evaluated capital-structure cashflows",
            )
        })?;
        for period in results.get_periods() {
            let Some(close) = period.get_end().previous_day() else {
                continue;
            };
            if close <= entry_date || close > exit_date {
                continue;
            }
            if let Some(&dist) = cs.equity_distribution.get(&period.get_id()) {
                validate_amount("waterfall equity distribution", dist, currency)?;
                if dist.amount_decimal() > rust_decimal::Decimal::ZERO {
                    flows.push((close, dist));
                }
            }
        }
    }
    Ok(flows)
}

#[cfg(test)]
mod funding_tests {
    use super::*;
    #[test]
    fn lbo_distinguishes_sizing_funded_return_and_limited_liability() {
        use finstack_quant_statements::builder::ModelBuilder;
        use time::macros::date;

        let entry = PeriodId::annual(2025).unwrap();
        let exit = PeriodId::annual(2028).unwrap();
        let close = date!(2025 - 12 - 31);
        let usd = |value| Money::from((value, Currency::USD));
        let mut builder = ModelBuilder::new("dated-buyout");
        builder.periods("2025..2028", Some("2025")).unwrap();
        builder.with_meta("currency", serde_json::json!("USD"));
        builder.source_snapshot("actuals-2025-12-31");
        builder.value_money("ebitda", &[(entry, usd(100_i64)), (exit, usd(120))]);
        builder
            .availability_dates("ebitda", &[(entry, close)])
            .unwrap();
        builder.value_money("total_debt", &[(exit, usd(440))]);
        builder.value_money("cash", &[(exit, usd(40))]);
        let model = builder.build().unwrap();
        let earnings = |period, multiple| LboEarnings {
            node: "ebitda".into(),
            period,
            multiple: DecimalWire(rust_decimal::Decimal::from(multiple)),
            basis: LboEarningsBasis::AsObserved,
        };
        let mut request = LboRequest {
            cut: super::super::corporate::StatementValuationCut {
                as_of: close,
                observed_through: close,
                currency: Currency::USD,
            },
            exit_valuation_date: date!(2028 - 12 - 31),
            entry: earnings(entry, 8_i64),
            funding: LboFunding {
                date: close,
                acquisition: LboAcquisition::CashFreeDebtFree,
                transaction_fees: usd(20),
                closing_credits: usd(0),
                debt: vec![LboDebtFunding {
                    name: "term".into(),
                    cash_proceeds: usd(500),
                    opening_face: usd(520),
                }],
                sponsor_commitment: Some(usd(300)),
            },
            exit: earnings(exit, 9),
            exit_claims_node: None,
            interim_distributions_node: None,
            include_waterfall_equity_distributions: false,
            checks: None,
        };
        let shortage = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(shortage.funding.funding_gap, Some(usd(20)));
        assert_eq!(shortage.exit.sized_moic, Some(2.125));
        assert_eq!(shortage.exit.funded_moic, None);
        // Independent ACT/365F root, 320 at close and 680 on day 1096.
        // Allow 1e-10 for the production solver's annual rate precision.
        let expected_irr = 0.2853460968170903;
        assert!((shortage.exit.sized_irr.unwrap() - expected_irr).abs() < 1e-10);
        assert_eq!(shortage.exit.funded_irr, None);
        request.funding.sponsor_commitment = Some(usd(320));
        let funded = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(funded.exit.funded_moic, Some(2.125));
        assert!((funded.exit.funded_irr.unwrap() - expected_irr).abs() < 1e-10);
        assert!((funded.exit.sized_irr.unwrap() - expected_irr).abs() < 1e-10);
        request.exit = earnings(exit, 2);
        let insolvency = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(insolvency.exit.common_equity_residual, usd(-160));
        assert_eq!(insolvency.exit.sponsor_proceeds, usd(0));
        assert_eq!(insolvency.exit.funded_moic, Some(0.0));
        assert_eq!(insolvency.exit.sized_irr, None);
        assert_eq!(insolvency.exit.funded_irr, None);
    }

    /// The funded worked example with one scalar node for formula checks.
    fn checked_example() -> (FinancialModelSpec, LboRequest) {
        use finstack_quant_statements::builder::ModelBuilder;
        use time::macros::date;

        let entry = PeriodId::annual(2025).unwrap();
        let exit = PeriodId::annual(2028).unwrap();
        let close = date!(2025 - 12 - 31);
        let usd = |value| Money::from((value, Currency::USD));
        let mut builder = ModelBuilder::new("dated-buyout");
        builder.periods("2025..2028", Some("2025")).unwrap();
        builder.with_meta("currency", serde_json::json!("USD"));
        builder.source_snapshot("actuals-2025-12-31");
        // Every node holds all four years, so a suite that reads each period is complete.
        let years: Vec<PeriodId> = (2025..=2028)
            .map(|year| PeriodId::annual(year).unwrap())
            .collect();
        let series = |values: [i64; 4]| -> Vec<(PeriodId, Money)> {
            years.iter().copied().zip(values.map(usd)).collect()
        };
        builder.value_money("ebitda", &series([100, 105, 112, 120]));
        builder.value_money("total_debt", &series([520, 500, 470, 440]));
        builder.value_money("cash", &series([10, 20, 30, 40]));
        let headroom: Vec<_> = years.iter().map(|year| (*year, 1.5.into())).collect();
        builder.value("covenant_headroom", &headroom);
        for node in ["ebitda", "total_debt", "cash", "covenant_headroom"] {
            builder.availability_dates(node, &[(entry, close)]).unwrap();
        }
        let model = builder.build().unwrap();
        let earnings = |period, multiple: i64| LboEarnings {
            node: "ebitda".into(),
            period,
            multiple: DecimalWire(rust_decimal::Decimal::from(multiple)),
            basis: LboEarningsBasis::AsObserved,
        };
        let request = LboRequest {
            cut: super::super::corporate::StatementValuationCut {
                as_of: close,
                observed_through: close,
                currency: Currency::USD,
            },
            exit_valuation_date: date!(2028 - 12 - 31),
            entry: earnings(entry, 8),
            funding: LboFunding {
                date: close,
                acquisition: LboAcquisition::CashFreeDebtFree,
                transaction_fees: usd(20),
                closing_credits: usd(0),
                debt: vec![LboDebtFunding {
                    name: "term".into(),
                    cash_proceeds: usd(500),
                    opening_face: usd(520),
                }],
                sponsor_commitment: Some(usd(320)),
            },
            exit: earnings(exit, 9),
            exit_claims_node: None,
            interim_distributions_node: None,
            include_waterfall_equity_distributions: false,
            checks: None,
        };
        (model, request)
    }

    fn spec_suite(formula: &str) -> LboCheckSuite {
        serde_json::from_value(serde_json::json!({
            "kind": "spec",
            "spec": {
                "name": "lbo",
                "builtin_checks": [],
                "formula_checks": [{
                    "id": "headroom",
                    "name": "Covenant headroom",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": formula,
                    "message_template": "Headroom out of bounds in {period}",
                    "tolerance": null
                }]
            }
        }))
        .unwrap()
    }

    fn lbo_policies() -> LboCheckPolicies {
        serde_json::from_value(serde_json::json!({ "credit": { "coverage_min_warn": 2.0 } }))
            .unwrap()
    }

    #[test]
    fn a_spec_suite_runs_on_the_dated_result_and_blocks_only_when_required() {
        use finstack_quant_statements::checks::CheckOutcome;

        let (model, mut request) = checked_example();
        request.checks = Some(LboQualification {
            suite: spec_suite("covenant_headroom > 1"),
            required: true,
        });
        let passed = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(passed.checks.unwrap().outcome, CheckOutcome::Pass);
        assert_eq!(passed.exit.funded_moic, Some(2.125));

        request.checks = Some(LboQualification {
            suite: spec_suite("covenant_headroom > 10"),
            required: false,
        });
        let reported = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(reported.checks.unwrap().outcome, CheckOutcome::Fail);
        assert_eq!(reported.exit.funded_moic, Some(2.125));

        request.checks = Some(LboQualification {
            suite: spec_suite("covenant_headroom > 10"),
            required: true,
        });
        let blocked = evaluate_lbo(&model, &request, None).unwrap_err();
        assert!(
            blocked
                .to_string()
                .contains("Required LBO check suite returned Fail")
        );
    }

    #[test]
    fn the_lbo_suite_is_lbo_model_checks_run_on_the_dated_result() {
        let (model, mut request) = checked_example();
        let policies = lbo_policies();
        request.checks = Some(LboQualification {
            suite: LboCheckSuite::Lbo {
                policies: Box::new(policies.clone()),
            },
            required: false,
        });

        let report = evaluate_lbo(&model, &request, None)
            .unwrap()
            .checks
            .unwrap();

        let results = request.cut.evaluate(&model, None).unwrap();
        let direct = lbo_model_checks(&model, policies.three_statement, policies.credit)
            .unwrap()
            .run(&model, &results)
            .unwrap();
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            serde_json::to_value(&direct).unwrap()
        );
        // The model has debt, EBITDA and cash: leverage runs. It has no
        // balance sheet, so that core check and the suite are incomplete.
        let by_id = |id: &str| {
            report
                .results
                .iter()
                .find(|result| result.check_id == id)
                .unwrap_or_else(|| panic!("no check '{id}'"))
        };
        use finstack_quant_statements::checks::CheckOutcome;
        assert_eq!(by_id("leverage_range").outcome, CheckOutcome::Pass);
        let skipped = by_id("balance_sheet_articulation");
        assert_eq!(skipped.outcome, CheckOutcome::Incomplete);
        assert_eq!(report.outcome, CheckOutcome::Incomplete);

        // A required suite that is incomplete blocks the result.
        request.checks = Some(LboQualification {
            suite: LboCheckSuite::Lbo {
                policies: Box::new(lbo_policies()),
            },
            required: true,
        });
        assert!(evaluate_lbo(&model, &request, None).is_err());
        let missing: Vec<&str> = skipped.findings[0]
            .nodes
            .iter()
            .map(|node| node.as_str())
            .collect();
        assert_eq!(
            missing,
            ["total_assets", "total_liabilities", "total_equity"]
        );
    }

    #[test]
    fn the_check_suite_choice_is_tagged_on_the_wire() {
        let spec = serde_json::to_value(spec_suite("covenant_headroom > 1")).unwrap();
        assert_eq!(spec["kind"], "spec");
        assert!(spec["spec"]["formula_checks"].is_array());

        let lbo = serde_json::to_value(LboCheckSuite::Lbo {
            policies: Box::new(lbo_policies()),
        })
        .unwrap();
        assert_eq!(lbo["kind"], "lbo");
        assert_eq!(lbo["policies"]["credit"]["coverage_min_warn"], 2.0);
        let bare: LboCheckSuite =
            serde_json::from_value(serde_json::json!({ "kind": "lbo" })).unwrap();
        assert!(matches!(bare, LboCheckSuite::Lbo { .. }));

        let untagged =
            serde_json::json!({ "name": "lbo", "builtin_checks": [], "formula_checks": [] });
        assert!(serde_json::from_value::<LboCheckSuite>(untagged).is_err());
        let unknown = serde_json::json!({ "kind": "zzz" });
        assert!(serde_json::from_value::<LboCheckSuite>(unknown).is_err());
        let extra = serde_json::json!({ "kind": "lbo", "policies": lbo["policies"], "zzz": 1 });
        assert!(serde_json::from_value::<LboCheckSuite>(extra).is_err());
    }

    #[test]
    fn lbo_interim_distributions_raise_irr_and_moic_and_reject_dual_sources() {
        use finstack_quant_statements::builder::ModelBuilder;
        use time::macros::date;

        let y2025 = PeriodId::annual(2025).unwrap();
        let y2026 = PeriodId::annual(2026).unwrap();
        let y2027 = PeriodId::annual(2027).unwrap();
        let y2028 = PeriodId::annual(2028).unwrap();
        let close = date!(2025 - 12 - 31);
        let usd = |v: i64| Money::from((v, Currency::USD));
        let mut builder = ModelBuilder::new("dividend-recap-lbo");
        builder.periods("2025..2028", Some("2025")).unwrap();
        builder.with_meta("currency", serde_json::json!("USD"));
        builder.source_snapshot("actuals-2025-12-31");
        builder.value_money("ebitda", &[(y2025, usd(100)), (y2028, usd(120))]);
        builder
            .availability_dates("ebitda", &[(y2025, close)])
            .unwrap();
        builder.value_money("total_debt", &[(y2028, usd(440))]);
        builder.value_money("cash", &[(y2028, usd(40))]);
        builder.value_money("sponsor_div", &[(y2026, usd(40)), (y2027, usd(60))]);
        let model = builder.build().unwrap();
        let earnings = |period, multiple: i64| LboEarnings {
            node: "ebitda".into(),
            period,
            multiple: DecimalWire(rust_decimal::Decimal::from(multiple)),
            basis: LboEarningsBasis::AsObserved,
        };
        let mut request = LboRequest {
            cut: super::super::corporate::StatementValuationCut {
                as_of: close,
                observed_through: close,
                currency: Currency::USD,
            },
            exit_valuation_date: date!(2028 - 12 - 31),
            entry: earnings(y2025, 8),
            funding: LboFunding {
                date: close,
                acquisition: LboAcquisition::CashFreeDebtFree,
                transaction_fees: usd(20),
                closing_credits: usd(0),
                debt: vec![LboDebtFunding {
                    name: "term".into(),
                    cash_proceeds: usd(500),
                    opening_face: usd(520),
                }],
                sponsor_commitment: Some(usd(320)),
            },
            exit: earnings(y2028, 9),
            exit_claims_node: None,
            interim_distributions_node: Some("sponsor_div".into()),
            include_waterfall_equity_distributions: false,
            checks: None,
        };

        let result = evaluate_lbo(&model, &request, None).unwrap();
        // Total distributions = 40 + 60 + 680 = 780 on 320 invested -> 2.4375x MOIC.
        assert_eq!(result.exit.funded_moic, Some(2.4375));
        assert_eq!(result.exit.sized_moic, Some(2.4375));
        // Independent ACT/365F bisection for 320 invested, receipts 40,
        // 60 and 680 on days 365, 730 and 1096, respectively.
        let expected_irr = 0.37842692809233186;
        assert!((result.exit.funded_irr.unwrap() - expected_irr).abs() < 1e-10);
        assert!((result.exit.sized_irr.unwrap() - expected_irr).abs() < 1e-10);

        let table = result.to_table().unwrap();
        assert_eq!(table.get_row_count(), 18);
        assert_eq!(table.get_columns().len(), 6);

        // Mutually exclusive distribution sources must be rejected.
        request.include_waterfall_equity_distributions = true;
        assert!(evaluate_lbo(&model, &request, None).is_err());
        request.include_waterfall_equity_distributions = false;

        // Entry inside 2026: that period's distribution is one flow at its
        // close, counted once and in full.
        let entry = date!(2026 - 04 - 15);
        request.cut.as_of = entry;
        request.funding.date = entry;
        let later = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(later.exit.funded_moic, Some(2.4375));
        assert_eq!(later.exit.sized_moic, Some(2.4375));
        // Same receipts 260, 625 and 991 days after the April entry.
        let expected_irr = 0.4318723981288236;
        assert!((later.exit.sized_irr.unwrap() - expected_irr).abs() < 1e-10);
        assert!((later.exit.funded_irr.unwrap() - expected_irr).abs() < 1e-10);

        // A waterfall distribution is a whole period's cash, so that source
        // needs an entry on a period's last day.
        request.interim_distributions_node = None;
        request.include_waterfall_equity_distributions = true;
        let error = evaluate_lbo(&model, &request, None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("requires an entry date on a period's last day"),
            "{error}"
        );
    }

    fn enter_on(request: &mut LboRequest, entry: Date) {
        request.cut.as_of = entry;
        request.funding.date = entry;
    }

    #[test]
    fn a_deal_may_close_after_the_accounts_it_is_priced_on() {
        use time::macros::date;

        let (model, mut request) = checked_example();
        let at_close = evaluate_lbo(&model, &request, None).unwrap();

        // The accounts stay published on 31 December 2025; the deal closes
        // in April 2026 on the same earnings and the same exit.
        enter_on(&mut request, date!(2026 - 04 - 15));
        let later = evaluate_lbo(&model, &request, None).unwrap();
        assert_eq!(later.entry_date, date!(2026 - 04 - 15));
        assert_eq!(later.entry_earnings, at_close.entry_earnings);
        assert_eq!(
            later.entry_enterprise_value,
            at_close.entry_enterprise_value
        );
        assert_eq!(later.exit.sponsor_proceeds, at_close.exit.sponsor_proceeds);
        assert_eq!(later.exit.funded_moic, at_close.exit.funded_moic);
        // The same money over a shorter holding period is a higher rate.
        assert!(later.exit.funded_irr.unwrap() > at_close.exit.funded_irr.unwrap());
    }

    #[test]
    fn the_entry_period_is_an_actual_period_closed_and_published_by_entry() {
        use time::macros::date;

        let entry_rule = "LBO entry earnings period must be an actual period that closed on or before the entry date";
        let message = |model: &FinancialModelSpec, request: &LboRequest| {
            evaluate_lbo(model, request, None).unwrap_err().to_string()
        };

        // Entry before the period closes, on figures dated earlier still.
        let (mut model, mut request) = checked_example();
        let mid_year = date!(2025 - 06 - 30);
        for node in model.nodes.values_mut() {
            for published in node.availability_dates.values_mut() {
                *published = mid_year;
            }
        }
        enter_on(&mut request, mid_year);
        request.cut.observed_through = mid_year;
        assert!(message(&model, &request).contains(entry_rule));

        // A forecast period cannot price the entry.
        let (model, mut request) = checked_example();
        request.entry.period = PeriodId::annual(2026).unwrap();
        enter_on(&mut request, date!(2026 - 12 - 31));
        assert!(message(&model, &request).contains(entry_rule));

        // Accounts published after the observation cutoff are not read: the
        // entry does not fall back to anything else.
        let (model, mut request) = checked_example();
        enter_on(&mut request, date!(2026 - 04 - 15));
        request.cut.observed_through = date!(2025 - 12 - 30);
        assert!(evaluate_lbo(&model, &request, None).is_err());
    }

    #[test]
    fn the_exit_period_is_the_projected_period_closing_on_the_exit_date() {
        use time::macros::date;

        let exit_rule =
            "LBO exit earnings period must be a projected period that closes on the exit date";
        let (model, mut request) = checked_example();
        request.exit_valuation_date = date!(2028 - 06 - 30);
        let error = evaluate_lbo(&model, &request, None).unwrap_err();
        assert!(error.to_string().contains(exit_rule));

        // An actual period cannot be the exit, even when it closes on the date.
        let (model, mut request) = checked_example();
        enter_on(&mut request, date!(2025 - 06 - 30));
        request.exit.period = PeriodId::annual(2025).unwrap();
        request.exit_valuation_date = date!(2025 - 12 - 31);
        request.cut.observed_through = date!(2025 - 06 - 30);
        assert!(evaluate_lbo(&model, &request, None).is_err());
    }
}
