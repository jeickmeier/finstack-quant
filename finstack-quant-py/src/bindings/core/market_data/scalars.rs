//! Python bindings for scalar market time series.

use std::str::FromStr;
use std::sync::Arc;

use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationObservation, MarketScalar, MarketScalarKind,
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyModule};

use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::core::money::{PyMoney, is_python_decimal, money_from_amount};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{extract_real_f64, is_bool_scalar};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;

fn to_datetime_indexed_pandas<'py>(
    py: Python<'py>,
    table: PyArrowTable,
    date_cols: &[&str],
    index_col: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let pd = py.import("pandas")?;
    let table_py = Bound::new(py, table)?;
    let frame = PyArrowTable::to_pandas(&table_py, py)?;
    let updates = PyDict::new(py);
    for &col in date_cols {
        let dt_col = pd.call_method1("to_datetime", (frame.get_item(col)?,))?;
        updates.set_item(col, dt_col)?;
    }
    let frame = frame.call_method("assign", (), Some(&updates))?;
    frame.call_method1("set_index", (index_col,))
}

/// Extract an `f64` observation from a `float`, `int` or `decimal.Decimal`
/// (rejecting `bool`).
///
/// A `Decimal` converts to `f64` with ``Decimal.__float__`` and is rejected
/// when non-finite.
pub(crate) fn extract_f64(value: &Bound<'_, PyAny>, field: &str) -> PyResult<f64> {
    if is_bool_scalar(value) {
        return Err(crate::errors::type_error(format!(
            "{field} must be float, int, or decimal.Decimal, not bool"
        )));
    }
    if is_python_decimal(value)? {
        let parsed: f64 = value.call_method0("__float__")?.extract()?;
        if !parsed.is_finite() {
            return Err(core_to_py(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NonFiniteValue {
                    kind: finstack_quant_core::NonFiniteKind::classify(parsed),
                },
            )));
        }
        return Ok(parsed);
    }
    extract_real_f64(value, field).map_err(|_| {
        crate::errors::type_error(format!("{field} must be float, int, or decimal.Decimal"))
    })
}

pub(crate) fn extract_market_scalar(
    value: &Bound<'_, PyAny>,
    currency: Option<&Bound<'_, PyAny>>,
) -> PyResult<MarketScalar> {
    let currency = currency.map(extract_currency).transpose()?;
    if let Ok(money) = value.extract::<PyRef<'_, PyMoney>>() {
        if let Some(currency) = currency
            && currency != money.inner.currency()
        {
            return Err(crate::errors::value_error(format!(
                "currency argument ({currency}) does not match Money currency ({})",
                money.inner.currency()
            )));
        }
        return Ok(MarketScalar::price(money.inner));
    }
    match currency {
        Some(_) if is_bool_scalar(value) => Err(crate::errors::type_error(
            "price value must be numeric, not bool",
        )),
        Some(currency) => money_from_amount(value, currency).map(MarketScalar::price),
        None => MarketScalar::unitless(extract_f64(value, "price value")?).map_err(core_to_py),
    }
}

/// Convert a market scalar to the native Python value representing it.
pub(super) fn market_scalar_to_py(py: Python<'_>, scalar: &MarketScalar) -> PyResult<Py<PyAny>> {
    match scalar.get_kind() {
        MarketScalarKind::Unitless(value) => value.into_py_any(py),
        MarketScalarKind::Price(money) => PyMoney::from_inner(money).into_py_any(py),
    }
}

