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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditScoringModel {
    /// Original Altman Z-score for public manufacturing companies.
    AltmanZ {
        /// Dated equity market capitalization in the statement currency.
        market_equity: Money,
        /// Date of market capitalization, matching the selected financial close.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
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

/// Calculate one canonical score using closing balance-sheet stocks at `period`
/// and trailing-twelve-month (LTM) flows ending at `period`.
///
/// Annual periods have a 1-slot LTM window (identical to full-year scoring);
/// semi-annual, quarterly, monthly, and daily plans sum income-statement flow
/// items (`ebit`, `revenue`, `net_income`) across every slot of the complete
/// 12-month window returned by [`ltm_window`], while reading balance-sheet
/// stock items at `period`.
///
/// The inputs are standard taxonomy items read from `results` by id. Every
/// model reads `total_assets` and `total_liabilities`. The Altman models add
/// `working_capital`, `retained_earnings` and `ebit`; the original Z-score
/// and Z-prime add `revenue`; every Altman model but the original Z-score
/// adds `total_equity` as book equity. Zmijewski adds `net_income`,
/// `current_assets` and `current_liabilities`.
///
/// # Arguments
/// * `results` - Evaluated monetary observations and their authoritative period plan.
/// * `period` - Reporting period with a complete 12-month trailing window in `results.periods`.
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
        .get_money("total_assets", &period_row.id)
        .ok_or_else(|| {
            Error::invalid_input("Credit score total assets require a monetary observation")
        })?;
    let currency = assets.currency();
    let stock_amount = |node: &str| -> Result<f64> {
        let money = results.get_money(node, &period_row.id).ok_or_else(|| {
            Error::invalid_input(format!(
                "Credit score requires monetary item '{node}' on {}",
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
                    "Credit score requires monetary flow item '{node}' on {slot} for LTM ending {}",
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
    let ratio = |num: f64, denom: f64| -> Result<f64> {
        if !denom.is_finite() || denom <= 0.0 {
            return Err(Error::invalid_input(
                "Credit score denominators must be finite and positive",
            ));
        }
        finite_ratio(num, denom)
    };
    let assets = assets.amount();
    let liabilities = stock_amount("total_liabilities")?;
    let altman_factors = || -> Result<[f64; 3]> {
        Ok([
            ratio(stock_amount("working_capital")?, assets)?,
            ratio(stock_amount("retained_earnings")?, assets)?,
            ratio(flow_ltm_amount("ebit")?, assets)?,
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
                sales_to_total_assets: ratio(flow_ltm_amount("revenue")?, assets)?,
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
                    stock_amount("total_equity")?,
                    liabilities,
                )?,
                sales_to_total_assets: ratio(flow_ltm_amount("revenue")?, assets)?,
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
                    stock_amount("total_equity")?,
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
            net_income_to_total_assets: ratio(flow_ltm_amount("net_income")?, assets)?,
            total_liabilities_to_total_assets: ratio(liabilities, assets)?,
            current_assets_to_current_liabilities: ratio(
                stock_amount("current_assets")?,
                stock_amount("current_liabilities")?,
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
///
/// # Errors
/// Rejects repeated periods or any observation invalid for its requested model.
pub fn score_statement_series(
    results: &StatementResult,
    rows: &[(PeriodId, CreditScoringModel)],
) -> Result<Vec<ScoringResult>> {
    let mut periods = std::collections::HashSet::with_capacity(rows.len());
    rows.iter()
        .map(|(period, model)| {
            if !periods.insert(*period) {
                return Err(Error::invalid_input(format!(
                    "Credit score period {period} was selected twice"
                )));
            }
            score_statement(results, period, model)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_statements::{builder::ModelBuilder, evaluator::Evaluator};

    #[test]
    fn zmijewski_only_reads_its_required_full_year_items() {
        let period = PeriodId::annual(2025).unwrap();
        let mut builder = ModelBuilder::new("annual-scoring");
        builder.periods("2025..2025", None).unwrap();
        for (node, amount) in [
            ("total_assets", 1000_i64),
            ("total_liabilities", 500),
            ("net_income", 75),
            ("current_assets", 200),
            ("current_liabilities", 125),
        ] {
            builder.value_money(node, &[(period, Money::from((amount, Currency::USD)))]);
        }
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        let scored = score_statement(&results, &period, &CreditScoringModel::Zmijewski).unwrap();
        assert!(
            (scored.score - (-4.336 - 4.513 * 0.075 + 5.679 * 0.5 + 0.004 * 1.6)).abs() < 1e-12
        );
        assert!(
            score_statement(
                &results,
                &PeriodId::quarter(2025, 4).unwrap(),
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
        builder.value_money("total_assets", &stocks(1000));
        builder.value_money("total_liabilities", &stocks(500));
        builder.value_money("total_equity", &stocks(500));
        builder.value_money("working_capital", &stocks(150));
        builder.value_money("retained_earnings", &stocks(200));
        builder.value_money("current_assets", &stocks(200));
        builder.value_money("current_liabilities", &stocks(125));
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

        // Q3 has only 3 quarters -> incomplete LTM window -> error.
        let warmup_err = score_statement(&results, &qs[2], &CreditScoringModel::Zmijewski)
            .expect_err("incomplete LTM window must fail");
        assert!(warmup_err.to_string().contains("complete 12-month"));

        // Q4 sums all 4 quarters of net_income (= 75) -> exact match with annual Zmijewski!
        let zm = score_statement(&results, &qs[3], &CreditScoringModel::Zmijewski).unwrap();
        assert!((zm.score - (-4.336 - 4.513 * 0.075 + 5.679 * 0.5 + 0.004 * 1.6)).abs() < 1e-12);

        // Q4 Altman Z'' sums 4 quarters of EBIT (= 120):
        // Z'' = 6.56*(150/1000) + 3.26*(200/1000) + 6.72*(120/1000) + 1.05*(500/500)
        let zpp =
            score_statement(&results, &qs[3], &CreditScoringModel::AltmanZDoublePrime).unwrap();
        let expected_zpp = 6.56 * 0.15 + 3.26 * 0.20 + 6.72 * 0.12 + 1.05 * 1.0;
        assert!((zpp.score - expected_zpp).abs() < 1e-12);
    }
}
