//! Python wrapper for `ModelBuilder`.
//!
//! Every fallible configuration step goes through the crate's non-consuming
//! mutable setters, so a typo in a formula, period range, or metric id raises
//! without discarding the model accumulated so far.

use super::capital_structure::PyWaterfallSpec;
use super::registry::PyRegistry;
use super::types::{PyFinancialModelSpec, PyForecastSpec, PyNodeSpec};
use super::{PERIOD_GRAMMAR, extract_money_series, extract_scalar_series, extract_value_series};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::dates::periods::PyPeriodPlan;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, statements_to_py, value_error};
use finstack_quant_statements::builder::{MixedNodeBuilder, ModelBuilder};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialStatementInstrument, NodeId, RollupMethod,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder")]
#[pyclass(name = "ModelBuilder", module = "finstack_quant.statements")]
pub struct PyModelBuilder {
    inner: Option<ModelBuilder>,
}

#[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder")]
#[pyclass(name = "MixedNodeBuilder", module = "finstack_quant.statements")]
pub struct PyMixedNodeBuilder {
    inner: Option<MixedNodeBuilder>,
}

#[pymethods]
impl PyMixedNodeBuilder {
    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.values")]
    #[pyo3(text_signature = "($self, values)")]
    fn values<'py>(
        mut slf: PyRefMut<'py, Self>,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = extract_value_series(values)?;
        slf.builder_mut()?.values(&parsed);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.forecast")]
    fn forecast<'py>(
        mut slf: PyRefMut<'py, Self>,
        forecast_spec: PyRef<'_, PyForecastSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?.forecast(forecast_spec.inner.clone());
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.formula")]
    fn formula<'py>(mut slf: PyRefMut<'py, Self>, formula: &str) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .formula(formula)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.name")]
    fn name<'py>(mut slf: PyRefMut<'py, Self>, name: &str) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?.name(name);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.rollup")]
    fn rollup<'py>(mut slf: PyRefMut<'py, Self>, rollup: &str) -> PyResult<PyRefMut<'py, Self>> {
        let method: RollupMethod = crate::bindings::extract::parse_label(rollup, "rollup")?;
        slf.builder_mut()?.rollup(method);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "MixedNodeBuilder.build")]
    fn build(&mut self) -> PyResult<PyModelBuilder> {
        let builder = self.take()?;
        let ready = builder.build().map_err(statements_to_py)?;
        Ok(PyModelBuilder { inner: Some(ready) })
    }

    fn __repr__(&self) -> String {
        match &self.inner {
            Some(builder) => format!("MixedNodeBuilder(node_id={:?})", builder.node_id().as_str()),
            None => "MixedNodeBuilder(state='consumed')".to_string(),
        }
    }
}

impl PyMixedNodeBuilder {
    fn take(&mut self) -> PyResult<MixedNodeBuilder> {
        self.inner
            .take()
            .ok_or_else(|| value_error("MixedNodeBuilder has already been consumed"))
    }

    fn builder_mut(&mut self) -> PyResult<&mut MixedNodeBuilder> {
        self.inner
            .as_mut()
            .ok_or_else(|| value_error("MixedNodeBuilder has already been consumed"))
    }
}

