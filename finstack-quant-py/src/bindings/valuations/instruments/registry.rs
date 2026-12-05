//! Typed instrument classes and their native extraction dispatch.

use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use pyo3::PyTypeInfo;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The Rust type a typed class stores, read from its one-field constructor.
fn stored_type<W, I: 'static>(_: fn(I) -> W) -> TypeId {
    TypeId::of::<I>()
}

/// Wrap `value` in the class `make` builds, when `value` is the type it stores.
fn wrap_stored<W, I>(
    py: Python<'_>,
    value: &dyn Any,
    make: fn(I) -> W,
) -> PyResult<Option<Py<PyAny>>>
where
    W: pyo3::PyClass + Into<pyo3::PyClassInitializer<W>>,
    I: Clone + 'static,
{
    value
        .downcast_ref::<I>()
        .map(|inner| Py::new(py, make(inner.clone())).map(Py::into_any))
        .transpose()
}

/// Share the typed class inventory between registration and argument dispatch.
macro_rules! with_typed_instruments {
    (
        $external_instrument:path;
        $(
            $module:ident {
                $($instrument:ident $(=> $builder:ident)?),+ $(,)?
            },
        )+
    ) => {
        pub(in super::super) const COMPOSITE_INSTRUMENT_NAME: &str =
            <$external_instrument as pyo3::PyClass>::NAME;

        pub(in super::super) fn register_composite_instrument(module: &Bound<'_, PyModule>) -> PyResult<()> {
            module.add_class::<$external_instrument>()
        }

        pub(super) fn register_typed_instruments(
            module: &Bound<'_, PyModule>,
            exports: &mut Vec<&'static str>,
        ) -> PyResult<()> {
            fn register_class<T: pyo3::PyClass>(
                module: &Bound<'_, PyModule>,
                exports: &mut Vec<&'static str>,
            ) -> PyResult<()> {
                module.add_class::<T>()?;
                exports.push(<T as pyo3::PyClass>::NAME);
                Ok(())
            }
            $(
                $(
                    register_class::<super::$module::$instrument>(module, exports)?;
                    $(register_class::<super::$module::$builder>(module, exports)?;)?
                )+
            )+
            Ok(())
        }

        pub(crate) fn extract_typed_instrument(
            obj: &Bound<'_, PyAny>,
        ) -> PyResult<Option<InstrumentJson>> {
            type Extract = for<'py> fn(&Bound<'py, PyAny>) -> PyResult<InstrumentJson>;
            static DISPATCH: PyOnceLock<HashMap<usize, Extract>> = PyOnceLock::new();

            let py = obj.py();
            let dispatch = DISPATCH.get_or_init(py, || {
                macro_rules! entry {
                    ($wrapper:ty) => {{
                        fn extract(obj: &Bound<'_, PyAny>) -> PyResult<InstrumentJson> {
                            let wrapper = obj.cast::<$wrapper>()?;
                            let inner = wrapper.borrow().inner.clone();
                            Ok(InstrumentJson::from(inner))
                        }
                        (
                            <$wrapper as PyTypeInfo>::type_object(py).as_ptr() as usize,
                            extract as Extract,
                        )
                    }};
                }

                HashMap::<usize, Extract>::from([
                    entry!($external_instrument),
                    $($(entry!(super::$module::$instrument),)+)+
                ])
            });
            // These classes are not subclassable. The exact dynamic type
            // selects the conversion without probing every registered class.
            dispatch
                .get(&(obj.get_type().as_ptr() as usize))
                .map(|extract| extract(obj))
                .transpose()
        }

        /// Wrap a held instrument in a new object of its typed class.
        ///
        /// The reverse of [`extract_typed_instrument`], over the same class
        /// list: the instrument's concrete Rust type selects the class, and
        /// the object stores a clone. `None` means no registered class stores
        /// that type.
        pub(crate) fn typed_instrument_to_py(
            py: Python<'_>,
            instrument: &dyn Instrument,
        ) -> PyResult<Option<Py<PyAny>>> {
            type Wrap = for<'py> fn(Python<'py>, &dyn Any) -> PyResult<Option<Py<PyAny>>>;
            static DISPATCH: OnceLock<HashMap<TypeId, Wrap>> = OnceLock::new();

            let dispatch = DISPATCH.get_or_init(|| {
                macro_rules! entry {
                    ($wrapper:ty) => {{
                        // Every registered class is one `inner` field over
                        // its Rust instrument, so the literal names the type.
                        type Wrapper = $wrapper;
                        fn wrap(py: Python<'_>, value: &dyn Any) -> PyResult<Option<Py<PyAny>>> {
                            wrap_stored(py, value, |inner| Wrapper { inner })
                        }
                        (stored_type(|inner| Wrapper { inner }), wrap as Wrap)
                    }};
                }

                HashMap::<TypeId, Wrap>::from([
                    entry!($external_instrument),
                    $($(entry!(super::$module::$instrument),)+)+
                ])
            });
            // The id of the value behind the trait object, not of the reference.
            let value = instrument.as_any();
            match dispatch.get(&(*value).type_id()) {
                Some(wrap) => wrap(py, value),
                None => Ok(None),
            }
        }
    };
}

