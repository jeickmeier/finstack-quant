//! pandas ``DataFrame`` ingestion helpers shared by the margin bindings.
//!
//! The ``from_dataframe`` constructors accept the long-format frames the
//! matching ``to_pandas`` / ``to_arrow`` exits emit. Rows are pulled through
//! ``DataFrame.to_dict("records")`` so the binding only touches plain Python
//! dicts; all interpretation of the rows happens in Rust (the ``add_*`` adders
//! and the sensitivity ``from_rows`` constructors).

use super::xva::PyExposureDiagnostics;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::dataframe_utils::{
    extract_indexed_table_rows, extract_numeric_table_column, extract_real_f64, is_dataframe_like,
    is_missing_cell, is_pandas_dataframe, is_pandas_series, materialize_arrow_input,
    table_column_names, table_column_to_pylist, table_to_py_records,
};
use crate::bindings::date_utils::py_to_date;
use crate::bindings::json_bridge::{extract_typed_or_serde, py_to_serde};
use crate::errors::core_to_py;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_margin::table::SensitivityRow;
use finstack_quant_margin::xva::types as xva;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyInt};

/// Construct a core [`Money`] value, mapping core errors to Python exceptions.
pub(super) fn money(amount: f64, currency: Currency) -> PyResult<Money> {
    Money::new(amount, currency).map_err(core_to_py)
}

/// Materialise a pandas `DataFrame`, Polars `DataFrame`, Arrow table, or any
/// object exposing ``to_dict("records")`` as Python row dicts.
pub(super) fn records<'py>(frame: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let rows = match table_to_py_records(frame.py(), frame)? {
        Some(rows) => rows,
        None => frame.call_method1(pyo3::intern!(frame.py(), "to_dict"), ("records",))?,
    };
    rows.try_iter()?
        .map(|row| row?.cast_into::<PyDict>().map_err(PyErr::from))
        .collect()
}

