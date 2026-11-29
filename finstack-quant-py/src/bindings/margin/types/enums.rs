//! Margin methodology, tenor, call type, clearing, asset class, and netting-set bindings.

use crate::bindings::macros::{label_enum, py_getters, typed_or_label, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult")]
#[pyclass(
    name = "ImCollateralResult",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyImCollateralResult {
    pub(crate) inner: fm::types::ImCollateralResult,
}

crate::bindings::macros::serde_repr!(PyImCollateralResult, "ImCollateralResult");
wire_methods!(
    PyImCollateralResult,
    fm::types::ImCollateralResult,
    "ImCollateralResult",
    module = "finstack_quant.margin._types.enums"
);

py_getters!(PyImCollateralResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.gross_initial_margin")]
    gross_initial_margin -> f64 = s.inner.gross_initial_margin.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.required_collateral")]
    required_collateral -> f64 = s.inner.required_collateral.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.current_collateral")]
    current_collateral -> f64 = s.inner.current_collateral.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.transfer")]
    transfer -> f64 = s.inner.transfer.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.currency")]
    currency -> String = s.inner.gross_initial_margin.currency().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult.segregated")]
    segregated -> bool = s.inner.segregated;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImMethodology")]
#[pyclass(
    name = "ImMethodology",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyImMethodology {
    pub(crate) inner: fm::types::ImMethodology,
}

label_enum!(
    PyImMethodology,
    fm::types::ImMethodology,
    "ImMethodology",
    module = "finstack_quant.margin._types.enums",
    variants = static_methods,
    label = |inner| Ok(inner.to_string()),
    repr = |inner, _name| Ok(format!("ImMethodology({inner})")),
    from_str(s) => s.parse::<fm::types::ImMethodology>().map_err(crate::errors::value_error),
    {
        haircut => Haircut,
        simm => Simm,
        schedule => Schedule,
        internal_model => InternalModel,
        clearing_house => ClearingHouse,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "MarginTenor")]
#[pyclass(
    name = "MarginTenor",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyMarginTenor {
    pub(crate) inner: fm::types::MarginTenor,
}

label_enum!(
    PyMarginTenor,
    fm::types::MarginTenor,
    "MarginTenor",
    module = "finstack_quant.margin._types.enums",
    variants = static_methods,
    label = |inner| Ok(inner.to_string()),
    repr = |inner, _name| Ok(format!("MarginTenor({inner})")),
    from_str(s) => s.parse::<fm::types::MarginTenor>().map_err(crate::errors::value_error),
    {
        daily => Daily,
        weekly => Weekly,
        monthly => Monthly,
        on_demand => OnDemand,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "MarginCallType")]
#[pyclass(
    name = "MarginCallType",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyMarginCallType {
    pub(crate) inner: fm::types::MarginCallType,
}

label_enum!(
    PyMarginCallType,
    fm::types::MarginCallType,
    "MarginCallType",
    module = "finstack_quant.margin._types.enums",
    variants = static_methods,
    label = |inner| Ok(inner.to_string()),
    repr = |inner, _name| Ok(format!("MarginCallType({inner})")),
    from_str(s) => s.parse::<fm::types::MarginCallType>().map_err(crate::errors::value_error),
    {
        initial_margin => InitialMargin,
        variation_margin_post => VariationMarginPost,
        variation_margin_collect => VariationMarginCollect,
        top_up => TopUp,
        substitution => Substitution,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus")]
#[pyclass(
    name = "ClearingStatus",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyClearingStatus {
    pub(crate) inner: fm::types::ClearingStatus,
}

crate::bindings::macros::wire_methods!(
    PyClearingStatus,
    fm::types::ClearingStatus,
    "ClearingStatus",
    module = "finstack_quant.margin._types.enums"
);

py_getters!(PyClearingStatus |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus.is_bilateral")]
    is_bilateral -> bool = matches!(s.inner, fm::types::ClearingStatus::Bilateral);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus.is_cleared")]
    is_cleared -> bool = matches!(s.inner, fm::types::ClearingStatus::Cleared { .. });
});

#[pymethods]
impl PyClearingStatus {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus.bilateral")]
    #[staticmethod]
    fn bilateral() -> Self {
        Self {
            inner: fm::types::ClearingStatus::Bilateral,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus.cleared")]
    #[staticmethod]
    fn cleared(ccp: &str) -> Self {
        Self {
            inner: fm::types::ClearingStatus::Cleared {
                ccp: ccp.to_string(),
            },
        }
    }

    fn __repr__(&self) -> String {
        format!("ClearingStatus({})", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "CollateralAssetClass")]
#[pyclass(
    name = "CollateralAssetClass",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyCollateralAssetClass {
    pub(crate) inner: fm::types::CollateralAssetClass,
}

label_enum!(
    PyCollateralAssetClass,
    fm::types::CollateralAssetClass,
    "CollateralAssetClass",
    module = "finstack_quant.margin._types.enums",
    variants = static_methods,
    label = |inner| Ok(inner.to_string()),
    repr = |inner, _name| Ok(format!("CollateralAssetClass({inner})")),
    from_str(s) => s.parse::<fm::types::CollateralAssetClass>().map_err(crate::errors::value_error),
    {
        cash => Cash,
        government_bonds => GovernmentBonds,
        agency_bonds => AgencyBonds,
        covered_bonds => CoveredBonds,
        corporate_bonds => CorporateBonds,
        equity => Equity,
        gold => Gold,
        mutual_funds => MutualFunds,
    }
);

#[pymethods]
impl PyCollateralAssetClass {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "CollateralAssetClass.standard_haircut")]
    fn standard_haircut(&self) -> PyResult<f64> {
        self.inner.standard_haircut().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "CollateralAssetClass.fx_addon")]
    fn fx_addon(&self) -> PyResult<f64> {
        self.inner.fx_addon().map_err(core_to_py)
    }
}

typed_or_label!(
    pub(crate) fn extract_asset_class -> fm::types::CollateralAssetClass,
    PyCollateralAssetClass,
    "a CollateralAssetClass or its lower-case wire label",
    |label| label.parse().map_err(crate::errors::value_error)
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId")]
#[pyclass(
    name = "NettingSetId",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyNettingSetId {
    pub(crate) inner: fm::types::NettingSetId,
}

wire_methods!(
    PyNettingSetId,
    fm::types::NettingSetId,
    "NettingSetId",
    module = "finstack_quant.margin._types.enums"
);
py_getters!(PyNettingSetId |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.counterparty_id")]
    counterparty_id -> &str = s.inner.counterparty_id();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.csa_id")]
    csa_id -> Option<&str> = s.inner.csa_id();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.ccp_id")]
    ccp_id -> Option<&str> = s.inner.ccp_id();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.is_cleared")]
    is_cleared -> bool = s.inner.is_cleared();
});

#[pymethods]
impl PyNettingSetId {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.bilateral")]
    #[staticmethod]
    fn bilateral(counterparty_id: &str, csa_id: &str) -> Self {
        Self {
            inner: fm::types::NettingSetId::bilateral(counterparty_id, csa_id),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.cleared")]
    #[staticmethod]
    fn cleared(ccp_id: &str) -> Self {
        Self {
            inner: fm::types::NettingSetId::cleared(ccp_id),
        }
    }

    fn __repr__(&self) -> String {
        format!("NettingSetId({})", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

/// Parse a ``NettingSetId`` argument.
pub(crate) fn extract_netting_set_id(obj: &Bound<'_, PyAny>) -> PyResult<fm::types::NettingSetId> {
    obj.cast::<PyNettingSetId>()
        .map(|wrapped| wrapped.borrow().inner.clone())
        .map_err(|_| {
            crate::errors::type_error(format!(
                "expected a NettingSetId (NettingSetId.bilateral(...) or \
                 NettingSetId.cleared(...)), got {}",
                obj.get_type()
                    .name()
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            ))
        })
}
