//! FX delta-quoted volatility surface Python wrapper.

use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;

use std::sync::Arc;

use pyo3::prelude::*;

use super::helpers::{CurveOptions, columns_to_arrow_table, extract_expiry_clock, parse_option};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::extract_real_f64;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface")]
#[pyclass(
    name = "FxDeltaVolSurface",
    module = "finstack_quant.core.market_data",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFxDeltaVolSurface {
    /// Shared Rust surface.
    pub(crate) inner: Arc<FxDeltaVolSurface>,
}

impl PyFxDeltaVolSurface {
    /// Build from an existing `Arc<FxDeltaVolSurface>`.
    pub(crate) fn from_inner(inner: Arc<FxDeltaVolSurface>) -> Self {
        Self { inner }
    }
}

fn extract_quotes(values: Vec<Bound<'_, PyAny>>, label: &str) -> PyResult<Vec<f64>> {
    values
        .into_iter()
        .map(|value| extract_real_f64(&value, label))
        .collect()
}

#[pymethods]
impl PyFxDeltaVolSurface {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.__init__")]
    #[new]
    #[pyo3(
        signature = (id, pair, expiries, atm_vols, rr_25d, bf_25d, **options),
        text_signature = "(id, pair, expiries, atm_vols, rr_25d, bf_25d, *, delta_convention, atm_convention, butterfly_convention, rr_10d=None, bf_10d=None, expiry_clock=None)"
    )]
    fn new(
        id: &str,
        pair: &Bound<'_, PyAny>,
        expiries: Vec<Bound<'_, PyAny>>,
        atm_vols: Vec<Bound<'_, PyAny>>,
        rr_25d: Vec<Bound<'_, PyAny>>,
        bf_25d: Vec<Bound<'_, PyAny>>,
        options: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        use finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams;
        use finstack_quant_core::money::fx::CurrencyPair;
        use finstack_quant_core::types::CurveId;

        let parsed_pair = if let Ok(s) = pair.extract::<String>() {
            s.trim().parse().map_err(core_to_py)?
        } else if let Ok(items) = pair.extract::<Vec<Bound<'_, PyAny>>>() {
            if items.len() != 2 {
                return Err(crate::errors::value_error(
                    "pair sequence must contain exactly 2 currencies (base, quote)",
                ));
            }
            let base = crate::bindings::core::currency::extract_currency(&items[0])?;
            let quote = crate::bindings::core::currency::extract_currency(&items[1])?;
            CurrencyPair::try_new(base, quote).map_err(core_to_py)?
        } else {
            return Err(crate::errors::type_error(
                "pair must be a currency pair string like 'EUR/USD' or a 2-tuple (base, quote)",
            ));
        };

        let options = CurveOptions::new("FxDeltaVolSurface", options)?;
        let delta_convention = options.required("delta_convention", parse_option)?;
        let atm_convention = options.required("atm_convention", parse_option)?;
        let butterfly_convention = options.required("butterfly_convention", parse_option)?;
        let rr_10d = options.optional("rr_10d", |obj| extract_quotes(obj.extract()?, "rr_10d"))?;
        let bf_10d = options.optional("bf_10d", |obj| extract_quotes(obj.extract()?, "bf_10d"))?;
        let expiry_clock = options.optional("expiry_clock", extract_expiry_clock)?;
        options.finish()?;
        let surface = FxDeltaVolSurface::from_params(FxDeltaVolSurfaceParams {
            id: CurveId::from(id),
            pair: parsed_pair,
            delta_convention,
            atm_convention,
            butterfly_convention,
            expiries: extract_quotes(expiries, "expiries")?,
            atm_vols: extract_quotes(atm_vols, "atm_vols")?,
            rr_25d: extract_quotes(rr_25d, "rr_25d")?,
            bf_25d: extract_quotes(bf_25d, "bf_25d")?,
            rr_10d,
            bf_10d,
            expiry_clock,
        })
        .map_err(core_to_py)?;
        Ok(Self {
            inner: Arc::new(surface),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.expiry_clock")]
    #[getter]
    fn expiry_clock(&self) -> Option<crate::bindings::core::dates::daycount::PyVolatilityClock> {
        self.inner
            .expiry_clock()
            .cloned()
            .map(crate::bindings::core::dates::daycount::PyVolatilityClock::from_inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "FxDeltaVolSurface(id='{}', pair='{}', num_expiries={}, has_10d={})",
            self.inner.id().as_str(),
            self.inner.pair(),
            self.inner.expiries().len(),
            if self.inner.rr_10d().is_some() {
                "True"
            } else {
                "False"
            }
        )
    }
}

crate::bindings::macros::py_getters!(PyFxDeltaVolSurface |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.id")]
    id -> &str = s.inner.id().as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.expiries")]
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.atm_vols")]
    atm_vols -> Vec<f64> = s.inner.atm_vols().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.rr_25d")]
    rr_25d -> Vec<f64> = s.inner.rr_25d().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.bf_25d")]
    bf_25d -> Vec<f64> = s.inner.bf_25d().to_vec();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.rr_10d")]
    rr_10d -> Option<Vec<f64>> = s.inner.rr_10d().map(<[f64]>::to_vec);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.bf_10d")]
    bf_10d -> Option<Vec<f64>> = s.inner.bf_10d().map(<[f64]>::to_vec);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.pair")]
    pair -> String = s.inner.pair().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.delta_convention")]
    delta_convention -> String = s.inner.delta_convention().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.atm_convention")]
    atm_convention -> String = s.inner.atm_convention().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.butterfly_convention")]
    butterfly_convention -> String = s.inner.butterfly_convention().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._curves.fx_vol_surface", "FxDeltaVolSurface.quote_type")]
    quote_type -> String = s.inner.quote_type().to_string();
});

impl PyFxDeltaVolSurface {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let mut columns = vec![
            ("expiry", self.inner.expiries().to_vec()),
            ("atm_vol", self.inner.atm_vols().to_vec()),
            ("rr_25d", self.inner.rr_25d().to_vec()),
            ("bf_25d", self.inner.bf_25d().to_vec()),
        ];
        if let (Some(rr), Some(bf)) = (self.inner.rr_10d(), self.inner.bf_10d()) {
            columns.push(("rr_10d", rr.to_vec()));
            columns.push(("bf_10d", bf.to_vec()));
        }
        columns_to_arrow_table(columns)
    }
}

tabular_methods!(
    PyFxDeltaVolSurface,
    "FxDeltaVolSurface",
    module = "finstack_quant.core.market_data._curves.fx_vol_surface"
);
wire_methods!(
    PyFxDeltaVolSurface,
    FxDeltaVolSurface,
    "FxDeltaVolSurface",
    module = "finstack_quant.core.market_data._curves.fx_vol_surface",
    arc
);
