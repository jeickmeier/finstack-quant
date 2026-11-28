//! Shared `#[pymethods]` generators for serde-backed wrapper types.
//!
//! The crate enables PyO3's `multiple-pymethods`, so a block generated here
//! sits alongside the wrapper's hand-written `#[pymethods]` block.

/// Generate `to_json` / `from_json` / `__reduce__` for a wrapper holding
/// `pub(crate) inner: T` where `T: Serialize + DeserializeOwned`.
///
/// - `wire_methods!(PyType, RustType, "Name")` deserializes straight into the
///   wrapper.
/// - Append `validate` when the Rust type's invariants are checked by an
///   inherent `validate()` returning a `finstack_quant_core` error rather than
///   by its `Deserialize` impl.
/// - Pass `module = "finstack_quant.domain"` to take the `to_json`, `from_json`
///   and `__reduce__` docstrings from that module's stubs.
/// - Append `to_dict` to also generate `to_dict`, returning the canonical
///   serde shape as a plain `dict`.
/// - Append `arc` when the wrapper holds `inner: Arc<T>`. Such types (curves,
///   surfaces) do not derive `PartialEq` in Rust, so this arm also emits
///   `__eq__` comparing the canonical JSON wire form.
/// - Append `json_only` for a [`label_enum!`] wrapper: it emits `to_json` /
///   `from_json` without `__reduce__`, because label enums pickle through
///   their class constant.
/// - Append `from_inner` with `module = "finstack_quant.domain"` when the
///   wrapper defines `fn from_inner(RustType) -> Self` to attach extra
///   wrapper-only state (e.g. cached metadata that defaults to `None` on JSON
///   deserialization).
/// - Append `rust_json` (with optional `module = "finstack_quant.domain"`) when
///   the Rust type owns its wire form through inherent `from_json(&str)` /
///   `to_json()` methods (both returning `finstack_quant_core::Result`), so both
///   directions run the Rust checks. Unknown-field rejection follows each
///   object's declared closure: closed objects reject unknown keys, while a
///   declared open extension object (for example `CreditCalibrationDiagnostics`)
///   accepts and discards them.
macro_rules! wire_methods {
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [], |inner| inner,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json")));
        $crate::bindings::macros::wire_methods!(@reduce $py_type, $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")));
    };

    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, from_inner) => {
        $crate::bindings::macros::wire_methods!(
            @documented_json_ctor $py_type, $rust_type, $name, [], |inner| Self::from_inner(inner),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json"))
        );
        $crate::bindings::macros::wire_methods!(@reduce $py_type, $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")));
    };

    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, to_dict) => {
        $crate::bindings::macros::wire_methods!($py_type, $rust_type, $name, module = $module);
        $crate::bindings::macros::wire_methods!(
            @documented_to_dict $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_dict"))
        );
    };

    ($py_type:ident, $rust_type:ty, $name:literal) => {
        $crate::bindings::macros::wire_methods!(@json $py_type, $rust_type, $name, [], |inner| inner);
        $crate::bindings::macros::wire_methods!(@reduce $py_type);
    };
    ($py_type:ident, $rust_type:ty, $name:literal, to_dict) => {
        $crate::bindings::macros::wire_methods!($py_type, $rust_type, $name);
        $crate::bindings::macros::wire_methods!(@to_dict $py_type);
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, validate) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [], |inner| {
            inner.validate().map_err($crate::errors::core_to_py)?;
            inner
        },
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json")));
        $crate::bindings::macros::wire_methods!(@reduce $py_type, $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")));
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, validate, to_dict) => {
        $crate::bindings::macros::wire_methods!(
            $py_type,
            $rust_type,
            $name,
            module = $module,
            validate
        );
        $crate::bindings::macros::wire_methods!(
            @documented_to_dict $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_dict"))
        );
    };
    ($py_type:ident, $rust_type:ty, $name:literal, validate) => {
        $crate::bindings::macros::wire_methods!(@json $py_type, $rust_type, $name, [], |inner| {
            inner.validate().map_err($crate::errors::core_to_py)?;
            inner
        });
        $crate::bindings::macros::wire_methods!(@reduce $py_type);
    };
    ($py_type:ident, $rust_type:ty, $name:literal, validate, to_dict) => {
        $crate::bindings::macros::wire_methods!($py_type, $rust_type, $name, validate);
        $crate::bindings::macros::wire_methods!(@to_dict $py_type);
    };
    (@to_dict $py_type:ident) => {
        $crate::bindings::macros::wire_methods!(
            @documented_to_dict $py_type,
            concat!(
                "Return every field as a plain ``dict`` (canonical serde shape).\n\n",
                "Raises\n------\nValueError\n    If the value cannot be serialized."
            )
        );
    };
    (@documented_to_dict $py_type:ident, $doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $doc]
            #[pyo3(text_signature = "($self)")]
            fn to_dict<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                $crate::bindings::json_bridge::serde_to_py(py, &self.inner)
            }
        }
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, arc) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [*], |inner| {
            ::std::sync::Arc::new(inner)
        },
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json")));
        $crate::bindings::macros::wire_methods!(@reduce $py_type, $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")));
        $crate::bindings::macros::wire_methods!(@wire_eq $py_type);
    };
    ($py_type:ident, $rust_type:ty, $name:literal, arc) => {
        $crate::bindings::macros::wire_methods!(@json $py_type, $rust_type, $name, [*], |inner| {
            ::std::sync::Arc::new(inner)
        });
        $crate::bindings::macros::wire_methods!(@reduce $py_type);
        $crate::bindings::macros::wire_methods!(@wire_eq $py_type);
    };
    (@wire_eq $py_type:ident) => {
        #[::pyo3::pymethods]
        impl $py_type {
            /// Structural equality via the canonical JSON wire form.
            fn __eq__(&self, other: &::pyo3::Bound<'_, ::pyo3::PyAny>) -> ::pyo3::PyResult<bool> {
                use ::pyo3::types::PyAnyMethods;
                let Ok(other) = other.extract::<::pyo3::PyRef<'_, Self>>() else {
                    return Ok(false);
                };
                Ok(self.to_json()? == other.to_json()?)
            }
        }
    };
    ($py_type:ident, $rust_type:ty, $name:literal, json_only) => {
        $crate::bindings::macros::wire_methods!(@json $py_type, $rust_type, $name, [], |inner| inner);
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, rust_json) => {
        $crate::bindings::macros::wire_methods!(
            @rust_json $py_type,
            $rust_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json"))
        );
        $crate::bindings::macros::wire_methods!(@reduce $py_type, $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")));
    };
    ($py_type:ident, $rust_type:ty, $name:literal, rust_json) => {
        $crate::bindings::macros::wire_methods!(
            @rust_json $py_type,
            $rust_type,
            concat!(
                "Serialize this ", $name, " to its canonical JSON wire form.\n\n",
                "Returns\n-------\nstr\n    Compact JSON that ``from_json`` accepts.\n\n",
                "Raises\n------\nValueError\n    If the value cannot be serialized."
            ),
            concat!(
                "Deserialize a ", $name, " from its canonical JSON wire form.\n\n",
                "Parameters\n----------\njson : str\n    JSON produced by ``to_json`` (strict field names).\n\n",
                "Returns\n-------\n", $name, "\n    The reconstructed value.\n\n",
                "Raises\n------\nValueError\n    If the JSON is malformed, carries a key its object's declared closure rejects, or fails validation."
            )
        );
        $crate::bindings::macros::wire_methods!(@reduce $py_type);
    };
    (@rust_json $py_type:ident, $rust_type:ty, $to_doc:expr_2021, $from_doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $to_doc]
            #[allow(clippy::wrong_self_convention)]
            #[pyo3(text_signature = "($self)")]
            fn to_json(&self) -> ::pyo3::PyResult<String> {
                self.inner.to_json().map_err($crate::errors::core_to_py)
            }

            #[doc = $from_doc]
            #[staticmethod]
            #[pyo3(text_signature = "(json)")]
            fn from_json(json: &str) -> ::pyo3::PyResult<Self> {
                Ok(Self {
                    inner: <$rust_type>::from_json(json).map_err($crate::errors::core_to_py)?,
                })
            }
        }
    };
    (@json $py_type:ident, $rust_type:ty, $name:literal, [$($deref:tt)?], |$inner:ident| $checked:expr_2021) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [$($deref)?], |$inner| $checked,
            concat!(
                "Serialize this ", $name, " to its canonical JSON wire form.\n\n",
                "Returns\n-------\nstr\n    Compact JSON that ``from_json`` accepts.\n\n",
                "Raises\n------\nValueError\n    If the value cannot be serialized."
            ),
            concat!(
                "Deserialize a ", $name, " from its canonical JSON wire form.\n\n",
                "Parameters\n----------\njson : str\n    JSON produced by ``to_json`` (strict field names).\n\n",
                "Returns\n-------\n", $name, "\n    The reconstructed value.\n\n",
                "Raises\n------\nValueError\n    If the JSON is malformed, carries unknown fields, or fails validation."
            ));
    };
    (@documented_json $py_type:ident, $rust_type:ty, $name:literal, [$($deref:tt)?], |$inner:ident| $checked:expr_2021, $to_doc:expr_2021, $from_doc:expr_2021) => {
        $crate::bindings::macros::wire_methods!(
            @documented_json_ctor $py_type, $rust_type, $name, [$($deref)?],
            |$inner| Self { inner: $checked }, $to_doc, $from_doc
        );
    };
    (@documented_json_ctor $py_type:ident, $rust_type:ty, $name:literal, [$($deref:tt)?], |$inner:ident| $ctor:expr_2021, $to_doc:expr_2021, $from_doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $to_doc]
            #[allow(clippy::wrong_self_convention)]
            #[pyo3(text_signature = "($self)")]
            fn to_json(&self) -> ::pyo3::PyResult<String> {
                $crate::bindings::json_bridge::serialize_json_with_context(
                    &$($deref)? self.inner,
                    concat!("failed to serialize ", $name),
                )
            }

            #[doc = $from_doc]
            #[staticmethod]
            #[pyo3(text_signature = "(json)")]
            fn from_json(json: &str) -> ::pyo3::PyResult<Self> {
                let $inner: $rust_type =
                    $crate::bindings::json_bridge::deserialize_json_with_context(
                        json,
                        concat!("invalid ", $name, " JSON"),
                    )?;
                Ok($ctor)
            }
        }
    };
    (@reduce $py_type:ident) => {
        $crate::bindings::macros::wire_methods!(@reduce $py_type, concat!(
            "Support ``pickle`` (and therefore ``multiprocessing``, ``joblib``, ``dask``)\n",
            "through the same strict serde round-trip as ``to_json`` / ``from_json``."
        ));
    };
    (@reduce $py_type:ident, $doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $doc]
            fn __reduce__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<(::pyo3::Bound<'py, ::pyo3::PyAny>, (String,))> {
                use ::pyo3::types::PyAnyMethods;
                let from_json = py.get_type::<Self>().getattr("from_json")?;
                $crate::bindings::pickle_support::reduce_via_json(from_json, self.to_json()?)
            }
        }
    };
}
pub(crate) use wire_methods;

