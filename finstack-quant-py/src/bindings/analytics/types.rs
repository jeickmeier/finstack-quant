//! Result classes for the analytics domain.

use crate::bindings::core::dates::periods::PyFiscalConfig;
use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::date_utils::date_to_py;
use crate::bindings::date_utils::dates_to_pylist;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use finstack_quant_analytics::{
    BetaResult, CorrelationResult, DatedSeries, DrawdownEpisode, GreeksResult, LookbackReturns,
    LookbackSample, MultiFactorResult, PeriodStats, RollingGreeks,
};
use finstack_quant_core::dates::Date;
use numpy::PyArray1;
use pyo3::prelude::*;

fn usize_to_i64(value: usize, field: &str) -> PyResult<i64> {
    i64::try_from(value)
        .map_err(|_| crate::errors::value_error(format!("{field} ({value}) exceeds i64 range")))
}

fn opt_date_to_py(py: Python<'_>, date: Option<Date>) -> PyResult<Option<Bound<'_, PyAny>>> {
    date.map(|d| date_to_py(py, d)).transpose()
}

fn wrap_samples(samples: &[LookbackSample]) -> Vec<PyLookbackSample> {
    samples
        .iter()
        .copied()
        .map(|inner| PyLookbackSample { inner })
        .collect()
}

#[doc = pydoc!("finstack_quant.analytics._types", "PeriodStats")]
#[pyclass(name = "PeriodStats", module = "finstack_quant.analytics", frozen)]
pub struct PyPeriodStats {
    pub(super) inner: PeriodStats,
}

py_getters!(PyPeriodStats("PeriodStats", module = "finstack_quant.analytics._types") |s| {
    n_obs -> usize = s.inner.n_obs;
    wins -> usize = s.inner.wins;
    losses -> usize = s.inner.losses;
    best -> f64 = s.inner.best;
    worst -> f64 = s.inner.worst;
    consecutive_wins -> usize = s.inner.consecutive_wins;
    consecutive_losses -> usize = s.inner.consecutive_losses;
    win_rate -> f64 = s.inner.win_rate;
    avg_return -> f64 = s.inner.avg_return;
    avg_win -> f64 = s.inner.avg_win;
    avg_loss -> f64 = s.inner.avg_loss;
    payoff_ratio -> f64 = s.inner.payoff_ratio;
    profit_factor -> f64 = s.inner.profit_factor;
    cpc_index -> f64 = s.inner.cpc_index;
    kelly_risk_fraction -> f64 = s.inner.kelly_risk_fraction;
});

serde_repr!(PyPeriodStats, "PeriodStats");

#[pymethods]
impl PyPeriodStats {
    #[doc = pydoc!("finstack_quant.analytics._types", "PeriodStats.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let (labels, values): (Vec<String>, Vec<f64>) = self
            .fields()
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .unzip();
        Ok(PyLabeledSeries::from_f64("period_stats", labels, values)?.with_index_name("metric"))
    }
}

impl PyPeriodStats {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let s = &self.inner;
        TableBuilder::new()
            .i64("n_obs", vec![usize_to_i64(s.n_obs, "n_obs")?])?
            .i64("wins", vec![usize_to_i64(s.wins, "wins")?])?
            .i64("losses", vec![usize_to_i64(s.losses, "losses")?])?
            .f64("best", vec![s.best])?
            .f64("worst", vec![s.worst])?
            .i64(
                "consecutive_wins",
                vec![usize_to_i64(s.consecutive_wins, "consecutive_wins")?],
            )?
            .i64(
                "consecutive_losses",
                vec![usize_to_i64(s.consecutive_losses, "consecutive_losses")?],
            )?
            .f64("win_rate", vec![s.win_rate])?
            .f64("avg_return", vec![s.avg_return])?
            .f64("avg_win", vec![s.avg_win])?
            .f64("avg_loss", vec![s.avg_loss])?
            .f64("payoff_ratio", vec![s.payoff_ratio])?
            .f64("profit_factor", vec![s.profit_factor])?
            .f64("cpc_index", vec![s.cpc_index])?
            .f64("kelly_risk_fraction", vec![s.kelly_risk_fraction])?
            .build()
    }

    /// Statistic names and values in `PeriodStats` field order (streak
    /// counts as `f64`).
    fn fields(&self) -> [(&'static str, f64); 15] {
        let s = &self.inner;
        [
            ("n_obs", s.n_obs as f64),
            ("wins", s.wins as f64),
            ("losses", s.losses as f64),
            ("best", s.best),
            ("worst", s.worst),
            ("consecutive_wins", s.consecutive_wins as f64),
            ("consecutive_losses", s.consecutive_losses as f64),
            ("win_rate", s.win_rate),
            ("avg_return", s.avg_return),
            ("avg_win", s.avg_win),
            ("avg_loss", s.avg_loss),
            ("payoff_ratio", s.payoff_ratio),
            ("profit_factor", s.profit_factor),
            ("cpc_index", s.cpc_index),
            ("kelly_risk_fraction", s.kelly_risk_fraction),
        ]
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "BetaResult")]
#[pyclass(name = "BetaResult", module = "finstack_quant.analytics", frozen)]
pub struct PyBetaResult {
    pub(super) inner: BetaResult,
}

