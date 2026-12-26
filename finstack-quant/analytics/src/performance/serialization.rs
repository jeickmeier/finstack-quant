//! Serde wire type for [`super::Performance`]; drawdown paths are rebuilt on load.

use super::engine::{
    check_panel_inputs, find_invalid_ticker, validate_observed_returns, validate_ticker_names,
};
use super::{Performance, TickerSpan, invalid_return_series};
use crate::returns::pairwise_returns;
use finstack_quant_core::dates::{Date, PeriodKind};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PerformanceState {
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    price_dates: Vec<Date>,
    returns: Vec<Vec<f64>>,
    /// Observed levels per ticker for a price panel, from the opening of its
    /// span; omitted for a return panel. They must derive `returns` exactly.
    #[serde(default)]
    prices: Option<Vec<Vec<f64>>>,
    return_spans: Vec<TickerSpan>,
    ticker_names: Vec<String>,
    benchmark_idx: Option<usize>,
    frequency: Option<PeriodKind>,
    start_idx: usize,
    end_idx: usize,
}

impl TryFrom<PerformanceState> for Performance {
    type Error = finstack_quant_core::Error;

    fn try_from(state: PerformanceState) -> Result<Self, Self::Error> {
        if let Some(index) = state.benchmark_idx
            && index >= state.ticker_names.len()
        {
            return Err(invalid_return_series(
                "<panel>",
                index,
                "benchmark index out of range",
            ));
        }
        let grid_len = state.price_dates.len().saturating_sub(1);
        if state.start_idx > state.end_idx || state.end_idx > grid_len {
            return Err(invalid_return_series(
                "<panel>",
                state.start_idx,
                "active window out of range",
            ));
        }
        let n_columns = state.returns.len();
        check_panel_inputs(
            &state.price_dates,
            n_columns,
            state.ticker_names.len(),
            "returns",
        )?;
        validate_ticker_names(&state.ticker_names)?;
        let mismatch = |field: &str, len: usize| {
            invalid_return_series(
                "<panel>",
                0,
                format!("{field}.len() = {len} does not match returns.len() = {n_columns}"),
            )
        };
        if state.return_spans.len() != n_columns {
            return Err(mismatch("return_spans", state.return_spans.len()));
        }
        if let Some(prices) = &state.prices
            && prices.len() != n_columns
        {
            return Err(mismatch("prices", prices.len()));
        }
        for (i, ((column, span), ticker)) in state
            .returns
            .iter()
            .zip(&state.return_spans)
            .zip(&state.ticker_names)
            .enumerate()
        {
            if span.start >= span.end || span.end > grid_len || span.len() != column.len() {
                return Err(invalid_return_series(
                    ticker,
                    span.start,
                    "return span does not match its column or date grid",
                ));
            }
            validate_observed_returns(column, ticker, span.start)?;
            // The drawdown path and the return statistics must describe one history.
            if let Some(prices) = &state.prices
                && pairwise_returns(&prices[i])? != *column
            {
                return Err(invalid_return_series(
                    ticker,
                    span.start,
                    "price levels do not reproduce the stored returns",
                ));
            }
        }
        Self {
            price_dates: state.price_dates,
            returns: state.returns,
            prices: state.prices,
            return_spans: state.return_spans,
            ticker_names: state.ticker_names,
            benchmark_idx: state.benchmark_idx,
            drawdowns: Vec::new(),
            frequency: state.frequency,
            start_idx: state.start_idx,
            end_idx: state.end_idx,
        }
        .with_drawdowns()
    }
}

/// Raw strict lookback carrier, admitted against resolved calendar boundaries.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LookbackReturnsState {
    ref_date: Date,
    ticker_names: Vec<String>,
    fiscal_config: finstack_quant_core::dates::FiscalConfig,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    mtd: Vec<f64>,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    qtd: Vec<f64>,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    ytd: Vec<f64>,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    fytd: Vec<f64>,
    mtd_samples: Vec<crate::aggregation::LookbackSample>,
    qtd_samples: Vec<crate::aggregation::LookbackSample>,
    ytd_samples: Vec<crate::aggregation::LookbackSample>,
    fytd_samples: Vec<crate::aggregation::LookbackSample>,
}

impl TryFrom<LookbackReturnsState> for super::LookbackReturns {
    type Error = finstack_quant_core::Error;
    fn try_from(state: LookbackReturnsState) -> Result<Self, Self::Error> {
        let result = Self {
            ref_date: state.ref_date,
            ticker_names: state.ticker_names,
            fiscal_config: state.fiscal_config,
            mtd: state.mtd,
            qtd: state.qtd,
            ytd: state.ytd,
            fytd: state.fytd,
            mtd_samples: state.mtd_samples,
            qtd_samples: state.qtd_samples,
            ytd_samples: state.ytd_samples,
            fytd_samples: state.fytd_samples,
        };
        result.validate()?;
        Ok(result)
    }
}

impl super::LookbackReturns {
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        let error = |message: &str| finstack_quant_core::Error::Validation(message.to_string());
        if self.ticker_names.is_empty() || find_invalid_ticker(&self.ticker_names).is_some() {
            return Err(error("lookback ticker names must be nonempty and unique"));
        }
        let starts = super::lookback_starts(self.ref_date, self.fiscal_config)?;
        let horizons = [
            (&self.mtd, &self.mtd_samples),
            (&self.qtd, &self.qtd_samples),
            (&self.ytd, &self.ytd_samples),
            (&self.fytd, &self.fytd_samples),
        ];
        for ((values, samples), start) in horizons.into_iter().zip(starts) {
            if values.len() != self.ticker_names.len() || samples.len() != self.ticker_names.len() {
                return Err(error(
                    "lookback values and sample vectors must match ticker names",
                ));
            }
            for (&value, sample) in values.iter().zip(samples) {
                sample.validate()?;
                if sample.n_obs == 0 {
                    if !value.is_nan() {
                        return Err(error("empty lookback sample must have undefined return"));
                    }
                } else if !value.is_finite()
                    || value < -1.0
                    || sample
                        .holding_end
                        .is_none_or(|end| end < start || end > self.ref_date)
                {
                    return Err(error(
                        "nonempty lookback requires finite return and actual ending bound inside its horizon",
                    ));
                }
            }
        }
        Ok(())
    }
}
