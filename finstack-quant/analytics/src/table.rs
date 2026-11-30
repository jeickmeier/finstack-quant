//! Columnar [`TableEnvelope`] exports for analytics result types.

use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

use crate::{
    BetaResult, CorrelationResult, DatedSeries, DrawdownEpisode, GreeksResult, LookbackReturns,
    MultiFactorResult, PeriodStats, RollingGreeks,
};

fn usize_to_i64(value: usize, field: &str) -> Result<i64> {
    i64::try_from(value)
        .map_err(|_| Error::Validation(format!("{field} ({value}) exceeds i64 range")))
}

impl PeriodStats {
    /// Export all fifteen period return statistics as a single-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if an integer count exceeds `i64::MAX`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "n_obs",
                    TableColumnData::Int64(vec![usize_to_i64(self.n_obs, "n_obs")?]),
                ),
                TableColumn::new(
                    "wins",
                    TableColumnData::Int64(vec![usize_to_i64(self.wins, "wins")?]),
                ),
                TableColumn::new(
                    "losses",
                    TableColumnData::Int64(vec![usize_to_i64(self.losses, "losses")?]),
                ),
                TableColumn::new("best", TableColumnData::Float64(vec![self.best])),
                TableColumn::new("worst", TableColumnData::Float64(vec![self.worst])),
                TableColumn::new(
                    "consecutive_wins",
                    TableColumnData::Int64(vec![usize_to_i64(
                        self.consecutive_wins,
                        "consecutive_wins",
                    )?]),
                ),
                TableColumn::new(
                    "consecutive_losses",
                    TableColumnData::Int64(vec![usize_to_i64(
                        self.consecutive_losses,
                        "consecutive_losses",
                    )?]),
                ),
                TableColumn::new("win_rate", TableColumnData::Float64(vec![self.win_rate])),
                TableColumn::new(
                    "avg_return",
                    TableColumnData::Float64(vec![self.avg_return]),
                ),
                TableColumn::new("avg_win", TableColumnData::Float64(vec![self.avg_win])),
                TableColumn::new("avg_loss", TableColumnData::Float64(vec![self.avg_loss])),
                TableColumn::new(
                    "payoff_ratio",
                    TableColumnData::Float64(vec![self.payoff_ratio]),
                ),
                TableColumn::new(
                    "profit_factor",
                    TableColumnData::Float64(vec![self.profit_factor]),
                ),
                TableColumn::new("cpc_index", TableColumnData::Float64(vec![self.cpc_index])),
                TableColumn::new(
                    "kelly_risk_fraction",
                    TableColumnData::Float64(vec![self.kelly_risk_fraction]),
                ),
            ],
            Default::default(),
        )
    }

    /// Export all fifteen period return statistics as a two-column `(metric, period_stats)` series table.
    ///
    /// Integer observation and streak counts are converted to `f64` for uniform
    /// numeric series representation.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_series_table(&self) -> Result<TableEnvelope> {
        let fields: [(&str, f64); 15] = [
            ("n_obs", self.n_obs as f64),
            ("wins", self.wins as f64),
            ("losses", self.losses as f64),
            ("best", self.best),
            ("worst", self.worst),
            ("consecutive_wins", self.consecutive_wins as f64),
            ("consecutive_losses", self.consecutive_losses as f64),
            ("win_rate", self.win_rate),
            ("avg_return", self.avg_return),
            ("avg_win", self.avg_win),
            ("avg_loss", self.avg_loss),
            ("payoff_ratio", self.payoff_ratio),
            ("profit_factor", self.profit_factor),
            ("cpc_index", self.cpc_index),
            ("kelly_risk_fraction", self.kelly_risk_fraction),
        ];
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "metric",
                    TableColumnData::String(fields.iter().map(|(k, _)| (*k).to_owned()).collect()),
                ),
                TableColumn::new(
                    "period_stats",
                    TableColumnData::Float64(fields.iter().map(|(_, v)| *v).collect()),
                ),
            ],
            Default::default(),
        )
    }
}

impl BetaResult {
    /// Export the beta regression point estimate and confidence interval as one row.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `n_obs` exceeds `i64::MAX`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("beta", TableColumnData::Float64(vec![self.beta])),
                TableColumn::new("std_err", TableColumnData::Float64(vec![self.std_err])),
                TableColumn::new("ci_lower", TableColumnData::Float64(vec![self.ci_lower])),
                TableColumn::new("ci_upper", TableColumnData::Float64(vec![self.ci_upper])),
                TableColumn::new(
                    "n_obs",
                    TableColumnData::Int64(vec![usize_to_i64(self.n_obs, "n_obs")?]),
                ),
                TableColumn::new(
                    "confidence_level",
                    TableColumnData::Float64(vec![self.confidence_level]),
                ),
            ],
            Default::default(),
        )
    }
}

impl GreeksResult {
    /// Export single-factor benchmark alpha, beta, and fit diagnostics as one row.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `n_obs` exceeds `i64::MAX`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("alpha", TableColumnData::Float64(vec![self.alpha])),
                TableColumn::new("beta", TableColumnData::Float64(vec![self.beta])),
                TableColumn::new("r_squared", TableColumnData::Float64(vec![self.r_squared])),
                TableColumn::new(
                    "adjusted_r_squared",
                    TableColumnData::Float64(vec![self.adjusted_r_squared]),
                ),
                TableColumn::new(
                    "n_obs",
                    TableColumnData::Int64(vec![usize_to_i64(self.n_obs, "n_obs")?]),
                ),
            ],
            Default::default(),
        )
    }
}