py_getters!(PyBetaResult("BetaResult", module = "finstack_quant.analytics._types") |s| {
    beta -> f64 = s.inner.beta;
    std_err -> f64 = s.inner.std_err;
    ci_lower -> f64 = s.inner.ci_lower;
    ci_upper -> f64 = s.inner.ci_upper;
    n_obs -> usize = s.inner.n_obs;
    confidence_level -> f64 = s.inner.confidence_level;
});

serde_repr!(PyBetaResult, "BetaResult");

impl PyBetaResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let r = &self.inner;
        TableBuilder::new()
            .f64("beta", vec![r.beta])?
            .f64("std_err", vec![r.std_err])?
            .f64("ci_lower", vec![r.ci_lower])?
            .f64("ci_upper", vec![r.ci_upper])?
            .i64("n_obs", vec![usize_to_i64(r.n_obs, "n_obs")?])?
            .f64("confidence_level", vec![r.confidence_level])?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "GreeksResult")]
#[pyclass(name = "GreeksResult", module = "finstack_quant.analytics", frozen)]
pub struct PyGreeksResult {
    pub(super) inner: GreeksResult,
}

py_getters!(PyGreeksResult("GreeksResult", module = "finstack_quant.analytics._types") |s| {
    alpha -> f64 = s.inner.alpha;
    beta -> f64 = s.inner.beta;
    r_squared -> f64 = s.inner.r_squared;
    adjusted_r_squared -> f64 = s.inner.adjusted_r_squared;
    n_obs -> usize = s.inner.n_obs;
});

serde_repr!(PyGreeksResult, "GreeksResult");

impl PyGreeksResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let r = &self.inner;
        TableBuilder::new()
            .f64("alpha", vec![r.alpha])?
            .f64("beta", vec![r.beta])?
            .f64("r_squared", vec![r.r_squared])?
            .f64("adjusted_r_squared", vec![r.adjusted_r_squared])?
            .i64("n_obs", vec![usize_to_i64(r.n_obs, "n_obs")?])?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "RollingGreeks")]
#[pyclass(name = "RollingGreeks", module = "finstack_quant.analytics", frozen)]
pub struct PyRollingGreeks {
    pub(super) inner: RollingGreeks,
}

py_py_getters!(PyRollingGreeks("RollingGreeks", module = "finstack_quant.analytics._types") |s, py, 'py| {
    dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.dates);
    alphas -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.alphas);
    betas -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.betas);
});

serde_repr!(PyRollingGreeks, "RollingGreeks");

impl PyRollingGreeks {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .date("date", &self.inner.dates)?
            .f64("alpha", self.inner.alphas.clone())?
            .f64("beta", self.inner.betas.clone())?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "MultiFactorResult")]
#[pyclass(
    name = "MultiFactorResult",
    module = "finstack_quant.analytics",
    frozen
)]
pub struct PyMultiFactorResult {
    pub(super) inner: MultiFactorResult,
}

py_getters!(PyMultiFactorResult("MultiFactorResult", module = "finstack_quant.analytics._types") |s| {
    alpha -> f64 = s.inner.alpha;
    r_squared -> f64 = s.inner.r_squared;
    adjusted_r_squared -> f64 = s.inner.adjusted_r_squared;
    residual_vol -> f64 = s.inner.residual_vol;
    n_obs -> usize = s.inner.n_obs;
});

py_py_getters!(PyMultiFactorResult("MultiFactorResult", module = "finstack_quant.analytics._types") |s, py, 'py| {
    betas -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.betas);
});

serde_repr!(PyMultiFactorResult, "MultiFactorResult");

tabular_methods!(
    PyMultiFactorResult,
    "MultiFactorResult",
    module = "finstack_quant.analytics._types",
    builder = build_arrow_table,
    arg = (factor_names: Option<Vec<String>> = None)
);

