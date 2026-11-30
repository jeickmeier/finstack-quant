//! SA-CCR counterparty credit risk EAD Python bindings.

use super::super::frame::{opt_date, opt_str, records, req_bool, req_date, req_f64, req_str};
use super::super::types::{PyNettingSetId, extract_netting_set_id};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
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

serde_repr!(PySaCcrTrade, "SaCcrTrade");
wire_methods!(
    PySaCcrTrade,
    SaCcrTrade,
    "SaCcrTrade",
    module = "finstack_quant.margin._regulatory.saccr",
    validate
);
py_getters!(PySaCcrTrade("SaCcrTrade", module = "finstack_quant.margin._regulatory.saccr") |s| {
    trade_id -> &str = &s.inner.trade_id;
    underlier -> &str = &s.inner.underlier;
    hedging_set -> &str = &s.inner.hedging_set;
    asset_class -> PyResult<String> = label(&s.inner.asset_class);
    supervisory_category -> PyResult<Option<String>> = s.inner.supervisory_category.as_ref().map(label).transpose();
    notional -> f64 = s.inner.notional;
    direction -> f64 = s.inner.direction;
    supervisory_delta -> f64 = s.inner.supervisory_delta;
    mtm -> f64 = s.inner.mtm;
    is_option -> bool = s.inner.is_option;
    option_type -> PyResult<Option<String>> = s.inner.option_type.as_ref().map(label).transpose();
});
py_py_getters!(PySaCcrTrade("SaCcrTrade", module = "finstack_quant.margin._regulatory.saccr") |s, py, 'py| {
    option_maturity_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .option_maturity_date
        .map(|date| date_to_py(py, date))
        .transpose();
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    end_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end_date);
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
py_getters!(PySaCcrNettingSetConfig("SaCcrNettingSetConfig", module = "finstack_quant.margin._regulatory.saccr") |s| {
    netting_set_id -> PyNettingSetId = PyNettingSetId {
        inner: s.inner.netting_set_id.clone(),
    };
    is_margined -> bool = s.inner.is_margined;
    collateral -> f64 = s.inner.collateral;
    threshold -> f64 = s.inner.threshold;
    mta -> f64 = s.inner.mta;
    nica -> f64 = s.inner.nica;
    mpor_days -> u32 = s.inner.mpor_days;
});
py_py_getters!(PySaCcrNettingSetConfig("SaCcrNettingSetConfig", module = "finstack_quant.margin._regulatory.saccr") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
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

py_getters!(PySaCcrEngine("SaCcrEngine", module = "finstack_quant.margin._regulatory.saccr") |s| {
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

serde_repr!(PyEadResult, "EadResult");
wire_methods!(
    PyEadResult,
    EadResult,
    "EadResult",
    module = "finstack_quant.margin._regulatory.saccr"
);
py_getters!(PyEadResult("EadResult", module = "finstack_quant.margin._regulatory.saccr") |s| {
    ead -> f64 = s.inner.ead;
    rc -> f64 = s.inner.rc;
    pfe -> f64 = s.inner.pfe;
    multiplier -> f64 = s.inner.multiplier;
    add_on_aggregate -> f64 = s.inner.add_on_aggregate;
    alpha -> f64 = s.inner.alpha;
    maturity_factor -> f64 = s.inner.maturity_factor;
    add_on_by_asset_class -> PyResult<BTreeMap<String, f64>> = s
        .inner
        .add_on_by_asset_class
        .iter()
        .map(|(ac, v)| Ok((label(ac)?, *v)))
        .collect();
});
serde_getters!(
    PyEadResult(
        "EadResult",
        module = "finstack_quant.margin._regulatory.saccr"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);

#[pymethods]
impl PyEadResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.saccr", "EadResult.to_add_on_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_add_on_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_add_on_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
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
