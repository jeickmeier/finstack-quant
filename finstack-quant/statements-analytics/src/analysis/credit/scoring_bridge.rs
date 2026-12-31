//! Statement observations admitted by the existing statistical credit score models.

use crate::analysis::units::finite_ratio;
use finstack_quant_core::dates::{Date, PeriodId, ltm_window};
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::scoring::{
    AltmanZDoublePrimeInput, AltmanZPrimeInput, AltmanZScoreInput, OhlsonOScoreInput,
    ScoringResult, ScoringZone, ZmijewskiInput, altman_em_score, altman_z_double_prime,
    altman_z_prime, altman_z_score, ohlson_o_score, zmijewski_score,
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
    /// Ohlson Model 1 uses nominal USD assets in dollars divided by the
    /// preceding year's US GNP price-level index (1968 = 100).
    OhlsonO {
        /// Positive finite divisor of total assets in the size predictor.
        price_level_index: f64,
    },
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
/// model reads `total_assets`. Zmijewski requires `total_debt`, while
/// other models read `total_liabilities`. The Altman models add
/// `working_capital`, `retained_earnings` and `ebit`; the original Z-score
/// and Z-prime add `revenue`; every Altman model but the original Z-score
/// adds `total_equity` as book equity. Zmijewski adds `net_income`,
/// `current_assets` and `current_liabilities`. Ohlson adds `working_capital`,
/// `current_assets`, `current_liabilities`, `funds_from_operations` (LTM) and
/// `net_income` for both the LTM ending at `period` and the twelve months
/// before it, which therefore must also be a complete window of the plan.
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
    let period_row = plan
        .iter()
        .find(|row| row.get_id() == *period)
        .ok_or_else(|| {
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
        .get_end()
        .previous_day()
        .ok_or_else(|| Error::invalid_input("Invalid score closing date"))?;
    let assets = results
        .get_money("total_assets", &period_row.get_id())
        .ok_or_else(|| {
            Error::invalid_input("Credit score total assets require a monetary observation")
        })?;
    let currency = assets.currency();
    let stock_amount = |node: &str| -> Result<f64> {
        let money = results
            .get_money(node, &period_row.get_id())
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "Credit score requires monetary item '{node}' on {}",
                    period_row.get_id()
                ))
            })?;
        if money.currency() != currency {
            return Err(Error::CurrencyMismatch(currency, money.currency()));
        }
        Ok(money.amount())
    };
    let flow_sum = |node: &str, slots: &[PeriodId]| -> Result<f64> {
        let mut total = Money::zero(currency);
        for slot in slots {
            let money = results.get_money(node, slot).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Credit score requires monetary flow item '{node}' on {slot} for LTM ending {}",
                    period_row.get_id()
                ))
            })?;
            if money.currency() != currency {
                return Err(Error::CurrencyMismatch(currency, money.currency()));
            }
            total = total.checked_add(money)?;
        }
        Ok(total.amount())
    };
    let flow_ltm_amount = |node: &str| flow_sum(node, &window.slots);
    let ratio = |num: f64, denom: f64| -> Result<f64> {
        if !denom.is_finite() || denom <= 0.0 {
            return Err(Error::invalid_input(
                "Credit score denominators must be finite and positive",
            ));
        }
        finite_ratio(num, denom)
    };
    let assets = assets.amount();
    let liabilities = || stock_amount("total_liabilities");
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
                market_equity_to_total_liabilities: ratio(market_equity.amount(), liabilities()?)?,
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
                    liabilities()?,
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
                    liabilities()?,
                )?,
            };
            if matches!(model, CreditScoringModel::AltmanEm) {
                altman_em_score(&input)
            } else {
                altman_z_double_prime(&input)
            }
        }
        CreditScoringModel::OhlsonO { price_level_index } => {
            if currency != finstack_quant_core::currency::Currency::USD {
                return Err(Error::invalid_input(
                    "Ohlson SIZE requires nominal USD assets",
                ));
            }
            let liabilities = liabilities()?;
            if !price_level_index.is_finite() || *price_level_index <= 0.0 {
                return Err(Error::invalid_input(
                    "Ohlson price-level index must be positive and finite",
                ));
            }
            let prior_period = window.slots[0]
                .shift(-1, plan.get_calendar())
                .map_err(|error| {
                    Error::invalid_input(format!("Ohlson prior-year window: {error}"))
                })?;
            let prior = ltm_window(prior_period, plan).map_err(|error| {
                Error::invalid_input(format!(
                    "Ohlson needs the twelve months before {period}: {error}"
                ))
            })?;
            if !prior.is_complete() {
                return Err(Error::invalid_input(format!(
                    "Ohlson needs a complete prior-year window ending {prior_period}"
                )));
            }
            let net_income = flow_ltm_amount("net_income")?;
            let prior_net_income = flow_sum("net_income", &prior.slots)?;
            let flag = |condition: bool| if condition { 1.0 } else { 0.0 };
            ohlson_o_score(&OhlsonOScoreInput {
                log_total_assets_adjusted: ratio(assets, *price_level_index)?.ln(),
                total_liabilities_to_total_assets: ratio(liabilities, assets)?,
                working_capital_to_total_assets: ratio(stock_amount("working_capital")?, assets)?,
                current_liabilities_to_current_assets: ratio(
                    stock_amount("current_liabilities")?,
                    stock_amount("current_assets")?,
                )?,
                liabilities_exceed_assets: flag(liabilities > assets),
                net_income_to_total_assets: ratio(net_income, assets)?,
                funds_from_operations_to_total_liabilities: ratio(
                    flow_ltm_amount("funds_from_operations")?,
                    liabilities,
                )?,
                negative_net_income_two_years: flag(net_income < 0.0 && prior_net_income < 0.0),
                net_income_change: ratio(
                    net_income - prior_net_income,
                    net_income.abs() + prior_net_income.abs(),
                )?,
            })
        }
        CreditScoringModel::Zmijewski => zmijewski_score(&ZmijewskiInput {
            net_income_to_total_assets: ratio(flow_ltm_amount("net_income")?, assets)?,
            total_debt_to_total_assets: ratio(stock_amount("total_debt")?, assets)?,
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
) -> Result<ScoreSeries> {
    let periods: Vec<_> = rows.iter().map(|(period, _)| *period).collect();
    check_periods(&periods)?;
    let scores = rows
        .iter()
        .map(|(period, model)| score_statement(results, period, model))
        .collect::<Result<_>>()?;
    Ok(ScoreSeries { periods, scores })
}

fn check_periods(periods: &[PeriodId]) -> Result<()> {
    let mut seen = std::collections::HashSet::with_capacity(periods.len());
    for period in periods {
        if !seen.insert(*period) {
            return Err(Error::invalid_input(format!(
                "Credit score period {period} was selected twice"
            )));
        }
    }
    Ok(())
}

/// Per-period credit scores in request order, retaining each model and its reported zone.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScoreSeries {
    /// Distinct fiscal periods, one per score.
    pub periods: Vec<PeriodId>,
    /// Native scoring results in the same order as the fiscal periods.
    pub scores: Vec<ScoringResult>,
}