/// Generate `__repr__` for a wrapper holding `inner: T` where `T: Serialize`.
///
/// `serde_repr!(PyType, "Name")` renders `Name(id=..., field=value, ...)` from
/// the fields the wire form names (`repr_id_first_from_serde`): the `id` when
/// there is one, then the first few fields, with collections summarised. A
/// wrapper whose identifying fields deserve their own wording writes
/// `__repr__` by hand instead; a class has one or the other, and
/// `tests/test_repr.py` fails when it has neither.
macro_rules! serde_repr {
    ($py_type:ident, $name:literal) => {
        #[::pyo3::pymethods]
        impl $py_type {
            /// Return ``repr(self)``.
            fn __repr__(&self) -> String {
                $crate::bindings::repr_support::repr_id_first_from_serde($name, &self.inner)
            }
        }
    };
}
pub(crate) use serde_repr;

/// Generate the class surface of an enum-like wrapper holding
/// `pub(crate) inner: T` for a `Copy + PartialEq` Rust enum `T`.
///
/// Emits one class constant per `CONST => Variant` pair, `__str__` (the
/// label), `__repr__` (`Name.CONST`) and `__reduce__`, which pickles through
/// the class constant (`getattr(Name, "CONST")`). Insert `from_name` before
/// the variant list to also emit the `from_name` classmethod parsing a label
/// through `T: FromStr`.
///
/// The label is `T`'s `Display` form unless `label = |v| expr` (with `v:
/// &T`) follows `from_name`. Equality and hashing come from the
/// `#[pyclass(eq, hash)]` attributes; type-specific methods live in the
/// wrapper's own `#[pymethods]` block.
macro_rules! label_enum {
    ($py_type:ident, $rust_type:ident, $name:literal, { $($pairs:tt)+ }) => {
        $crate::bindings::macros::label_enum!(
            @impl $py_type, $rust_type, $name, |v| ::std::string::ToString::to_string(v),
            { $($pairs)+ }
        );
    };
    ($py_type:ident, $rust_type:ident, $name:literal, from_name, { $($pairs:tt)+ }) => {
        $crate::bindings::macros::label_enum!(
            @impl $py_type, $rust_type, $name, |v| ::std::string::ToString::to_string(v),
            { $($pairs)+ }
        );
        $crate::bindings::macros::label_enum!(@from_name $py_type, $rust_type, $name);
    };
    (
        $py_type:ident, $rust_type:ident, $name:literal, from_name,
        label = |$v:ident| $label:expr_2021, { $($pairs:tt)+ }
    ) => {
        $crate::bindings::macros::label_enum!(
            @impl $py_type, $rust_type, $name, |$v| $label, { $($pairs)+ }
        );
        $crate::bindings::macros::label_enum!(@from_name $py_type, $rust_type, $name);
    };
    (
        @impl $py_type:ident, $rust_type:ident, $name:literal, |$v:ident| $label:expr_2021,
        { $( $(#[$meta:meta])* $const:ident => $variant:ident ),+ $(,)? }
    ) => {
        impl $py_type {
            /// Name of the class constant holding this value.
            fn const_name(&self) -> &'static str {
                [$( (stringify!($const), $rust_type::$variant) ),+]
                    .into_iter()
                    .find(|(_, variant)| *variant == self.inner)
                    .map_or("?", |(name, _)| name)
            }

            /// Label returned by `__str__` (and parsed by `from_name`).
            fn label(&self) -> String {
                let $v = &self.inner;
                $label
            }
        }

        #[::pyo3::pymethods]
        impl $py_type {
            $(
                $(#[$meta])*
                #[classattr]
                const $const: $py_type = $py_type { inner: $rust_type::$variant };
            )+

            #[doc = concat!("Return ``repr(self)``: the class constant, e.g. ``", $name, ".NAME``.")]
            fn __repr__(&self) -> String {
                format!(concat!($name, ".{}"), self.const_name())
            }

            /// Return ``str(self)``: the canonical label.
            fn __str__(&self) -> String {
                self.label()
            }

            /// Support ``pickle`` by reconstructing the class constant.
            fn __reduce__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<(
                ::pyo3::Bound<'py, ::pyo3::PyAny>,
                (::pyo3::Bound<'py, ::pyo3::types::PyType>, &'static str),
            )> {
                use ::pyo3::types::PyAnyMethods;
                let getattr = py.import("builtins")?.getattr("getattr")?;
                Ok((getattr, (py.get_type::<Self>(), self.const_name())))
            }
        }
    };
    (@from_name $py_type:ident, $rust_type:ident, $name:literal) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = concat!(
                "Parse a ", $name, " from its label; the class docstring lists the accepted spellings.\n\n",
                "Parameters\n----------\nname : str\n    Label to parse.\n\n",
                "Returns\n-------\n", $name, "\n    The matching value.\n\n",
                "Raises\n------\nValueError\n    If ``name`` is not a recognised label."
            )]
            #[classmethod]
            #[pyo3(text_signature = "(cls, name)")]
            fn from_name(
                _cls: &::pyo3::Bound<'_, ::pyo3::types::PyType>,
                name: &str,
            ) -> ::pyo3::PyResult<Self> {
                name.parse::<$rust_type>()
                    .map(|inner| Self { inner })
                    .map_err($crate::errors::core_to_py)
            }
        }
    };
}
pub(crate) use label_enum;

