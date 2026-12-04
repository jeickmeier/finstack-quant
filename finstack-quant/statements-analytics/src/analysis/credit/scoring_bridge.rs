//! Statement observations admitted by the existing statistical credit score models.

use crate::analysis::units::finite_ratio;
use finstack_quant_core::dates::{Date, PeriodId, ltm_window};
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::scoring::{
    AltmanZDoublePrimeInput, AltmanZPrimeInput, AltmanZScoreInput, ScoringResult, ZmijewskiInput,
    altman_em_score, altman_z_double_prime, altman_z_prime, altman_z_score, zmijewski_score,
};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::{Error, Result};

/// Reporting model and any observation required beyond the statements.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditScoringModel {
    /// Original Altman Z-score for public manufacturing companies.
    AltmanZ {
        /// Dated equity market capitalization in the statement currency.
        market_equity: Money,
        /// Date of market capitalization, matching the selected financial close.
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "finstack_quant_core::wire::DateWire")
        )]
        as_of: Date,
    },
    /// Altman Z-prime for privately held manufacturing companies.
    AltmanZPrime,
    /// Four-factor Altman Z-double-prime for nonmanufacturing companies.
    AltmanZDoublePrime,
    /// Altman emerging-market score using book equity and four factors.
    AltmanEm,
    /// Zmijewski's accounting-ratio probit score.
    Zmijewski,
}

/// Exact statement node IDs supporting the selected statistical score.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StatementScoringMapping {
    /// Closing total assets, a positive same-currency monetary observation.
    pub total_assets: String,
    /// Closing total liabilities in statement currency.
    pub total_liabilities: String,
    /// Closing net working capital used by the Altman models.
    pub working_capital: Option<String>,
    /// Closing retained earnings used by the Altman models.
    pub retained_earnings: Option<String>,
    /// Full-year EBIT used by the Altman models.
    pub ebit: Option<String>,
    /// Full-year sales used by the manufacturing Altman models.
    pub sales: Option<String>,
    /// Closing book equity for the book-value Altman models.
    pub book_equity: Option<String>,
    /// Closing current assets for Zmijewski.
    pub current_assets: Option<String>,
    /// Closing current liabilities for Zmijewski.
    pub current_liabilities: Option<String>,
    /// Full-year net income for Zmijewski.
    pub net_income: Option<String>,
}

