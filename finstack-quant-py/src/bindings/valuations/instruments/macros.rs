//! Macros shared by every typed instrument wrapper and builder.
//!
//! `instrument_trait_methods!` stamps the common `market_dependencies` /
//! `default_model` / `attributes` / `to_dict` surface onto a wrapper,
//! `instrument_envelope_methods!` adds envelope serialization, pickle and
//! the instrument identifier, plus builder methods when a builder exists.
//! `builder_set!` is the
//! body of one consuming builder setter. Each macro expands to
//! `#[pymethods]` blocks (the crate enables `multiple-pymethods`), so the
//! per-instrument constructors, accessors and typed helpers stay in a
//! hand-written block beside the invocations.

/// Stamp the `Instrument` trait surface shared by every typed instrument wrapper.
///
/// Expands to a `#[pymethods]` block with `market_dependencies`,
/// `default_model`, `attributes` and `to_dict`. Pricing is not a method: a
/// typed instrument is priced by `price_instrument`. The wrapper must expose
/// `pub(crate) inner` (the Rust instrument); `$name` is its Python class name
/// and `module` the stub module holding its docstrings (the private fragment
/// that mirrors the wrapper's Rust file).
macro_rules! instrument_trait_methods {
    ($ty:ident, $name:literal, module = $module:literal) => {
        #[pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".market_dependencies"))]
            #[pyo3(text_signature = "($self)")]
            fn market_dependencies<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
                let deps = finstack_quant_valuations::instruments::Instrument::market_dependencies(
                    &self.inner,
                )
                .map_err($crate::errors::core_to_py)?;
                $crate::bindings::json_bridge::serde_to_py(py, &deps)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".default_model"))]
            #[getter]
            fn default_model(&self) -> String {
                finstack_quant_valuations::instruments::Instrument::default_model(&self.inner)
                    .to_string()
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".attributes"))]
            #[getter]
            fn attributes(&self) -> $crate::bindings::core::types::PyAttributes {
                $crate::bindings::core::types::PyAttributes::from_inner(
                    finstack_quant_valuations::instruments::Instrument::attributes(&self.inner).clone(),
                )
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_dict"))]
            #[pyo3(text_signature = "($self)")]
            fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
                $crate::bindings::json_bridge::serde_to_py(py, &self.inner)
            }
        }
    };
}

pub(crate) use instrument_trait_methods;

