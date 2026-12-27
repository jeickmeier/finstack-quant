//! Python bindings for Brinson-Fachler attribution.
//!
//! The entry points (`brinson_fachler`, `carino_link`, `brinson_linked`) return `Py*` wrappers
//! over the canonical Rust results; each wrapper's `to_json()` gives the exact
//! JSON wire string for pipelines that exchange documents.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult")]
#[pyclass(
    name = "BrinsonPeriodResult",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyBrinsonPeriodResult {
    pub(crate) inner: finstack_quant_portfolio::brinson::BrinsonPeriodResult,
}

plot_accessor!(
    PyBrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);

wire_methods!(
    PyBrinsonPeriodResult,
    finstack_quant_portfolio::brinson::BrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);
py_getters!(PyBrinsonPeriodResult("BrinsonPeriodResult", module = "finstack_quant.portfolio._brinson") |s| {
    total_allocation -> f64 = s.inner.total_allocation;
    total_selection -> f64 = s.inner.total_selection;
    total_interaction -> f64 = s.inner.total_interaction;
    portfolio_return -> f64 = s.inner.portfolio_return;
    benchmark_return -> f64 = s.inner.benchmark_return;
    total_excess_return -> f64 = s.inner.total_excess_return;
});
serde_getters!(
    PyBrinsonPeriodResult(
        "BrinsonPeriodResult",
        module = "finstack_quant.portfolio._brinson"
    ) | s
        | {
            source = &s.inner.source;
            sectors = &s.inner.sectors;
        }
);
serde_repr!(PyBrinsonPeriodResult, "BrinsonPeriodResult");

impl PyBrinsonPeriodResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyBrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution")]
#[pyclass(
    name = "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyCarinoLinkedAttribution {
    pub(crate) inner: finstack_quant_portfolio::brinson::CarinoLinkedAttribution,
}

plot_accessor!(
    PyCarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);

wire_methods!(
    PyCarinoLinkedAttribution,
    finstack_quant_portfolio::brinson::CarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);
py_getters!(PyCarinoLinkedAttribution("CarinoLinkedAttribution", module = "finstack_quant.portfolio._brinson") |s| {
    portfolio_return_compounded -> f64 = s.inner.portfolio_return_compounded;
    benchmark_return_compounded -> f64 = s.inner.benchmark_return_compounded;
    active_return_compounded -> f64 = s.inner.active_return_compounded;
    linked_allocation -> f64 = s.inner.linked_allocation;
    linked_selection -> f64 = s.inner.linked_selection;
    linked_interaction -> f64 = s.inner.linked_interaction;
});
serde_getters!(
    PyCarinoLinkedAttribution(
        "CarinoLinkedAttribution",
        module = "finstack_quant.portfolio._brinson"
    ) | s
        | {
            periods = &s.inner.periods;
            linked_sectors = &s.inner.linked_sectors;
        }
);
serde_repr!(PyCarinoLinkedAttribution, "CarinoLinkedAttribution");

