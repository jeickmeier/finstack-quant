//! Typed instruments, builders, and instrument pricing bindings.

pub(crate) mod agency_cmo;
pub(crate) mod agency_mbs_passthrough;
pub(crate) mod agency_tba;
pub(crate) mod asian_option;
pub(crate) mod asset_backed_facility;
pub(crate) mod autocallable;
pub(crate) mod barrier_option;
pub(crate) mod basis_swap;
pub(crate) mod basket;
pub(crate) mod bermudan_swaption;
pub(crate) mod bond;
mod bond_analytics;
mod bond_breakeven;
pub(crate) mod bond_future;
mod bond_future_basis;
mod bond_quotes;
mod bond_workout;
pub(crate) mod callable_range_accrual;
pub(crate) mod cliquet_option;
pub(crate) mod cms_option;
pub(crate) mod cms_spread_option;
pub(crate) mod cms_swap;
pub(crate) mod commodity_asian_option;
pub(crate) mod commodity_forward;
pub(crate) mod commodity_future;
pub(crate) mod commodity_future_option;
pub(crate) mod commodity_spot_option;
pub(crate) mod commodity_spread_option;
pub(crate) mod commodity_swap;
pub(crate) mod commodity_swaption;
pub(crate) mod convertible;
mod convertible_spot_ladder;
pub(crate) mod credit;
pub(crate) mod deposit;
pub(crate) mod dollar_roll;
pub(crate) mod equity;
pub(crate) mod equity_future;
pub(crate) mod equity_future_option;
pub(crate) mod equity_spot;
pub(crate) mod equity_total_return_future;
pub(crate) mod equity_total_return_swap;
pub(crate) mod fi_index_total_return_swap;
pub(crate) mod fra;
pub(crate) mod fx;
pub(crate) mod fx_barrier_option;
pub(crate) mod fx_digital_option;
pub(crate) mod fx_future;
pub(crate) mod fx_future_option;
pub(crate) mod fx_spot;
pub(crate) mod fx_swap;
pub(crate) mod fx_touch_option;
pub(crate) mod fx_variance_swap;
pub(crate) mod inflation_bond;
pub(crate) mod inflation_cap_floor;
pub(crate) mod inflation_swap;
pub(crate) mod interest_rate_future;
pub(crate) mod interest_rate_future_option;
mod json_validation;
mod legs;
pub(crate) mod levered_real_estate_equity;
pub(crate) mod listed;
pub(crate) mod lookback_option;
pub(crate) mod macros;
pub(crate) mod market_history;
mod merton_mc;
mod metadata;
pub(crate) mod ndf;
pub(crate) mod pricing;
pub(crate) mod private_markets_fund;
pub(crate) mod quanto_option;
pub(crate) mod range_accrual;
pub(crate) mod rates;
pub(crate) mod real_estate_asset;
mod registry;
pub(crate) mod repo;
pub(crate) mod revolving_credit;
pub(crate) mod snowball;
pub(crate) mod structured_credit;
pub(crate) mod tarn;
pub(crate) mod term_loan;
pub(crate) mod variance_swap;
pub(crate) mod volatility_index_future;
pub(crate) mod volatility_index_future_option;
pub(crate) mod xccy_swap;
pub(crate) mod yoy_inflation_swap;

use crate::bindings::pydoc::pydoc;
use json_validation::{instrument_envelope_from_spec, validate_instrument_json};
use pyo3::prelude::*;
use pyo3::types::PyList;

pub(crate) use bond::PyBond;
use registry::register_typed_instruments;
pub(super) use registry::{COMPOSITE_INSTRUMENT_NAME, register_composite_instrument};
pub(crate) use registry::{extract_typed_instrument, typed_instrument_to_py};
pub(crate) use term_loan::PyTermLoan;

pub(super) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "instruments")?;
    m.setattr(
        "__doc__",
        pydoc!("finstack_quant.valuations.instruments", "__module__"),
    )?;

    m.add_function(wrap_pyfunction!(validate_instrument_json, &m)?)?;
    m.add_function(wrap_pyfunction!(instrument_envelope_from_spec, &m)?)?;
    m.add_class::<term_loan::PyOidSchedule>()?;
    merton_mc::register(py, &m)?;
    bond_quotes::register(&m)?;
    bond_analytics::register(&m)?;
    bond_breakeven::register(&m)?;
    bond_workout::register(&m)?;
    bond_future_basis::register(&m)?;
    legs::register(py, &m)?;
    listed::register(&m)?;

    credit::register(py, &m)?;
    convertible::register(py, &m)?;
    convertible_spot_ladder::register(&m)?;
    structured_credit::register(py, &m)?;
    asset_backed_facility::register(py, &m)?;
    pricing::register(py, &m)?;
    market_history::register(&m)?;
    metadata::register(&m)?;
    let mut exports = vec![
        "OidSchedule",
        "validate_instrument_json",
        "instrument_envelope_from_spec",
    ];
    exports.extend_from_slice(merton_mc::EXPORTS);
    exports.extend_from_slice(bond_quotes::EXPORTS);
    exports.extend_from_slice(bond_analytics::EXPORTS);
    exports.extend_from_slice(bond_breakeven::EXPORTS);
    exports.extend_from_slice(bond_workout::EXPORTS);
    exports.extend_from_slice(bond_future_basis::EXPORTS);
    exports.extend_from_slice(legs::EXPORTS);
    exports.extend_from_slice(listed::EXPORTS);
    exports.extend_from_slice(credit::EXPORTS);
    exports.extend_from_slice(convertible::EXPORTS);
    exports.extend_from_slice(convertible_spot_ladder::EXPORTS);
    exports.extend_from_slice(structured_credit::EXPORTS);
    exports.extend_from_slice(asset_backed_facility::EXPORTS);
    exports.extend_from_slice(pricing::EXPORTS);
    exports.extend_from_slice(market_history::EXPORTS);
    exports.extend_from_slice(metadata::EXPORTS);
    register_typed_instruments(&m, &mut exports)?;
    exports.sort_unstable();
    let all = PyList::new(py, exports)?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