/// Calculate one canonical score using closing balance-sheet stocks at `period`
/// and trailing-twelve-month (LTM) flows ending at `period`.
///
/// Annual periods have a 1-slot LTM window (identical to full-year scoring);
/// semi-annual, quarterly, monthly, and daily plans sum income-statement flow
/// nodes (`ebit`, `sales`, `net_income`) across every slot of the complete
/// 12-month window returned by [`ltm_window`], while reading balance-sheet
/// stock nodes at `period`.
///
/// # Arguments
/// * `results` - Evaluated monetary observations and their authoritative period plan.
/// * `period` - Reporting period with a complete 12-month trailing window in `results.periods`.
/// * `mapping` - Exact node identities required by the chosen model.
/// * `model` - Elected score, including matched market capitalization for original Altman Z.
///
/// # Errors
/// Rejects missing required inputs, absent periods, incomplete trailing windows
/// (such as early quarterly warm-up periods), weekly plans, mixed currency,
/// nonpositive denominators, inappropriate market-equity inputs and an invalid
/// numerical score.
pub fn score_statement(
    results: &StatementResult,
    period: &PeriodId,
    mapping: &StatementScoringMapping,
    model: &CreditScoringModel,
) -> Result<ScoringResult> {
    let plan = results.periods.as_ref().ok_or_else(|| {
        Error::invalid_input("A credit score requires statement results carrying a period plan")
    })?;
    let period_row = plan.iter().find(|row| row.id == *period).ok_or_else(|| {
        Error::invalid_input(format!(
            "Credit score period {period} is not present in the statement period plan"
        ))
    })?;
    let window = ltm_window(*period, plan)
        .map_err(|error| Error::invalid_input(format!("Credit score trailing window: {error}")))?;
    if !window.is_complete() {
        return Err(Error::invalid_input(format!(
            "Credit score at {period} requires a complete 12-month trailing window \
             (found {} of {} periods)",
            window.slots.len(),
            window.required()
        )));
    }
    let close = period_row
        .end
        .previous_day()
        .ok_or_else(|| Error::invalid_input("Invalid score closing date"))?;
    let assets = results
        .get_money(&mapping.total_assets, &period_row.id)
        .ok_or_else(|| {
            Error::invalid_input("Credit score total assets require a monetary observation")
        })?;
    let currency = assets.currency();
    let stock_amount = |node: &str| -> Result<f64> {
        let money = results.get_money(node, &period_row.id).ok_or_else(|| {
            Error::invalid_input(format!(
                "Credit score requires monetary node '{node}' on {}",
                period_row.id
            ))
        })?;
        if money.currency() != currency {
            return Err(Error::CurrencyMismatch(currency, money.currency()));
        }
        Ok(money.amount())
    };
    let flow_ltm_amount = |node: &str| -> Result<f64> {
        let mut total = Money::zero(currency);
        for slot in &window.slots {
            let money = results.get_money(node, slot).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Credit score requires monetary flow node '{node}' on {slot} for LTM ending {}",
                    period_row.id
                ))
            })?;
            if money.currency() != currency {
                return Err(Error::CurrencyMismatch(currency, money.currency()));
            }
            total = total.checked_add(money)?;
        }
        Ok(total.amount())
    };
    let required_stock = |node: &Option<String>, role: &str| -> Result<f64> {
        stock_amount(node.as_deref().ok_or_else(|| {
            Error::invalid_input(format!("Selected credit model requires the {role} node"))
        })?)
    };
    let required_flow = |node: &Option<String>, role: &str| -> Result<f64> {
        flow_ltm_amount(node.as_deref().ok_or_else(|| {
            Error::invalid_input(format!("Selected credit model requires the {role} node"))
        })?)
    };
    let ratio = |num: f64, denom: f64| -> Result<f64> {
        if !denom.is_finite() || denom <= 0.0 {
            return Err(Error::invalid_input(
                "Credit score denominators must be finite and positive",
            ));
        }
        finite_ratio(num, denom)
    };
    let assets = assets.amount();
    let liabilities = stock_amount(&mapping.total_liabilities)?;
    let altman_factors = || -> Result<[f64; 3]> {
        Ok([
            ratio(
                required_stock(&mapping.working_capital, "working capital")?,
                assets,
            )?,
            ratio(
                required_stock(&mapping.retained_earnings, "retained earnings")?,
                assets,
            )?,
            ratio(required_flow(&mapping.ebit, "EBIT")?, assets)?,
        ])
    };
    let result = match model {
        CreditScoringModel::AltmanZ {
            market_equity,
            as_of,
        } => {
            if *as_of != close
                || market_equity.currency() != currency
                || market_equity.amount() < 0.0
            {
                return Err(Error::invalid_input(
                    "Market capitalization must be nonnegative in statement currency at the period close",
                ));
            }
            let [
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
            ] = altman_factors()?;
            altman_z_score(&AltmanZScoreInput {
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
                market_equity_to_total_liabilities: ratio(market_equity.amount(), liabilities)?,
                sales_to_total_assets: ratio(required_flow(&mapping.sales, "sales")?, assets)?,
            })
        }
        CreditScoringModel::AltmanZPrime => {
            let [
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
            ] = altman_factors()?;
            altman_z_prime(&AltmanZPrimeInput {
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
                book_equity_to_total_liabilities: ratio(
                    required_stock(&mapping.book_equity, "book equity")?,
                    liabilities,
                )?,
                sales_to_total_assets: ratio(required_flow(&mapping.sales, "sales")?, assets)?,
            })
        }
        CreditScoringModel::AltmanZDoublePrime | CreditScoringModel::AltmanEm => {
            let [
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
            ] = altman_factors()?;
            let input = AltmanZDoublePrimeInput {
                working_capital_to_total_assets,
                retained_earnings_to_total_assets,
                ebit_to_total_assets,
                book_equity_to_total_liabilities: ratio(
                    required_stock(&mapping.book_equity, "book equity")?,
                    liabilities,
                )?,
            };
            if matches!(model, CreditScoringModel::AltmanEm) {
                altman_em_score(&input)
            } else {
                altman_z_double_prime(&input)
            }
        }
        CreditScoringModel::Zmijewski => zmijewski_score(&ZmijewskiInput {
            net_income_to_total_assets: ratio(
                required_flow(&mapping.net_income, "net income")?,
                assets,
            )?,
            total_liabilities_to_total_assets: ratio(liabilities, assets)?,
            current_assets_to_current_liabilities: ratio(
                required_stock(&mapping.current_assets, "current assets")?,
                required_stock(&mapping.current_liabilities, "current liabilities")?,
            )?,
        }),
    };
    result.map_err(|error| Error::invalid_input(error.to_string()))
}