impl PyMultiFactorResult {
    fn build_arrow_table(&self, factor_names: Option<Vec<String>>) -> PyResult<PyArrowTable> {
        let betas = &self.inner.betas;
        let names = match factor_names {
            Some(names) if names.len() != betas.len() => {
                return Err(crate::errors::value_error(format!(
                    "factor_names has {} entries but the regression fitted {} betas",
                    names.len(),
                    betas.len()
                )));
            }
            Some(names) => names,
            None => (0..betas.len()).map(|i| format!("factor_{i}")).collect(),
        };
        let n = betas.len();
        TableBuilder::new()
            .utf8("factor", names)?
            .f64("beta", betas.clone())?
            .f64("alpha", vec![self.inner.alpha; n])?
            .f64("r_squared", vec![self.inner.r_squared; n])?
            .f64("adjusted_r_squared", vec![self.inner.adjusted_r_squared; n])?
            .f64("residual_vol", vec![self.inner.residual_vol; n])?
            .i64("n_obs", vec![usize_to_i64(self.inner.n_obs, "n_obs")?; n])?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "DrawdownEpisode")]
#[pyclass(name = "DrawdownEpisode", module = "finstack_quant.analytics", frozen)]
pub struct PyDrawdownEpisode {
    pub(super) inner: DrawdownEpisode,
}

py_getters!(PyDrawdownEpisode("DrawdownEpisode", module = "finstack_quant.analytics._types") |s| {
    duration_days -> i64 = s.inner.duration_days;
    max_drawdown -> f64 = s.inner.max_drawdown;
});

py_py_getters!(PyDrawdownEpisode("DrawdownEpisode", module = "finstack_quant.analytics._types") |s, py, 'py| {
    start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start);
    valley -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.valley);
    end -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.end);
});

serde_repr!(PyDrawdownEpisode, "DrawdownEpisode");

impl PyDrawdownEpisode {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let e = &self.inner;
        TableBuilder::new()
            .date("start", &[e.start])?
            .date("valley", &[e.valley])?
            .nullable_date("end", &[e.end])?
            .i64("duration_days", vec![e.duration_days])?
            .f64("max_drawdown", vec![e.max_drawdown])?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "LookbackReturns")]
#[pyclass(name = "LookbackReturns", module = "finstack_quant.analytics", frozen)]
pub struct PyLookbackReturns {
    pub(super) inner: LookbackReturns,
}

py_getters!(PyLookbackReturns("LookbackReturns", module = "finstack_quant.analytics._types") |s| {
    ticker_names -> Vec<String> = s.inner.ticker_names.clone();
    fiscal_config -> PyFiscalConfig = PyFiscalConfig { inner: s.inner.fiscal_config };
    mtd_samples -> Vec<PyLookbackSample> = wrap_samples(&s.inner.mtd_samples);
    qtd_samples -> Vec<PyLookbackSample> = wrap_samples(&s.inner.qtd_samples);
    ytd_samples -> Vec<PyLookbackSample> = wrap_samples(&s.inner.ytd_samples);
    fytd_samples -> Vec<PyLookbackSample> = wrap_samples(&s.inner.fytd_samples);
});

py_py_getters!(PyLookbackReturns("LookbackReturns", module = "finstack_quant.analytics._types") |s, py, 'py| {
    ref_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.ref_date);
    mtd -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.mtd);
    qtd -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.qtd);
    ytd -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.ytd);
    fytd -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.fytd);
});

#[pymethods]
impl PyLookbackReturns {
    fn __repr__(&self) -> String {
        format!(
            "LookbackReturns(mtd_len={}, fytd_len={})",
            self.inner.mtd.len(),
            self.inner.fytd.len()
        )
    }
}

impl PyLookbackReturns {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .utf8("ticker", self.inner.ticker_names.clone())?
            .f64("mtd", self.inner.mtd.clone())?
            .f64("qtd", self.inner.qtd.clone())?
            .f64("ytd", self.inner.ytd.clone())?
            .f64("fytd", self.inner.fytd.clone())?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "DatedSeries")]
#[pyclass(name = "DatedSeries", module = "finstack_quant.analytics", frozen)]
pub struct PyDatedSeries {
    pub(super) inner: DatedSeries,
}

py_getters!(PyDatedSeries("DatedSeries", module = "finstack_quant.analytics._types") |s| {
    value_column -> &'static str = s.inner.value_column.as_str();
});

py_py_getters!(PyDatedSeries("DatedSeries", module = "finstack_quant.analytics._types") |s, py, 'py| {
    values -> Bound<'py, PyArray1<f64>> = PyArray1::from_slice(py, &s.inner.values);
    dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.dates);
});

serde_repr!(PyDatedSeries, "DatedSeries");

impl PyDatedSeries {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .date("date", &self.inner.dates)?
            .f64(self.inner.value_column.as_str(), self.inner.values.clone())?
            .build()
    }
}

#[doc = pydoc!("finstack_quant.analytics._types", "LookbackSample")]
#[pyclass(name = "LookbackSample", module = "finstack_quant.analytics", frozen)]
pub struct PyLookbackSample {
    pub(super) inner: LookbackSample,
}

