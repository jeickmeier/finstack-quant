//! Shared curve binding helpers.

use finstack_quant_core::dates::{DayCount, VolatilityClock};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

use crate::bindings::core::dates::daycount::{PyVolatilityClock, extract_day_count};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{extract_real_f64, is_bool_scalar};
use crate::bindings::date_utils::py_to_date;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::{core_to_py, type_error};

/// Consume recognized constructor keywords and reject any that remain.
pub(super) struct CurveOptions<'py> {
    name: &'static str,
    values: Option<Bound<'py, PyDict>>,
}

impl<'py> CurveOptions<'py> {
    pub(super) fn new(name: &'static str, values: Option<&Bound<'py, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            name,
            values: values.map(PyDictMethods::copy).transpose()?,
        })
    }

    fn take(&self, key: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
        let Some(values) = &self.values else {
            return Ok(None);
        };
        let value = values.get_item(key)?;
        if value.is_some() {
            values.del_item(key)?;
        }
        Ok(value)
    }

    pub(super) fn required<T>(
        &self,
        key: &str,
        extract: impl FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> PyResult<T> {
        let obj = self.take(key)?.ok_or_else(|| {
            type_error(format!(
                "{}() missing required keyword-only argument '{key}'",
                self.name
            ))
        })?;
        extract(&obj)
    }

    pub(super) fn optional<T>(
        &self,
        key: &str,
        extract: impl FnOnce(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> PyResult<Option<T>> {
        self.take(key)?
            .filter(|obj| !obj.is_none())
            .as_ref()
            .map(extract)
            .transpose()
    }

    pub(super) fn finish(self) -> PyResult<()> {
        if let Some(values) = &self.values
            && let Some((key, _)) = values.iter().next()
        {
            let key: String = key.extract()?;
            return Err(type_error(format!(
                "{}() got an unexpected keyword argument '{key}'",
                self.name
            )));
        }
        Ok(())
    }
}

/// Conventions shared by interpolated dated curves.
pub(super) struct InterpolatedCurveOptions {
    pub(super) day_count: DayCount,
    pub(super) calendar_id: Option<String>,
    pub(super) interp: InterpStyle,
    pub(super) extrapolation: ExtrapolationPolicy,
}

impl InterpolatedCurveOptions {
    pub(super) fn extract(options: &CurveOptions<'_>) -> PyResult<Self> {
        Ok(Self {
            interp: options.required("interp", parse_option)?,
            extrapolation: options.required("extrapolation", parse_option)?,
            day_count: options.required("day_count", extract_day_count)?,
            calendar_id: options.optional("calendar_id", |obj| obj.extract())?,
        })
    }
}

/// Extract a dated curve's numeric knot coordinates and values.
pub(super) fn extract_knots(
    knots: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
) -> PyResult<Vec<(f64, f64)>> {
    knots
        .into_iter()
        .map(|(time, value)| {
            Ok((
                extract_real_f64(&time, "knot time")?,
                extract_real_f64(&value, "knot value")?,
            ))
        })
        .collect()
}

/// Parse a host keyword using its Rust convention parser.
pub(super) fn parse_option<T>(value: &Bound<'_, PyAny>) -> PyResult<T>
where
    T: std::str::FromStr<Err = finstack_quant_core::Error>,
{
    value
        .cast::<PyString>()?
        .to_str()?
        .parse()
        .map_err(core_to_py)
}

/// Extract the same typed expiry clock accepted by both volatility surfaces.
pub(super) fn extract_expiry_clock(obj: &Bound<'_, PyAny>) -> PyResult<VolatilityClock> {
    let clock = obj.extract::<PyRef<'_, PyVolatilityClock>>()?;
    Ok(clock.inner.clone())
}

/// A curve query coordinate: a year fraction or a calendar date.
///
/// Curve query methods accept either form so callers can pass the object they
/// already hold. Year fractions dispatch to the `t`-based Rust method and
/// dates to the `*_on_date` twin.
pub(super) enum TimePoint {
    /// Year fraction from the curve base date.
    Years(f64),
    /// Calendar date, converted with the curve day count by Rust.
    Date(finstack_quant_core::dates::Date),
}

/// Extract a [`TimePoint`] from a real numeric scalar (`float`, `int`, or
/// NumPy real scalar, excluding `bool` / `numpy.bool_`), a `datetime.date`-like
/// object, or an ISO-8601 date string.
pub(super) fn extract_time_point(obj: &Bound<'_, PyAny>) -> PyResult<TimePoint> {
    if is_bool_scalar(obj) {
        return Err(type_error(
            "time point must be a numeric year fraction or date, not bool",
        ));
    }
    let type_name = obj.get_type().name()?;
    if type_name != "datetime64"
        && type_name != "timedelta64"
        && !obj.is_instance_of::<PyString>()
        && let Ok(years) = extract_real_f64(obj, "time point")
    {
        return Ok(TimePoint::Years(years));
    }
    Ok(TimePoint::Date(py_to_date(obj)?))
}

/// Build an Arrow table from named float columns, in the given order.
pub(super) fn columns_to_arrow_table<'a>(
    columns: impl IntoIterator<Item = (&'a str, Vec<f64>)>,
) -> PyResult<PyArrowTable> {
    let mut builder = TableBuilder::new();
    for (name, values) in columns {
        builder = builder.f64(name, values)?;
    }
    builder.build()
}
