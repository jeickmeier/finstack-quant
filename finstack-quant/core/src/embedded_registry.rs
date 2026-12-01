//! Shared loader for embedded JSON registries.
//!
//! Registries keep ownership of their domain payload and validation logic. This
//! loader handles JSON decoding and process-wide `OnceLock` caching for the
//! embedded payload.
//!
//! Callers:
//! - Declare a `static MY_REGISTRY: EmbeddedJsonRegistry<MyRegistry> = …;`
//!   (or `EmbeddedJsonRegistry<MyRegistry, MyFile>` when the on-disk document
//!   shape differs from the resolved registry type).
//! - Call `MY_REGISTRY.load_validated(MyRegistry::validate)` when `D == T`, or
//!   `MY_REGISTRY.load(build)` when converting a decoded wire document `D` into
//!   a resolved type `T`.
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
//! use finstack_quant_core::{Error, Result};
//! use serde::Deserialize;
//!
//! #[derive(Clone, Deserialize)]
//! struct Registry {
//!     version: u32,
//! }
//!
//! static REGISTRY: EmbeddedJsonRegistry<Registry> =
//!     EmbeddedJsonRegistry::new(r#"{"version": 1}"#, "example");
//!
//! fn validate(registry: &Registry) -> Result<()> {
//!     if registry.version == 1 {
//!         Ok(())
//!     } else {
//!         Err(Error::Validation("unsupported version".to_string()))
//!     }
//! }
//!
//! let registry = REGISTRY.load_validated(validate)?;
//! assert_eq!(registry.version, 1);
//! # Ok::<(), Error>(())
//! ```

use crate::{Error, Result};
use serde::de::DeserializeOwned;
use std::marker::PhantomData;
use std::sync::OnceLock;

/// Loader for a single versioned JSON registry shipped as a compile-time asset.
///
/// `T` is the resolved registry type handed to callers; `D` is the serde
/// document type decoded from the JSON text (defaults to `T`). The loader
/// caches the built registry in a `OnceLock` so the JSON parse + validation
/// cost is paid at most once per process. A failed first load is cached too and
/// returned by clone on every subsequent call, which keeps the outcome
/// deterministic for compile-time assets.
pub struct EmbeddedJsonRegistry<T: 'static, D = T> {
    /// Raw JSON content, typically `include_str!("…json")`.
    embedded_raw: &'static str,
    /// Human-readable label used in error messages (e.g. "credit assumptions").
    parse_label: &'static str,
    /// Process-wide cache of the parsed-and-validated embedded registry.
    cell: OnceLock<Result<T>>,
    /// Marker tying the loader to its serde document type.
    document: PhantomData<fn() -> D>,
}

impl<T, D> EmbeddedJsonRegistry<T, D>
where
    T: Clone + Send + Sync + 'static,
    D: DeserializeOwned,
{
    /// Construct a loader. Intended for `static` storage.
    ///
    /// # Arguments
    ///
    /// * `embedded_raw` - Compile-time JSON text of the registry, usually an
    ///   `include_str!` of the versioned data file; decoded as `D` on first load.
    /// * `parse_label` - Short human-readable registry name spliced into parse
    ///   and validation error messages (for example `"rating-scale"`).
    pub const fn new(embedded_raw: &'static str, parse_label: &'static str) -> Self {
        Self {
            embedded_raw,
            parse_label,
            cell: OnceLock::new(),
            document: PhantomData,
        }
    }

    /// Load (and cache) the embedded registry, applying `build`.
    ///
    /// Returns a borrowed reference to the cached value. If parsing or
    /// `build` fails, the failure is also cached and returned by clone on
    /// every subsequent call.
    ///
    /// # Arguments
    ///
    /// * `build` - Validation/conversion hook invoked once with the decoded
    ///   document; it must reject invalid content with [`Error::Validation`]
    ///   and return the resolved registry otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the embedded JSON does not decode as
    /// `D`, or propagates the error returned by `build`.
    pub fn load<F>(&self, build: F) -> Result<&T>
    where
        F: FnOnce(D) -> Result<T>,
    {
        self.cell
            .get_or_init(|| parse_and_build(self.embedded_raw, self.parse_label, build))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl<T> EmbeddedJsonRegistry<T, T>
where
    T: Clone + Send + Sync + DeserializeOwned + 'static,
{
    /// Load (and cache) the embedded registry, validating it in place with `validate`.
    ///
    /// Convenience entry point for registries whose on-disk document type
    /// matches the resolved type (`D = T`), avoiding a boilerplate
    /// `|doc| { doc.validate()?; Ok(doc) }` wrapper at every adopter.
    ///
    /// # Arguments
    ///
    /// * `validate` - In-place validation hook invoked once on the decoded
    ///   registry; must reject invalid content with [`Error::Validation`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the embedded JSON does not decode as
    /// `T`, or propagates the error returned by `validate`.
    pub fn load_validated<F>(&self, validate: F) -> Result<&T>
    where
        F: FnOnce(&T) -> Result<()>,
    {
        self.load(|doc| {
            validate(&doc)?;
            Ok(doc)
        })
    }
}

fn parse_and_build<T, D, F>(raw: &str, parse_label: &str, build: F) -> Result<T>
where
    D: DeserializeOwned,
    F: FnOnce(D) -> Result<T>,
{
    let document = serde_json::from_str::<D>(raw).map_err(|err| {
        Error::Validation(format!(
            "failed to parse embedded {parse_label} registry: {err}"
        ))
    })?;
    build(document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
    struct DummyRegistry {
        version: u32,
    }

    const RAW: &str = r#"{"version": 1}"#;

    static REG: EmbeddedJsonRegistry<DummyRegistry> = EmbeddedJsonRegistry::new(RAW, "dummy");

    fn validate_v1(r: &DummyRegistry) -> Result<()> {
        if r.version == 1 {
            Ok(())
        } else {
            Err(Error::Validation(format!(
                "unsupported version {}",
                r.version
            )))
        }
    }

    #[test]
    fn embedded_loads_through_validate() {
        let reg = REG.load_validated(validate_v1).expect("should load");
        assert_eq!(reg.version, 1);
    }

    #[test]
    fn validation_failure_is_propagated_and_cached() {
        static BAD: EmbeddedJsonRegistry<DummyRegistry> =
            EmbeddedJsonRegistry::new(r#"{"version": 99}"#, "bad dummy");
        let err = BAD
            .load_validated(validate_v1)
            .expect_err("invalid version must fail validation");
        assert!(matches!(err, Error::Validation(_)));
        let second = BAD
            .load_validated(validate_v1)
            .expect_err("cached failure must repeat deterministically");
        assert_eq!(second, err);
    }

    #[test]
    fn document_type_can_differ_from_registry_type() {
        #[derive(Deserialize)]
        struct File {
            version: u32,
        }
        static SPLIT: EmbeddedJsonRegistry<DummyRegistry, File> =
            EmbeddedJsonRegistry::new(RAW, "split");
        let reg = SPLIT
            .load(|file| {
                Ok(DummyRegistry {
                    version: file.version,
                })
            })
            .expect("should load");
        assert_eq!(reg.version, 1);
    }
}
