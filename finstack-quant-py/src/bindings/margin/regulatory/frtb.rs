//! FRTB Sensitivity-Based Approach (SBA) Python bindings.

use super::super::frame::sensitivity_rows;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::module_utils::parse_currency;
use crate::errors::core_to_py;
use finstack_quant_margin::regulatory::frtb::{
    CorrelationScenario, DrcPosition, FrtbRiskClass, FrtbSbaEngine, FrtbSbaResult,
    FrtbSensitivities,
};
use pyo3::prelude::*;
use std::collections::BTreeMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities")]
#[pyclass(
    name = "FrtbSensitivities",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFrtbSensitivities {
    pub(crate) inner: FrtbSensitivities,
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "DrcPosition")]
#[pyclass(
    name = "DrcPosition",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
pub(crate) struct PyDrcPosition {
    inner: DrcPosition,
}

crate::bindings::macros::serde_repr!(PyDrcPosition, "DrcPosition");
crate::bindings::macros::wire_methods!(
    PyDrcPosition,
    DrcPosition,
    "DrcPosition",
    module = "finstack_quant.margin._regulatory.frtb",
    validate,
    to_dict
);

#[pymethods]
impl PyDrcPosition {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "DrcPosition.__init__")]
    #[new]
    #[pyo3(signature = (**fields))]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: DrcPosition =
            crate::bindings::module_utils::fields_from_py(py, fields, "DRC position")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

impl PyFrtbSensitivities {
    pub(crate) fn from_inner(inner: FrtbSensitivities) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyFrtbSensitivities,
    FrtbSensitivities,
    "FrtbSensitivities",
    module = "finstack_quant.margin._regulatory.frtb"
);
py_getters!(PyFrtbSensitivities |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.base_currency")]
    base_currency -> String = s.inner.base_currency.to_string();
});

macro_rules! frtb_adders {
    (
        ccy_amount: [ $( $ca_fn:ident ),+ $(,)? ],
        delta5: [ $( $d5_fn:ident($d5_id:ident) ),+ $(,)? ],
        vega4: [ $( $v4_fn:ident($v4_id:ident) ),+ $(,)? ],
        cvr4: [ $( $c4_fn:ident($c4_id:ident) ),+ $(,)? ],
        eq3: [ $( $e3_fn:ident ),+ $(,)? ],
    ) => {
        #[pymethods]
        impl PyFrtbSensitivities {
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.margin._regulatory.frtb",
                    concat!("FrtbSensitivities.", stringify!($ca_fn))
                )]
                #[pyo3(signature = (currency, amount))]
                fn $ca_fn(&mut self, currency: &str, amount: f64) -> PyResult<()> {
                    let ccy = parse_currency(currency)?;
                    self.inner.$ca_fn(ccy, amount);
                    Ok(())
                }
            )+
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.margin._regulatory.frtb",
                    concat!("FrtbSensitivities.", stringify!($d5_fn))
                )]
                #[pyo3(signature = ($d5_id, bucket, tenor, basis, amount))]
                fn $d5_fn(&mut self, $d5_id: &str, bucket: u8, tenor: &str, basis: &str, amount: f64) {
                    self.inner.$d5_fn($d5_id, bucket, tenor, basis, amount);
                }
            )+
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.margin._regulatory.frtb",
                    concat!("FrtbSensitivities.", stringify!($v4_fn))
                )]
                #[pyo3(signature = ($v4_id, bucket, maturity, amount))]
                fn $v4_fn(&mut self, $v4_id: &str, bucket: u8, maturity: &str, amount: f64) {
                    self.inner.$v4_fn($v4_id, bucket, maturity, amount);
                }
            )+
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.margin._regulatory.frtb",
                    concat!("FrtbSensitivities.", stringify!($c4_fn))
                )]
                #[pyo3(signature = ($c4_id, bucket, cvr_up, cvr_down))]
                fn $c4_fn(&mut self, $c4_id: &str, bucket: u8, cvr_up: f64, cvr_down: f64) {
                    self.inner.$c4_fn($c4_id, bucket, cvr_up, cvr_down);
                }
            )+
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.margin._regulatory.frtb",
                    concat!("FrtbSensitivities.", stringify!($e3_fn))
                )]
                #[pyo3(signature = (underlier, bucket, amount))]
                fn $e3_fn(&mut self, underlier: &str, bucket: u8, amount: f64) {
                    self.inner.$e3_fn(underlier, bucket, amount);
                }
            )+
        }
    };
}

frtb_adders!(
    ccy_amount: [
        add_girr_inflation_delta,
        add_girr_xccy_basis_delta,
    ],
    delta5: [
        add_csr_nonsec_delta(issuer),
        add_csr_sec_ctp_delta(tranche),
        add_csr_sec_nonctp_delta(tranche),
        add_commodity_delta(name),
    ],
    vega4: [
        add_csr_nonsec_vega(issuer),
        add_csr_sec_ctp_vega(tranche),
        add_csr_sec_nonctp_vega(tranche),
        add_commodity_vega(name),
        add_equity_vega(underlier),
    ],
    cvr4: [
        add_csr_nonsec_curvature(issuer),
        add_csr_sec_ctp_curvature(tranche),
        add_csr_sec_nonctp_curvature(tranche),
        add_commodity_curvature(name),
        add_equity_curvature(underlier),
    ],
    eq3: [
        add_equity_delta,
        add_equity_repo_delta,
    ],
);

