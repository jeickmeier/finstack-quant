//! Margin methodology, tenor, call type, clearing, asset class, and netting-set bindings.

use crate::bindings::core::money::PyMoney;
use crate::bindings::macros::{label_enum, py_getters, typed_or_label, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImCollateralResult")]
#[pyclass(name = "ImCollateralResult", module = "finstack_quant.margin", frozen)]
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

py_getters!(PyImCollateralResult("ImCollateralResult", module = "finstack_quant.margin._types.enums") |s| {
    gross_initial_margin -> PyMoney = PyMoney::from_inner(s.inner.gross_initial_margin);
    required_collateral -> PyMoney = PyMoney::from_inner(s.inner.required_collateral);
    current_collateral -> PyMoney = PyMoney::from_inner(s.inner.current_collateral);
    transfer -> PyMoney = PyMoney::from_inner(s.inner.transfer);
    segregated -> bool = s.inner.segregated;
});

crate::bindings::macros::tabular_methods!(
    PyImCollateralResult,
    "ImCollateralResult",
    module = "finstack_quant.margin._types.enums",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ImMethodology")]
#[pyclass(
    name = "ImMethodology",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash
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
    from_name(name) => name.parse::<fm::types::ImMethodology>().map_err(crate::errors::value_error),
    {
        HAIRCUT => Haircut,
        SIMM => Simm,
        SCHEDULE => Schedule,
        CLEARING_HOUSE => ClearingHouse,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "MarginTenor")]
#[pyclass(
    name = "MarginTenor",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash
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
    from_name(name) => name.parse::<fm::types::MarginTenor>().map_err(crate::errors::value_error),
    {
        DAILY => Daily,
        WEEKLY => Weekly,
        MONTHLY => Monthly,
        ON_DEMAND => OnDemand,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "MarginCallType")]
#[pyclass(
    name = "MarginCallType",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash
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
    from_name(name) => name.parse::<fm::types::MarginCallType>().map_err(crate::errors::value_error),
    {
        VARIATION_MARGIN_POST => VariationMarginPost,
        VARIATION_MARGIN_COLLECT => VariationMarginCollect,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus")]
#[pyclass(
    name = "ClearingStatus",
    module = "finstack_quant.margin",
    frozen,
    eq,
    hash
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

py_getters!(PyClearingStatus("ClearingStatus", module = "finstack_quant.margin._types.enums") |s| {
    is_bilateral -> bool = matches!(s.inner, fm::types::ClearingStatus::Bilateral);
    is_cleared -> bool = matches!(s.inner, fm::types::ClearingStatus::Cleared { .. });
    ccp -> Option<&str> = match &s.inner {
        fm::types::ClearingStatus::Cleared { ccp, .. } => Some(ccp.as_str()),
        _ => None,
    };
    clearing_member_id -> Option<&str> = match &s.inner {
        fm::types::ClearingStatus::Cleared { clearing_member_id, .. } => clearing_member_id.as_deref(),
        _ => None,
    };
    account_id -> Option<&str> = match &s.inner {
        fm::types::ClearingStatus::Cleared { account_id, .. } => account_id.as_deref(),
        _ => None,
    };
    service_id -> Option<&str> = match &s.inner {
        fm::types::ClearingStatus::Cleared { service_id, .. } => service_id.as_deref(),
        _ => None,
    };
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
            inner: fm::types::ClearingStatus::cleared(ccp),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "ClearingStatus.cleared_partitioned")]
    #[staticmethod]
    #[pyo3(signature = (ccp, *, clearing_member_id=None, account_id=None, service_id=None))]
    fn cleared_partitioned(
        ccp: &str,
        clearing_member_id: Option<String>,
        account_id: Option<String>,
        service_id: Option<String>,
    ) -> Self {
        Self {
            inner: fm::types::ClearingStatus::Cleared {
                ccp: ccp.to_string(),
                clearing_member_id,
                account_id,
                service_id,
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
    hash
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
    from_name(name) => name.parse::<fm::types::CollateralAssetClass>().map_err(crate::errors::value_error),
    {
        CASH => Cash,
        GOVERNMENT_BONDS => GovernmentBonds,
        AGENCY_BONDS => AgencyBonds,
        COVERED_BONDS => CoveredBonds,
        CORPORATE_BONDS => CorporateBonds,
        EQUITY => Equity,
        GOLD => Gold,
        MUTUAL_FUNDS => MutualFunds,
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
    hash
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
py_getters!(PyNettingSetId("NettingSetId", module = "finstack_quant.margin._types.enums") |s| {
    counterparty_id -> &str = s.inner.counterparty_id();
    csa_id -> Option<&str> = s.inner.csa_id();
    ccp_id -> Option<&str> = s.inner.ccp_id();
    clearing_member_id -> Option<&str> = s.inner.clearing_member_id();
    account_id -> Option<&str> = s.inner.account_id();
    service_id -> Option<&str> = s.inner.service_id();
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.enums", "NettingSetId.cleared_partitioned")]
    #[staticmethod]
    #[pyo3(signature = (ccp_id, *, clearing_member_id=None, account_id=None, service_id=None))]
    fn cleared_partitioned(
        ccp_id: &str,
        clearing_member_id: Option<String>,
        account_id: Option<String>,
        service_id: Option<String>,
    ) -> Self {
        Self {
            inner: fm::types::NettingSetId::cleared_partitioned(
                ccp_id,
                clearing_member_id,
                account_id,
                service_id,
            ),
        }
    }

    fn __repr__(&self) -> String {
        format!("NettingSetId({})", self.inner)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}