/// Parse `(date, value)` observation pairs into chronologically ascending Rust values.
fn parse_observations(
    observations: &[(Bound<'_, PyAny>, Bound<'_, PyAny>)],
) -> PyResult<Vec<(finstack_quant_core::dates::Date, f64)>> {
    observations
        .iter()
        .enumerate()
        .map(|(index, (date, value))| {
            Ok((
                py_to_date(date)?,
                extract_f64(value, &format!("observations[{index}] value"))?,
            ))
        })
        .collect()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries")]
#[pyclass(
    name = "ScalarTimeSeries",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyScalarTimeSeries {
    /// Underlying Rust series.
    pub(crate) inner: ScalarTimeSeries,
}

impl PyScalarTimeSeries {
    /// Build from an existing Rust series.
    pub(crate) fn from_inner(inner: ScalarTimeSeries) -> Self {
        Self { inner }
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let observations = self.inner.observations();
        let dates: Vec<finstack_quant_core::dates::Date> =
            observations.iter().map(|(date, _)| *date).collect();
        let values: Vec<f64> = observations.iter().map(|(_, value)| *value).collect();
        TableBuilder::new()
            .date("date", &dates)?
            .f64("value", values)?
            .build()
    }
}

#[pymethods]
impl PyScalarTimeSeries {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.__init__")]
    #[new]
    #[pyo3(signature = (id, observations, interpolation, extrapolation, currency=None))]
    fn new(
        id: &str,
        observations: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        interpolation: &str,
        extrapolation: &str,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let observations = parse_observations(&observations)?;
        let interpolation = SeriesInterpolation::from_str(interpolation).map_err(core_to_py)?;
        let extrapolation = SeriesExtrapolation::from_str(extrapolation).map_err(core_to_py)?;
        let currency = currency.map(extract_currency).transpose()?;
        let inner = ScalarTimeSeries::new(id, observations, currency, interpolation, extrapolation)
            .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.observations")]
    #[getter]
    fn observations<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> {
        self.inner
            .observations()
            .into_iter()
            .map(|(date, value)| Ok((date_to_py(py, date)?, value)))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.get_value")]
    #[pyo3(text_signature = "($self, date)")]
    fn get_value(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner.get_value(py_to_date(date)?).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.get_value_exact")]
    #[pyo3(text_signature = "($self, date)")]
    fn get_value_exact(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner
            .get_value_exact(py_to_date(date)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.first_date")]
    #[getter]
    fn first_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .first_date()
            .map(|d| date_to_py(py, d))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.last_date")]
    #[getter]
    fn last_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .last_date()
            .map(|d| date_to_py(py, d))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        to_datetime_indexed_pandas(py, self.to_arrow_table()?, &["date"], "date")
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "ScalarTimeSeries(id={:?}, observations={})",
            self.inner.id().as_str(),
            self.inner.len()
        )
    }
}

crate::bindings::macros::py_getters!(PyScalarTimeSeries |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.currency")]
    currency -> Option<PyCurrency> = s.inner.currency().map(PyCurrency::from_inner);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.interpolation")]
    interpolation -> String = s.inner.interpolation().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.extrapolation")]
    extrapolation -> String = s.inner.extrapolation().to_string();
});

tabular_methods!(
    PyScalarTimeSeries,
    "ScalarTimeSeries",
    module = "finstack_quant.core.market_data._scalars",
    custom_pandas
);
wire_methods!(
    PyScalarTimeSeries,
    ScalarTimeSeries,
    "ScalarTimeSeries",
    module = "finstack_quant.core.market_data._scalars"
);

#[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationObservation")]
#[pyclass(
    name = "InflationObservation",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyInflationObservation {
    inner: InflationObservation,
}

crate::bindings::macros::serde_repr!(PyInflationObservation, "InflationObservation");
crate::bindings::macros::wire_methods!(
    PyInflationObservation,
    InflationObservation,
    "InflationObservation",
    module = "finstack_quant.core.market_data._scalars"
);

#[pymethods]
impl PyInflationObservation {
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationObservation.__init__")]
    #[new]
    fn new(
        reference_month: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
        available_on: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: InflationObservation {
                reference_month: py_to_date(reference_month)?,
                value: extract_f64(value, "value")?,
                available_on: py_to_date(available_on)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationObservation.reference_month")]
    #[getter]
    fn reference_month<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.reference_month)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationObservation.available_on")]
    #[getter]
    fn available_on<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.available_on)
    }
}

crate::bindings::macros::py_getters!(PyInflationObservation |s| {
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationObservation.value")]
    value -> f64 = s.inner.value;
});

#[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationExpectedRelease")]
#[pyclass(
    name = "InflationExpectedRelease",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyInflationExpectedRelease {
    inner: InflationExpectedRelease,
}

crate::bindings::macros::serde_repr!(PyInflationExpectedRelease, "InflationExpectedRelease");
crate::bindings::macros::wire_methods!(
    PyInflationExpectedRelease,
    InflationExpectedRelease,
    "InflationExpectedRelease",
    module = "finstack_quant.core.market_data._scalars"
);

#[pymethods]
impl PyInflationExpectedRelease {
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationExpectedRelease.__init__")]
    #[new]
    fn new(
        reference_month: &Bound<'_, PyAny>,
        expected_release: &Bound<'_, PyAny>,
        known_on: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: InflationExpectedRelease {
                reference_month: py_to_date(reference_month)?,
                expected_release: py_to_date(expected_release)?,
                known_on: py_to_date(known_on)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationExpectedRelease.reference_month")]
    #[getter]
    fn reference_month<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.reference_month)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationExpectedRelease.expected_release")]
    #[getter]
    fn expected_release<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.expected_release)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationExpectedRelease.known_on")]
    #[getter]
    fn known_on<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.known_on)
    }
}

#[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex")]
#[pyclass(
    name = "InflationIndex",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyInflationIndex {
    /// Underlying Rust inflation index (shared, so `MarketContext` getters
    /// hand out `Arc` clones instead of deep copies).
    pub(crate) inner: Arc<InflationIndex>,
}