/// Bind canonical instrument envelope methods with optional builder authoring.
///
/// Each wrapper receives `from_json`, `to_json`, `__reduce__`, and the stable
/// `id` property. Supply `builder` and `seed` to expose the Rust builder and
/// the pricing-override setters for a builder-backed instrument. The
/// `no_builder` form takes the instrument's name for serialization errors.
///
/// Docstrings come from the `module` stub under the Python class names.
macro_rules! instrument_envelope_methods {
    (
        $ty:ident($name:literal, module = $module:literal), $variant:ident,
        builder = $builder:ident($builder_name:literal, no_fields),
        seed = $seed:expr_2021 $(,)?
    ) => {
        $crate::bindings::valuations::instruments::macros::instrument_envelope_methods!(
            @envelope $ty, $name, $module, stringify!($variant)
        );
        $crate::bindings::valuations::instruments::macros::instrument_envelope_methods!(
            @builder $ty, $name, $module, $builder, $builder_name, $seed
        );
        $crate::bindings::valuations::instruments::macros::instrument_envelope_methods!(
            @pricing_overrides $ty, $name, $builder, $builder_name, module = $module
        );
    };
    (
        $ty:ident($name:literal, module = $module:literal),
        no_builder, context = $context:literal $(,)?
    ) => {
        $crate::bindings::valuations::instruments::macros::instrument_envelope_methods!(
            @envelope $ty, $name, $module, $context
        );
    };
    (@envelope $ty:ident, $name:literal, $module:literal, $context:expr_2021) => {
        #[pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__"))]
            fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
                let from_json = py.get_type::<Self>().getattr("from_json")?;
                $crate::bindings::pickle_support::reduce_via_json(from_json, self.to_json()?)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json"))]
            #[staticmethod]
            #[pyo3(text_signature = "(json)")]
            fn from_json(json: &str) -> PyResult<Self> {
                $crate::bindings::valuations::convert::parse_typed_instrument_json(json).map(|inner| Self { inner })
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json"))]
            #[pyo3(text_signature = "($self)")]
            fn to_json(&self) -> PyResult<String> {
                $crate::bindings::valuations::convert::serialize_typed_instrument_json(
                    finstack_quant_valuations::instruments::json_loader::InstrumentJson::from(
                        self.inner.clone(),
                    ),
                    $context,
                )
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".id"))]
            #[getter]
            fn id(&self) -> &str {
                finstack_quant_valuations::instruments::Instrument::id(&self.inner)
            }
        }
    };
    (
        @builder $ty:ident, $name:literal, $module:literal, $builder:ident,
        $builder_name:literal, $seed:expr_2021
    ) => {
        #[pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".builder"))]
            #[staticmethod]
            #[pyo3(text_signature = "()")]
            fn builder() -> $builder {
                $builder { inner: Some($seed) }
            }
        }

        #[pymethods]
        impl $builder {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($builder_name, ".build"))]
            #[pyo3(text_signature = "($self)")]
            fn build(mut slf: PyRefMut<'_, Self>) -> PyResult<$ty> {
                let b = $crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
                let inner = b.build().map_err($crate::errors::core_to_py)?;
                Ok($ty { inner })
            }

            fn __repr__(&self) -> String {
                format!(
                    concat!($builder_name, "(consumed={})"),
                    $crate::bindings::repr_support::py_bool(self.inner.is_none())
                )
            }
        }
    };
    // Bind serde-backed pricing override getters and consuming builder setters.
    (
        @pricing_overrides $instrument:ty, $name:literal, $builder:ty, $builder_name:literal,
        module = $module:literal
    ) => {
        #[pyo3::pymethods]
        impl $instrument {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".instrument_pricing_overrides"))]
            #[getter]
            fn instrument_pricing_overrides<'py>(
                &self,
                py: pyo3::Python<'py>,
            ) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                $crate::bindings::json_bridge::serde_to_py(
                    py,
                    &self.inner.instrument_pricing_overrides,
                )
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".metric_pricing_overrides"))]
            #[getter]
            fn metric_pricing_overrides<'py>(
                &self,
                py: pyo3::Python<'py>,
            ) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                $crate::bindings::json_bridge::serde_to_py(
                    py,
                    &self.inner.metric_pricing_overrides,
                )
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".scenario_pricing_overrides"))]
            #[getter]
            fn scenario_pricing_overrides<'py>(
                &self,
                py: pyo3::Python<'py>,
            ) -> pyo3::PyResult<pyo3::Bound<'py, pyo3::PyAny>> {
                $crate::bindings::json_bridge::serde_to_py(
                    py,
                    &self.inner.scenario_pricing_overrides,
                )
            }
        }

        #[pyo3::pymethods]
        impl $builder {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($builder_name, ".instrument_pricing_overrides"))]
            #[pyo3(text_signature = "($self, value)")]
            fn instrument_pricing_overrides<'py>(
                mut slf: pyo3::PyRefMut<'py, Self>,
                py: pyo3::Python<'py>,
                value: &pyo3::Bound<'py, pyo3::PyAny>,
            ) -> pyo3::PyResult<pyo3::PyRefMut<'py, Self>> {
                let overrides: finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides =
                    $crate::bindings::module_utils::py_to_serde(
                        py,
                        value,
                        "instrument_pricing_overrides",
                    )?;
                let builder = $crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
                slf.inner = Some(builder.instrument_pricing_overrides(overrides));
                Ok(slf)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($builder_name, ".metric_pricing_overrides"))]
            #[pyo3(text_signature = "($self, value)")]
            fn metric_pricing_overrides<'py>(
                mut slf: pyo3::PyRefMut<'py, Self>,
                value: &pyo3::Bound<'py, pyo3::PyAny>,
            ) -> pyo3::PyResult<pyo3::PyRefMut<'py, Self>> {
                let overrides =
                    $crate::bindings::valuations::instruments::pricing::metric_pricing_overrides_from_py(
                        value,
                    )?;
                let builder = $crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
                slf.inner = Some(builder.metric_pricing_overrides(overrides));
                Ok(slf)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($builder_name, ".scenario_pricing_overrides"))]
            #[pyo3(text_signature = "($self, value)")]
            fn scenario_pricing_overrides<'py>(
                mut slf: pyo3::PyRefMut<'py, Self>,
                py: pyo3::Python<'py>,
                value: &pyo3::Bound<'py, pyo3::PyAny>,
            ) -> pyo3::PyResult<pyo3::PyRefMut<'py, Self>> {
                let overrides: finstack_quant_valuations::instruments::pricing_overrides::ScenarioPricingOverrides =
                    $crate::bindings::module_utils::py_to_serde(
                        py,
                        value,
                        "scenario_pricing_overrides",
                    )?;
                let builder = $crate::bindings::valuations::convert::take_builder(&mut slf.inner)?;
                slf.inner = Some(builder.scenario_pricing_overrides(overrides));
                Ok(slf)
            }
        }
    };
}
pub(crate) use instrument_envelope_methods;

