//! Comparable company metrics, peer filters, and peer-set Python bindings.

use crate::bindings::dataframe_utils::{is_bool_scalar, is_missing_cell};
use crate::bindings::extract::label;
use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::extract_typed_or_serde;
use finstack_quant_core::types::Attributes;
use finstack_quant_statements_analytics::analysis::{
    CompanyMetrics, MetricExtractor, PeerFilter, PeerSet, PeriodBasis,
};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};
use std::collections::{BTreeMap, BTreeSet};

use crate::errors::{display_to_py, value_error};

/// Parse a period basis: ``"ltm"``, ``"ntm"`` or any other label as ``custom``.
fn parse_period_basis(label: &str) -> PeriodBasis {
    crate::bindings::extract::parse_label::<PeriodBasis>(label, "period basis")
        .unwrap_or_else(|_| PeriodBasis::Custom(label.to_string()))
}

pub(crate) fn period_basis_label(basis: &PeriodBasis) -> PyResult<String> {
    match basis {
        PeriodBasis::Custom(name) => Ok(name.clone()),
        other => label(other),
    }
}

pub(super) fn parse_extractor(name: &str) -> PyResult<MetricExtractor> {
    name.parse().map_err(display_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics")]
#[pyclass(
    name = "CompanyMetrics",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCompanyMetrics {
    pub(crate) inner: CompanyMetrics,
}

crate::bindings::macros::serde_repr!(PyCompanyMetrics, "CompanyMetrics", field_order);

#[pymethods]
impl PyCompanyMetrics {
    #[new]
    #[pyo3(signature = (id, metrics=None, tags=None, meta=None))]
    fn new(
        id: &str,
        metrics: Option<&Bound<'_, PyDict>>,
        tags: Option<Vec<String>>,
        meta: Option<BTreeMap<String, String>>,
    ) -> PyResult<Self> {
        let mut inner = match metrics {
            Some(metrics) => {
                let mut values = Vec::with_capacity(metrics.len());
                for (key, val) in metrics.iter() {
                    let name: String = key.extract()?;
                    let invalid = || {
                        crate::errors::value_error(format!(
                            "metric '{name}' for company '{id}' must be a number or None, got {}",
                            val.get_type().name().map_or_else(
                                |_| "unknown".to_string(),
                                |t| t.to_string_lossy().into_owned()
                            )
                        ))
                    };
                    if is_bool_scalar(&val) {
                        return Err(invalid());
                    }
                    let Ok(v) = val.extract::<Option<f64>>() else {
                        return Err(invalid());
                    };
                    values.push((name, v));
                }
                CompanyMetrics::from_flat_metrics(id, values)
            }
            None => CompanyMetrics::new(id),
        };
        inner.attributes = Attributes {
            tags: tags
                .unwrap_or_default()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            meta: meta.unwrap_or_default(),
        };
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics.id")]
    #[getter]
    fn id(&self) -> &str {
        self.inner.id.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics.tags")]
    #[getter]
    fn tags(&self) -> Vec<String> {
        self.inner.attributes.tags.iter().cloned().collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics.meta")]
    #[getter]
    fn meta(&self) -> BTreeMap<String, String> {
        self.inner.attributes.meta.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics.custom")]
    #[getter]
    fn custom(&self) -> Vec<(String, f64)> {
        self.inner
            .custom
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "CompanyMetrics.get")]
    #[pyo3(text_signature = "($self, name)")]
    fn get(&self, name: &str) -> Option<f64> {
        self.inner.get(name)
    }
}

wire_methods!(
    PyCompanyMetrics,
    CompanyMetrics,
    "CompanyMetrics",
    module = "finstack_quant.statements_analytics._comps.peers"
);

/// Extract a `CompanyMetrics` from a typed object or a dict of the serde shape.
pub(crate) fn extract_company_metrics(obj: &Bound<'_, PyAny>) -> PyResult<CompanyMetrics> {
    extract_typed_or_serde(obj, "company_metrics", |value: &PyCompanyMetrics| {
        value.inner.clone()
    })
}

fn company_from_cells<'py>(
    id: String,
    cells: impl Iterator<Item = PyResult<(String, Bound<'py, PyAny>)>>,
) -> PyResult<CompanyMetrics> {
    let mut values = Vec::with_capacity(cells.size_hint().0);
    let mut meta = BTreeMap::new();
    for entry in cells {
        let (column, cell) = entry?;
        if is_missing_cell(&cell)? {
            values.push((column, None));
        } else if !is_bool_scalar(&cell)
            && let Ok(value) = cell.extract::<f64>()
        {
            values.push((column, (!value.is_nan()).then_some(value)));
        } else if let Ok(label) = cell.extract::<String>() {
            meta.insert(column, label);
        } else {
            return Err(value_error(format!(
                "column '{column}' for company '{id}' must be numeric, string or missing"
            )));
        }
    }
    let mut metrics = CompanyMetrics::from_flat_metrics(id, values);
    metrics.attributes.meta = meta;
    Ok(metrics)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter")]
#[pyclass(
    name = "PeerFilter",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyPeerFilter {
    pub(crate) inner: PeerFilter,
}

crate::bindings::macros::serde_repr!(PyPeerFilter, "PeerFilter", field_order);

#[pymethods]
impl PyPeerFilter {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, gics_sectors=[], gics_industries=[], countries=[], market_cap_min=None, market_cap_max=None, ratings=[], required_tags=[], excluded_tags=[], selectors=[])"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: PeerFilter =
            crate::bindings::module_utils::fields_from_py(py, fields, "PeerFilter")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.gics_sectors")]
    #[getter]
    fn gics_sectors(&self) -> Vec<String> {
        self.inner.gics_sectors.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.gics_industries")]
    #[getter]
    fn gics_industries(&self) -> Vec<String> {
        self.inner.gics_industries.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.countries")]
    #[getter]
    fn countries(&self) -> Vec<String> {
        self.inner.countries.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.market_cap_min")]
    #[getter]
    fn market_cap_min(&self) -> Option<f64> {
        self.inner.market_cap_min
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.market_cap_max")]
    #[getter]
    fn market_cap_max(&self) -> Option<f64> {
        self.inner.market_cap_max
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.ratings")]
    #[getter]
    fn ratings(&self) -> Vec<String> {
        self.inner.ratings.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.required_tags")]
    #[getter]
    fn required_tags(&self) -> Vec<String> {
        self.inner.required_tags.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.excluded_tags")]
    #[getter]
    fn excluded_tags(&self) -> Vec<String> {
        self.inner.excluded_tags.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.selectors")]
    #[getter]
    fn selectors(&self) -> Vec<String> {
        self.inner.selectors.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerFilter.accepts")]
    #[pyo3(text_signature = "($self, company)")]
    fn accepts(&self, company: &PyCompanyMetrics) -> bool {
        self.inner.accepts(&company.inner)
    }
}

wire_methods!(
    PyPeerFilter,
    PeerFilter,
    "PeerFilter",
    module = "finstack_quant.statements_analytics._comps.peers"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet")]
#[pyclass(
    name = "PeerSet",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyPeerSet {
    pub(crate) inner: PeerSet,
}

impl PyPeerSet {
    fn from_company_rows(
        companies: impl Iterator<Item = PyResult<CompanyMetrics>>,
        subject_id: &str,
        period_basis: &str,
    ) -> PyResult<Self> {
        let mut subject = None;
        let mut peers = Vec::with_capacity(companies.size_hint().0);
        for company in companies {
            let company = company?;
            if company.id.as_str() == subject_id {
                if subject.replace(company).is_some() {
                    return Err(value_error(format!(
                        "duplicate subject_id '{subject_id}' in DataFrame"
                    )));
                }
            } else {
                peers.push(company);
            }
        }
        let subject = subject.ok_or_else(|| {
            crate::errors::key_error(format!("subject_id '{subject_id}' not found in DataFrame"))
        })?;
        Ok(Self {
            inner: PeerSet::new(subject, peers, parse_period_basis(period_basis)),
        })
    }
}

#[pymethods]
impl PyPeerSet {
    #[new]
    #[pyo3(signature = (subject, peers, period_basis))]
    fn new(
        subject: &Bound<'_, PyAny>,
        peers: Vec<Bound<'_, PyAny>>,
        period_basis: &str,
    ) -> PyResult<Self> {
        let subject = extract_company_metrics(subject)?;
        let peers = peers
            .iter()
            .map(extract_company_metrics)
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            inner: PeerSet::new(subject, peers, parse_period_basis(period_basis)),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.from_universe")]
    #[staticmethod]
    #[pyo3(signature = (subject, universe, filter, period_basis))]
    fn from_universe(
        subject: &Bound<'_, PyAny>,
        universe: Vec<Bound<'_, PyAny>>,
        filter: &PyPeerFilter,
        period_basis: &str,
    ) -> PyResult<(Self, usize)> {
        let subject = extract_company_metrics(subject)?;
        let universe = universe
            .iter()
            .map(extract_company_metrics)
            .collect::<PyResult<Vec<_>>>()?;
        let (inner, excluded_count) = PeerSet::from_universe(
            subject,
            &universe,
            &filter.inner,
            parse_period_basis(period_basis),
        );
        Ok((Self { inner }, excluded_count))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.from_dataframe")]
    #[staticmethod]
    #[pyo3(signature = (df, subject_id, period_basis, id_column=None))]
    fn from_dataframe(
        df: &Bound<'_, PyAny>,
        subject_id: &str,
        period_basis: &str,
        id_column: Option<&str>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{
            has_arrow_c_stream, is_polars_dataframe, materialize_arrow_input, table_column_names,
            table_to_py_records,
        };
        let py = df.py();
        if is_polars_dataframe(df)? || has_arrow_c_stream(df)? {
            let df = &if df.is_instance_of::<crate::bindings::core::table::PyArrowTable>() {
                df.clone()
            } else {
                materialize_arrow_input(df)?
            };
            let cols = table_column_names(df)?;
            if cols.is_empty() {
                return Err(value_error("DataFrame has no columns"));
            }
            let id_col = match id_column {
                Some(c) => {
                    if !cols.iter().any(|name| name == c) {
                        return Err(crate::errors::key_error(format!(
                            "id_column {c:?} not found in DataFrame"
                        )));
                    }
                    c.to_owned()
                }
                None => cols
                    .iter()
                    .find(|c| matches!(c.as_str(), "id" | "company_id"))
                    .cloned()
                    .unwrap_or_else(|| cols[0].clone()),
            };
            let rows_py = table_to_py_records(py, df)?
                .ok_or_else(|| value_error("expected table records"))?;
            let rows: Vec<Bound<'_, PyDict>> = rows_py.extract()?;
            let companies = rows.into_iter().map(|row| {
                let row = row.copy()?;
                let id = row.call_method1("pop", (&id_col,))?.str()?.extract()?;
                company_from_cells(id, row.iter().map(|(key, cell)| Ok((key.extract()?, cell))))
            });
            return Self::from_company_rows(companies, subject_id, period_basis);
        }

        let records = match id_column {
            Some(column) => df.call_method1("set_index", (column,))?,
            None => df.clone(),
        };
        let columns: Vec<String> = records.getattr("columns")?.extract()?;
        let index: Vec<Bound<'_, PyAny>> = records
            .getattr("index")?
            .call_method0("tolist")?
            .extract()?;
        let rows: Vec<Vec<Bound<'_, PyAny>>> = records
            .getattr("values")?
            .call_method0("tolist")?
            .extract()?;

        let companies = index.into_iter().zip(rows).map(|(id, row)| {
            company_from_cells(
                id.str()?.extract()?,
                columns.iter().cloned().zip(row).map(Ok),
            )
        });
        Self::from_company_rows(companies, subject_id, period_basis)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.subject")]
    #[getter]
    fn subject(&self) -> PyCompanyMetrics {
        PyCompanyMetrics {
            inner: self.inner.subject.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.peers")]
    #[getter]
    fn peers(&self) -> Vec<PyCompanyMetrics> {
        self.inner
            .peers
            .iter()
            .cloned()
            .map(|inner| PyCompanyMetrics { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.period_basis")]
    #[getter]
    fn period_basis(&self) -> PyResult<String> {
        period_basis_label(&self.inner.period_basis)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.peers", "PeerSet.peer_count")]
    #[getter]
    fn peer_count(&self) -> usize {
        self.inner.peer_count()
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "PeerSet(subject='{}', peers={}, period_basis='{}')",
            self.inner.subject.id,
            self.inner.peers.len(),
            self.period_basis()?
        ))
    }
}

wire_methods!(
    PyPeerSet,
    PeerSet,
    "PeerSet",
    module = "finstack_quant.statements_analytics._comps.peers"
);