#[pymethods]
impl PyFrtbSensitivities {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.__init__")]
    #[new]
    #[pyo3(signature = (base_currency))]
    fn new(base_currency: &str) -> PyResult<Self> {
        let ccy = parse_currency(base_currency)?;
        Ok(Self {
            inner: FrtbSensitivities::new(ccy),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.from_dataframe")]
    #[staticmethod]
    #[pyo3(signature = (frame, base_currency))]
    fn from_dataframe(frame: &Bound<'_, PyAny>, base_currency: &str) -> PyResult<Self> {
        let inner =
            FrtbSensitivities::from_rows(parse_currency(base_currency)?, &sensitivity_rows(frame)?)
                .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_girr_delta")]
    #[pyo3(signature = (currency, curve_id, tenor, amount))]
    fn add_girr_delta(
        &mut self,
        currency: &str,
        curve_id: &str,
        tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_girr_delta(parse_currency(currency)?, curve_id, tenor, amount)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_fx_delta")]
    #[pyo3(signature = (ccy1, ccy2, amount))]
    fn add_fx_delta(&mut self, ccy1: &str, ccy2: &str, amount: f64) -> PyResult<()> {
        let c1 = parse_currency(ccy1)?;
        let c2 = parse_currency(ccy2)?;
        self.inner.add_fx_delta(c1, c2, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_girr_vega")]
    #[pyo3(signature = (currency, option_maturity, underlying_tenor, amount))]
    fn add_girr_vega(
        &mut self,
        currency: &str,
        option_maturity: &str,
        underlying_tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        let ccy = parse_currency(currency)?;
        self.inner
            .add_girr_vega(ccy, option_maturity, underlying_tenor, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_fx_vega")]
    #[pyo3(signature = (ccy1, ccy2, maturity, amount))]
    fn add_fx_vega(&mut self, ccy1: &str, ccy2: &str, maturity: &str, amount: f64) -> PyResult<()> {
        let c1 = parse_currency(ccy1)?;
        let c2 = parse_currency(ccy2)?;
        self.inner.add_fx_vega(c1, c2, maturity, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_girr_curvature")]
    #[pyo3(signature = (currency, cvr_up, cvr_down))]
    fn add_girr_curvature(&mut self, currency: &str, cvr_up: f64, cvr_down: f64) -> PyResult<()> {
        let ccy = parse_currency(currency)?;
        self.inner.add_girr_curvature(ccy, cvr_up, cvr_down);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_fx_curvature")]
    #[pyo3(signature = (ccy1, ccy2, cvr_up, cvr_down))]
    fn add_fx_curvature(
        &mut self,
        ccy1: &str,
        ccy2: &str,
        cvr_up: f64,
        cvr_down: f64,
    ) -> PyResult<()> {
        let c1 = parse_currency(ccy1)?;
        let c2 = parse_currency(ccy2)?;
        self.inner.add_fx_curvature(c1, c2, cvr_up, cvr_down);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_drc_position")]
    #[pyo3(signature = (position))]
    fn add_drc_position(&mut self, position: &Bound<'_, PyAny>) -> PyResult<()> {
        let position: DrcPosition = if let Ok(typed) = position.cast::<PyDrcPosition>() {
            typed.borrow().inner.clone()
        } else {
            crate::bindings::module_utils::py_to_serde(position.py(), position, "position")?
        };
        position.validate().map_err(core_to_py)?;
        self.inner.add_drc_position(position);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSensitivities.add_rrao_position")]
    #[pyo3(signature = (instrument_id, notional, is_exotic))]
    fn add_rrao_position(&mut self, instrument_id: &str, notional: f64, is_exotic: bool) {
        self.inner
            .add_rrao_position(instrument_id, notional, is_exotic);
    }

    fn __repr__(&self) -> String {
        let s = &self.inner;
        let delta = s.girr_delta.len()
            + s.girr_inflation_delta.len()
            + s.girr_xccy_basis_delta.len()
            + s.csr_nonsec_delta.len()
            + s.csr_sec_ctp_delta.len()
            + s.csr_sec_nonctp_delta.len()
            + s.equity_delta.len()
            + s.commodity_delta.len()
            + s.fx_delta.len();
        let vega = s.girr_vega.len()
            + s.csr_nonsec_vega.len()
            + s.csr_sec_ctp_vega.len()
            + s.csr_sec_nonctp_vega.len()
            + s.equity_vega.len()
            + s.commodity_vega.len()
            + s.fx_vega.len();
        let curvature = s.girr_curvature.len()
            + s.csr_nonsec_curvature.len()
            + s.csr_sec_ctp_curvature.len()
            + s.csr_sec_nonctp_curvature.len()
            + s.equity_curvature.len()
            + s.commodity_curvature.len()
            + s.fx_curvature.len();
        format!(
            "FrtbSensitivities(base_currency={}, delta={delta}, vega={vega}, curvature={curvature}, drc={}, rrao={})",
            s.base_currency,
            s.drc_positions.len(),
            s.rrao_exotic_notionals.len(),
        )
    }
}

impl PyFrtbSensitivities {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyFrtbSensitivities,
    "FrtbSensitivities",
    module = "finstack_quant.margin._regulatory.frtb"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaEngine")]
#[pyclass(
    name = "FrtbSbaEngine",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
pub struct PyFrtbSbaEngine {
    inner: FrtbSbaEngine,
}

py_getters!(PyFrtbSbaEngine |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaEngine.scenarios")]
    scenarios -> PyResult<Vec<String>> = s
        .inner
        .scenarios()
        .iter()
        .map(label)
        .collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaEngine.risk_classes")]
    risk_classes -> PyResult<Vec<String>> = s
        .inner
        .risk_classes()
        .iter()
        .map(label)
        .collect();
});

#[pymethods]
impl PyFrtbSbaEngine {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaEngine.__init__")]
    #[new]
    #[pyo3(signature = (scenarios = None, risk_classes = None))]
    fn new(scenarios: Option<Vec<String>>, risk_classes: Option<Vec<String>>) -> PyResult<Self> {
        let scenarios = scenarios
            .map(|labels| {
                labels
                    .iter()
                    .map(|s| parse_label::<CorrelationScenario>(s, "scenario"))
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let risk_classes = risk_classes
            .map(|labels| {
                labels
                    .iter()
                    .map(|s| parse_label::<FrtbRiskClass>(s, "risk_class"))
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let inner = FrtbSbaEngine::with_selection(scenarios, risk_classes).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaEngine.calculate")]
    fn calculate(
        &self,
        py: Python<'_>,
        sensitivities: &PyFrtbSensitivities,
    ) -> PyResult<PyFrtbSbaResult> {
        let result = py
            .detach(|| self.inner.calculate(&sensitivities.inner))
            .map_err(core_to_py)?;
        Ok(PyFrtbSbaResult::from_inner(result))
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "FrtbSbaEngine(scenarios={:?}, risk_classes={:?})",
            self.scenarios()?,
            self.risk_classes()?
        ))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult")]
#[pyclass(
    name = "FrtbSbaResult",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFrtbSbaResult {
    inner: FrtbSbaResult,
}

impl PyFrtbSbaResult {
    fn from_inner(inner: FrtbSbaResult) -> Self {
        Self { inner }
    }

    fn labeled(map: &BTreeMap<FrtbRiskClass, f64>) -> PyResult<BTreeMap<String, f64>> {
        map.iter().map(|(rc, v)| Ok((label(rc)?, *v))).collect()
    }
}

wire_methods!(
    PyFrtbSbaResult,
    FrtbSbaResult,
    "FrtbSbaResult",
    module = "finstack_quant.margin._regulatory.frtb"
);
py_getters!(PyFrtbSbaResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.total")]
    total -> f64 = s.inner.total;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.drc")]
    drc -> f64 = s.inner.drc;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.rrao")]
    rrao -> f64 = s.inner.rrao;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.binding_scenario")]
    binding_scenario -> PyResult<String> = label(&s.inner.binding_scenario);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.delta_by_risk_class")]
    delta_by_risk_class -> PyResult<BTreeMap<String, f64>> = Self::labeled(&s.inner.delta_by_risk_class);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.vega_by_risk_class")]
    vega_by_risk_class -> PyResult<BTreeMap<String, f64>> = Self::labeled(&s.inner.vega_by_risk_class);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.curvature_by_risk_class")]
    curvature_by_risk_class -> PyResult<BTreeMap<String, f64>> = Self::labeled(&s.inner.curvature_by_risk_class);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.scenario_charges")]
    scenario_charges -> PyResult<BTreeMap<String, f64>> = s
        .inner
        .scenario_charges
        .iter()
        .map(|(sc, v)| Ok((label(sc)?, *v)))
        .collect();
});

#[pymethods]
impl PyFrtbSbaResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.scenario_breakdown")]
    #[getter]
    fn scenario_breakdown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.scenario_breakdown)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.to_breakdown_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_breakdown_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_breakdown_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._regulatory.frtb", "FrtbSbaResult.to_scenario_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_scenario_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_scenario_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "FrtbSbaResult(total={:.2}, drc={:.2}, rrao={:.2}, binding_scenario={:?})",
            self.inner.total,
            self.inner.drc,
            self.inner.rrao,
            self.binding_scenario()?
        ))
    }
}

impl PyFrtbSbaResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyFrtbSbaResult,
    "FrtbSbaResult",
    module = "finstack_quant.margin._regulatory.frtb"
);
