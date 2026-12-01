//! Python enum wrappers for feature transform operation selectors.

use crate::bindings::macros::{label_enum, py_getters};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_features::{CrossSectionalOp, PairwiseOp, TimeSeriesOp};
use pyo3::prelude::*;

/// Define an operation wrapper and its domain-specific metadata.
macro_rules! feature_operation {
    ($py_type:ident, $rust_type:ident, $name:literal) => {
        #[doc = pydoc!("finstack_quant.features._ops", $name)]
        #[pyclass(
            name = $name,
            module = "finstack_quant.features",
            frozen,
            eq,
            hash,
            skip_from_py_object
        )]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct $py_type {
            /// Inner operation.
            pub(crate) inner: $rust_type,
        }

        label_enum!(
            $py_type,
            $name,
            module = "finstack_quant.features._ops",
            members = $rust_type::ALL,
            label = |operation| operation.name(),
            new(name) => name.parse::<$rust_type>().map_err(core_to_py)
        );

        py_getters!($py_type |operation| {
            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".name"))]
            name -> String = operation.inner.name();

            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".param_keys"))]
            param_keys -> Vec<&'static str> = operation.inner.param_keys().to_vec();
        });

        #[pymethods]
        impl $py_type {
            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".values"))]
            #[staticmethod]
            #[pyo3(text_signature = "()")]
            fn values() -> Vec<String> {
                $rust_type::values()
            }
        }
    };
}

feature_operation!(PyTimeSeriesOp, TimeSeriesOp, "TimeSeriesOp");
feature_operation!(PyCrossSectionalOp, CrossSectionalOp, "CrossSectionalOp");
feature_operation!(PyPairwiseOp, PairwiseOp, "PairwiseOp");