with_typed_instruments! {
    super::super::composite::PyCompositeInstrument;

    bond { PyBond => PyBondBuilder, },
    term_loan { PyTermLoan => PyTermLoanBuilder, },
    agency_cmo { PyAgencyCmo => PyAgencyCmoBuilder, },
    agency_mbs_passthrough { PyAgencyMbsPassthrough => PyAgencyMbsPassthroughBuilder, },
    agency_tba { PyAgencyTba => PyAgencyTbaBuilder, },
    asian_option { PyAsianOption => PyAsianOptionBuilder, },
    asset_backed_facility { PyAssetBackedFacility => PyAssetBackedFacilityBuilder, },
    autocallable { PyAutocallable => PyAutocallableBuilder, },
    barrier_option { PyBarrierOption => PyBarrierOptionBuilder, },
    basis_swap { PyBasisSwap => PyBasisSwapBuilder, },
    basket { PyBasket => PyBasketBuilder, },
    bermudan_swaption { PyBermudanSwaption => PyBermudanSwaptionBuilder, },
    bond_future { PyBondFuture => PyBondFutureBuilder, },
    callable_range_accrual { PyCallableRangeAccrual => PyCallableRangeAccrualBuilder, },
    cliquet_option { PyCliquetOption => PyCliquetOptionBuilder, },
    cms_option { PyCmsOption => PyCmsOptionBuilder, },
    cms_spread_option { PyCmsSpreadOption => PyCmsSpreadOptionBuilder, },
    cms_swap { PyCmsSwap => PyCmsSwapBuilder, },
    commodity_asian_option { PyCommodityAsianOption => PyCommodityAsianOptionBuilder, },
    commodity_forward { PyCommodityForward => PyCommodityForwardBuilder, },
    commodity_future { PyCommodityFuture => PyCommodityFutureBuilder, },
    commodity_future_option { PyCommodityFutureOption => PyCommodityFutureOptionBuilder, },
    commodity_spot_option { PyCommoditySpotOption => PyCommoditySpotOptionBuilder, },
    commodity_spread_option { PyCommoditySpreadOption => PyCommoditySpreadOptionBuilder, },
    commodity_swap { PyCommoditySwap => PyCommoditySwapBuilder, },
    commodity_swaption { PyCommoditySwaption => PyCommoditySwaptionBuilder, },
    convertible { PyConvertibleBond => PyConvertibleBondBuilder, },
    credit {
        PyCdsIndex => PyCdsIndexBuilder,
        PyCdsOption => PyCdsOptionBuilder,
        PyCdsTranche => PyCdsTrancheBuilder,
        PyCreditDefaultSwap => PyCreditDefaultSwapBuilder,
    },
    deposit { PyDeposit => PyDepositBuilder, },
    dollar_roll { PyDollarRoll => PyDollarRollBuilder, },
    equity { PyEquityOption => PyEquityOptionBuilder, },
    equity_future { PyEquityFuture => PyEquityFutureBuilder, },
    equity_future_option { PyEquityFutureOption => PyEquityFutureOptionBuilder, },
    equity_spot { PyEquity => PyEquityBuilder, },
    equity_total_return_future {
        PyEquityTotalReturnFuture => PyEquityTotalReturnFutureBuilder,
    },
    equity_total_return_swap { PyEquityTotalReturnSwap => PyEquityTotalReturnSwapBuilder, },
    fi_index_total_return_swap {
        PyFiIndexTotalReturnSwap => PyFiIndexTotalReturnSwapBuilder,
    },
    fra { PyForwardRateAgreement => PyForwardRateAgreementBuilder, },
    fx {
        PyFxForward => PyFxForwardBuilder,
        PyFxOption => PyFxOptionBuilder,
    },
    fx_barrier_option { PyFxBarrierOption => PyFxBarrierOptionBuilder, },
    fx_digital_option { PyFxDigitalOption => PyFxDigitalOptionBuilder, },
    fx_future { PyFxFuture => PyFxFutureBuilder, },
    fx_future_option { PyFxFutureOption => PyFxFutureOptionBuilder, },
    fx_spot { PyFxSpot => PyFxSpotBuilder, },
    fx_swap { PyFxSwap => PyFxSwapBuilder, },
    fx_touch_option { PyFxTouchOption => PyFxTouchOptionBuilder, },
    fx_variance_swap { PyFxVarianceSwap => PyFxVarianceSwapBuilder, },
    inflation_bond { PyInflationLinkedBond => PyInflationLinkedBondBuilder, },
    inflation_cap_floor { PyInflationCapFloor => PyInflationCapFloorBuilder, },
    inflation_swap { PyInflationSwap => PyInflationSwapBuilder, },
    interest_rate_future { PyInterestRateFuture => PyInterestRateFutureBuilder, },
    interest_rate_future_option {
        PyInterestRateFutureOption => PyInterestRateFutureOptionBuilder,
    },
    levered_real_estate_equity {
        PyLeveredRealEstateEquity => PyLeveredRealEstateEquityBuilder,
    },
    lookback_option { PyLookbackOption => PyLookbackOptionBuilder, },
    ndf { PyNdf => PyNdfBuilder, },
    private_markets_fund { PyPrivateMarketsFund => PyPrivateMarketsFundBuilder, },
    quanto_option { PyQuantoOption => PyQuantoOptionBuilder, },
    range_accrual { PyRangeAccrual => PyRangeAccrualBuilder, },
    rates {
        PyCapFloor => PyCapFloorBuilder,
        PyInterestRateSwap => PyInterestRateSwapBuilder,
        PySwaption => PySwaptionBuilder,
    },
    real_estate_asset { PyRealEstateAsset => PyRealEstateAssetBuilder, },
    repo { PyRepo => PyRepoBuilder, },
    revolving_credit { PyRevolvingCredit => PyRevolvingCreditBuilder, },
    snowball { PySnowball => PySnowballBuilder, },
    structured_credit {
        PyStructuredCredit => PyStructuredCreditBuilder,
        PyStructuredCreditTranche,
    },
    tarn { PyTarn => PyTarnBuilder, },
    variance_swap { PyVarianceSwap => PyVarianceSwapBuilder, },
    volatility_index_future { PyVolatilityIndexFuture => PyVolatilityIndexFutureBuilder, },
    volatility_index_future_option {
        PyVolatilityIndexFutureOption => PyVolatilityIndexFutureOptionBuilder,
    },
    xccy_swap { PyXccySwap => PyXccySwapBuilder, },
    yoy_inflation_swap { PyYoYInflationSwap => PyYoYInflationSwapBuilder, },
}