impl PyCarinoLinkedAttribution {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyCarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "brinson_fachler")]
#[pyfunction]
#[pyo3(text_signature = "(sectors, config)")]
fn brinson_fachler(
    py: Python<'_>,
    sectors: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyBrinsonPeriodResult> {
    let sectors: Vec<finstack_quant_portfolio::brinson::SectorPeriod> =
        extract_records(py, sectors, "sectors")?;
    let config: finstack_quant_portfolio::attribution::AttributionPeriodConfig =
        crate::bindings::json_bridge::py_to_serde(py, config, "config")?;
    Ok(PyBrinsonPeriodResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::brinson_fachler(&sectors, &config)
                .map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "carino_link")]
#[pyfunction]
#[pyo3(text_signature = "(periods)")]
fn carino_link(py: Python<'_>, periods: &Bound<'_, PyAny>) -> PyResult<PyCarinoLinkedAttribution> {
    let periods: Vec<finstack_quant_portfolio::brinson::BrinsonPeriodResult> =
        if let Ok(typed) = periods.extract::<Vec<PyRef<'_, PyBrinsonPeriodResult>>>() {
            typed.into_iter().map(|item| item.inner.clone()).collect()
        } else {
            extract_records(py, periods, "periods")?
        };
    Ok(PyCarinoLinkedAttribution {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::carino_link(&periods).map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "brinson_linked")]
#[pyfunction]
#[pyo3(signature = (periods, configs = None), text_signature = "(periods, configs=None)")]
fn brinson_linked(
    py: Python<'_>,
    periods: &Bound<'_, PyAny>,
    configs: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyCarinoLinkedAttribution> {
    use finstack_quant_portfolio::attribution::AttributionPeriodConfig;
    use finstack_quant_portfolio::brinson::{BrinsonAttributionSource, SectorPeriod};
    use std::collections::HashMap;

    if let Some(records) = crate::bindings::dataframe_utils::table_to_py_records(py, periods)? {
        let cfgs = configs.ok_or_else(|| {
            crate::errors::value_error(
                "brinson_linked requires configs when given a DataFrame of sector rows",
            )
        })?;
        let rows: Vec<Bound<'_, PyDict>> = records.extract()?;
        let mut order: Vec<String> = Vec::new();
        let mut index_by_label: HashMap<String, usize> = HashMap::new();
        let mut grouped_rows: Vec<Vec<Bound<'_, PyDict>>> = Vec::new();

        for row in rows {
            let fields = row.copy()?;
            let period = fields
                .call_method1("pop", ("period",))
                .map_err(|_| {
                    crate::errors::value_error(
                        "brinson_linked expects a 'period' column when given a single DataFrame",
                    )
                })?
                .str()?
                .to_string();
            if let Some(&idx) = index_by_label.get(&period) {
                grouped_rows[idx].push(fields);
            } else {
                let idx = order.len();
                index_by_label.insert(period.clone(), idx);
                order.push(period);
                grouped_rows.push(vec![fields]);
            }
        }

        let period_configs: Vec<AttributionPeriodConfig> =
            if let Ok(cfg_dict) = cfgs.cast::<PyDict>() {
                let mut out = Vec::with_capacity(order.len());
                for label in &order {
                    let item = cfg_dict.get_item(label)?.ok_or_else(|| {
                        crate::errors::value_error(format!(
                            "configs missing entry for period '{label}'"
                        ))
                    })?;
                    out.push(crate::bindings::json_bridge::py_to_serde(
                        py, &item, "config",
                    )?);
                }
                out
            } else {
                let list: Vec<AttributionPeriodConfig> = extract_records(py, cfgs, "configs")?;
                if list.len() != order.len() {
                    return Err(crate::errors::value_error(format!(
                        "configs length ({}) must match unique period count ({})",
                        list.len(),
                        order.len()
                    )));
                }
                list
            };

        let mut sources = Vec::with_capacity(order.len());
        for (config, row_dicts) in period_configs.into_iter().zip(grouped_rows) {
            let list = PyList::new(py, row_dicts)?;
            let sectors: Vec<SectorPeriod> = crate::bindings::json_bridge::py_to_serde(
                py,
                list.as_any(),
                "Brinson sector periods",
            )?;
            sources.push(BrinsonAttributionSource { config, sectors });
        }
        let inner = py
            .detach(move || finstack_quant_portfolio::brinson::brinson_linked(&sources))
            .map_err(portfolio_to_py)?;
        return Ok(PyCarinoLinkedAttribution { inner });
    }

    let sources: Vec<BrinsonAttributionSource> = if let Some(cfgs) = configs {
        let sector_periods: Vec<Vec<SectorPeriod>> = extract_records(py, periods, "periods")?;
        let cfgs: Vec<AttributionPeriodConfig> = extract_records(py, cfgs, "configs")?;
        if sector_periods.len() != cfgs.len() {
            return Err(crate::errors::value_error(format!(
                "configs length ({}) must match periods length ({})",
                cfgs.len(),
                sector_periods.len()
            )));
        }
        cfgs.into_iter()
            .zip(sector_periods)
            .map(|(config, sectors)| BrinsonAttributionSource { config, sectors })
            .collect()
    } else {
        extract_records(py, periods, "periods")?
    };
    Ok(PyCarinoLinkedAttribution {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::brinson_linked(&sources).map_err(portfolio_to_py)
        })?,
    })
}
/// Register Brinson attribution functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBrinsonPeriodResult>()?;
    m.add_class::<PyCarinoLinkedAttribution>()?;
    m.add_function(wrap_pyfunction!(brinson_fachler, m)?)?;
    m.add_function(wrap_pyfunction!(carino_link, m)?)?;
    m.add_function(wrap_pyfunction!(brinson_linked, m)?)?;
    Ok(())
}