/// Apply one consuming Rust setter inside a Python builder method.
///
/// Takes the wrapped Rust builder out of `$slf.inner` (``ValueError`` once
/// `build()` consumed it), stores `$apply(builder)` back and returns
/// `Ok($slf)` for chaining.
macro_rules! builder_set {
    ($slf:ident, $apply:expr_2021) => {{
        let b = $crate::bindings::valuations::convert::take_builder(&mut $slf.inner)?;
        $slf.inner = Some($apply(b));
        Ok($slf)
    }};
}
pub(crate) use builder_set;

/// Expose the Rust instrument's example with the Python class's stub docs.
macro_rules! instrument_example {
    ($ty:ident($name:literal), $rust:ty, module = $module:literal) => {
        #[::pyo3::pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".example"))]
            #[staticmethod]
            #[pyo3(text_signature = "()")]
            fn example() -> ::pyo3::PyResult<Self> {
                <$rust>::example()
                    .map(|inner| Self { inner })
                    .map_err($crate::errors::core_to_py)
            }
        }
    };
}
pub(crate) use instrument_example;

/// Declare an instrument and its builder over the canonical Rust types.
///
/// Each Python value stores the corresponding immutable Rust instrument.
/// The builder wraps the consuming Rust builder and supports continued
/// editing through the instrument's `to_builder()`. Supply `example` to
/// expose the Rust instrument's no-argument, fallible example factory.
macro_rules! py_typed_instrument {
    (
        $ty:ident($name:literal), $rust:ty,
        $builder:ident($builder_name:literal), $rust_builder:ty,
        $variant:ident, module = $module:literal, seed = $seed:expr_2021
        $(, $option:ident)* $(,)?
    ) => {
        #[doc = $crate::bindings::pydoc::pydoc!($module, $name)]
        #[::pyo3::pyclass(
            name = $name,
            module = "finstack_quant.valuations.instruments",
            frozen,
            skip_from_py_object
        )]
        #[derive(Clone)]
        pub struct $ty {
            pub(crate) inner: $rust,
        }

        #[doc = $crate::bindings::pydoc::pydoc!($module, $builder_name)]
        #[::pyo3::pyclass(
            name = $builder_name,
            module = "finstack_quant.valuations.instruments",
            skip_from_py_object
        )]
        pub struct $builder {
            inner: Option<$rust_builder>,
        }

        $crate::bindings::macros::serde_repr!($ty, $name);
        $crate::bindings::valuations::instruments::macros::instrument_envelope_methods!(
            $ty($name, module = $module),
            $variant,
            builder = $builder($builder_name, no_fields),
            seed = $seed,
        );
        $crate::bindings::valuations::instruments::macros::instrument_trait_methods!(
            $ty, $name, module = $module
        );

        #[::pyo3::pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_builder"))]
            fn to_builder(&self) -> $builder {
                $builder { inner: Some(self.inner.to_builder()) }
            }
        }
        $(
            $crate::bindings::valuations::instruments::macros::py_typed_instrument!(
                @option $option, $ty($name), $rust, $builder($builder_name), $module
            );
        )*
    };
    (@option instrument_expiry, $ty:ident($name:literal), $rust:ty, $builder:ident($builder_name:literal), $module:literal) => {
        #[::pyo3::pymethods]
        impl $ty {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".expiry"))]
            #[getter]
            fn expiry<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
                $crate::bindings::valuations::convert::instrument_expiry(py, &self.inner)
            }
        }
    };
    (@option example, $ty:ident($name:literal), $rust:ty, $builder:ident($builder_name:literal), $module:literal) => {
        $crate::bindings::valuations::instruments::macros::instrument_example!(
            $ty($name), $rust, module = $module
        );
    };
    (@option future_option, $ty:ident($name:literal), $rust:ty, $builder:ident($builder_name:literal), $module:literal) => {
        $crate::bindings::valuations::instruments::macros::py_typed_instrument!(
            @option example, $ty($name), $rust, $builder($builder_name), $module
        );
        $crate::bindings::valuations::instruments::macros::py_typed_instrument!(
            @option instrument_expiry, $ty($name), $rust, $builder($builder_name), $module
        );
        $crate::bindings::valuations::instruments::macros::py_instrument_getters!(
            $ty($name, module = $module) |s| {
                terms -> $crate::bindings::valuations::instruments::listed::PyFutureOptionTerms =
                    $crate::bindings::valuations::instruments::listed::PyFutureOptionTerms {
                        inner: s.inner.terms.clone(),
                    };
            }
        );

        $crate::bindings::valuations::instruments::macros::py_builder_setters!(
            $builder($builder_name, module = $module) |slf| {
                id(value: &str) {
                    let value = finstack_quant_core::types::InstrumentId::new(value);
                } => |builder| builder.id(value);
                terms(value: &$crate::bindings::valuations::instruments::listed::PyFutureOptionTerms) {
                    let value = value.inner.clone();
                } => |builder| builder.terms(value);
                attributes(value: &Bound<'_, PyAny>) {
                    let value = $crate::bindings::valuations::convert::attributes_from_py(value)?;
                } => |builder| builder.attributes(value);
            }
        );
    };
}
pub(crate) use py_typed_instrument;