/// Calculate canonical scores for explicitly selected annual periods in request order.
///
/// # Arguments
/// * `results` - Evaluated monetary observations and their period plan.
/// * `rows` - Unique periods and their elected scoring models. Market
///   capitalization, when required, belongs to each period's close.
/// * `mapping` - Shared named statement nodes required by the elected methods.
///
/// # Errors
/// Rejects repeated periods or any observation invalid for its requested model.
pub fn score_statement_series(
    results: &StatementResult,
    rows: &[(PeriodId, CreditScoringModel)],
    mapping: &StatementScoringMapping,
) -> Result<Vec<ScoringResult>> {
    let mut periods = std::collections::HashSet::with_capacity(rows.len());
    rows.iter()
        .map(|(period, model)| {
            if !periods.insert(*period) {
                return Err(Error::invalid_input(format!(
                    "Credit score period {period} was selected twice"
                )));
            }
            score_statement(results, period, mapping, model)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_statements::{builder::ModelBuilder, evaluator::Evaluator};

    #[test]
    fn zmijewski_only_reads_its_required_full_year_nodes() {
        let period = PeriodId::annual(2025).unwrap();
        let mut builder = ModelBuilder::new("annual-scoring");
        builder.periods("2025..2025", None).unwrap();
        for (node, amount) in [
            ("assets", 1000_i64),
            ("liabilities", 500),
            ("income", 75),
            ("liquid_assets", 200),
            ("short_debt", 125),
        ] {
            builder.value_money(node, &[(period, Money::from((amount, Currency::USD)))]);
        }
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        let mapping = StatementScoringMapping {
            total_assets: "assets".into(),
            total_liabilities: "liabilities".into(),
            working_capital: None,
            retained_earnings: None,
            ebit: None,
            sales: None,
            book_equity: None,
            current_assets: Some("liquid_assets".into()),
            current_liabilities: Some("short_debt".into()),
            net_income: Some("income".into()),
        };
        let scored =
            score_statement(&results, &period, &mapping, &CreditScoringModel::Zmijewski).unwrap();
        assert!(
            (scored.score - (-4.336 - 4.513 * 0.075 + 5.679 * 0.5 + 0.004 * 1.6)).abs() < 1e-12
        );
        assert!(
            score_statement(
                &results,
                &PeriodId::quarter(2025, 4).unwrap(),
                &mapping,
                &CreditScoringModel::Zmijewski,
            )
            .is_err()
        );
        assert!(
            score_statement_series(
                &results,
                &[
                    (period, CreditScoringModel::Zmijewski),
                    (period, CreditScoringModel::Zmijewski)
                ],
                &mapping,
            )
            .is_err()
        );
    }

    #[test]
    fn quarterly_ltm_scoring_sums_four_quarter_flows_and_rejects_warmup() {
        let qs: Vec<PeriodId> = (1..=4)
            .map(|q| PeriodId::quarter(2025, q).unwrap())
            .collect();
        let usd = |v: i64| Money::from((v, Currency::USD));
        let mut builder = ModelBuilder::new("quarterly-ltm-scoring");
        builder.periods("2025Q1..Q4", None).unwrap();
        let stocks = |v: i64| qs.iter().map(|&p| (p, usd(v))).collect::<Vec<_>>();
        builder.value_money("assets", &stocks(1000));
        builder.value_money("liabilities", &stocks(500));
        builder.value_money("book_equity", &stocks(500));
        builder.value_money("wc", &stocks(150));
        builder.value_money("re", &stocks(200));
        builder.value_money("ca", &stocks(200));
        builder.value_money("cl", &stocks(125));
        // Flows across 4 quarters sum to EBIT=120, NI=75.
        builder.value_money(
            "ebit",
            &[
                (qs[0], usd(25)),
                (qs[1], usd(30)),
                (qs[2], usd(30)),
                (qs[3], usd(35)),
            ],
        );
        builder.value_money(
            "net_income",
            &[
                (qs[0], usd(15)),
                (qs[1], usd(20)),
                (qs[2], usd(20)),
                (qs[3], usd(20)),
            ],
        );
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        let mapping = StatementScoringMapping {
            total_assets: "assets".into(),
            total_liabilities: "liabilities".into(),
            working_capital: Some("wc".into()),
            retained_earnings: Some("re".into()),
            ebit: Some("ebit".into()),
            sales: None,
            book_equity: Some("book_equity".into()),
            current_assets: Some("ca".into()),
            current_liabilities: Some("cl".into()),
            net_income: Some("net_income".into()),
        };

        // Q3 has only 3 quarters -> incomplete LTM window -> error.
        let warmup_err =
            score_statement(&results, &qs[2], &mapping, &CreditScoringModel::Zmijewski)
                .expect_err("incomplete LTM window must fail");
        assert!(warmup_err.to_string().contains("complete 12-month"));

        // Q4 sums all 4 quarters of net_income (= 75) -> exact match with annual Zmijewski!
        let zm =
            score_statement(&results, &qs[3], &mapping, &CreditScoringModel::Zmijewski).unwrap();
        assert!((zm.score - (-4.336 - 4.513 * 0.075 + 5.679 * 0.5 + 0.004 * 1.6)).abs() < 1e-12);

        // Q4 Altman Z'' sums 4 quarters of EBIT (= 120):
        // Z'' = 6.56*(150/1000) + 3.26*(200/1000) + 6.72*(120/1000) + 1.05*(500/500)
        let zpp = score_statement(
            &results,
            &qs[3],
            &mapping,
            &CreditScoringModel::AltmanZDoublePrime,
        )
        .unwrap();
        let expected_zpp = 6.56 * 0.15 + 3.26 * 0.20 + 6.72 * 0.12 + 1.05 * 1.0;
        assert!((zpp.score - expected_zpp).abs() < 1e-12);
    }
}
