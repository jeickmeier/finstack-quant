//! Python bindings for scalar market time series.

use std::str::FromStr;
use std::sync::Arc;

use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationObservation, MarketScalar, MarketScalarKind,
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::core::money::{PyMoney, is_python_decimal, money_from_amount};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{extract_real_f64, is_bool_scalar};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;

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

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.get_value")]
    #[pyo3(text_signature = "($self, date)")]
    fn get_value(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner.get_value(py_to_date(date)?).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.get_value_exact")]
    #[pyo3(text_signature = "($self, date)")]
    fn get_value_exact(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner
            .get_value_exact(py_to_date(date)?)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "ScalarTimeSeries.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.to_arrow_table()?
            .to_pandas_with_datetime_dates(py)?
            .call_method1("set_index", ("date",))
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }
}

serde_repr!(PyScalarTimeSeries, "ScalarTimeSeries");

py_getters!(PyScalarTimeSeries("ScalarTimeSeries", module = "finstack_quant.core.market_data._scalars") |s| {
    id -> &str = s.inner.id().as_str();
    currency -> Option<PyCurrency> = s.inner.currency().map(PyCurrency::from_inner);
    interpolation -> String = s.inner.interpolation().to_string();
    extrapolation -> String = s.inner.extrapolation().to_string();
});

py_py_getters!(PyScalarTimeSeries("ScalarTimeSeries", module = "finstack_quant.core.market_data._scalars") |s, py, 'py| {
    observations -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = s
        .inner
        .observations()
        .into_iter()
        .map(|(date, value)| Ok((date_to_py(py, date)?, value)))
        .collect();
    first_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .first_date()
        .map(|d| date_to_py(py, d))
        .transpose();
    last_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .last_date()
        .map(|d| date_to_py(py, d))
        .transpose();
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
}

py_getters!(PyInflationObservation("InflationObservation", module = "finstack_quant.core.market_data._scalars") |s| {
    value -> f64 = s.inner.value;
});

py_py_getters!(PyInflationObservation("InflationObservation", module = "finstack_quant.core.market_data._scalars") |s, py, 'py| {
    reference_month -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.reference_month);
    available_on -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.available_on);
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
}

py_py_getters!(PyInflationExpectedRelease("InflationExpectedRelease", module = "finstack_quant.core.market_data._scalars") |s, py, 'py| {
    reference_month -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.reference_month);
    expected_release -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expected_release);
    known_on -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.known_on);
});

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

    #[doc = pydoc!("finstack_quant.core.market_data._scalars", "InflationIndex.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.to_arrow_table()?
            .to_pandas_with_datetime_dates(py)?
            .call_method1("set_index", ("reference_month",))
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }
}

serde_repr!(PyInflationIndex, "InflationIndex", arc);

py_getters!(PyInflationIndex("InflationIndex", module = "finstack_quant.core.market_data._scalars") |s| {
    id -> &str = s.inner.id();
    currency -> PyCurrency = PyCurrency::from_inner(s.inner.currency());
    observations -> Vec<PyInflationObservation> = s
        .inner
        .observations()
        .iter()
        .map(|&inner| PyInflationObservation { inner })
        .collect();
});

py_py_getters!(PyInflationIndex("InflationIndex", module = "finstack_quant.core.market_data._scalars") |s, py, 'py| {
    knowledge_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.knowledge_date());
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
