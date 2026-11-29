//! Expiry-resolved SIMM curvature input conversion.

use crate::bindings::macros::py_getters;
use crate::errors::core_to_py;
use finstack_quant_margin::types::SimmCurvatureSensitivity;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity")]
#[pyclass(
    name = "SimmCurvatureSensitivity",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySimmCurvatureSensitivity {
    pub(super) inner: SimmCurvatureSensitivity,
}

crate::bindings::macros::serde_repr!(PySimmCurvatureSensitivity, "SimmCurvatureSensitivity");
crate::bindings::macros::wire_methods!(
    PySimmCurvatureSensitivity,
    SimmCurvatureSensitivity,
    "SimmCurvatureSensitivity",
    module = "finstack_quant.margin._im_curvature",
    validate
);

#[pymethods]
impl PySimmCurvatureSensitivity {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.__init__")]
    #[new]
    #[pyo3(signature = (risk_class, bucket, factor, expiry_tenor, volatility_weighted_vega, risk_tenor=None))]
    fn new(
        risk_class: &str,
        bucket: String,
        factor: String,
        expiry_tenor: String,
        volatility_weighted_vega: f64,
        risk_tenor: Option<String>,
    ) -> PyResult<Self> {
        let inner = SimmCurvatureSensitivity {
            risk_class: risk_class.parse().map_err(crate::errors::value_error)?,
            bucket,
            factor,
            risk_tenor,
            expiry_tenor,
            volatility_weighted_vega,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PySimmCurvatureSensitivity |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.bucket")]
    bucket -> &str = &s.inner.bucket;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.factor")]
    factor -> &str = &s.inner.factor;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.risk_tenor")]
    risk_tenor -> Option<&str> = s.inner.risk_tenor.as_deref();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.expiry_tenor")]
    expiry_tenor -> &str = &s.inner.expiry_tenor;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.risk_class")]
    risk_class -> String = s.inner.risk_class.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im_curvature", "SimmCurvatureSensitivity.volatility_weighted_vega")]
    volatility_weighted_vega -> f64 = s.inner.volatility_weighted_vega;
});
