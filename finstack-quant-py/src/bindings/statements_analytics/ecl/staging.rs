//! IFRS 9 staging enum, flags, configuration, and classification bindings.

use super::model::PyExposure;
use crate::bindings::dataframe_utils::extract_real_f64;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{label_enum, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::repr_support::py_bool;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis as rust_ecl;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.statements_analytics._ecl.staging", "Stage")]
#[pyclass(
    name = "Stage",
    module = "finstack_quant.statements_analytics",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyStage {
    pub(crate) inner: rust_ecl::Stage,
}

label_enum!(
    PyStage,
    rust_ecl::Stage,
    "Stage",
    module = "finstack_quant.statements_analytics._ecl.staging",
    variants = constants,
    repr = |_inner, name| Ok(format!("Stage.{name}")),
    {
        STAGE_1 as "Stage1" => Stage1,
        STAGE_2 as "Stage2" => Stage2,
        STAGE_3 as "Stage3" => Stage3,
    }
);

#[pymethods]
impl PyStage {
    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.staging", "Stage.from_str")]
    #[staticmethod]
    fn from_str<'py>(py: Python<'py>, value: &str) -> PyResult<Bound<'py, Self>> {
        Self::from_inner(py, parse_label(value, "stage")?)
    }

    #[doc = pydoc!("finstack_quant.statements_analytics._ecl.staging", "Stage.value")]
    #[getter]
    fn value(&self) -> PyResult<String> {
        label(&self.inner)
    }
}

impl PyStage {
    pub(super) fn from_inner<'py>(
        py: Python<'py>,
        inner: rust_ecl::Stage,
    ) -> PyResult<Bound<'py, Self>> {
        let name = Self { inner }.variant_name()?;
        Ok(py.get_type::<Self>().getattr(name)?.cast_into()?)
    }
}

