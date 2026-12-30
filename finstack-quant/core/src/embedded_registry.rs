//! Embedded registries use a single deterministic builder per document.
//! Returned errors and values are cached. Panics are not cached.
//! Each owner is responsible for immutable resolved state and validity
//! of the embedded assumptions.

use crate::{Error, Result};
use serde::de::DeserializeOwned;
use std::sync::OnceLock;

/// Embedded document and its fixed domain builder.
pub struct EmbeddedJsonRegistry<T, D = T> {
    embedded_raw: &'static str,
    parse_label: &'static str,
    build: fn(D) -> Result<T>,
    cell: OnceLock<Result<T>>,
}

impl<T, D: DeserializeOwned> EmbeddedJsonRegistry<T, D> {
    /// Bind a deterministic, document-only builder to this registry.
    ///
    /// # Arguments
    /// * `embedded_raw` - Embedded UTF-8 JSON document parsed on first access.
    /// * `parse_label` - Registry name included in parse diagnostics.
    /// * `build` - Fallible validation and conversion from document to immutable registry.
    pub const fn new(
        embedded_raw: &'static str,
        parse_label: &'static str,
        build: fn(D) -> Result<T>,
    ) -> Self {
        Self {
            embedded_raw,
            parse_label,
            build,
            cell: OnceLock::new(),
        }
    }
    /// Return the shared registry or the original parse or build error.
    pub fn load(&self) -> Result<&T> {
        self.cell
            .get_or_init(|| {
                crate::contract::check_json_collections(
                    self.embedded_raw.as_bytes(),
                    &crate::contract::LoadLimits::default(),
                    &[],
                )
                .map_err(|err| {
                    Error::Validation(format!(
                        "invalid embedded {} registry: {err}",
                        self.parse_label
                    ))
                })?;
                let document = serde_json::from_str(self.embedded_raw).map_err(|err| {
                    Error::Validation(format!(
                        "failed to parse embedded {} registry: {err}",
                        self.parse_label
                    ))
                })?;
                (self.build)(document)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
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

    static REG: EmbeddedJsonRegistry<DummyRegistry> =
        EmbeddedJsonRegistry::new(RAW, "dummy", validate_v1);

    fn validate_v1(r: DummyRegistry) -> Result<DummyRegistry> {
        if r.version == 1 {
            Ok(r)
        } else {
            Err(Error::Validation(format!(
                "unsupported version {}",
                r.version
            )))
        }
    }

    #[test]
    fn embedded_loads_through_validate() {
        let reg = REG.load().expect("should load");
        assert_eq!(reg.version, 1);
        assert!(std::ptr::eq(reg, REG.load().expect("cached")));
    }

    #[test]
    fn validation_failure_is_propagated_and_cached() {
        static BAD: EmbeddedJsonRegistry<DummyRegistry> =
            EmbeddedJsonRegistry::new(r#"{"version": 99}"#, "bad dummy", validate_v1);
        let err = BAD
            .load()
            .expect_err("invalid version must fail validation");
        assert!(matches!(err, Error::Validation(_)));
        let second = BAD
            .load()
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
            EmbeddedJsonRegistry::new(RAW, "split", |file| {
                Ok(DummyRegistry {
                    version: file.version,
                })
            });
        let reg = SPLIT.load().expect("should load");
        assert_eq!(reg.version, 1);
    }
}