/// Declare ordinary typed getters and resolve their docs from the owning stub.
macro_rules! py_instrument_getters {
    ($ty:ident($name:literal, module = $module:literal) |$wrapper:ident| {
        $($field:ident -> $field_type:ty = $value:expr_2021;)+
    }) => {
        $crate::bindings::macros::py_getters!($ty |$wrapper| {
            $(
                #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".", stringify!($field)))]
                $field -> $field_type = $value;
            )+
        });
    };
}
pub(crate) use py_instrument_getters;

/// Declare getters that use the attached interpreter to render a Rust value.
macro_rules! py_py_getters {
    ($ty:ident($name:literal, module = $module:literal) |$wrapper:ident, $py:ident, $py_lifetime:lifetime| {
        $($field:ident -> $field_type:ty = $value:expr_2021;)+
    }) => {
        #[::pyo3::pymethods]
        impl $ty {
            $(
                #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".", stringify!($field)))]
                #[getter]
                fn $field<$py_lifetime>(&self, $py: Python<$py_lifetime>) -> $field_type {
                    let $wrapper = self;
                    $value
                }
            )+
        }
    };
}
pub(crate) use py_py_getters;

/// Declare consuming builder setters. Conversion runs before taking the
/// Rust builder from its wrapper, so rejected input leaves it available.
macro_rules! py_builder_setters {
    ($ty:ident($name:literal, module = $module:literal) |$wrapper:ident| {
        $(
            $(#[$attr:meta])*
            $setter:ident($($argument:ident: $argument_type:ty),* $(,)?)
            $( { $($convert:tt)* } )? => |$builder:ident| $set:expr_2021;
        )+
    }) => {
        #[::pyo3::pymethods]
        impl $ty {
            $(
                #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".", stringify!($setter)))]
                $(#[$attr])*
                fn $setter<'py>(
                    mut $wrapper: PyRefMut<'py, Self>,
                    $($argument: $argument_type),*
                ) -> PyResult<PyRefMut<'py, Self>> {
                    $($($convert)*)?
                    let $builder = $crate::bindings::valuations::convert::take_builder(&mut $wrapper.inner)?;
                    $wrapper.inner = Some($set);
                    Ok($wrapper)
                }
            )+
        }
    };
}
pub(crate) use py_builder_setters;