impl PyInflationIndex {
    /// Build from an existing Rust inflation index.
    pub(crate) fn from_inner(inner: Arc<InflationIndex>) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyInflationIndex {
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.__init__")]
    #[new]
    fn new(
        id: &str,
        observations: Vec<PyRef<'_, PyInflationObservation>>,
        currency: &Bound<'_, PyAny>,
        knowledge_date: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        InflationIndex::new(
            id,
            observations.into_iter().map(|obs| obs.inner).collect(),
            extract_currency(currency)?,
            py_to_date(knowledge_date)?,
        )
        .map(|inner| Self::from_inner(Arc::new(inner)))
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.with_expected_releases")]
    fn with_expected_releases(
        &self,
        expected_releases: Vec<PyRef<'_, PyInflationExpectedRelease>>,
    ) -> PyResult<Self> {
        let inner = self
            .inner
            .as_ref()
            .clone()
            .with_expected_releases(expected_releases.into_iter().map(|rel| rel.inner).collect())
            .map_err(core_to_py)?;
        Ok(Self::from_inner(Arc::new(inner)))
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.get_expected_release")]
    fn get_expected_release(
        &self,
        reference_month: &Bound<'_, PyAny>,
    ) -> PyResult<Option<PyInflationExpectedRelease>> {
        self.inner
            .get_expected_release(py_to_date(reference_month)?)
            .map(|rel| rel.map(|inner| PyInflationExpectedRelease { inner }))
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.get_expected_releases")]
    fn get_expected_releases(&self) -> Vec<PyInflationExpectedRelease> {
        self.inner
            .get_expected_releases()
            .iter()
            .map(|&inner| PyInflationExpectedRelease { inner })
            .collect()
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.get_observation")]
    fn get_observation(
        &self,
        reference_month: &Bound<'_, PyAny>,
    ) -> PyResult<PyInflationObservation> {
        self.inner
            .get_observation(py_to_date(reference_month)?)
            .map(|inner| PyInflationObservation { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.qualified_monthly_observation")]
    fn qualified_monthly_observation(
        &self,
        year: i32,
        month: u8,
        knowledge_date: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let month = time::Month::try_from(month)
            .map_err(|err| crate::errors::value_error(err.to_string()))?;
        self.inner
            .qualified_monthly_observation(year, month, py_to_date(knowledge_date)?)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.date_range")]
    fn date_range<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
        self.inner
            .date_range()
            .map(|(first, last)| Ok((date_to_py(py, first)?, date_to_py(py, last)?)))
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.knowledge_date")]
    #[getter]
    fn knowledge_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.knowledge_date())
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.observations")]
    #[getter]
    fn observations(&self) -> Vec<PyInflationObservation> {
        self.inner
            .observations()
            .iter()
            .map(|&inner| PyInflationObservation { inner })
            .collect()
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        to_datetime_indexed_pandas(
            py,
            self.to_arrow_table()?,
            &["reference_month", "available_on"],
            "reference_month",
        )
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "InflationIndex(id={:?}, observations={})",
            self.inner.id(),
            self.inner.len()
        )
    }
}

crate::bindings::macros::py_getters!(PyInflationIndex |s| {
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.id")]
    id -> &str = s.inner.id();
    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.currency")]
    currency -> PyCurrency = PyCurrency::from_inner(s.inner.currency());
});

impl PyInflationIndex {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let observations = self.inner.observations();
        let months: Vec<_> = observations.iter().map(|obs| obs.reference_month).collect();
        let values: Vec<_> = observations.iter().map(|obs| obs.value).collect();
        let available: Vec<_> = observations.iter().map(|obs| obs.available_on).collect();
        TableBuilder::new()
            .date("reference_month", &months)?
            .f64("value", values)?
            .date("available_on", &available)?
            .build()
    }
}

tabular_methods!(
    PyInflationIndex,
    "InflationIndex",
    module = "finstack_quant.core.market_data._scalars",
    custom_pandas
);

wire_methods!(
    PyInflationIndex,
    InflationIndex,
    "InflationIndex",
    module = "finstack_quant.core.market_data._scalars",
    arc
);

pub(super) const EXPORTS: &[&str] = &[
    "InflationIndex",
    "InflationObservation",
    "InflationExpectedRelease",
    "ScalarTimeSeries",
];

/// Register scalar time-series classes on `finstack_quant.core.market_data`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyScalarTimeSeries>()?;
    m.add_class::<PyInflationIndex>()?;
    m.add_class::<PyInflationObservation>()?;
    m.add_class::<PyInflationExpectedRelease>()?;
    Ok(())
}
