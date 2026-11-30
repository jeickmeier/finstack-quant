//! Native parameter objects used by calibration step authoring.

use crate::bindings::json_bridge::fields_from_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use crate::errors::type_error;
use finstack_quant_calibration::api::schema::{self, StepParams};
use pyo3::prelude::*;
use pyo3::types::PyDict;

macro_rules! define_step_params {
    ($($name:ident => $native:ident, $variant:ident, $py_name:literal;)*) => {
        $(
            #[doc = pydoc!("finstack_quant.calibration._step_params", $py_name)]
            #[pyclass(name = $py_name, module = "finstack_quant.calibration", frozen, skip_from_py_object)]
            pub(super) struct $name {
                inner: schema::$native,
            }

            crate::bindings::macros::serde_repr!($name, $py_name);

            #[pymethods]
            impl $name {
                #[doc = pydoc!("finstack_quant.calibration._step_params", concat!($py_name, ".__init__"))]
                #[new]
                #[pyo3(signature = (**fields))]
                fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
                    fields_from_py(py, fields, $py_name).map(|inner| Self { inner })
                }
            }

            wire_methods!(
                $name,
                schema::$native,
                $py_name,
                module = "finstack_quant.calibration._step_params"
            );
        )*

        /// Extract the step parameters held by a native params object or its tagged wire dict.
        pub(super) fn extract(value: &Bound<'_, PyAny>) -> PyResult<StepParams> {
            $(
                if let Ok(params) = value.cast::<$name>() {
                    return Ok(StepParams::$variant(params.borrow().inner.clone()));
                }
            )*
            if let Ok(dict) = value.cast::<PyDict>() {
                return crate::bindings::json_bridge::py_to_serde(
                    value.py(),
                    dict.as_any(),
                    "StepParams",
                );
            }
            Err(type_error(
                "expected a native calibration step parameter object or a tagged StepParams dict",
            ))
        }

        pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
            $(module.add_class::<$name>()?;)*
            Ok(())
        }

    }
}

define_step_params! {
    PyDiscountCurveParams => DiscountCurveParams, Discount, "DiscountCurveParams";
    PyForwardCurveParams => ForwardCurveParams, Forward, "ForwardCurveParams";
    PyHazardCurveParams => HazardCurveParams, Hazard, "HazardCurveParams";
    PyInflationCurveParams => InflationCurveParams, Inflation, "InflationCurveParams";
    PyVolSurfaceParams => VolSurfaceParams, VolSurface, "VolSurfaceParams";
    PySwaptionVolParams => SwaptionVolParams, SwaptionVol, "SwaptionVolParams";
    PyBaseCorrelationParams => BaseCorrelationParams, BaseCorrelation, "BaseCorrelationParams";
    PyStudentTParams => StudentTParams, StudentT, "StudentTParams";
    PyHullWhiteStepParams => HullWhiteStepParams, HullWhite, "HullWhiteStepParams";
    PyCapFloorHullWhiteStepParams => CapFloorHullWhiteStepParams, CapFloorHullWhite, "CapFloorHullWhiteStepParams";
    PySviSurfaceParams => SviSurfaceParams, SviSurface, "SviSurfaceParams";
    PyXccyBasisParams => XccyBasisParams, XccyBasis, "XccyBasisParams";
    PyParametricCurveParams => ParametricCurveParams, Parametric, "ParametricCurveParams";
}
