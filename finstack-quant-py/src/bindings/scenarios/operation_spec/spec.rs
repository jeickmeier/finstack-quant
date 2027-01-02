//! OperationSpec builder wrapper.

use super::helpers::{extract_detachments, extract_nodes};
use crate::bindings::dataframe_utils::real;
use crate::errors::scenarios_to_py;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::OperationSpec;
use finstack_quant_statements::types::NodeId;
use pyo3::prelude::*;
use pyo3::types::PyType;

use super::helpers::{
    extract_attrs, extract_curve_kind, extract_tenor_match_mode, extract_time_roll_mode,
    parse_instrument_types,
};
use super::hierarchy::PyHierarchyTarget;
use super::rate_binding::PyRateBindingSpec;
use crate::bindings::cashflows::builder::specs::{
    PyDefaultModelSpec, PyPrepaymentModelSpec, PyRecoveryModelSpec,
};
use crate::bindings::core::currency::extract_currency;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec")]
#[pyclass(
    name = "OperationSpec",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyOperationSpec {
    pub(crate) inner: OperationSpec,
}

impl PyOperationSpec {
    pub(crate) fn from_inner(inner: OperationSpec) -> Self {
        Self { inner }
    }

    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| self.inner.to_json()).map_err(scenarios_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| OperationSpec::from_json(json))
            .map(Self::from_inner)
            .map_err(scenarios_to_py)
    }
}

