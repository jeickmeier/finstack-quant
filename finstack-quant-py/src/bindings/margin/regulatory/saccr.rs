//! SA-CCR counterparty credit risk EAD Python bindings.

use super::super::frame::{opt_date, opt_str, records, req_bool, req_date, req_f64, req_str};
use super::super::types::{PyNettingSetId, extract_netting_set_id};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{label, parse_label};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::repr_support::py_bool;
use crate::errors::core_to_py;
use finstack_quant_margin::regulatory::sa_ccr::{
    EadResult, SaCcrAssetClass, SaCcrEngine, SaCcrNettingSetConfig, SaCcrOptionType,
    SaCcrSupervisoryCategory, SaCcrTrade,
};
use pyo3::prelude::*;
use std::collections::BTreeMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade")]
#[pyclass(
    name = "SaCcrTrade",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySaCcrTrade {
    pub(crate) inner: SaCcrTrade,
}

wire_methods!(
    PySaCcrTrade,
    SaCcrTrade,
    "SaCcrTrade",
    module = "finstack_quant.margin._regulatory.saccr",
    validate
);
py_getters!(PySaCcrTrade |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.trade_id")]
    trade_id -> &str = &s.inner.trade_id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.underlier")]
    underlier -> &str = &s.inner.underlier;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.hedging_set")]
    hedging_set -> &str = &s.inner.hedging_set;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.asset_class")]
    asset_class -> PyResult<String> = label(&s.inner.asset_class);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.supervisory_category")]
    supervisory_category -> PyResult<Option<String>> = s.inner.supervisory_category.as_ref().map(label).transpose();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.notional")]
    notional -> f64 = s.inner.notional;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.direction")]
    direction -> f64 = s.inner.direction;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.supervisory_delta")]
    supervisory_delta -> f64 = s.inner.supervisory_delta;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.mtm")]
    mtm -> f64 = s.inner.mtm;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.is_option")]
    is_option -> bool = s.inner.is_option;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.option_type")]
    option_type -> PyResult<Option<String>> = s.inner.option_type.as_ref().map(label).transpose();
});

#[pymethods]
impl PySaCcrTrade {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, trade_id, asset_class, notional, start_date, end_date, underlier, hedging_set, direction, supervisory_delta, mtm, is_option, option_type=None, supervisory_category=None, option_maturity_date=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: SaCcrTrade =
            crate::bindings::module_utils::fields_from_py(py, fields, "SaCcrTrade")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.from_dataframe")]
    #[staticmethod]
    fn from_dataframe(frame: &Bound<'_, PyAny>) -> PyResult<Vec<Self>> {
        records(frame)?
            .iter()
            .map(|row| {
                let inner = SaCcrTrade {
                    supervisory_category: opt_str(row, "supervisory_category")?
                        .map(|s| {
                            parse_label::<SaCcrSupervisoryCategory>(&s, "supervisory_category")
                        })
                        .transpose()?,
                    option_maturity_date: opt_date(row, "option_maturity_date")?,
                    trade_id: req_str(row, "trade_id")?,
                    asset_class: parse_label::<SaCcrAssetClass>(
                        &req_str(row, "asset_class")?,
                        "asset_class",
                    )?,
                    notional: req_f64(row, "notional")?,
                    start_date: req_date(row, "start_date")?,
                    end_date: req_date(row, "end_date")?,
                    underlier: req_str(row, "underlier")?,
                    hedging_set: req_str(row, "hedging_set")?,
                    direction: req_f64(row, "direction")?,
                    supervisory_delta: req_f64(row, "supervisory_delta")?,
                    mtm: req_f64(row, "mtm")?,
                    is_option: req_bool(row, "is_option")?,
                    option_type: opt_str(row, "option_type")?
                        .map(|label| parse_label::<SaCcrOptionType>(&label, "option_type"))
                        .transpose()?,
                };
                inner.validate().map_err(core_to_py)?;
                Ok(Self { inner })
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.option_maturity_date")]
    #[getter]
    fn option_maturity_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .option_maturity_date
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.start_date")]
    #[getter]
    fn start_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.start_date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrTrade.end_date")]
    #[getter]
    fn end_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.end_date)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "SaCcrTrade(trade_id={:?}, asset_class={:?}, notional={:.2}, start_date={}, end_date={}, direction={}, supervisory_delta={}, mtm={:.2}, is_option={})",
            self.inner.trade_id,
            self.asset_class()?,
            self.inner.notional,
            self.inner.start_date,
            self.inner.end_date,
            self.inner.direction,
            self.inner.supervisory_delta,
            self.inner.mtm,
            py_bool(self.inner.is_option),
        ))
    }
}