impl RollingGreeks {
    /// Export rolling `(date, alpha, beta)` series as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if dates, alphas, and betas differ in length.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("date", TableColumnData::Date(self.dates.clone())),
                TableColumn::new("alpha", TableColumnData::Float64(self.alphas.clone())),
                TableColumn::new("beta", TableColumnData::Float64(self.betas.clone())),
            ],
            Default::default(),
        )
    }
}

impl MultiFactorResult {
    /// Export multi-factor regression loadings alongside repeated regression summary scalars.
    ///
    /// Columns are `factor`, `beta`, `alpha`, `r_squared`, `adjusted_r_squared`,
    /// `residual_vol`, and `n_obs`.
    ///
    /// # Arguments
    ///
    /// * `factor_names` - Optional factor labels matching `self.betas.len()`.
    ///   When `None`, defaults to `factor_0`, `factor_1`, ....
    ///
    /// # Errors
    ///
    /// Returns a validation error if `factor_names` length disagrees with
    /// `self.betas.len()` or if `n_obs` exceeds `i64::MAX`.
    pub fn to_table(&self, factor_names: Option<&[String]>) -> Result<TableEnvelope> {
        let n = self.betas.len();
        let names: Vec<String> = match factor_names {
            Some(names) if names.len() != n => {
                return Err(Error::Validation(format!(
                    "factor_names has {} entries but the regression fitted {n} betas",
                    names.len()
                )));
            }
            Some(names) => names.to_vec(),
            None => (0..n).map(|i| format!("factor_{i}")).collect(),
        };
        let n_obs = usize_to_i64(self.n_obs, "n_obs")?;
        TableEnvelope::new(
            vec![
                TableColumn::new("factor", TableColumnData::String(names)),
                TableColumn::new("beta", TableColumnData::Float64(self.betas.clone())),
                TableColumn::new("alpha", TableColumnData::Float64(vec![self.alpha; n])),
                TableColumn::new(
                    "r_squared",
                    TableColumnData::Float64(vec![self.r_squared; n]),
                ),
                TableColumn::new(
                    "adjusted_r_squared",
                    TableColumnData::Float64(vec![self.adjusted_r_squared; n]),
                ),
                TableColumn::new(
                    "residual_vol",
                    TableColumnData::Float64(vec![self.residual_vol; n]),
                ),
                TableColumn::new("n_obs", TableColumnData::Int64(vec![n_obs; n])),
            ],
            Default::default(),
        )
    }
}

impl DrawdownEpisode {
    /// Export this drawdown episode as a single-row [`TableEnvelope`].
    ///
    /// Columns are `start` (`Date`), `valley` (`Date`), nullable `end` (`NullableDate`),
    /// `duration_days` (`Int64`), and `max_drawdown` (`Float64`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("start", TableColumnData::Date(vec![self.start])),
                TableColumn::new("valley", TableColumnData::Date(vec![self.valley])),
                TableColumn::new("end", TableColumnData::NullableDate(vec![self.end])),
                TableColumn::new(
                    "duration_days",
                    TableColumnData::Int64(vec![self.duration_days]),
                ),
                TableColumn::new(
                    "max_drawdown",
                    TableColumnData::Float64(vec![self.max_drawdown]),
                ),
            ],
            Default::default(),
        )
    }
}

impl LookbackReturns {
    /// Export per-ticker MTD, QTD, YTD, and FYTD returns as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if ticker and return vector lengths disagree.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("ticker", TableColumnData::String(self.ticker_names.clone())),
                TableColumn::new("mtd", TableColumnData::Float64(self.mtd.clone())),
                TableColumn::new("qtd", TableColumnData::Float64(self.qtd.clone())),
                TableColumn::new("ytd", TableColumnData::Float64(self.ytd.clone())),
                TableColumn::new("fytd", TableColumnData::Float64(self.fytd.clone())),
            ],
            Default::default(),
        )
    }
}

impl DatedSeries {
    /// Export this dated series as a two-column `(date, <value_column>)` [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if `dates` and `values` differ in length.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("date", TableColumnData::Date(self.dates.clone())),
                TableColumn::new(
                    self.value_column.as_str(),
                    TableColumnData::Float64(self.values.clone()),
                ),
            ],
            Default::default(),
        )
    }
}

impl CorrelationResult {
    /// Export the square correlation matrix with a leading `ticker` label column.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the matrix dimensions disagree with `self.tickers.len()`.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let tickers = &self.tickers;
        if self.matrix.len() != tickers.len() {
            return Err(Error::Validation(format!(
                "correlation matrix has {} rows for {} tickers",
                self.matrix.len(),
                tickers.len()
            )));
        }
        let mut columns = Vec::with_capacity(tickers.len() + 1);
        columns.push(TableColumn::new(
            "ticker",
            TableColumnData::String(tickers.clone()),
        ));
        for (j, ticker) in tickers.iter().enumerate() {
            let column: Vec<f64> = self
                .matrix
                .iter()
                .map(|row| {
                    row.get(j).copied().ok_or_else(|| {
                        Error::Validation("correlation matrix row shorter than tickers".into())
                    })
                })
                .collect::<Result<_>>()?;
            columns.push(TableColumn::new(
                ticker.as_str(),
                TableColumnData::Float64(column),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}
