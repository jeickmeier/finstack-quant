//! Typed authoring for factor definitions and their native market mappings.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::dataframe_utils::real;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, serde_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{FactorDefinition, FactorId, MarketMapping};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping")]
#[pyclass(
    name = "MarketMapping",
    module = "finstack_quant.models.factor",
    frozen
)]
#[derive(Clone)]
pub(super) struct PyMarketMapping {
    inner: MarketMapping,
}

crate::bindings::macros::serde_repr!(PyMarketMapping, "MarketMapping");

#[pymethods]
impl PyMarketMapping {
    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.curve_parallel")]
    #[staticmethod]
    fn curve_parallel(curve_ids: Vec<String>, units: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: MarketMapping::CurveParallel {
                curve_ids: curve_ids.into_iter().map(CurveId::new).collect(),
                units: py_to_serde(units.py(), units, "units")?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.curve_bucketed")]
    #[staticmethod]
    fn curve_bucketed(
        curve_id: &str,
        tenor_weights: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
    ) -> PyResult<Self> {
        let tenor_weights = tenor_weights
            .iter()
            .map(|(tenor, weight)| Ok((real(tenor)?, real(weight)?)))
            .collect::<PyResult<_>>()?;
        Ok(Self {
            inner: MarketMapping::CurveBucketed {
                curve_id: CurveId::new(curve_id),
                tenor_weights,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.equity_spot")]
    #[staticmethod]
    fn equity_spot(tickers: Vec<String>) -> Self {
        Self {
            inner: MarketMapping::EquitySpot { tickers },
        }
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.fx_rate")]
    #[staticmethod]
    fn fx_rate(base: &Bound<'_, PyAny>, quote: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: MarketMapping::FxRate {
                pair: (extract_currency(base)?, extract_currency(quote)?),
            },
        })
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.vol_shift")]
    #[staticmethod]
    fn vol_shift(vol_surface_ids: Vec<String>) -> Self {
        Self {
            inner: MarketMapping::VolShift { vol_surface_ids },
        }
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.credit_spread")]
    #[staticmethod]
    fn credit_spread(curve_ids: Vec<String>) -> Self {
        Self {
            inner: MarketMapping::CreditSpread {
                curve_ids: curve_ids.into_iter().map(CurveId::new).collect(),
            },
        }
    }

    #[doc = pydoc!("finstack_quant.models.factor._definitions", "MarketMapping.assignment_credit")]
    #[staticmethod]
    fn assignment_credit() -> Self {
        Self {
            inner: MarketMapping::AssignmentCredit,
        }
    }
}

wire_methods!(
    PyMarketMapping,
    MarketMapping,
    "MarketMapping",
    module = "finstack_quant.models.factor._definitions"
);

py_getters!(PyMarketMapping("MarketMapping", module = "finstack_quant.models.factor._definitions") |s| {
    kind -> &'static str = match s.inner {
        MarketMapping::CurveParallel { .. } => "curve_parallel",
        MarketMapping::CurveBucketed { .. } => "curve_bucketed",
        MarketMapping::EquitySpot { .. } => "equity_spot",
        MarketMapping::FxRate { .. } => "fx_rate",
        MarketMapping::VolShift { .. } => "vol_shift",
        MarketMapping::CreditSpread { .. } => "credit_spread",
        MarketMapping::AssignmentCredit => "assignment_credit",
    };
});

#[doc = pydoc!("finstack_quant.models.factor._definitions", "FactorDefinition")]
#[pyclass(
    name = "FactorDefinition",
    module = "finstack_quant.models.factor",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyFactorDefinition {
    pub(crate) inner: FactorDefinition,
}

crate::bindings::macros::serde_repr!(PyFactorDefinition, "FactorDefinition");

#[pymethods]
impl PyFactorDefinition {
    #[doc = pydoc!("finstack_quant.models.factor._definitions", "FactorDefinition.__init__")]
    #[new]
    #[pyo3(signature = (id, factor_type, market_mapping, description=None))]
    fn new(
        id: &str,
        factor_type: &Bound<'_, PyAny>,
        market_mapping: &PyMarketMapping,
        description: Option<String>,
    ) -> PyResult<Self> {
        let inner = FactorDefinition {
            id: FactorId::new(id),
            factor_type: py_to_serde(factor_type.py(), factor_type, "factor_type")?,
            market_mapping: market_mapping.inner.clone(),
            description,
        };
        inner
            .validate_mapping()
            .map_err(crate::errors::core_to_py)?;
        Ok(Self { inner })
    }
}

wire_methods!(
    PyFactorDefinition,
    FactorDefinition,
    "FactorDefinition",
    module = "finstack_quant.models.factor._definitions"
);

py_getters!(PyFactorDefinition("FactorDefinition", module = "finstack_quant.models.factor._definitions") |s| {
    id -> String = s.inner.id.as_str().to_owned();
    market_mapping -> PyMarketMapping = PyMarketMapping {
        inner: s.inner.market_mapping.clone(),
    };
    description -> Option<&str> = s.inner.description.as_deref();
});

serde_getters!(
    PyFactorDefinition(
        "FactorDefinition",
        module = "finstack_quant.models.factor._definitions"
    ) | s
        | {
            factor_type = &s.inner.factor_type;
        }
);