impl PySaCcrTrade {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PySaCcrTrade,
    "SaCcrTrade",
    module = "finstack_quant.margin._regulatory.saccr"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig")]
#[pyclass(
    name = "SaCcrNettingSetConfig",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySaCcrNettingSetConfig {
    pub(crate) inner: SaCcrNettingSetConfig,
}

wire_methods!(
    PySaCcrNettingSetConfig,
    SaCcrNettingSetConfig,
    "SaCcrNettingSetConfig",
    module = "finstack_quant.margin._regulatory.saccr",
    validate
);
py_getters!(PySaCcrNettingSetConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.netting_set_id")]
    netting_set_id -> PyNettingSetId = PyNettingSetId {
        inner: s.inner.netting_set_id.clone(),
    };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.is_margined")]
    is_margined -> bool = s.inner.is_margined;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.collateral")]
    collateral -> f64 = s.inner.collateral;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.threshold")]
    threshold -> f64 = s.inner.threshold;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.mta")]
    mta -> f64 = s.inner.mta;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.nica")]
    nica -> f64 = s.inner.nica;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.mpor_days")]
    mpor_days -> u32 = s.inner.mpor_days;
});

#[pymethods]
impl PySaCcrNettingSetConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.unmargined")]
    #[staticmethod]
    #[pyo3(signature = (netting_set_id, collateral, as_of))]
    fn unmargined(
        netting_set_id: &Bound<'_, PyAny>,
        collateral: f64,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let inner = SaCcrNettingSetConfig::unmargined(
            extract_netting_set_id(netting_set_id)?,
            collateral,
            py_to_date(as_of)?,
        );
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.margined")]
    #[staticmethod]
    #[pyo3(signature = (netting_set_id, collateral, threshold, mta, nica, mpor_days, as_of))]
    fn margined(
        netting_set_id: &Bound<'_, PyAny>,
        collateral: f64,
        threshold: f64,
        mta: f64,
        nica: f64,
        mpor_days: u32,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let inner = SaCcrNettingSetConfig::margined(
            extract_netting_set_id(netting_set_id)?,
            collateral,
            threshold,
            mta,
            nica,
            mpor_days,
            py_to_date(as_of)?,
        );
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrNettingSetConfig.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    fn __repr__(&self) -> String {
        format!(
            "SaCcrNettingSetConfig(netting_set_id={}, as_of={}, is_margined={}, collateral={:.2}, threshold={:.2}, mta={:.2}, nica={:.2}, mpor_days={})",
            self.inner.netting_set_id,
            self.inner.as_of,
            py_bool(self.inner.is_margined),
            self.inner.collateral,
            self.inner.threshold,
            self.inner.mta,
            self.inner.nica,
            self.inner.mpor_days,
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrEngine")]
#[pyclass(
    name = "SaCcrEngine",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
pub struct PySaCcrEngine {
    inner: SaCcrEngine,
}

py_getters!(PySaCcrEngine |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrEngine.alpha")]
    alpha -> f64 = s.inner.alpha();
});

#[pymethods]
impl PySaCcrEngine {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrEngine.__init__")]
    #[new]
    #[pyo3(signature = (alpha = None))]
    fn new(alpha: Option<f64>) -> PyResult<Self> {
        let inner = match alpha {
            Some(a) => SaCcrEngine::with_alpha(a).map_err(core_to_py)?,
            None => SaCcrEngine::default(),
        };
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "SaCcrEngine.calculate_ead")]
    fn calculate_ead(
        &self,
        py: Python<'_>,
        trades: Vec<PyRef<'_, PySaCcrTrade>>,
        config: &PySaCcrNettingSetConfig,
    ) -> PyResult<PyEadResult> {
        let trade_vec: Vec<SaCcrTrade> = trades.iter().map(|t| t.inner.clone()).collect();
        let result = py
            .detach(|| self.inner.calculate_ead(&trade_vec, &config.inner))
            .map_err(core_to_py)?;
        Ok(PyEadResult::from_inner(result))
    }

    fn __repr__(&self) -> String {
        format!("SaCcrEngine(alpha={})", self.inner.alpha())
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult")]
#[pyclass(
    name = "EadResult",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyEadResult {
    inner: EadResult,
}

impl PyEadResult {
    fn from_inner(inner: EadResult) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyEadResult,
    EadResult,
    "EadResult",
    module = "finstack_quant.margin._regulatory.saccr"
);
py_getters!(PyEadResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.ead")]
    ead -> f64 = s.inner.ead;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.rc")]
    rc -> f64 = s.inner.rc;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.pfe")]
    pfe -> f64 = s.inner.pfe;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.multiplier")]
    multiplier -> f64 = s.inner.multiplier;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.add_on_aggregate")]
    add_on_aggregate -> f64 = s.inner.add_on_aggregate;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.alpha")]
    alpha -> f64 = s.inner.alpha;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.maturity_factor")]
    maturity_factor -> f64 = s.inner.maturity_factor;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.add_on_by_asset_class")]
    add_on_by_asset_class -> PyResult<BTreeMap<String, f64>> = s
        .inner
        .add_on_by_asset_class
        .iter()
        .map(|(ac, v)| Ok((label(ac)?, *v)))
        .collect();
});

#[pymethods]
impl PyEadResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.to_add_on_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_add_on_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_add_on_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "EadResult(ead={:.2}, rc={:.2}, pfe={:.2}, alpha={:.2})",
            self.inner.ead, self.inner.rc, self.inner.pfe, self.inner.alpha
        )
    }
}

impl PyEadResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyEadResult,
    "EadResult",
    module = "finstack_quant.margin._regulatory.saccr"
);