impl ScoreSeries {
    /// Pair existing credit scores with their fiscal periods without rescoring.
    ///
    /// # Arguments
    ///
    /// * `periods` - Distinct fiscal periods in the desired display order.
    /// * `scores` - One model result per period, in the same order.
    ///
    /// # Errors
    ///
    /// Rejects duplicate periods or unequal lengths.
    pub fn new(periods: Vec<PeriodId>, scores: Vec<ScoringResult>) -> Result<Self> {
        let series = Self { periods, scores };
        series.validate()?;
        Ok(series)
    }

    /// Check the one-to-one association between fiscal periods and scores.
    ///
    /// # Errors
    ///
    /// Returns an input error for duplicate periods or unequal lengths.
    pub fn validate(&self) -> Result<()> {
        if self.periods.len() != self.scores.len() {
            return Err(Error::invalid_input(
                "Supply one distinct fiscal period per score.",
            ));
        }
        check_periods(&self.periods)
    }

    /// Export one row per period in request order, with model, raw score, zone
    /// and decimal implied PD (null for uncalibrated Altman scores).
    ///
    /// # Errors
    ///
    /// Rejects inconsistent periods, scores or table columns.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        self.validate()?;
        let Self { periods, scores } = self;
        let zone = |zone| match zone {
            ScoringZone::Safe => "safe",
            ScoringZone::Grey => "grey",
            ScoringZone::Distress => "distress",
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::String(periods.iter().map(ToString::to_string).collect()),
                ),
                TableColumn::new(
                    "model",
                    TableColumnData::String(
                        scores
                            .iter()
                            .map(|s| finstack_quant_core::wire::serde_label(&s.model))
                            .collect::<finstack_quant_core::Result<_>>()?,
                    ),
                ),
                TableColumn::new(
                    "score",
                    TableColumnData::Float64(scores.iter().map(|s| s.score).collect()),
                ),
                TableColumn::new(
                    "zone",
                    TableColumnData::NullableString(
                        scores
                            .iter()
                            .map(|s| s.zone.map(|z| zone(z).to_owned()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "model_probability",
                    TableColumnData::NullableFloat64(
                        scores.iter().map(|s| s.model_probability).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_statements::{builder::ModelBuilder, evaluator::Evaluator};

    /// Expected values from Ohlson's (1980) published coefficients applied
    /// outside the test to SIZE = ln(1,000,000 / 100), TL/TA 0.6, WC/TA 0.1,
    /// CL/CA 2/3, NI/TA 0.05, FFO/TL 80,000 / 600,000, CHIN
    /// (50,000 − 30,000) / 80,000 = 0.25 and both indicators zero:
    /// O = −2.03589186472764, PD = 1 / (1 + e^{−O}) = 0.11548571055142277.
    #[test]
    fn ohlson_reads_two_years_of_statements() {
        let (prior, period) = (
            PeriodId::annual(2024).unwrap(),
            PeriodId::annual(2025).unwrap(),
        );
        let mut builder = ModelBuilder::new("ohlson-scoring");
        builder.periods("2024..2025", None).unwrap();
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        for (node, amount) in [
            ("total_assets", 1_000_000_i64),
            ("total_liabilities", 600_000),
            ("working_capital", 100_000),
            ("current_assets", 300_000),
            ("current_liabilities", 200_000),
            ("funds_from_operations", 80_000),
        ] {
            builder.value_money(node, &[(period, usd(amount))]);
        }
        builder.value_money("net_income", &[(prior, usd(30_000)), (period, usd(50_000))]);
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        let model = CreditScoringModel::OhlsonO {
            price_level_index: 100.0,
        };
        let scored = score_statement(&results, &period, &model).unwrap();
        assert!((scored.score - -2.03589186472764).abs() < 1e-12);
        assert!((scored.model_probability.unwrap() - 0.11548571055142277).abs() < 1e-12);
        // The first year has no prior year to compare with.
        assert!(score_statement(&results, &prior, &model).is_err());
        let bad_index = CreditScoringModel::OhlsonO {
            price_level_index: 0.0,
        };
        assert!(score_statement(&results, &period, &bad_index).is_err());
    }

    #[test]
    fn zmijewski_only_reads_its_required_full_year_items() {
        let period = PeriodId::annual(2025).unwrap();
        let mut builder = ModelBuilder::new("annual-scoring");
        builder.periods("2025..2025", None).unwrap();
        for (node, amount) in [
            ("total_assets", 1000_i64),
            ("total_debt", 500),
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
        assert!((scored.score - -1.828575).abs() < 1e-12);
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
        builder.value_money("total_debt", &stocks(500));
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
        assert!((zm.score - -1.828575).abs() < 1e-12);

        // Q4 Altman Z'' sums 4 quarters of EBIT (= 120):
        // Z'' = 6.56*(150/1000) + 3.26*(200/1000) + 6.72*(120/1000) + 1.05*(500/500)
        let zpp =
            score_statement(&results, &qs[3], &CreditScoringModel::AltmanZDoublePrime).unwrap();
        let expected_zpp = 3.4924;
        assert!((zpp.score - expected_zpp).abs() < 1e-12);
    }

    #[test]
    fn score_series_table_pairs_each_period_with_its_score() {
        use finstack_quant_core::table::TableColumnData;
        let periods = [
            PeriodId::annual(2024).unwrap(),
            PeriodId::annual(2025).unwrap(),
        ];
        let scores = [
            zmijewski_score(&ZmijewskiInput {
                net_income_to_total_assets: 0.1,
                total_debt_to_total_assets: 0.4,
                current_assets_to_current_liabilities: 2.0,
            })
            .unwrap(),
            altman_z_double_prime(&AltmanZDoublePrimeInput {
                working_capital_to_total_assets: 0.0,
                retained_earnings_to_total_assets: 0.0,
                ebit_to_total_assets: 0.0,
                book_equity_to_total_liabilities: 0.0,
            })
            .unwrap(),
        ];
        let series = ScoreSeries::new(periods.to_vec(), scores.to_vec()).unwrap();
        let table = series.to_table().unwrap();
        assert_eq!(
            table.column("period").unwrap().data,
            TableColumnData::String(vec!["2024".into(), "2025".into()])
        );
        assert_eq!(
            table.column("zone").unwrap().data,
            TableColumnData::NullableString(vec![None, Some("distress".into())])
        );
        assert_eq!(
            table.column("model_probability").unwrap().data,
            TableColumnData::NullableFloat64(vec![scores[0].model_probability, None])
        );
        assert!(ScoreSeries::new(periods[..1].to_vec(), scores.to_vec()).is_err());
        assert!(ScoreSeries::new(vec![periods[0], periods[0]], scores.to_vec()).is_err());
    }
}