/// Read an optional text cell; ``None``/``NaN`` become ``None``.
///
/// Numeric cells (a bucket index that pandas inferred as ``int64``) are
/// rendered with ``str()`` so a frame round-tripped through ``pd.to_numeric``
/// still ingests.
fn opt_str(row: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<String>> {
    match row.get_item(key)? {
        Some(value) if !is_missing_cell(&value)? => {
            if let Ok(text) = value.extract::<String>() {
                return Ok(Some(text));
            }
            // The upper bound is exclusive because i64::MAX rounds to 2^63 as f64.
            let min = i64::MIN as f64;
            if !value.is_instance_of::<PyInt>()
                && let Ok(number) = extract_real_f64(&value, key)
                && number.fract() == 0.0
                && (min..-min).contains(&number)
            {
                return Ok(Some((number as i64).to_string()));
            }
            Ok(Some(value.str()?.to_string()))
        }
        _ => Ok(None),
    }
}

/// Read a required text cell.
fn req_str(row: &Bound<'_, PyDict>, key: &str) -> PyResult<String> {
    opt_str(row, key)?.ok_or_else(|| {
        crate::errors::value_error(format!("from_dataframe: column '{key}' is missing or null"))
    })
}

/// Read a required float cell.
fn req_f64(row: &Bound<'_, PyDict>, key: &str) -> PyResult<f64> {
    match row.get_item(key)? {
        Some(value) if !value.is_none() => extract_real_f64(&value, key).map_err(|_| {
            crate::errors::value_error(format!(
                "from_dataframe: column '{key}' must be numeric, got {}",
                value
                    .get_type()
                    .name()
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            ))
        }),
        _ => Err(crate::errors::value_error(format!(
            "from_dataframe: column '{key}' is missing or null"
        ))),
    }
}

/// Read an optional float cell; ``None``/``NaN``/``pd.NA`` become ``None``.
fn opt_f64(row: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<f64>> {
    match row.get_item(key)? {
        Some(value) if !is_missing_cell(&value)? => {
            extract_real_f64(&value, key).map(Some).map_err(|_| {
                crate::errors::value_error(format!(
                    "from_dataframe: column '{key}' must be numeric"
                ))
            })
        }
        _ => Ok(None),
    }
}

/// Convert a long-format sensitivity frame into Rust [`SensitivityRow`]s.
///
/// Only cell conversion happens here; the meaning of each
/// ``(risk_class, kind)`` row is decoded by the Rust ``from_rows``
/// constructors. Absent optional columns read as nulls.
pub(super) fn sensitivity_rows(frame: &Bound<'_, PyAny>) -> PyResult<Vec<SensitivityRow>> {
    records(frame)?
        .iter()
        .map(|row| {
            Ok(SensitivityRow {
                risk_class: req_str(row, "risk_class")?,
                bucket: opt_str(row, "bucket")?,
                tenor: opt_str(row, "tenor")?,
                curve_id: opt_str(row, "curve_id")?,
                expiry_tenor: opt_str(row, "expiry_tenor")?,
                issuer: opt_str(row, "issuer")?,
                kind: req_str(row, "kind")?,
                sector: opt_str(row, "sector")?,
                seniority: opt_str(row, "seniority")?,
                maturity_years: opt_f64(row, "maturity_years")?,
                pnl_adjustment: opt_f64(row, "pnl_adjustment")?,
                amount: req_f64(row, "amount")?,
            })
        })
        .collect()
}

/// Read dated funding observations from explicit pairs, a pandas Series,
/// or a 2-column DataFrame/Arrow table.
pub(super) fn dated_pairs_from_series_or_list(
    observations: &Bound<'_, PyAny>,
) -> PyResult<Vec<(finstack_quant_core::dates::Date, f64)>> {
    let read_pair = |item: Bound<'_, PyAny>| {
        let (date, value): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item.extract()?;
        Ok((
            py_to_date(&date)?,
            extract_real_f64(&value, "dated observation")?,
        ))
    };
    if is_pandas_series(observations)? {
        return extract_indexed_table_rows(observations, "dated observation", py_to_date);
    }
    if is_dataframe_like(observations)? {
        let observations = &materialize_arrow_input(observations)?;
        let cols = table_column_names(observations)?;
        if cols.len() != 2 {
            return Err(crate::errors::value_error(format!(
                "dated observations DataFrame must have 2 columns (date, value), got {}",
                cols.len()
            )));
        }
        let dates_py = table_column_to_pylist(observations, &cols[0])?.unwrap_or_default();
        let vals = extract_numeric_table_column(observations, &cols[1])?;
        return dates_py
            .iter()
            .zip(vals)
            .map(|(d, v)| Ok((py_to_date(d)?, v)))
            .collect();
    }
    observations
        .try_iter()?
        .map(|item| item.and_then(read_pair))
        .collect()
}

/// Parse a pandas, Polars, or Arrow exposure frame into a validated [`xva::ExposureProfile`].
pub(super) fn exposure_profile_from_dataframe<'py>(
    frame: &Bound<'py, PyAny>,
    as_of: Option<&Bound<'py, PyAny>>,
    currency: Option<&Bound<'py, PyAny>>,
    basis: Option<&Bound<'py, PyAny>>,
    diagnostics: Option<&Bound<'py, PyAny>>,
    time_col: Option<&str>,
) -> PyResult<xva::ExposureProfile> {
    let py = frame.py();
    if !is_dataframe_like(frame)? && !frame.hasattr("attrs")? {
        return Err(crate::errors::type_error(
            "expected a pandas DataFrame, Polars DataFrame, or Arrow table",
        ));
    }
    let attrs_meta: Option<Bound<'py, PyDict>> = if frame.hasattr("attrs")? {
        let attributes = frame.getattr("attrs")?;
        match attributes.get_item("finstack_exposure") {
            Ok(metadata) => Some(metadata.cast_into::<PyDict>()?),
            Err(err) if err.is_instance_of::<pyo3::exceptions::PyKeyError>(py) => None,
            Err(err) => return Err(err),
        }
    } else {
        None
    };
    let meta_or =
        |explicit: Option<&Bound<'py, PyAny>>, key: &str| -> PyResult<Option<Bound<'py, PyAny>>> {
            if let Some(value) = explicit {
                return Ok(Some(value.clone()));
            }
            match attrs_meta.as_ref() {
                Some(dict) => dict.get_item(key),
                None => Ok(None),
            }
        };
    let (Some(as_of_obj), Some(currency_obj)) =
        (meta_or(as_of, "as_of")?, meta_or(currency, "currency")?)
    else {
        return Err(crate::errors::value_error(
            "exposure DataFrame has no finstack_exposure metadata; pass as_of=... and currency=...",
        ));
    };
    let as_of = py_to_date(&as_of_obj)?;
    let currency = extract_currency(&currency_obj)?;
    let basis_obj = meta_or(basis, "basis")?.ok_or_else(|| {
        crate::errors::value_error("ExposureProfile: missing required field 'basis'")
    })?;
    let basis: xva::ExposureBasis = py_to_serde(py, &basis_obj, "ExposureBasis")?;
    let diag_obj = meta_or(diagnostics, "diagnostics")?.ok_or_else(|| {
        crate::errors::value_error("ExposureProfile: missing required field 'diagnostics'")
    })?;
    let diagnostics: xva::ExposureDiagnostics = extract_typed_or_serde(
        &diag_obj,
        "ExposureDiagnostics",
        |typed: &PyExposureDiagnostics| typed.inner.clone(),
    )?;

    let frame = &materialize_arrow_input(frame)?;
    let parse_floats = |items: &[Bound<'_, PyAny>], name: &str| -> PyResult<Vec<f64>> {
        items
            .iter()
            .map(|item| extract_real_f64(item, name))
            .collect()
    };
    let read_floats = |name: &str| -> PyResult<Vec<f64>> {
        let items = table_column_to_pylist(frame, name)?.ok_or_else(|| {
            crate::errors::value_error(format!("exposure DataFrame has no '{name}' column"))
        })?;
        parse_floats(&items, name)
    };
    let date_items = table_column_to_pylist(frame, "dates")?
        .ok_or_else(|| crate::errors::value_error("exposure DataFrame has no 'dates' column"))?;
    let dates = date_items.iter().map(py_to_date).collect::<PyResult<_>>()?;
    let mtm_values = read_floats("mtm_values")?;
    let epe = read_floats("epe")?;
    let ene = read_floats("ene")?;
    let time_items: Vec<Bound<'_, PyAny>> = if let Some(col_name) = time_col {
        table_column_to_pylist(frame, col_name)?.ok_or_else(|| {
            crate::errors::key_error(format!("exposure DataFrame has no time_col {col_name:?}"))
        })?
    } else if let Some(time_items) = table_column_to_pylist(frame, "times")? {
        time_items
    } else if is_pandas_dataframe(frame)? {
        frame
            .getattr("index")?
            .call_method0("tolist")?
            .try_iter()?
            .collect::<PyResult<Vec<_>>>()?
    } else {
        return Err(crate::errors::value_error(
            "exposure DataFrame has no 'times' column; pass time_col=... or include a 'times' column",
        ));
    };
    let times = parse_floats(&time_items, "times")?;
    let inner = xva::ExposureProfile {
        as_of,
        currency,
        basis,
        dates,
        times,
        mtm_values,
        epe,
        ene,
        diagnostics,
    };
    inner.validate().map_err(core_to_py)?;
    Ok(inner)
}