/// Generate an extractor accepting a wrapper instance or a label string.
///
/// `typed_or_label!(vis fn name -> Inner, Wrapper, "expected text", |label| parse)`
/// returns `Wrapper.inner` for a wrapper, `parse` (a `PyResult<Inner>`) for a
/// `str`, and raises `TypeError("expected <expected text>")` otherwise.
macro_rules! typed_or_label {
    (
        $vis:vis fn $fn_name:ident -> $inner:ty, $wrapper:ty, $expected:literal,
        |$label:ident| $parse:expr_2021
    ) => {
        #[doc = concat!("Extract a value from a wrapper instance or its label; expects ", $expected, ".")]
        $vis fn $fn_name(obj: &::pyo3::Bound<'_, ::pyo3::PyAny>) -> ::pyo3::PyResult<$inner> {
            use ::pyo3::types::{PyAnyMethods, PyStringMethods};
            if let Ok(typed) = obj.extract::<::pyo3::PyRef<'_, $wrapper>>() {
                return Ok(typed.inner);
            }
            if let Ok(text) = obj.cast::<::pyo3::types::PyString>() {
                let $label: &str = &text.to_str()?;
                return $parse;
            }
            Err(::pyo3::exceptions::PyTypeError::new_err(concat!("expected ", $expected)))
        }
    };
}
pub(crate) use typed_or_label;

