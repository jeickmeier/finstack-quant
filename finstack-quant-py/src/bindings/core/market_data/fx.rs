//! Python bindings for `finstack_quant_core::money::fx` FX matrix and conversion policy.

use std::sync::Arc;

use finstack_quant_core::money::fx::{
    CurrencyPair, FxConversionPolicy, FxMatrix, FxPairConvention, FxQuery, FxRateResult,
    invert_fx_rate as rust_invert_fx_rate,
};
use pyo3::prelude::*;
use pyo3::types::{PyModule, PyType};
use pyo3::wrap_pyfunction;

use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{label_enum, tabular_methods, typed_or_label, wire_methods};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;

typed_or_label!(
    pub(super) fn extract_fx_policy -> FxConversionPolicy,
    PyFxConversionPolicy,
    "FxConversionPolicy or str",
    |label| label.parse().map_err(core_to_py)
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxConversionPolicy")]
#[pyclass(
    name = "FxConversionPolicy",
    module = "finstack_quant.core.market_data",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyFxConversionPolicy {
    /// Inner Rust policy.
    pub(crate) inner: FxConversionPolicy,
}

label_enum!(PyFxConversionPolicy, FxConversionPolicy, "FxConversionPolicy", module = "finstack_quant.core.market_data._fx", from_name, {
    CASHFLOW_DATE => CashflowDate,
    PERIOD_END => PeriodEnd,
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxRateResult")]
#[pyclass(
    name = "FxRateResult",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyFxRateResult {
    /// Inner Rust result.
    pub(crate) inner: FxRateResult,
}

#[pymethods]
impl PyFxRateResult {
    fn __float__(&self) -> f64 {
        self.inner.rate
    }

    fn __repr__(&self) -> String {
        format!(
            "FxRateResult(rate={}, triangulated={})",
            self.inner.rate,
            if self.inner.triangulated {
                "True"
            } else {
                "False"
            },
        )
    }
}

crate::bindings::macros::py_getters!(PyFxRateResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxRateResult.rate")]
    rate -> f64 = s.inner.rate;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxRateResult.triangulated")]
    triangulated -> bool = s.inner.triangulated;
});

impl PyFxRateResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .f64("rate", vec![self.inner.rate])?
            .bool("triangulated", vec![self.inner.triangulated])?
            .build()
    }
}

tabular_methods!(
    PyFxRateResult,
    "FxRateResult",
    module = "finstack_quant.core.market_data._fx"
);
wire_methods!(
    PyFxRateResult,
    FxRateResult,
    "FxRateResult",
    module = "finstack_quant.core.market_data._fx"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix")]
#[pyclass(
    name = "FxMatrix",
    module = "finstack_quant.core.market_data",
    skip_from_py_object
)]
pub struct PyFxMatrix {
    /// The matrix used for rate lookups (includes triangulation / caching).
    pub(crate) inner: Arc<FxMatrix>,
}

/// The explicit routing pivot: ``None`` disables routing, otherwise a
/// ``Currency`` or ISO code.
fn optional_pivot(
    value: &Bound<'_, PyAny>,
) -> PyResult<Option<finstack_quant_core::currency::Currency>> {
    if value.is_none() {
        Ok(None)
    } else {
        extract_currency(value).map(Some)
    }
}

/// Build an Arrow table from pair-global or cached `(base, quote, rate)` FX quotes.
fn pair_quotes_table(
    rows: &[(
        finstack_quant_core::currency::Currency,
        finstack_quant_core::currency::Currency,
        f64,
    )],
) -> PyResult<PyArrowTable> {
    TableBuilder::new()
        .utf8("base", rows.iter().map(|q| q.0.to_string()).collect())?
        .utf8("quote", rows.iter().map(|q| q.1.to_string()).collect())?
        .f64("rate", rows.iter().map(|q| q.2).collect())?
        .build()
}