#[pymethods]
impl PyModelBuilder {
    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.__init__")]
    #[new]
    #[pyo3(text_signature = "(id)")]
    fn new(id: &str) -> Self {
        Self {
            inner: Some(ModelBuilder::new(id)),
        }
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.from_spec")]
    #[staticmethod]
    fn from_spec(spec: &PyFinancialModelSpec) -> PyResult<Self> {
        let builder = ModelBuilder::from_spec(spec.inner.clone()).map_err(statements_to_py)?;
        Ok(Self {
            inner: Some(builder),
        })
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.periods")]
    #[pyo3(signature = (range, actuals_until=None))]
    fn periods<'py>(
        mut slf: PyRefMut<'py, Self>,
        range: &str,
        actuals_until: Option<&str>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .periods(range, actuals_until)
            .map_err(|error| {
                value_error(format!(
                    "invalid period range {range:?}: {error}; {PERIOD_GRAMMAR}"
                ))
            })?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.periods_explicit")]
    #[pyo3(text_signature = "($self, plan)")]
    fn periods_explicit<'py>(
        mut slf: PyRefMut<'py, Self>,
        plan: PyRef<'_, PyPeriodPlan>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .periods_explicit(plan.inner.clone())
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.constant")]
    fn constant<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let value = super::extract_amount_or_scalar(value)?;
        slf.builder_mut()?
            .constant(node_id, value)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.value")]
    #[pyo3(text_signature = "($self, node_id, values)")]
    fn value<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = extract_value_series(values)?;
        slf.builder_mut()?.value(node_id, &parsed);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.value_scalar")]
    #[pyo3(text_signature = "($self, node_id, values)")]
    fn value_scalar<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = extract_scalar_series(values)?;
        slf.builder_mut()?.value_scalar(node_id, &parsed);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.value_money")]
    #[pyo3(text_signature = "($self, node_id, values)")]
    fn value_money<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = extract_money_series(values)?;
        slf.builder_mut()?.value_money(node_id, &parsed);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.from_dataframe")]
    #[pyo3(signature = (df, node_id_column=None, currency=None, scale=1.0))]
    fn from_dataframe<'py>(
        mut slf: PyRefMut<'py, Self>,
        df: &Bound<'py, PyAny>,
        node_id_column: Option<&str>,
        currency: Option<&Bound<'py, PyAny>>,
        scale: f64,
    ) -> PyResult<PyRefMut<'py, Self>> {
        use crate::bindings::dataframe_utils::{
            extract_keyed_table_rows, extract_real_f64, is_missing_cell,
        };
        let units = finstack_quant_statements::builder::ObservationUnits {
            currency: currency.map(extract_currency).transpose()?,
            scale,
        };
        let keyed =
            extract_keyed_table_rows(df, node_id_column, &["node_id"], false, "from_dataframe")?;
        let mut rows: Vec<(NodeId, Vec<Option<AmountOrScalar>>)> =
            Vec::with_capacity(keyed.rows.len());
        for (node_id, raw_cells) in keyed.rows {
            let mut cells = Vec::with_capacity(keyed.columns.len());
            for (col, cell) in keyed.columns.iter().zip(raw_cells) {
                if is_missing_cell(&cell)? {
                    cells.push(None);
                    continue;
                }
                let value = extract_real_f64(&cell, "cell").map_err(|_| {
                    value_error(format!(
                        "from_dataframe cell ({node_id:?}, {col}) is not numeric"
                    ))
                })?;
                cells.push((!value.is_nan()).then(|| AmountOrScalar::scalar(value)));
            }
            rows.push((NodeId::new(node_id), cells));
        }

        let labels: Vec<&str> = keyed.columns.iter().map(String::as_str).collect();
        slf.builder_mut()?
            .import_observations(&labels, &rows, &units)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.import_mapped")]
    #[pyo3(text_signature = "($self, source, mapping)")]
    fn import_mapped<'py>(
        mut slf: PyRefMut<'py, Self>,
        source: PyRef<'_, super::source::PySourceTable>,
        mapping: PyRef<'_, super::source::PySourceMapping>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .import_mapped(&source.inner, &mapping.inner)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.coverage")]
    #[pyo3(text_signature = "($self, registry)")]
    fn coverage(
        &self,
        registry: PyRef<'_, PyRegistry>,
    ) -> PyResult<super::coverage::PyMappingReport> {
        self.inner
            .as_ref()
            .ok_or_else(Self::consumed_error)?
            .coverage(&registry.inner)
            .map(super::coverage::PyMappingReport::from_inner)
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.availability_dates")]
    #[pyo3(text_signature = "($self, node_id, availability_dates)")]
    fn availability_dates<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        availability_dates: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed = super::extract_period_pairs(availability_dates)?
            .into_iter()
            .map(|(period, date)| Ok((super::parse_period_id(&period)?, py_to_date(&date)?)))
            .collect::<PyResult<Vec<_>>>()?;
        slf.builder_mut()?
            .availability_dates(node_id, &parsed)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.rollup")]
    #[pyo3(text_signature = "($self, node_id, rollup)")]
    fn rollup<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        rollup: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let method: RollupMethod = crate::bindings::extract::parse_label(rollup, "rollup")?;
        slf.builder_mut()?
            .rollup(node_id, method)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.compute")]
    #[pyo3(text_signature = "($self, node_id, formula)")]
    fn compute<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        formula: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .compute(node_id, formula)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.insert_node")]
    #[pyo3(text_signature = "($self, node)")]
    fn insert_node<'py>(
        mut slf: PyRefMut<'py, Self>,
        node: PyRef<'_, PyNodeSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec = node.inner.clone();
        slf.builder_mut()?.insert_node(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.replace_node")]
    #[pyo3(text_signature = "($self, node)")]
    fn replace_node<'py>(
        mut slf: PyRefMut<'py, Self>,
        node: PyRef<'_, PyNodeSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec = node.inner.clone();
        slf.builder_mut()?
            .replace_node(spec)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.remove_node")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn remove_node<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .remove_node(node_id)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.source_snapshot")]
    #[pyo3(text_signature = "($self, snapshot_id)")]
    fn source_snapshot<'py>(
        mut slf: PyRefMut<'py, Self>,
        snapshot_id: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?.source_snapshot(snapshot_id);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.mixed")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn mixed(&mut self, node_id: &str) -> PyResult<PyMixedNodeBuilder> {
        let state = self.take()?;
        Ok(PyMixedNodeBuilder {
            inner: Some(state.mixed(node_id)),
        })
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.forecast")]
    #[pyo3(text_signature = "($self, node_id, forecast_spec)")]
    fn forecast<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        forecast_spec: PyRef<'_, PyForecastSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .forecast(node_id, forecast_spec.inner.clone());
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.where_clause")]
    #[pyo3(text_signature = "($self, node_id, where_clause)")]
    fn where_clause<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        where_clause: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .where_clause(node_id, where_clause)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.currency")]
    #[pyo3(text_signature = "($self, currency)")]
    fn currency<'py>(
        mut slf: PyRefMut<'py, Self>,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let currency = extract_currency(currency)?;
        slf.builder_mut()?.currency(currency);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.as_money")]
    #[pyo3(signature = (node_id, source, currency=None))]
    fn as_money<'py>(
        mut slf: PyRefMut<'py, Self>,
        node_id: &str,
        source: &str,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let currency = currency
            .map(crate::bindings::core::currency::extract_currency)
            .transpose()?;
        slf.builder_mut()?
            .as_money(node_id, source, currency)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.with_meta")]
    #[pyo3(text_signature = "($self, key, value)")]
    fn with_meta<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        key: &str,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let value = crate::bindings::json_bridge::py_to_serde(py, value, "meta value")?;
        slf.builder_mut()?.with_meta(key, value);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.taxonomy")]
    #[pyo3(text_signature = "($self, taxonomy)")]
    fn taxonomy<'py>(
        mut slf: PyRefMut<'py, Self>,
        taxonomy: PyRef<'_, super::taxonomy::PyTaxonomy>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .taxonomy(taxonomy.inner.clone())
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.add_available_metrics")]
    #[pyo3(text_signature = "($self, registry)")]
    fn add_available_metrics<'py>(
        mut slf: PyRefMut<'py, Self>,
        registry: PyRef<'_, PyRegistry>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?.add_available_metrics(&registry.inner);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.add_metric_from_registry")]
    #[pyo3(text_signature = "($self, qualified_id, registry)")]
    fn add_metric_from_registry<'py>(
        mut slf: PyRefMut<'py, Self>,
        qualified_id: &str,
        registry: PyRef<'_, PyRegistry>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.builder_mut()?
            .add_metric_from_registry(qualified_id, &registry.inner)
            .map_err(statements_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.add_debt")]
    #[pyo3(text_signature = "($self, id, instrument)")]
    fn add_debt<'py>(
        mut slf: PyRefMut<'py, Self>,
        id: &str,
        instrument: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec = crate::bindings::extract::extract_instrument(instrument)?
            .into_instrument_json()
            .map_err(core_to_py)?;
        let spec = FinancialStatementInstrument::try_from(spec).map_err(statements_to_py)?;
        slf.builder_mut()?.add_debt(id, spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.reporting_currency")]
    #[pyo3(text_signature = "($self, currency)")]
    fn reporting_currency<'py>(
        mut slf: PyRefMut<'py, Self>,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let ccy = extract_currency(currency)?;
        slf.builder_mut()?.reporting_currency(ccy);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.fx_policy")]
    #[pyo3(text_signature = "($self, policy)")]
    fn fx_policy<'py>(mut slf: PyRefMut<'py, Self>, policy: &str) -> PyResult<PyRefMut<'py, Self>> {
        let parsed: finstack_quant_statements::types::CapitalFxPolicy = policy
            .parse()
            .map_err(|e| value_error(format!("invalid fx_policy {policy:?}: {e}")))?;
        slf.builder_mut()?.fx_policy(parsed);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.waterfall")]
    #[pyo3(text_signature = "($self, waterfall_spec)")]
    fn waterfall<'py>(
        mut slf: PyRefMut<'py, Self>,
        waterfall_spec: PyRef<'_, PyWaterfallSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec = waterfall_spec.inner.clone();
        slf.builder_mut()?.waterfall(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.covenants")]
    #[pyo3(text_signature = "($self, covenants_spec)")]
    fn covenants<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        covenants_spec: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec: finstack_quant_statements::capital_structure::CapitalStructureCovenantsSpec =
            crate::bindings::json_bridge::py_to_serde(py, covenants_spec, "covenants_spec")?;
        slf.builder_mut()?.covenants(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.pricing_grid")]
    #[pyo3(text_signature = "($self, grid)")]
    fn pricing_grid<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        grid: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec: finstack_quant_statements::capital_structure::PricingGridSpec =
            crate::bindings::json_bridge::py_to_serde(py, grid, "grid")?;
        slf.builder_mut()?.pricing_grid(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.default_rate")]
    #[pyo3(text_signature = "($self, default_rate)")]
    fn default_rate<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        default_rate: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec: finstack_quant_statements::capital_structure::DefaultRateSpec =
            crate::bindings::json_bridge::py_to_serde(py, default_rate, "default_rate")?;
        slf.builder_mut()?.default_rate(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.refinancing")]
    #[pyo3(text_signature = "($self, refinancing)")]
    fn refinancing<'py>(
        mut slf: PyRefMut<'py, Self>,
        py: Python<'py>,
        refinancing: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec: finstack_quant_statements::capital_structure::RefinancingSpec =
            crate::bindings::json_bridge::py_to_serde(py, refinancing, "refinancing")?;
        slf.builder_mut()?.refinancing(spec);
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.statements._builder", "ModelBuilder.build")]
    #[pyo3(text_signature = "($self)")]
    fn build(&mut self) -> PyResult<PyFinancialModelSpec> {
        let state = self.take()?;
        let spec = state.build().map_err(statements_to_py)?;
        Ok(PyFinancialModelSpec { inner: spec })
    }

    fn __repr__(&self) -> String {
        match &self.inner {
            Some(b) => format!(
                "ModelBuilder(id={:?}, state='{}', periods={}, nodes={})",
                b.id(),
                if b.periods_slice().is_empty() {
                    "need_periods"
                } else {
                    "ready"
                },
                b.periods_slice().len(),
                b.nodes().len()
            ),
            None => "ModelBuilder(state='consumed')".to_string(),
        }
    }
}

impl PyModelBuilder {
    fn consumed_error() -> PyErr {
        value_error(
            "Builder is no longer usable: it was consumed by build()/mixed(). Construct a new \
             ModelBuilder.",
        )
    }

    fn take(&mut self) -> PyResult<ModelBuilder> {
        self.inner.take().ok_or_else(Self::consumed_error)
    }

    /// Mutable access to the builder without taking ownership, so a
    /// fallible Rust call cannot leave the wrapper empty.
    pub(crate) fn builder_mut(&mut self) -> PyResult<&mut ModelBuilder> {
        self.inner.as_mut().ok_or_else(Self::consumed_error)
    }
}

/// Register builder classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyModelBuilder>()?;
    m.add_class::<PyMixedNodeBuilder>()?;
    Ok(())
}
