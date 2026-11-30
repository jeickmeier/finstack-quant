//! IFRS 9 staging enum, flags, configuration, and classification bindings.

use super::model::PyExposure;
use crate::bindings::dataframe_utils::extract_real_f64;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{label_enum, py_getters, py_py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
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
}

py_getters!(PyStage("Stage", module = "finstack_quant.statements_analytics._ecl.staging") |s| {
    value -> PyResult<String> = label(&s.inner);
});

impl PyStage {
    pub(super) fn from_inner<'py>(
        py: Python<'py>,
        inner: rust_ecl::Stage,
    ) -> PyResult<Bound<'py, Self>> {
        let name = Self { inner }.variant_name()?;
        Ok(py.get_type::<Self>().getattr(name)?.cast_into()?)
    }
}

crate::bindings::macros::typed_or_label!(
    pub(crate) fn extract_stage -> rust_ecl::Stage,
    PyStage,
    "a Stage or one of 'stage1', 'stage2', 'stage3'",
    |label| parse_label(label, "stage")
);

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

serde_repr!(PyQualitativeFlags, "QualitativeFlags", field_order);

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
}

py_getters!(PyQualitativeFlags("QualitativeFlags", module = "finstack_quant.statements_analytics._ecl.staging") |s| {
    watchlist -> bool = s.inner.watchlist;
    forbearance -> bool = s.inner.forbearance;
    adverse_conditions -> bool = s.inner.adverse_conditions;
    custom -> Vec<String> = s.inner.custom.clone();
    bankruptcy -> bool = s.inner.bankruptcy;
    distressed_modification -> bool = s.inner.distressed_modification;
    cross_default -> bool = s.inner.cross_default;
    other_default_evidence -> Vec<String> = s.inner.other_default_evidence.clone();
    active_flags -> Vec<String> = s.inner.active_flags();
    active_default_evidence -> Vec<String> = s.inner.active_default_evidence();
});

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
}

py_getters!(PyStagingConfig("StagingConfig", module = "finstack_quant.statements_analytics._ecl.staging") |s| {
    pd_delta_absolute -> f64 = s.inner.pd_delta_absolute;
    pd_delta_relative -> Option<f64> = s.inner.pd_delta_relative;
    rating_downgrade_notches -> u32 = s.inner.rating_downgrade_notches;
    rating_scale_labels -> Option<Vec<String>> = s.inner.rating_scale_labels.clone();
    dpd_stage2_threshold -> u32 = s.inner.dpd_stage2_threshold;
    dpd_stage3_threshold -> u32 = s.inner.dpd_stage3_threshold;
    qualitative_triggers_enabled -> bool = s.inner.qualitative_triggers_enabled;
    stage3_qualitative_triggers_enabled -> bool = s.inner.stage3_qualitative_triggers_enabled;
    cure_periods_stage2_to_1 -> u32 = s.inner.cure_periods_stage2_to_1;
    cure_periods_stage3_to_2 -> u32 = s.inner.cure_periods_stage3_to_2;
});

serde_repr!(PyStagingConfig, "StagingConfig", field_order);
wire_methods!(
    PyStagingConfig,
    rust_ecl::StagingConfig,
    "StagingConfig",
    module = "finstack_quant.statements_analytics._ecl.staging",
    validate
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

py_getters!(PyStageResult("StageResult", module = "finstack_quant.statements_analytics._ecl.staging") |s| {
    triggers -> Vec<String> = s.inner.triggers.iter().map(ToString::to_string).collect();
    cured -> bool = s.inner.cured;
});

py_py_getters!(PyStageResult("StageResult", module = "finstack_quant.statements_analytics._ecl.staging") |s, py, 'py| {
    stage -> PyResult<Bound<'py, PyStage>> = PyStage::from_inner(py, s.inner.stage);
});

serde_repr!(PyStageResult, "StageResult");

wire_methods!(
    PyStageResult,
    rust_ecl::StageResult,
    "StageResult",
    module = "finstack_quant.statements_analytics._ecl.staging"
);

fn staging_config(config: Option<&PyStagingConfig>) -> rust_ecl::StagingConfig {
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
