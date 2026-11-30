//! Shared `#[pymethods]` generators for serde-backed wrapper types.
//!
//! The crate enables PyO3's `multiple-pymethods`, so a block generated here
//! sits alongside the wrapper's hand-written `#[pymethods]` block.

/// Generate `to_json` / `from_json` / `__reduce__` for a wrapper holding
/// `pub(crate) inner: T` where `T: Serialize + DeserializeOwned`.
///
/// - `wire_methods!(PyType, RustType, "Name", module = "finstack_quant.domain")`
///   deserializes straight into the wrapper.
/// - Append `validate` when the Rust type's invariants are checked by an
///   inherent `validate()` returning a `finstack_quant_core` error rather than
///   by its `Deserialize` impl. Use `validate = method` for an alternate Rust
///   validator or `validate_with = path::to_mapper` for another crate's typed
///   validation error.
/// - Pass `module = "finstack_quant.domain"` to take the `to_json`, `from_json`
///   and `__reduce__` docstrings from that module's stubs.
/// - Append `to_dict` with `module = "finstack_quant.domain"` to also
///   generate `to_dict`, returning the canonical serde shape as a plain `dict`.
/// - Append `arc` when the wrapper holds `inner: Arc<T>`. Such types (curves,
///   surfaces) do not derive `PartialEq` in Rust, so this arm also emits
///   `__eq__` comparing the canonical JSON wire form.
/// - Append `json_only` for a [`label_enum!`] wrapper: it emits `to_json` /
///   `from_json` without `__reduce__`, because label enums pickle through
///   their class constant.
/// - Use `encode = method, decode = method` for a wrapper with a custom
///   canonical wire representation, or `decode = method` when only decoding is
///   custom and encoding is standard GIL-released `serde_json::to_string`.
///   The encoder receives `&self` and the attached Python token, and the
///   decoder receives the token and JSON text. Append `input = name` when the
///   decoder's Python keyword differs from `json`.
/// - Append `rust_json` when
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

    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, to_dict) => {
        $crate::bindings::macros::wire_methods!($py_type, $rust_type, $name, module = $module);
        $crate::bindings::macros::wire_methods!(
            @documented_to_dict $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_dict"))
        );
    };

    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, validate) => {
        $crate::bindings::macros::wire_methods!(
            $py_type, $rust_type, $name, module = $module, validate_with = $crate::errors::core_to_py
        );
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, validate = $validator:ident) => {
        $crate::bindings::macros::wire_methods!(
            @validated $py_type, $rust_type, $name, $module, $validator, $crate::errors::core_to_py
        );
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, validate_with = $mapper:path) => {
        $crate::bindings::macros::wire_methods!(
            @validated $py_type, $rust_type, $name, $module, validate, $mapper
        );
    };
    (@validated $py_type:ident, $rust_type:ty, $name:literal, $module:literal, $validator:ident, $mapper:path) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [], |inner| {
            inner.$validator().map_err($mapper)?;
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
    (@wire_eq $py_type:ident) => {
        #[::pyo3::pymethods]
        impl $py_type {
            fn __eq__(&self, other: &::pyo3::Bound<'_, ::pyo3::PyAny>) -> ::pyo3::PyResult<bool> {
                use ::pyo3::types::PyAnyMethods;
                let Ok(other) = other.extract::<::pyo3::PyRef<'_, Self>>() else {
                    return Ok(false);
                };
                Ok(self.to_json()? == other.to_json()?)
            }
        }
    };
    ($py_type:ident, $rust_type:ty, $name:literal, module = $module:literal, json_only) => {
        $crate::bindings::macros::wire_methods!(@documented_json $py_type, $rust_type, $name, [], |inner| inner,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json")));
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
    ($py_type:ident, $name:literal, module = $module:literal, decode = $decode:ident) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json"))]
            #[allow(clippy::wrong_self_convention)]
            #[pyo3(text_signature = "($self)")]
            fn to_json(&self, py: ::pyo3::Python<'_>) -> ::pyo3::PyResult<String> {
                py.detach(|| ::serde_json::to_string(&self.inner)).map_err(|error| {
                    $crate::errors::serde_json_to_py(error, concat!("failed to serialize ", $name))
                })
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json"))]
            #[staticmethod]
            #[pyo3(text_signature = "(json)")]
            fn from_json(py: ::pyo3::Python<'_>, json: &str) -> ::pyo3::PyResult<Self> {
                Self::$decode(py, json)
            }
        }
        $crate::bindings::macros::wire_methods!(
            @reduce_json $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")),
            |value, py| value.to_json(py)
        );
    };
    ($py_type:ident, $name:literal, module = $module:literal, encode = $encode:ident, decode = $decode:ident) => {
        $crate::bindings::macros::wire_methods!(
            $py_type, $name, module = $module, encode = $encode, decode = $decode, input = json
        );
    };
    (
        $py_type:ident, $name:literal, module = $module:literal,
        encode = $encode:ident, decode = $decode:ident, input = $input:ident
    ) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_json"))]
            #[allow(clippy::wrong_self_convention)]
            fn to_json(&self, py: ::pyo3::Python<'_>) -> ::pyo3::PyResult<String> {
                self.$encode(py)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_json"))]
            #[staticmethod]
            fn from_json(py: ::pyo3::Python<'_>, $input: &str) -> ::pyo3::PyResult<Self> {
                Self::$decode(py, $input)
            }
        }
        $crate::bindings::macros::wire_methods!(
            @reduce_json $py_type,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__")),
            |value, py| value.to_json(py)
        );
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
    (@documented_json $py_type:ident, $rust_type:ty, $name:literal, [$($deref:tt)?], |$inner:ident| $checked:expr_2021, $to_doc:expr_2021, $from_doc:expr_2021) => {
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
                Ok(Self { inner: $checked })
            }
        }
    };
    (@reduce $py_type:ident, $doc:expr_2021) => {
        $crate::bindings::macros::wire_methods!(@reduce_json $py_type, $doc, |value, py| value.to_json());
    };
    (@reduce_json $py_type:ident, $doc:expr_2021, |$value:ident, $py:ident| $encoded:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $doc]
            fn __reduce__<'py>(
                &self,
                $py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<(::pyo3::Bound<'py, ::pyo3::PyAny>, (String,))> {
                use ::pyo3::types::PyAnyMethods;
                let $value = self;
                let from_json = $py.get_type::<Self>().getattr("from_json")?;
                $crate::bindings::pickle_support::reduce_via_json(from_json, $encoded?)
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
/// wrapper can use `field_order` to keep the field renderer's order or
/// `enum_fields` to render unit variants as constants and include payload
/// fields for data variants. A wrapper whose identifying fields need custom
/// wording writes `__repr__` by hand. `tests/test_repr.py` requires a repr.
macro_rules! serde_repr {
    ($(#[$doc:meta])* $py_type:ident, $name:literal) => {
        $crate::bindings::macros::serde_repr!(
            @impl $(#[$doc])* $py_type, $name, [], repr_id_first_from_serde
        );
    };
    ($(#[$doc:meta])* $py_type:ident, $name:literal, arc) => {
        $crate::bindings::macros::serde_repr!(
            @impl $(#[$doc])* $py_type, $name, [*], repr_id_first_from_serde
        );
    };
    ($(#[$doc:meta])* $py_type:ident, $name:literal, variant) => {
        $crate::bindings::macros::serde_repr!(
            @impl $(#[$doc])* $py_type, $name, [], constructor_repr_from_serde
        );
    };
    ($(#[$doc:meta])* $py_type:ident, $name:literal, field_order) => {
        $crate::bindings::macros::serde_repr!(
            @impl $(#[$doc])* $py_type, $name, [], repr_from_serde
        );
    };
    ($(#[$doc:meta])* $py_type:ident, $name:literal, enum_fields) => {
        $crate::bindings::macros::serde_repr!(
            @impl $(#[$doc])* $py_type, $name, [], enum_repr_from_serde
        );
    };
    (@impl $(#[$doc:meta])* $py_type:ident, $name:literal, [$($deref:tt)?], $render:ident) => {
        #[::pyo3::pymethods]
        impl $py_type {
            $(#[$doc])*
            fn __repr__(&self) -> String {
                $crate::bindings::repr_support::$render($name, &$($deref)? self.inner)
            }
        }
    };
}
pub(crate) use serde_repr;

/// Generate the Python variants, display and pickle protocol of a unit enum.
///
/// The constants form exposes `Name.CONST`; `variants = static_methods`
/// and `variants = class_methods` expose no-argument factories instead.
/// A member can specify a Python spelling with `rust_name as "PythonName"`. All
/// callable documentation is read from the owning stub. Type-specific
/// properties live in the wrapper's own `#[pymethods]` block.
///
/// Explicit forms supply the existing repr and, when distinct, string
/// formatting. Use `from_str(parameter)` or `new(parameter)` when the type
/// parses a label through a static method or a constructor. Use `from_name`
/// on the constants shorthand to parse via the native `FromStr` impl.
/// Use `members = variants` for a copyable enum whose existing Python surface
/// exposes a member dictionary and reconstructs values through the constructor.
macro_rules! label_enum {
    (
        $py_type:ident, $name:literal, module = $module:literal,
        members = $members:expr_2021,
        label = |$value:ident| $label:expr_2021,
        new($parameter:ident) => $parse:expr_2021 $(,)?
    ) => {
        $crate::bindings::macros::label_enum!(
            @parse $py_type, $name, $module, new($parameter) => $parse
        );

        impl $py_type {
            fn enum_label(&self) -> String {
                let $value = &self.inner;
                $label
            }
        }

        #[::pyo3::pymethods]
        impl $py_type {
            #[classattr]
            fn __members__(py: ::pyo3::Python<'_>) -> ::pyo3::PyResult<::pyo3::Bound<'_, ::pyo3::types::PyDict>> {
                use ::pyo3::types::PyDictMethods as _;
                let members = ::pyo3::types::PyDict::new(py);
                for inner in $members {
                    let member = Self { inner: *inner };
                    members.set_item(member.enum_label().to_ascii_uppercase(), member)?;
                }
                Ok(members)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__class_getitem__"))]
            #[classmethod]
            fn __class_getitem__(
                cls: &::pyo3::Bound<'_, ::pyo3::types::PyType>,
                key: &str,
            ) -> ::pyo3::PyResult<Self> {
                use ::pyo3::types::PyAnyMethods as _;
                let members = cls.getattr("__members__")?;
                Ok(*members.get_item(key)?.extract::<::pyo3::PyRef<'_, Self>>()?)
            }

            fn __str__(&self) -> String {
                self.enum_label()
            }

            fn __repr__(&self) -> String {
                format!(concat!($name, ".{}"), self.enum_label().to_ascii_uppercase())
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__"))]
            fn __reduce__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> (::pyo3::Bound<'py, ::pyo3::types::PyType>, (String,)) {
                (py.get_type::<Self>(), (self.enum_label(),))
            }
        }
    };
    ($py_type:ident, $rust_type:path, $name:literal, module = $module:literal, { $($pairs:tt)+ }) => {
        $crate::bindings::macros::label_enum!(
            $py_type, $rust_type, $name, module = $module,
            variants = constants,
            label = |value| Ok(::std::string::ToString::to_string(value)),
            repr = |_value, variant| Ok(format!(concat!($name, ".{}"), variant)),
            { $($pairs)+ }
        );
    };
    (
        $py_type:ident, $rust_type:path, $name:literal, module = $module:literal, from_name,
        $(label = |$v:ident| $label:expr_2021, )?
        { $($pairs:tt)+ }
    ) => {
        $crate::bindings::macros::label_enum!(
            $py_type, $rust_type, $name, module = $module,
            variants = constants,
            label = |value| $crate::bindings::macros::label_enum!(@display value $(, |$v| $label)?),
            repr = |_value, variant| Ok(format!(concat!($name, ".{}"), variant)),
            { $($pairs)+ }
        );
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".from_name"))]
            #[classmethod]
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
    (
        $py_type:ident, $rust_type:path, $name:literal, module = $module:literal,
        variants = $style:ident,
        $(label = |$value:ident| $label:expr_2021, )?
        repr = |$repr_value:ident, $repr_name:ident| $repr:expr_2021,
        $($parser:ident($parameter:ident) => $parse:expr_2021, )?
        { $( $(#[$meta:meta])* $member:ident $(as $alias:literal)? => $variant:ident ),+ $(,)? }
    ) => {
        $crate::bindings::macros::label_enum!(
            @variants $style, $py_type, $rust_type, $name, $module,
            { $( $(#[$meta])* $member $(as $alias)? => $variant ),+ }
        );
        $(
            $crate::bindings::macros::label_enum!(
                @parse $py_type, $name, $module, $parser($parameter) => $parse
            );
        )?

        impl $py_type {
            /// Python member that exposes this Rust variant.
            fn variant_name(&self) -> ::pyo3::PyResult<&'static str> {
                [$(
                    (
                        $crate::bindings::macros::label_enum!(@member_name $member $(as $alias)?),
                        <$rust_type>::$variant,
                    )
                ),+]
                    .into_iter()
                    .find(|(_, variant)| *variant == self.inner)
                    .map(|(member, _)| member)
                    .ok_or_else(|| $crate::errors::value_error(concat!(
                        $name, " variant has no Python member"
                    )))
            }
        }

        #[::pyo3::pymethods]
        impl $py_type {
            fn __repr__(&self) -> ::pyo3::PyResult<String> {
                let $repr_value = &self.inner;
                let $repr_name = self.variant_name()?;
                $repr
            }

            fn __str__(&self) -> ::pyo3::PyResult<String> {
                $crate::bindings::macros::label_enum!(@string self $(, |$value| $label)?)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__reduce__"))]
            fn __reduce__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<(
                ::pyo3::Bound<'py, ::pyo3::PyAny>,
                ::pyo3::Bound<'py, ::pyo3::types::PyTuple>,
            )> {
                $crate::bindings::macros::label_enum!(
                    @pickle $style, py, py.get_type::<Self>(), self.variant_name()?
                )
            }
        }
    };
    (@display $value:ident) => {
        Ok(::std::string::ToString::to_string($value))
    };
    (@display $value:ident, |$param:ident| $label:expr_2021) => {{
        let $param = $value;
        Ok($label)
    }};
    (@string $self:ident) => {
        $self.__repr__()
    };
    (@string $self:ident, |$value:ident| $label:expr_2021) => {{
        let $value = &$self.inner;
        $label
    }};
    (@member_name $member:ident) => {
        stringify!($member)
    };
    (@member_name $member:ident as $alias:literal) => {
        $alias
    };
    (
        @variants constants, $py_type:ident, $rust_type:path, $name:literal, $module:literal,
        { $( $(#[$meta:meta])* $member:ident $(as $alias:literal)? => $variant:ident ),+ }
    ) => {
        #[::pyo3::pymethods]
        impl $py_type {
            $(
                $(#[$meta])*
                #[classattr]
                $(#[pyo3(name = $alias)])?
                const $member: Self = Self { inner: <$rust_type>::$variant };
            )+
        }
    };
    (
        @variants static_methods, $py_type:ident, $rust_type:path, $name:literal, $module:literal,
        $pairs:tt
    ) => {
        $crate::bindings::macros::label_enum!(
            @methods $py_type, $rust_type, $name, $module, staticmethod, (), $pairs
        );
    };
    (
        @variants class_methods, $py_type:ident, $rust_type:path, $name:literal, $module:literal,
        $pairs:tt
    ) => {
        $crate::bindings::macros::label_enum!(
            @methods $py_type, $rust_type, $name, $module, classmethod,
            (_cls: &::pyo3::Bound<'_, ::pyo3::types::PyType>), $pairs
        );
    };
    (
        @methods $py_type:ident, $rust_type:path, $name:literal, $module:literal,
        $method_attr:ident, $parameters:tt,
        { $( $(#[$meta:meta])* $member:ident $(as $alias:literal)? => $variant:ident ),+ }
    ) => {
        #[::pyo3::pymethods]
        impl $py_type {
            $(
                $(#[$meta])*
                #[doc = $crate::bindings::pydoc::pydoc!(
                    $module,
                    concat!($name, ".", $crate::bindings::macros::label_enum!(@member_name $member $(as $alias)?))
                )]
                #[$method_attr]
                $(#[pyo3(name = $alias)])?
                fn $member $parameters -> Self {
                    Self { inner: <$rust_type>::$variant }
                }
            )+
        }
    };
    (@parse $py_type:ident, $name:literal, $module:literal, new($parameter:ident) => $parse:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".__init__"))]
            #[new]
            fn new($parameter: &str) -> ::pyo3::PyResult<Self> {
                $parse.map(|inner| Self { inner })
            }
        }
    };
    (@parse $py_type:ident, $name:literal, $module:literal, $method:ident($parameter:ident) => $parse:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".", stringify!($method)))]
            #[staticmethod]
            fn $method($parameter: &str) -> ::pyo3::PyResult<Self> {
                $parse.map(|inner| Self { inner })
            }
        }
    };
    (@pickle constants, $py:ident, $class:expr_2021, $name:expr_2021) => {{
        use ::pyo3::types::PyAnyMethods as _;
        let getattr = $py.import("builtins")?.getattr("getattr")?;
        let args = ::pyo3::IntoPyObject::into_pyobject(($class, $name), $py)?;
        Ok((getattr, args))
    }};
    (@pickle $style:ident, $py:ident, $class:expr_2021, $name:expr_2021) => {{
        use ::pyo3::types::PyAnyMethods as _;
        let factory = $class.getattr($name)?;
        Ok((factory, ::pyo3::types::PyTuple::empty($py)))
    }};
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
            Err($crate::errors::type_error(concat!("expected ", $expected)))
        }
    };
}
pub(crate) use typed_or_label;

/// Generate read-only `#[getter]`s whose body is one expression.
///
/// Forms:
/// - `py_getters!(PyType |s| { #[doc = pydoc!(...)] name -> Ret = expr; ... })`
/// - `py_getters!(PyType("ClassName", module = "finstack_quant.mod") |s| { name -> Ret = expr; ... })`
///   resolves each entry's docstring automatically from `pydoc!(module, "ClassName.<name>")`.
///
/// Inside `expr`, the binder (`s`) is the wrapper (`&self`), so a body reads
/// `s.inner.field`. Getters that need `py` use [`py_py_getters!`] or [`serde_getters!`].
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
    ($py_type:ident($cls:literal, module = $module:literal) |$s:ident| { $( $name:ident -> $ret:ty = $body:expr_2021; )+ }) => {
        $crate::bindings::macros::py_getters!($py_type |$s| {
            $(
                #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($cls, ".", stringify!($name)))]
                $name -> $ret = $body;
            )+
        });
    };
}
pub(crate) use py_getters;

/// Generate read-only `#[getter]`s that require the attached Python token `py`.
///
/// `py_py_getters!(PyType("ClassName", module = "finstack_quant.mod") |s, py, 'py| { name -> Ret = expr; ... })`
/// resolves each entry's docstring from `pydoc!(module, "ClassName.<name>")`.
macro_rules! py_py_getters {
    ($py_type:ident($name:literal, module = $module:literal) |$wrapper:ident, $py:ident, $py_lifetime:lifetime| {
        $($field:ident -> $field_type:ty = $value:expr_2021;)+
    }) => {
        #[::pyo3::pymethods]
        impl $py_type {
            $(
                #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".", stringify!($field)))]
                #[getter]
                fn $field<$py_lifetime>(&self, $py: ::pyo3::Python<$py_lifetime>) -> $field_type {
                    let $wrapper = self;
                    $value
                }
            )+
        }
    };
}
pub(crate) use py_py_getters;

/// Generate read-only `#[getter]`s that convert a Rust field via `serde_to_py`.
///
/// `serde_getters!(PyType("ClassName", module = "finstack_quant.mod") |s| { name = &s.inner.field; ... })`
/// emits `fn name<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>>`.
macro_rules! serde_getters {
    ($py_type:ident($name:literal, module = $module:literal) |$wrapper:ident| {
        $($field:ident = $value:expr_2021;)+
    }) => {
        $crate::bindings::macros::py_py_getters!($py_type($name, module = $module) |$wrapper, py, 'py| {
            $(
                $field -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> =
                    $crate::bindings::json_bridge::serde_to_py(py, $value);
            )+
        });
    };
}
pub(crate) use serde_getters;

/// Generate shared Arrow / pandas / Polars / PyArrow export methods for a
/// wrapper that implements `to_arrow_table(&self)` (or a parameterized builder).
///
/// Zero-arg forms:
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain");`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain", index = "col");`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain", unnamed_index = "col");`
/// - `tabular_methods!(PyType, "Name", module = "finstack_quant.domain", custom_pandas);`
///
/// Parameterized forms:
/// - Optional argument with default (also emits `__arrow_c_stream__`, `__arrow_c_schema__`, `_repr_html_`):
///   `tabular_methods!(PyType, "Name", module = "...", builder = method, arg = (param: Ty = default) [, html_arg = expr] [, custom_pandas]);`
/// - Required argument (omits zero-arg C-stream / HTML protocol methods):
///   `tabular_methods!(PyType, "Name", module = "...", builder = method, required_arg = (param: Ty) [, index = "col"]);`
macro_rules! tabular_methods {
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

    ($py_type:ident, $name:literal, module = $module:literal, index = $col:expr_2021) => {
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

    ($py_type:ident, $name:literal, module = $module:literal, unnamed_index = $col:literal) => {
        $crate::bindings::macros::tabular_methods!(
            $py_type, $name, module = $module, custom_pandas
        );
        $crate::bindings::macros::tabular_methods!(
            @pandas_indexed $py_type,
            $col,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pandas")),
            rename_axis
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

    (
        $py_type:ident, $name:literal, module = $module:literal,
        builder = $builder:ident,
        arg = ($arg:ident : $arg_ty:ty = $default:expr_2021)
    ) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core_opt $py_type, $builder, $arg, $arg_ty, $default, $default,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))
        );
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pandas"))]
            #[pyo3(signature = ($arg = $default))]
            fn to_pandas<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                $crate::bindings::core::table::PyArrowTable::to_pandas(&table, py)
            }
        }
    };

    (
        $py_type:ident, $name:literal, module = $module:literal,
        builder = $builder:ident,
        arg = ($arg:ident : $arg_ty:ty = $default:expr_2021),
        html_arg = $html_default:expr_2021,
        custom_pandas
    ) => {
        $crate::bindings::macros::tabular_methods!(
            @arrow_core_opt $py_type, $builder, $arg, $arg_ty, $default, $html_default,
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars")),
            $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))
        );
    };

    (
        $py_type:ident, $name:literal, module = $module:literal,
        builder = $builder:ident,
        required_arg = ($arg:ident : $arg_ty:ty)
        $(, index = $col:expr_2021)?
    ) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_arrow"))]
            fn to_arrow(
                &self,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<$crate::bindings::core::table::PyArrowTable> {
                self.$builder($arg)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pandas"))]
            fn to_pandas<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                let frame = $crate::bindings::core::table::PyArrowTable::to_pandas(&table, py)?;
                $(
                    use ::pyo3::types::PyAnyMethods;
                    let frame = frame.call_method1("set_index", ($col,))?;
                )?
                Ok(frame)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_polars"))]
            fn to_polars<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                $crate::bindings::core::table::PyArrowTable::to_polars(&table, py)
            }

            #[doc = $crate::bindings::pydoc::pydoc!($module, concat!($name, ".to_pyarrow"))]
            fn to_pyarrow<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                $crate::bindings::core::table::PyArrowTable::to_pyarrow(&table, py)
            }
        }
    };

    (@arrow_core_opt $py_type:ident, $builder:ident, $arg:ident, $arg_ty:ty, $default:expr_2021, $html_default:expr_2021, $to_arrow_doc:expr_2021, $to_polars_doc:expr_2021, $to_pyarrow_doc:expr_2021) => {
        #[::pyo3::pymethods]
        impl $py_type {
            #[doc = $to_arrow_doc]
            #[pyo3(signature = ($arg = $default))]
            fn to_arrow(
                &self,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<$crate::bindings::core::table::PyArrowTable> {
                self.$builder($arg)
            }

            #[doc = $to_polars_doc]
            #[pyo3(signature = ($arg = $default))]
            fn to_polars<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                $crate::bindings::core::table::PyArrowTable::to_polars(&table, py)
            }

            #[doc = $to_pyarrow_doc]
            #[pyo3(signature = ($arg = $default))]
            fn to_pyarrow<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                $arg: $arg_ty,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::PyAny>> {
                let table = ::pyo3::Bound::new(py, self.$builder($arg)?)?;
                $crate::bindings::core::table::PyArrowTable::to_pyarrow(&table, py)
            }

            #[pyo3(signature = (requested_schema = None))]
            fn __arrow_c_stream__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                requested_schema: Option<::pyo3::Bound<'py, ::pyo3::PyAny>>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                let _ = requested_schema;
                self.$builder($default)?.arrow_c_stream(py)
            }

            fn __arrow_c_schema__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                self.$builder($default)?.arrow_c_schema(py)
            }

            fn _repr_html_(&self) -> Option<String> {
                self.$builder($html_default).ok().map(|t| t.render_html())
            }
        }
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

            #[pyo3(signature = (requested_schema = None))]
            fn __arrow_c_stream__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
                requested_schema: Option<::pyo3::Bound<'py, ::pyo3::PyAny>>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                let _ = requested_schema;
                self.to_arrow_table()?.arrow_c_stream(py)
            }

            fn __arrow_c_schema__<'py>(
                &self,
                py: ::pyo3::Python<'py>,
            ) -> ::pyo3::PyResult<::pyo3::Bound<'py, ::pyo3::types::PyCapsule>> {
                self.to_arrow_table()?.arrow_c_schema(py)
            }

            fn _repr_html_(&self) -> Option<String> {
                self.to_arrow_table().ok().map(|t| t.render_html())
            }
        }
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

    (@pandas_indexed $py_type:ident, $col:expr_2021, $doc:expr_2021 $(, $rename:ident)?) => {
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
                let frame = frame.call_method1("set_index", ($col,))?;
                $(let frame = frame.call_method1(stringify!($rename), (py.None(),))?;)?
                Ok(frame)
            }
        }
    };
}
pub(crate) use tabular_methods;