/// Extract a stage from a `Stage` object or its serde name.
pub(crate) fn extract_stage(obj: &Bound<'_, PyAny>) -> PyResult<rust_ecl::Stage> {
    if let Ok(stage) = obj.extract::<PyStage>() {
        return Ok(stage.inner);
    }
    let label: String = obj.extract().map_err(|_| {
        crate::errors::value_error(
            "stage must be a Stage or one of 'stage1', 'stage2', 'stage3'".to_string(),
        )
    })?;
    parse_label(&label, "stage")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags")]
#[pyclass(
    name = "QualitativeFlags",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyQualitativeFlags {
    pub(crate) inner: rust_ecl::QualitativeFlags,
}

crate::bindings::macros::serde_repr!(PyQualitativeFlags, "QualitativeFlags", field_order);

#[pymethods]
impl PyQualitativeFlags {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, watchlist=False, forbearance=False, adverse_conditions=False, custom=[], bankruptcy=False, distressed_modification=False, cross_default=False, other_default_evidence=[])"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: rust_ecl::QualitativeFlags =
            crate::bindings::module_utils::fields_from_py(py, fields, "QualitativeFlags")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.watchlist")]
    #[getter]
    fn watchlist(&self) -> bool {
        self.inner.watchlist
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.forbearance")]
    #[getter]
    fn forbearance(&self) -> bool {
        self.inner.forbearance
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.adverse_conditions")]
    #[getter]
    fn adverse_conditions(&self) -> bool {
        self.inner.adverse_conditions
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.custom")]
    #[getter]
    fn custom(&self) -> Vec<String> {
        self.inner.custom.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.bankruptcy")]
    #[getter]
    fn bankruptcy(&self) -> bool {
        self.inner.bankruptcy
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.distressed_modification")]
    #[getter]
    fn distressed_modification(&self) -> bool {
        self.inner.distressed_modification
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.cross_default")]
    #[getter]
    fn cross_default(&self) -> bool {
        self.inner.cross_default
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.other_default_evidence")]
    #[getter]
    fn other_default_evidence(&self) -> Vec<String> {
        self.inner.other_default_evidence.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.active_flags")]
    #[getter]
    fn active_flags(&self) -> Vec<String> {
        self.inner.active_flags()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "QualitativeFlags.active_default_evidence")]
    #[getter]
    fn active_default_evidence(&self) -> Vec<String> {
        self.inner.active_default_evidence()
    }
}

wire_methods!(
    PyQualitativeFlags,
    rust_ecl::QualitativeFlags,
    "QualitativeFlags",
    module = "finstack_quant.statements_analytics._ecl.staging"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig")]
#[pyclass(
    name = "StagingConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyStagingConfig {
    pub(crate) inner: rust_ecl::StagingConfig,
}

#[pymethods]
impl PyStagingConfig {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, pd_delta_absolute=0.01, pd_delta_relative=2.0, rating_downgrade_notches=3, rating_scale_labels=None, dpd_stage2_threshold=30, dpd_stage3_threshold=90, qualitative_triggers_enabled=True, stage3_qualitative_triggers_enabled=True, cure_periods_stage2_to_1=3, cure_periods_stage3_to_2=12)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: rust_ecl::StagingConfig =
            crate::bindings::module_utils::fields_from_py(py, fields, "StagingConfig")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.pd_delta_absolute")]
    #[getter]
    fn pd_delta_absolute(&self) -> f64 {
        self.inner.pd_delta_absolute
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.pd_delta_relative")]
    #[getter]
    fn pd_delta_relative(&self) -> Option<f64> {
        self.inner.pd_delta_relative
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.rating_downgrade_notches")]
    #[getter]
    fn rating_downgrade_notches(&self) -> u32 {
        self.inner.rating_downgrade_notches
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.rating_scale_labels")]
    #[getter]
    fn rating_scale_labels(&self) -> Option<Vec<String>> {
        self.inner.rating_scale_labels.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.dpd_stage2_threshold")]
    #[getter]
    fn dpd_stage2_threshold(&self) -> u32 {
        self.inner.dpd_stage2_threshold
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.dpd_stage3_threshold")]
    #[getter]
    fn dpd_stage3_threshold(&self) -> u32 {
        self.inner.dpd_stage3_threshold
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.qualitative_triggers_enabled")]
    #[getter]
    fn qualitative_triggers_enabled(&self) -> bool {
        self.inner.qualitative_triggers_enabled
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.stage3_qualitative_triggers_enabled")]
    #[getter]
    fn stage3_qualitative_triggers_enabled(&self) -> bool {
        self.inner.stage3_qualitative_triggers_enabled
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.cure_periods_stage2_to_1")]
    #[getter]
    fn cure_periods_stage2_to_1(&self) -> u32 {
        self.inner.cure_periods_stage2_to_1
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StagingConfig.cure_periods_stage3_to_2")]
    #[getter]
    fn cure_periods_stage3_to_2(&self) -> u32 {
        self.inner.cure_periods_stage3_to_2
    }
}

impl PyStagingConfig {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            self.inner.validate().map_err(core_to_py)?;
            serde_json::to_string(&self.inner)
                .map_err(|e| crate::errors::serde_json_to_py(e, "StagingConfig"))
        })
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| {
            let inner: rust_ecl::StagingConfig = serde_json::from_str(json)
                .map_err(|e| crate::errors::serde_json_to_py(e, "invalid StagingConfig JSON"))?;
            inner.validate().map_err(core_to_py)?;
            Ok(Self { inner })
        })
    }
}

crate::bindings::macros::serde_repr!(PyStagingConfig, "StagingConfig", field_order);
wire_methods!(
    PyStagingConfig,
    "StagingConfig",
    module = "finstack_quant.statements_analytics._ecl.staging",
    encode = encode_json,
    decode = decode_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StageResult")]
#[pyclass(
    name = "StageResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyStageResult {
    pub(crate) inner: rust_ecl::StageResult,
}

#[pymethods]
impl PyStageResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StageResult.stage")]
    #[getter]
    fn stage<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyStage>> {
        PyStage::from_inner(py, self.inner.stage)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StageResult.triggers")]
    #[getter]
    fn triggers(&self) -> Vec<String> {
        self.inner
            .triggers
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "StageResult.cured")]
    #[getter]
    fn cured(&self) -> bool {
        self.inner.cured
    }

    fn __repr__(&self) -> String {
        format!(
            "StageResult(stage=Stage.{:?}, triggers={:?}, cured={})",
            self.inner.stage,
            self.triggers(),
            py_bool(self.inner.cured)
        )
    }
}

wire_methods!(
    PyStageResult,
    rust_ecl::StageResult,
    "StageResult",
    module = "finstack_quant.statements_analytics._ecl.staging"
);

pub(super) fn staging_config(config: Option<&PyStagingConfig>) -> rust_ecl::StagingConfig {
    config.map_or_else(rust_ecl::StagingConfig::default, |c| c.inner.clone())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._ecl.staging", "classify_stage")]
#[pyfunction]
#[pyo3(signature = (exposure, current_pd, origination_pd, config=None))]
pub(super) fn classify_stage(
    exposure: &PyExposure,
    current_pd: &Bound<'_, PyAny>,
    origination_pd: &Bound<'_, PyAny>,
    config: Option<&PyStagingConfig>,
) -> PyResult<PyStageResult> {
    let inner = rust_ecl::classify_stage(
        &exposure.inner,
        extract_real_f64(current_pd, "current_pd")?,
        extract_real_f64(origination_pd, "origination_pd")?,
        &staging_config(config),
    )
    .map_err(core_to_py)?;
    Ok(PyStageResult { inner })
}