serde_repr!(PyLookbackSample, "LookbackSample");

py_getters!(PyLookbackSample("LookbackSample", module = "finstack_quant.analytics._types") |s| {
    n_obs -> usize = s.inner.n_obs;
});

py_py_getters!(PyLookbackSample("LookbackSample", module = "finstack_quant.analytics._types") |s, py, 'py| {
    holding_start -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.holding_start);
    holding_end -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.holding_end);
});

#[doc = pydoc!("finstack_quant.analytics._types", "CorrelationResult")]
#[pyclass(
    name = "CorrelationResult",
    module = "finstack_quant.analytics",
    frozen
)]
pub struct PyCorrelationResult {
    pub(super) inner: CorrelationResult,
}

py_getters!(PyCorrelationResult("CorrelationResult", module = "finstack_quant.analytics._types") |s| {
    tickers -> Vec<String> = s.inner.tickers.clone();
    matrix -> Vec<Vec<f64>> = s.inner.matrix.clone();
    n_obs -> usize = s.inner.n_obs;
});

py_py_getters!(PyCorrelationResult("CorrelationResult", module = "finstack_quant.analytics._types") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    end_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end_date);
});

serde_repr!(PyCorrelationResult, "CorrelationResult");

impl PyCorrelationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let tickers = &self.inner.tickers;
        if self.inner.matrix.len() != tickers.len() {
            return Err(crate::errors::value_error(format!(
                "correlation matrix has {} rows for {} tickers",
                self.inner.matrix.len(),
                tickers.len()
            )));
        }
        let mut builder = TableBuilder::new().utf8("ticker", tickers.clone())?;
        for (j, ticker) in tickers.iter().enumerate() {
            let column: Vec<f64> = self
                .inner
                .matrix
                .iter()
                .map(|row| {
                    row.get(j).copied().ok_or_else(|| {
                        crate::errors::value_error("correlation matrix row shorter than tickers")
                    })
                })
                .collect::<PyResult<_>>()?;
            builder = builder.f64(ticker, column)?;
        }
        builder.build()
    }
}

wire_methods!(
    PyPeriodStats,
    PeriodStats,
    "PeriodStats",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyPeriodStats,
    "PeriodStats",
    module = "finstack_quant.analytics._types"
);
wire_methods!(
    PyBetaResult,
    BetaResult,
    "BetaResult",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyBetaResult,
    "BetaResult",
    module = "finstack_quant.analytics._types"
);
wire_methods!(
    PyGreeksResult,
    GreeksResult,
    "GreeksResult",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyGreeksResult,
    "GreeksResult",
    module = "finstack_quant.analytics._types"
);
wire_methods!(
    PyRollingGreeks,
    RollingGreeks,
    "RollingGreeks",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyRollingGreeks,
    "RollingGreeks",
    module = "finstack_quant.analytics._types",
    index = "date"
);
wire_methods!(
    PyMultiFactorResult,
    MultiFactorResult,
    "MultiFactorResult",
    module = "finstack_quant.analytics._types"
);
wire_methods!(
    PyDrawdownEpisode,
    DrawdownEpisode,
    "DrawdownEpisode",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyDrawdownEpisode,
    "DrawdownEpisode",
    module = "finstack_quant.analytics._types"
);
wire_methods!(
    PyLookbackReturns,
    LookbackReturns,
    "LookbackReturns",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyLookbackReturns,
    "LookbackReturns",
    module = "finstack_quant.analytics._types",
    index = "ticker"
);
wire_methods!(
    PyDatedSeries,
    DatedSeries,
    "DatedSeries",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyDatedSeries,
    "DatedSeries",
    module = "finstack_quant.analytics._types",
    index = "date"
);

pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCorrelationResult>()?;
    m.add_class::<PyLookbackSample>()?;
    m.add_class::<PyPeriodStats>()?;
    m.add_class::<PyBetaResult>()?;
    m.add_class::<PyGreeksResult>()?;
    m.add_class::<PyRollingGreeks>()?;
    m.add_class::<PyMultiFactorResult>()?;
    m.add_class::<PyDrawdownEpisode>()?;
    m.add_class::<PyLookbackReturns>()?;
    m.add_class::<PyDatedSeries>()?;
    Ok(())
}

wire_methods!(
    PyLookbackSample,
    LookbackSample,
    "LookbackSample",
    module = "finstack_quant.analytics._types"
);

wire_methods!(
    PyCorrelationResult,
    CorrelationResult,
    "CorrelationResult",
    module = "finstack_quant.analytics._types"
);
tabular_methods!(
    PyCorrelationResult,
    "CorrelationResult",
    module = "finstack_quant.analytics._types",
    index = "ticker"
);