/// Generate read-only `#[getter]`s whose body is one expression.
///
/// `py_getters!(PyType |s| { /// docs \n name -> Ret = expr; ... })` expands
/// to a `#[pymethods]` block with one `#[getter] fn name(&self) -> Ret` per
/// entry. Inside `expr`, the binder (`s`) is the wrapper (`&self`), so a body
/// reads `s.inner.field`. Each entry's docstring is forwarded verbatim.
/// Getters that need `py`, a lifetime or more than one statement stay
/// hand-written.
macro_rules! py_getters {
    ($py_type:ident |$s:ident| { $( $(#[$doc:meta])* $name:ident -> $ret:ty = $body:expr_2021; )+ }) => {
        #[::pyo3::pymethods]
        impl $py_type {
            $(
                $(#[$doc])*
                #[getter]
                fn $name(&self) -> $ret {
                    let $s = self;
                    $body
                }
            )+
        }
    };
}
pub(crate) use py_getters;

/// Generate shared Arrow / pandas / Polars / PyArrow export methods for a
/// wrapper that implements `pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable>`.
///
/// Emits `to_arrow()`, `to_pandas()` (unless `custom_pandas`), `to_polars()`,
/// `to_pyarrow()`, `__arrow_c_stream__()`, `__arrow_c_schema__()`, and
/// `_repr_html_()`.
///
/// Forms:
/// - `tabular_methods!(PyType);`
/// - `tabular_methods!(PyType, index = "col");`
/// - `tabular_methods!(PyType, custom_pandas);`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain");`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain", index = "col");`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain", custom_pandas);`
macro_rules! tabular_methods {
    ($py_type:ident) => {
        $crate::bindings::macros::tabular_methods!(@arrow_core $py_type);
        $crate::bindings::macros::tabular_methods!(@pandas_plain $py_type);
    };

    ($py_type:ident, index = $col:literal) => {
        $crate::bindings::macros::tabular_methods!(@arrow_core $py_type);
        $crate::bindings::macros::tabular_methods!(@pandas_indexed $py_type, $col);
    };

    ($py_type:ident, custom_pandas) => {
        $crate::bindings::macros::tabular_methods!(@arrow_core $py_type);
    };

    ($py_type:ident, $name:literal, module = $module:literal) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))
        );
        $crate::bindings::macros::tabular_methods!(
            @pandas_plain $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pandas"))
        );
    };

    ($py_type:ident, $name:literal, module = $module:literal, index = $col:literal) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))
        );
        $crate::bindings::macros::tabular_methods!(
            @pandas_indexed $py_type,
            $col,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pandas"))
        );
    };

    ($py_type:ident, $name:literal, module = $module:literal, custom_pandas) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))
        );
    };

    (@arrow_core $py_type:ident) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core $py_type,
            concat!(
                "Return an ``ArrowTable`` representation.\n\n",
                "Returns\n-------\nArrowTable\n    Zero-copy Arrow ``RecordBatch`` wrapper implementing ``__arrow_c_stream__``.\n\n",
                "Raises\n------\nValueError\n    If the Arrow table cannot be constructed."
            ),
            concat!(
                "Return a ``polars.DataFrame`` representation (lazily imports ``polars``).\n\n",
                "Returns\n-------\npolars.DataFrame\n    DataFrame constructed via the Arrow PyCapsule interface.\n\n",
                "Raises\n------\nImportError\n    If ``polars`` is not installed."
            ),
            concat!(
                "Return a ``pyarrow.Table`` representation (lazily imports ``pyarrow``).\n\n",
                "Returns\n-------\npyarrow.Table\n    Zero-copy table constructed via the Arrow PyCapsule interface.\n\n",
                "Raises\n------\nImportError\n    If ``pyarrow`` is not installed."
            )
        );
    };

    (@arrow_core $py_type:ident, $to_arrow_doc:expr_2021, $to_polars_doc:expr_2021, $to_pyarrow_doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $to_arrow_doc]
            #[pyo3(text_signature = "($self)")]
            fn to_arrow(
                &self,
            ) -> ::pyo3::PyResult<$crate::bindings::core::table::PyArrowTable> {
                self.to_arrow_table()
            }

            #[doc = $to_polars_doc]
            #[pyo3(text_signature = "($self)")]
            fn to_polars<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.to_arrow_table()?)?;
                $crate::bindings::core::table::PyArrowTable::to_polars(&table, py)
            }

            #[doc = $to_pyarrow_doc]
            #[pyo3(text_signature = "($self)")]
            fn to_pyarrow<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.to_arrow_table()?)?;
                $crate::bindings::core::table::PyArrowTable::to_pyarrow(&table, py)
            }

            /// Export via the Arrow PyCapsule C-stream protocol (`arrow_array_stream`).
            #[pyo3(signature = (requested_schema = None))]
            fn __arrow_c_stream__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                requested_schema: Option<::pyo3::Bound<'py, ::pyo3::PyAny>>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                let _ = requested_schema;
                self.to_arrow_table()?.arrow_c_stream(py)
            }

            /// Export the Arrow schema via the Arrow PyCapsule interface (`arrow_schema`).
            fn __arrow_c_schema__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                self.to_arrow_table()?.arrow_c_schema(py)
            }

            /// Render as an HTML table preview in Jupyter notebooks.
            fn _repr_html_(&self) -> Option<String> {
                self.to_arrow_table().ok().map(|t| t.render_html())
            }
        }
    };

    (@pandas_plain $py_type:ident) => {
        $crate::bindings::macros::tabular_methods!(
            @pandas_plain $py_type,
            concat!(
                "Return a ``pandas.DataFrame`` representation (lazily imports ``pandas``).\n\n",
                "Returns\n-------\npandas.DataFrame\n    DataFrame constructed via PyArrow when installed, or directly from Arrow buffers.\n\n",
                "Raises\n------\nImportError\n    If ``pandas`` is not installed."
            )
        );
    };

    (@pandas_plain $py_type:ident, $doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $doc]
            #[pyo3(text_signature = "($self)")]
            fn to_pandas<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.to_arrow_table()?)?;
                $crate::bindings::core::table::PyArrowTable::to_pandas(&table, py)
            }
        }
    };

    (@pandas_indexed $py_type:ident, $col:literal) => {
        $crate::bindings::macros::tabular_methods!(
            @pandas_indexed $py_type,
            $col,
            concat!(
                "Return a ``pandas.DataFrame`` indexed by ``", $col, "`` (lazily imports ``pandas``).\n\n",
                "Returns\n-------\npandas.DataFrame\n    DataFrame indexed by ``", $col, "``.\n\n",
                "Raises\n------\nImportError\n    If ``pandas`` is not installed."
            )
        );
    };

    (@pandas_indexed $py_type:ident, $col:literal, $doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $doc]
            #[pyo3(text_signature = "($self)")]
            fn to_pandas<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                use ::pyo3::types::PyAnyMethods;
                let table = ::pyo3::Bound::new(py, self.to_arrow_table()?)?;
                let frame = $crate::bindings::core::table::PyArrowTable::to_pandas(&table, py)?;
                frame.call_method1("set_index", ($col,))
            }
        }
    };
}
pub(crate) use tabular_methods;