/// Build an Arrow table from date-and-policy pinned `(base, quote, date, policy, rate)` quotes.
fn pinned_quotes_table(
    rows: &[(
        finstack_quant_core::currency::Currency,
        finstack_quant_core::currency::Currency,
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::fx::FxConversionPolicy,
        f64,
    )],
) -> PyResult<PyArrowTable> {
    let dates: Vec<_> = rows.iter().map(|q| q.2).collect();
    TableBuilder::new()
        .utf8("base", rows.iter().map(|q| q.0.to_string()).collect())?
        .utf8("quote", rows.iter().map(|q| q.1.to_string()).collect())?
        .date("date", &dates)?
        .utf8("policy", rows.iter().map(|q| q.3.to_string()).collect())?
        .f64("rate", rows.iter().map(|q| q.4).collect())?
        .build()
}

/// Extract a numeric FX value as `f64`, rejecting Python `bool`.
fn extract_fx_float(value: &Bound<'_, PyAny>, field: &str) -> PyResult<f64> {
    if crate::bindings::dataframe_utils::is_bool_scalar(value) {
        return Err(crate::errors::type_error(format!(
            "{field} must be a number, not bool"
        )));
    }
    value.extract::<f64>()
}

#[pymethods]
impl PyFxMatrix {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.__init__")]
    #[new]
    #[pyo3(text_signature = "(pivot_currency)")]
    fn new(pivot_currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: Arc::new(FxMatrix::new(
                Arc::new(finstack_quant_core::money::fx::SimpleFxProvider::new()),
                optional_pivot(pivot_currency)?,
            )),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.set_quote_on")]
    #[pyo3(text_signature = "($self, base, quote, date, policy, rate)")]
    fn set_quote_on(
        &self,
        base: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
        date: &Bound<'_, PyAny>,
        policy: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let base_currency = extract_currency(base)?;
        let quote_currency = extract_currency(quote)?;
        let date = py_to_date(date)?;
        let policy = extract_fx_policy(policy)?;
        let rate = extract_fx_float(rate, "rate")?;
        self.inner
            .set_quote_on(base_currency, quote_currency, date, policy, rate)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.rate")]
    #[pyo3(text_signature = "($self, base, quote, date, policy)")]
    fn rate(
        &self,
        base: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
        date: &Bound<'_, PyAny>,
        policy: &Bound<'_, PyAny>,
    ) -> PyResult<PyFxRateResult> {
        let base_currency = extract_currency(base)?;
        let quote_currency = extract_currency(quote)?;
        let d = py_to_date(date)?;
        let query = FxQuery::new(base_currency, quote_currency, d, extract_fx_policy(policy)?);

        let result = self.inner.rate(query).map_err(core_to_py)?;
        Ok(PyFxRateResult { inner: result })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.set_quotes")]
    #[pyo3(text_signature = "($self, quotes)")]
    fn set_quotes(
        &self,
        quotes: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>, Bound<'_, PyAny>)>,
    ) -> PyResult<()> {
        let quotes = quotes
            .iter()
            .map(|(base, quote, rate)| {
                Ok((
                    extract_currency(base)?,
                    extract_currency(quote)?,
                    extract_fx_float(rate, "rate")?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
        self.inner.set_quotes(&quotes).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.from_dict")]
    #[staticmethod]
    #[pyo3(text_signature = "(quotes, pivot_currency)")]
    fn from_dict(
        quotes: &Bound<'_, pyo3::types::PyDict>,
        pivot_currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let mut parsed = Vec::with_capacity(quotes.len());
        for (key, value) in quotes.iter() {
            let pair: String = key.extract()?;
            let pair: CurrencyPair = pair.parse().map_err(core_to_py)?;
            parsed.push((pair.base, pair.quote, extract_fx_float(&value, "rate")?));
        }
        FxMatrix::from_quotes(&parsed, optional_pivot(pivot_currency)?)
            .map(|matrix| Self {
                inner: Arc::new(matrix),
            })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.quotes")]
    fn quotes(&self) -> PyResult<PyArrowTable> {
        let state = self.inner.get_serializable_state().map_err(core_to_py)?;
        pair_quotes_table(&state.quotes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.provider_quotes")]
    fn provider_quotes(&self) -> PyResult<PyArrowTable> {
        let state = self.inner.get_serializable_state().map_err(core_to_py)?;
        pair_quotes_table(&state.provider_quotes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.pinned_quotes")]
    fn pinned_quotes(&self) -> PyResult<PyArrowTable> {
        let state = self.inner.get_serializable_state().map_err(core_to_py)?;
        pinned_quotes_table(&state.pinned_quotes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxMatrix.provider_pinned_quotes")]
    fn provider_pinned_quotes(&self) -> PyResult<PyArrowTable> {
        let state = self.inner.get_serializable_state().map_err(core_to_py)?;
        pinned_quotes_table(&state.provider_pinned_quotes)
    }

    fn __repr__(&self) -> PyResult<String> {
        let state = self.inner.get_serializable_state().map_err(core_to_py)?;
        if state.provider_quotes.is_empty() && state.provider_pinned_quotes.is_empty() {
            Ok(format!(
                "FxMatrix(quotes={}, pinned_quotes={})",
                state.quotes.len(),
                state.pinned_quotes.len()
            ))
        } else {
            Ok(format!(
                "FxMatrix(quotes={}, pinned_quotes={}, provider_quotes={}, provider_pinned_quotes={})",
                state.quotes.len(),
                state.pinned_quotes.len(),
                state.provider_quotes.len(),
                state.provider_pinned_quotes.len()
            ))
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention")]
#[pyclass(
    name = "FxPairConvention",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug)]
pub struct PyFxPairConvention {
    /// Inner Rust convention.
    pub(crate) inner: FxPairConvention,
}

#[pymethods]
impl PyFxPairConvention {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.__init__")]
    #[new]
    #[pyo3(text_signature = "(base, quote, pip_size)")]
    fn new(
        base: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
        pip_size: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let pip_size = extract_fx_float(pip_size, "pip_size")?;
        FxPairConvention::new(extract_currency(base)?, extract_currency(quote)?, pip_size)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.__reduce__")]
    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> (Bound<'py, PyType>, (&'static str, &'static str, f64)) {
        (
            py.get_type::<Self>(),
            (
                self.inner.get_base().code(),
                self.inner.get_quote().code(),
                self.inner.get_pip_size(),
            ),
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.rate_points")]
    #[pyo3(text_signature = "($self, pips)")]
    fn rate_points(&self, pips: &Bound<'_, PyAny>) -> PyResult<f64> {
        let pips = extract_fx_float(pips, "pips")?;
        self.inner.rate_points(pips).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "FxPairConvention(base={}, quote={}, pip_size={})",
            self.inner.get_base(),
            self.inner.get_quote(),
            self.inner.get_pip_size(),
        )
    }
}

crate::bindings::macros::py_getters!(PyFxPairConvention |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.base")]
    base -> PyCurrency = PyCurrency::from_inner(s.inner.get_base());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.quote")]
    quote -> PyCurrency = PyCurrency::from_inner(s.inner.get_quote());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "FxPairConvention.pip_size")]
    pip_size -> f64 = s.inner.get_pip_size();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._fx", "invert_fx_rate")]
#[pyfunction]
#[pyo3(text_signature = "(rate)")]
fn invert_fx_rate(rate: &Bound<'_, PyAny>) -> PyResult<f64> {
    let rate = extract_fx_float(rate, "rate")?;
    rust_invert_fx_rate(rate).map_err(core_to_py)
}

pub(super) const EXPORTS: &[&str] = &[
    "FxConversionPolicy",
    "FxMatrix",
    "FxPairConvention",
    "FxRateResult",
    "invert_fx_rate",
];

/// Register FX classes and convention helpers on `finstack_quant.core.market_data`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFxConversionPolicy>()?;
    m.add_class::<PyFxRateResult>()?;
    m.add_class::<PyFxMatrix>()?;
    m.add_class::<PyFxPairConvention>()?;
    m.add_function(wrap_pyfunction!(invert_fx_rate, m)?)?;
    Ok(())
}
