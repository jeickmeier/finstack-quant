//! Shared WASM macros: handle methods (`json_round_trip!`, `wasm_getters!` and
//! `enum_factories!`) and functions that check one input (`checked_inputs!`).

/// Generate functions that parse one input with its Rust type and return the
/// checked value in canonical form.
///
/// Each row is the function's JSDoc, then
/// `fn rust_name(param: RustType => "accepted type") -> "returned type" as jsName;`.
macro_rules! checked_inputs {
    ($(
        $(#[$doc:meta])*
        fn $fn_name:ident($param:ident: $ty:ty => $accepted:literal) -> $returned:literal as $js_name:ident;
    )+) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen::prelude::wasm_bindgen(
                js_name = $js_name,
                unchecked_return_type = $returned
            )]
            pub fn $fn_name(
                #[wasm_bindgen(unchecked_param_type = $accepted)]
                $param: wasm_bindgen::JsValue,
            ) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
                $crate::utils::to_js_value(&$crate::utils::input::from_js_json::<$ty>(
                    &$param,
                    stringify!($param),
                )?)
            }
        )+
    };
}

/// Generate the `fromJson` / `toJson` pair for a handle wrapping a serde
/// type (or `Arc<T>`) in `inner`.
///
/// Both exits use the canonical Rust serde form, so the JSON is the same text
/// Python `to_json` / `from_json` exchange. The arms mirror Python's
/// `wire_methods!`:
/// - Default: accepts `JsonInput` (JSON text or plain object).
/// - `string`: restricts `fromJson`'s TypeScript input type to `string` (for
///   quoted-string enums/ratings).
/// - `arc`: wraps `inner` in `Arc<T>` on load and dereferences `&*self.inner`
///   on save.
/// - `validate`: runs inherent `validate()` after deserializing rather than
///   relying on `Deserialize`.
/// - `rust_json <RustType>`: owns its wire form through inherent
///   `from_json(&str)` / `to_json()` methods.
macro_rules! json_round_trip {
    ($js:ident, $class:ident) => {
        json_round_trip!(
            @impl $js, $class, "JsonInput",
            "Unknown fields are rejected where the Rust type denies them.",
            |json| $crate::utils::input::from_js_json(&json, "json")?,
            |inner| serde_json::to_string(inner).map_err($crate::utils::to_js_err)
        );
    };
    ($js:ident, $class:ident, string) => {
        json_round_trip!(
            @impl $js, $class, "string",
            "Unknown fields are rejected where the Rust type denies them.",
            |json| $crate::utils::input::from_js_json(&json, "json")?,
            |inner| serde_json::to_string(inner).map_err($crate::utils::to_js_err)
        );
    };
    ($js:ident, $class:ident, arc) => {
        json_round_trip!(
            @impl $js, $class, "JsonInput",
            "Unknown fields are rejected where the Rust type denies them.",
            |json| ::std::sync::Arc::new($crate::utils::input::from_js_json(&json, "json")?),
            |inner| serde_json::to_string(&**inner).map_err($crate::utils::to_js_err)
        );
    };
    ($js:ident, $class:ident, validate) => {
        json_round_trip!(
            @impl $js, $class, "JsonInput",
            "Unknown fields are rejected where the Rust type denies them and the Rust validation rules are applied again.",
            |json| {
                let loaded = Self {
                    inner: $crate::utils::input::from_js_json(&json, "json")?,
                };
                loaded.inner.validate().map_err($crate::utils::to_js_err)?;
                loaded.inner
            },
            |inner| serde_json::to_string(inner).map_err($crate::utils::to_js_err)
        );
    };
    ($js:ident, $class:ident, rust_json $rust:ty) => {
        json_round_trip!(
            @impl $js, $class, "JsonInput",
            "Unknown fields are rejected where the Rust type denies them and the Rust validation rules are applied again.",
            |json| <$rust>::from_json(&$crate::utils::input::json_text(&json, "json")?)
                .map_err($crate::utils::to_js_err)?,
            |inner| inner.to_json().map_err($crate::utils::to_js_err)
        );
    };
    (@impl $js:ident, $class:ident, $param_ty:literal, $validation_doc:literal, |$json:ident| $load:expr_2021, |$inner:ident| $dump:expr_2021) => {
        #[wasm_bindgen::prelude::wasm_bindgen(js_class = $class)]
        impl $js {
            /// Load a handle from its canonical JSON wire form, the same form
            /// Python `from_json` reads.
            ///
            #[doc = $validation_doc]
            /// @param json - Canonical JSON for this type, as JSON text or a plain object.
            /// @returns The validated handle.
            ///
            /// # Errors
            ///
            /// Throws a `TypeError` (`kind: "invalid_type"`) if `json` is neither
            /// a string nor a plain object, and a `validation` error if it is
            /// malformed or fails the type's validation.
            #[wasm_bindgen(js_name = fromJson)]
            pub fn from_json(
                #[wasm_bindgen(unchecked_param_type = $param_ty)] json: wasm_bindgen::JsValue,
            ) -> Result<$js, wasm_bindgen::JsValue> {
                let $json = json;
                Ok(Self { inner: $load })
            }

            /// Serialize to the canonical JSON wire form accepted by `fromJson`
            /// and by Python `from_json`.
            /// @returns Compact canonical JSON text.
            ///
            /// # Errors
            ///
            /// Throws a `validation` error if serialization fails, for example
            /// on a non-finite value the type's wire form rejects.
            #[wasm_bindgen(js_name = toJson)]
            pub fn to_json(&self) -> Result<String, wasm_bindgen::JsValue> {
                let $inner = &self.inner;
                $dump
            }
        }
    };
}

/// Generate read-only `#[wasm_bindgen(getter)]` methods on a handle.
macro_rules! wasm_getters {
    (
        $js:ident, $class:ident |$s:ident| {
            $(
                $(#[$doc:meta])*
                $name:ident $(as $js_name:ident)? $(returns $ts:literal)? -> $ret:ty = $body:expr_2021;
            )+
        }
    ) => {
        #[finstack_quant_wasm_macros::plain_docs]
        #[wasm_bindgen::prelude::wasm_bindgen(js_class = $class)]
        impl $js {
            $(
                $(#[$doc])*
                #[wasm_bindgen(getter $(, js_name = $js_name)? $(, unchecked_return_type = $ts)?)]
                pub fn $name(&self) -> $ret {
                    let $s = self;
                    $body
                }
            )+
        }
    };
}

/// Generate one zero-argument static factory per enum value:
/// `name as jsName => Variant`.
macro_rules! enum_factories {
    ($js:ident, $class:ident, $rust:ident {
        $( $(#[$doc:meta])* $name:ident $(as $js_name:ident)? => $variant:ident, )+
    }) => {
        #[finstack_quant_wasm_macros::plain_docs]
        #[wasm_bindgen::prelude::wasm_bindgen(js_class = $class)]
        impl $js {
            $(
                $(#[$doc])*
                $(#[wasm_bindgen(js_name = $js_name)])?
                pub fn $name() -> $js {
                    $js { inner: $rust::$variant }
                }
            )+
        }
    };
}
