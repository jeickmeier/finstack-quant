//! Native parameter objects used by calibration step authoring.

use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::fields_from_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::type_error;
use finstack_quant_calibration::api::schema::{self, StepParams};
use pyo3::prelude::*;
use pyo3::types::PyDict;

macro_rules! define_step_params {
    ($($name:ident => $native:ident, $variant:ident, $py_name:literal, $constructor_doc:literal;)*) => {
        $(
            #[doc = pydoc!("finstack_quant.calibration._step_params", $py_name)]
            #[pyclass(name = $py_name, module = "finstack_quant.calibration", frozen, skip_from_py_object)]
            pub(super) struct $name {
                inner: schema::$native,
            }

            crate::bindings::macros::serde_repr!($name, $py_name);

            #[pymethods]
            impl $name {
                #[doc = pydoc!("finstack_quant.calibration._step_params", $constructor_doc)]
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
                module = "finstack_quant.calibration._step_params",
                to_dict
            );
        )*

        /// Extract the step parameters held by a native params object.
        pub(super) fn extract(value: &Bound<'_, PyAny>) -> PyResult<StepParams> {
            $(
                if let Ok(params) = value.cast::<$name>() {
                    return Ok(StepParams::$variant(params.borrow().inner.clone()));
                }
            )*
            Err(type_error("expected a native calibration step parameter object"))
        }

        pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
            $(module.add_class::<$name>()?;)*
            Ok(())
        }

    }
}

define_step_params! {
    PyDiscountCurveParams => DiscountCurveParams, Discount, "DiscountCurveParams", "DiscountCurveParams.__init__";
    PyForwardCurveParams => ForwardCurveParams, Forward, "ForwardCurveParams", "ForwardCurveParams.__init__";
    PyHazardCurveParams => HazardCurveParams, Hazard, "HazardCurveParams", "HazardCurveParams.__init__";
    PyInflationCurveParams => InflationCurveParams, Inflation, "InflationCurveParams", "InflationCurveParams.__init__";
    PyVolSurfaceParams => VolSurfaceParams, VolSurface, "VolSurfaceParams", "VolSurfaceParams.__init__";
    PySwaptionVolParams => SwaptionVolParams, SwaptionVol, "SwaptionVolParams", "SwaptionVolParams.__init__";
    PyBaseCorrelationParams => BaseCorrelationParams, BaseCorrelation, "BaseCorrelationParams", "BaseCorrelationParams.__init__";
    PyStudentTParams => StudentTParams, StudentT, "StudentTParams", "StudentTParams.__init__";
    PyHullWhiteStepParams => HullWhiteStepParams, HullWhite, "HullWhiteStepParams", "HullWhiteStepParams.__init__";
    PyCapFloorHullWhiteStepParams => CapFloorHullWhiteStepParams, CapFloorHullWhite, "CapFloorHullWhiteStepParams", "CapFloorHullWhiteStepParams.__init__";
    PySviSurfaceParams => SviSurfaceParams, SviSurface, "SviSurfaceParams", "SviSurfaceParams.__init__";
    PyXccyBasisParams => XccyBasisParams, XccyBasis, "XccyBasisParams", "XccyBasisParams.__init__";
    PyParametricCurveParams => ParametricCurveParams, Parametric, "ParametricCurveParams", "ParametricCurveParams.__init__";
}