#[pymethods]
impl PyOperationSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.market_fx_pct")]
    #[classmethod]
    #[pyo3(signature = (base, quote, pct, policy))]
    fn market_fx_pct(
        _cls: &Bound<'_, PyType>,
        base: &Bound<'_, PyAny>,
        quote: &Bound<'_, PyAny>,
        pct: &Bound<'_, PyAny>,
        policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let base = extract_currency(base)?;
        let quote = extract_currency(quote)?;
        Ok(Self::from_inner(OperationSpec::MarketFxPct {
            base,
            quote,
            pct: crate::bindings::dataframe_utils::extract_real_f64(pct, "pct")?,
            policy: crate::bindings::core::market_data::fx::extract_fx_policy(policy)?,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.equity_price_pct")]
    #[classmethod]
    #[pyo3(signature = (ids, pct))]
    fn equity_price_pct(
        _cls: &Bound<'_, PyType>,
        ids: Vec<String>,
        pct: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let pct = crate::bindings::dataframe_utils::extract_real_f64(pct, "pct")?;
        Ok(Self::from_inner(OperationSpec::EquityPricePct { ids, pct }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.instrument_price_pct_by_attr")]
    #[classmethod]
    #[pyo3(signature = (attrs, pct))]
    fn instrument_price_pct_by_attr(
        _cls: &Bound<'_, PyType>,
        attrs: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::InstrumentPricePctByAttr {
            attrs: extract_attrs(attrs)?,
            pct,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.curve_parallel_bp")]
    #[classmethod]
    #[pyo3(signature = (curve_kind, curve_id, bp, discount_curve_id=None))]
    fn curve_parallel_bp(
        _cls: &Bound<'_, PyType>,
        curve_kind: &Bound<'_, PyAny>,
        curve_id: &str,
        #[pyo3(from_py_with = real)] bp: f64,
        discount_curve_id: Option<String>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::CurveParallelBp {
            curve_kind: extract_curve_kind(curve_kind)?,
            curve_id: CurveId::from(curve_id),
            discount_curve_id: discount_curve_id.map(CurveId::from),
            bp,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hazard_replay")]
    #[classmethod]
    fn hazard_replay(
        _cls: &Bound<'_, PyType>,
        curve_id: &str,
        action: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::HazardReplay {
            curve_id: CurveId::from(curve_id),
            action: crate::bindings::json_bridge::py_to_serde(action.py(), action, "HazardAction")?,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.curve_node_bp")]
    #[classmethod]
    #[pyo3(signature = (curve_kind, curve_id, nodes, match_mode, discount_curve_id=None))]
    fn curve_node_bp(
        _cls: &Bound<'_, PyType>,
        curve_kind: &Bound<'_, PyAny>,
        curve_id: &str,
        #[pyo3(from_py_with = extract_nodes)] nodes: Vec<(String, f64)>,
        match_mode: &Bound<'_, PyAny>,
        discount_curve_id: Option<String>,
    ) -> PyResult<Self> {
        let match_mode = extract_tenor_match_mode(match_mode)?;
        Ok(Self::from_inner(OperationSpec::CurveNodeBp {
            curve_kind: extract_curve_kind(curve_kind)?,
            curve_id: CurveId::from(curve_id),
            discount_curve_id: discount_curve_id.map(CurveId::from),
            nodes,
            match_mode,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.commodity_curve_parallel_pct")]
    #[classmethod]
    fn commodity_curve_parallel_pct(
        _cls: &Bound<'_, PyType>,
        curve_id: &str,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::CommodityCurveParallelPct {
            curve_id: CurveId::from(curve_id),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.commodity_curve_node_pct")]
    #[classmethod]
    #[pyo3(signature = (curve_id, nodes, match_mode))]
    fn commodity_curve_node_pct(
        _cls: &Bound<'_, PyType>,
        curve_id: &str,
        #[pyo3(from_py_with = extract_nodes)] nodes: Vec<(String, f64)>,
        match_mode: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let match_mode = extract_tenor_match_mode(match_mode)?;
        Ok(Self::from_inner(OperationSpec::CommodityCurveNodePct {
            curve_id: CurveId::from(curve_id),
            nodes,
            match_mode,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hierarchy_commodity_curve_parallel_pct")]
    #[classmethod]
    fn hierarchy_commodity_curve_parallel_pct(
        _cls: &Bound<'_, PyType>,
        target: PyRef<'_, PyHierarchyTarget>,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::HierarchyCommodityCurveParallelPct {
            target: target.inner.clone(),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.vol_index_parallel_pts")]
    #[classmethod]
    #[pyo3(signature = (curve_id, points))]
    fn vol_index_parallel_pts(
        _cls: &Bound<'_, PyType>,
        curve_id: &str,
        #[pyo3(from_py_with = real)] points: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::VolIndexParallelPts {
            curve_id: CurveId::from(curve_id),
            points,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.vol_index_node_pts")]
    #[classmethod]
    #[pyo3(signature = (curve_id, nodes, match_mode))]
    fn vol_index_node_pts(
        _cls: &Bound<'_, PyType>,
        curve_id: &str,
        #[pyo3(from_py_with = extract_nodes)] nodes: Vec<(String, f64)>,
        match_mode: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let match_mode = extract_tenor_match_mode(match_mode)?;
        Ok(Self::from_inner(OperationSpec::VolIndexNodePts {
            curve_id: CurveId::from(curve_id),
            nodes,
            match_mode,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.base_corr_parallel_pts")]
    #[classmethod]
    #[pyo3(signature = (surface_id, points))]
    fn base_corr_parallel_pts(
        _cls: &Bound<'_, PyType>,
        surface_id: &str,
        #[pyo3(from_py_with = real)] points: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::BaseCorrParallelPts {
            surface_id: CurveId::from(surface_id),
            points,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.base_corr_bucket_pts")]
    #[classmethod]
    #[pyo3(signature = (surface_id, points, detachment_bp=None))]
    fn base_corr_bucket_pts(
        _cls: &Bound<'_, PyType>,
        surface_id: &str,
        #[pyo3(from_py_with = real)] points: f64,
        detachment_bp: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::BaseCorrBucketPts {
            surface_id: CurveId::from(surface_id),
            detachment_bp: detachment_bp.map(extract_detachments).transpose()?,
            points,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.vol_surface_parallel_pct")]
    #[classmethod]
    #[pyo3(signature = (vol_surface_id, pct))]
    fn vol_surface_parallel_pct(
        _cls: &Bound<'_, PyType>,
        vol_surface_id: &str,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: CurveId::from(vol_surface_id),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.vol_surface_bucket_pct")]
    #[classmethod]
    #[pyo3(signature = (vol_surface_id, pct, expiries=None, secondary=None))]
    fn vol_surface_bucket_pct(
        cls: &Bound<'_, PyType>,
        vol_surface_id: &str,
        #[pyo3(from_py_with = real)] pct: f64,
        expiries: Option<Vec<String>>,
        secondary: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: CurveId::from(vol_surface_id),
            expiries,
            secondary: crate::bindings::json_bridge::opt_py_to_serde(
                cls.py(),
                secondary,
                "secondary",
            )?,
            pct,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.stmt_forecast_percent")]
    #[classmethod]
    #[pyo3(signature = (node_id, pct))]
    fn stmt_forecast_percent(
        _cls: &Bound<'_, PyType>,
        node_id: &str,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::StmtForecastPercent {
            node_id: NodeId::from(node_id),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.stmt_forecast_assign")]
    #[classmethod]
    #[pyo3(signature = (node_id, value))]
    fn stmt_forecast_assign(
        _cls: &Bound<'_, PyType>,
        node_id: &str,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::StmtForecastAssign {
            node_id: NodeId::from(node_id),
            value: crate::bindings::statements::extract_amount_or_scalar(value)?,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.rate_binding")]
    #[classmethod]
    #[pyo3(signature = (binding))]
    fn rate_binding(_cls: &Bound<'_, PyType>, binding: PyRef<'_, PyRateBindingSpec>) -> Self {
        Self::from_inner(OperationSpec::RateBinding {
            binding: binding.inner.clone(),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.instrument_spread_bp_by_attr")]
    #[classmethod]
    #[pyo3(signature = (attrs, bp))]
    fn instrument_spread_bp_by_attr(
        _cls: &Bound<'_, PyType>,
        attrs: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = real)] bp: f64,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::InstrumentSpreadBpByAttr {
            attrs: extract_attrs(attrs)?,
            bp,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.instrument_price_pct_by_type")]
    #[classmethod]
    #[pyo3(signature = (instrument_types, pct))]
    fn instrument_price_pct_by_type(
        _cls: &Bound<'_, PyType>,
        instrument_types: Vec<String>,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> PyResult<Self> {
        let instrument_types = parse_instrument_types(instrument_types)?;
        Ok(Self::from_inner(OperationSpec::InstrumentPricePctByType {
            instrument_types,
            pct,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.instrument_spread_bp_by_type")]
    #[classmethod]
    #[pyo3(signature = (instrument_types, bp))]
    fn instrument_spread_bp_by_type(
        _cls: &Bound<'_, PyType>,
        instrument_types: Vec<String>,
        #[pyo3(from_py_with = real)] bp: f64,
    ) -> PyResult<Self> {
        let instrument_types = parse_instrument_types(instrument_types)?;
        Ok(Self::from_inner(OperationSpec::InstrumentSpreadBpByType {
            instrument_types,
            bp,
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.asset_correlation_pts")]
    #[classmethod]
    #[pyo3(signature = (instrument_ids, delta_pts))]
    fn asset_correlation_pts(
        _cls: &Bound<'_, PyType>,
        instrument_ids: Vec<String>,
        #[pyo3(from_py_with = real)] delta_pts: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::AssetCorrelationPts {
            instrument_ids,
            delta_pts,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.structured_credit_assumptions")]
    #[classmethod]
    #[pyo3(signature = (*, prepayment_spec=None, default_spec=None, recovery_spec=None))]
    fn structured_credit_assumptions(
        _cls: &Bound<'_, PyType>,
        prepayment_spec: Option<PyRef<'_, PyPrepaymentModelSpec>>,
        default_spec: Option<PyRef<'_, PyDefaultModelSpec>>,
        recovery_spec: Option<PyRef<'_, PyRecoveryModelSpec>>,
    ) -> PyResult<Self> {
        let operation = OperationSpec::StructuredCreditAssumptions {
            prepayment_spec: prepayment_spec.map(|spec| spec.inner.clone()),
            default_spec: default_spec.map(|spec| spec.inner.clone()),
            recovery_spec: recovery_spec.map(|spec| spec.inner.clone()),
        };
        operation.validate().map_err(scenarios_to_py)?;
        Ok(Self::from_inner(operation))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hierarchy_curve_parallel_bp")]
    #[classmethod]
    #[pyo3(signature = (curve_kind, target, bp, discount_curve_id=None))]
    fn hierarchy_curve_parallel_bp(
        _cls: &Bound<'_, PyType>,
        curve_kind: &Bound<'_, PyAny>,
        target: PyRef<'_, PyHierarchyTarget>,
        #[pyo3(from_py_with = real)] bp: f64,
        discount_curve_id: Option<String>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::HierarchyCurveParallelBp {
            curve_kind: extract_curve_kind(curve_kind)?,
            target: target.inner.clone(),
            bp,
            discount_curve_id: discount_curve_id.map(CurveId::from),
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hierarchy_vol_surface_parallel_pct")]
    #[classmethod]
    #[pyo3(signature = (target, pct))]
    fn hierarchy_vol_surface_parallel_pct(
        _cls: &Bound<'_, PyType>,
        target: PyRef<'_, PyHierarchyTarget>,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::HierarchyVolSurfaceParallelPct {
            target: target.inner.clone(),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hierarchy_equity_price_pct")]
    #[classmethod]
    #[pyo3(signature = (target, pct))]
    fn hierarchy_equity_price_pct(
        _cls: &Bound<'_, PyType>,
        target: PyRef<'_, PyHierarchyTarget>,
        #[pyo3(from_py_with = real)] pct: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::HierarchyEquityPricePct {
            target: target.inner.clone(),
            pct,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.hierarchy_base_corr_parallel_pts")]
    #[classmethod]
    #[pyo3(signature = (target, points))]
    fn hierarchy_base_corr_parallel_pts(
        _cls: &Bound<'_, PyType>,
        target: PyRef<'_, PyHierarchyTarget>,
        #[pyo3(from_py_with = real)] points: f64,
    ) -> Self {
        Self::from_inner(OperationSpec::HierarchyBaseCorrParallelPts {
            target: target.inner.clone(),
            points,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.time_roll_forward")]
    #[classmethod]
    fn time_roll_forward(
        _cls: &Bound<'_, PyType>,
        period: &str,
        apply_shocks: bool,
        roll_mode: &Bound<'_, PyAny>,
        policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(OperationSpec::time_roll_forward(
            period,
            apply_shocks,
            extract_time_roll_mode(roll_mode)?,
            crate::bindings::json_bridge::py_to_serde(policy.py(), policy, "TimeRollPolicy")?,
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(scenarios_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.requires_instruments")]
    fn requires_instruments(&self) -> bool {
        self.inner.requires_instruments()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.spec", "OperationSpec.mutates_instruments")]
    fn mutates_instruments(&self) -> bool {
        self.inner.mutates_instruments()
    }
}

crate::bindings::macros::py_getters!(PyOperationSpec("OperationSpec", module = "finstack_quant.scenarios._operation_spec.spec") |s| {
    kind -> &'static str = s.inner.kind();
});

crate::bindings::macros::wire_methods!(
    PyOperationSpec,
    "OperationSpec",
    module = "finstack_quant.scenarios._operation_spec.spec",
    encode = encode_json,
    decode = decode_json
);

crate::bindings::macros::serde_repr!(PyOperationSpec, "OperationSpec");
