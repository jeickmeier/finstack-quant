//! Loader for CDS conventions embedded in JSON registries.

use super::json::{RegistrySpec, insert_non_overlapping, parse_entries, validate_calendar_id};
use crate::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use crate::market::conventions::{CdsConvention, CdsConventionSpec, DatedConvention};
use finstack_quant_core::Error;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind};

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "CDS",
    schema: "finstack_quant.instruments.cds.conventions.registry.v2",
    namespace: "instruments.cds.market_conventions",
};

/// Parsed CDS convention table used to build
/// [`ConventionRegistry`](crate::market::conventions::ConventionRegistry).
#[derive(Debug)]
pub(crate) struct CdsRegistryTables {
    /// Positive data edition.
    pub edition: u32,
    /// Explicit `{currency}:{clause}` rows only (no `ANY` fallbacks).
    pub entries: FxHashMap<CdsConventionKey, Vec<DatedConvention<CdsConventionSpec>>>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CdsConventionsRecord {
    doc_clause: CdsDocClause,
    family: CdsConvention,
    day_count: DayCount,
    payment_frequency: String,
    business_day_convention: BusinessDayConvention,
    stub_convention: StubKind,
    settlement_days: u16,
    calendar_id: String,
}

impl CdsConventionsRecord {
    fn into_spec(self) -> Result<CdsConventionSpec, Error> {
        if let Some(expected_family) = CdsConvention::family_from_doc_clause(self.doc_clause)
            && expected_family != self.family
        {
            return Err(Error::Validation(format!(
                "CDS convention registry record doc_clause {:?} requires family {:?}, got {:?}",
                self.doc_clause, expected_family, self.family
            )));
        }
        validate_calendar_id(&self.calendar_id, "calendar_id", SPEC.name)?;
        let payment_frequency = super::json::parse_tenor_field(
            &self.payment_frequency,
            "payment_frequency",
            SPEC.name,
        )?;

        Ok(CdsConventionSpec {
            family: self.family,
            calendar_id: self.calendar_id,
            day_count: self.day_count,
            business_day_convention: self.business_day_convention,
            stub: self.stub_convention,
            settlement_days: self.settlement_days,
            frequency: payment_frequency,
        })
    }
}

/// Load the CDS conventions from the embedded JSON registry.
pub(crate) fn load_registry() -> Result<CdsRegistryTables, Error> {
    let json = include_str!("../../../../data/conventions/cds_conventions.json");
    load_registry_from_str(json)
}

pub(crate) fn load_registry_from_str(json: &str) -> Result<CdsRegistryTables, Error> {
    let parsed = parse_entries::<CdsConventionsRecord>(json, SPEC)?;
    let edition = parsed.edition;

    let mut entries: FxHashMap<CdsConventionKey, Vec<DatedConvention<CdsConventionSpec>>> =
        FxHashMap::default();

    for entry in parsed.entries {
        let expected_doc_clause = entry.record.doc_clause;
        let spec = entry.record.into_spec()?;
        for key_str in entry.ids {
            let (prefix, clause_str) = key_str.split_once(':').ok_or_else(|| {
                Error::Validation(format!(
                    "Invalid CDS convention registry id '{key_str}': expected '<Currency>:<DocClause>'"
                ))
            })?;
            if clause_str.contains(':') {
                return Err(Error::Validation(format!(
                    "Invalid CDS convention registry id '{key_str}': expected exactly one ':' separator"
                )));
            }
            if prefix.eq_ignore_ascii_case("ANY") {
                return Err(Error::Validation(format!(
                    "Invalid CDS convention registry id '{key_str}': wildcard 'ANY' rows are not permitted"
                )));
            }

            let currency = prefix.parse::<Currency>().map_err(|_| {
                Error::Validation(format!(
                    "Invalid CDS convention registry id '{key_str}': unknown currency '{prefix}'"
                ))
            })?;
            if currency.to_string() != prefix {
                return Err(Error::Validation(format!(
                    "Invalid CDS convention registry id '{key_str}': currency prefix must use exact canonical spelling '{}'",
                    currency
                )));
            }

            let clause = clause_str
                .parse::<CdsDocClause>()
                .map_err(Error::Validation)?;
            if clause != expected_doc_clause {
                return Err(Error::Validation(format!(
                    "CDS convention registry id '{key_str}' doc clause does not match record doc_clause {:?}",
                    expected_doc_clause
                )));
            }

            let key = CdsConventionKey {
                currency,
                doc_clause: clause,
            };
            let dated = DatedConvention {
                edition,
                effective_from: entry.effective_from,
                effective_to: entry.effective_to,
                provenance: entry.provenance.clone(),
                record: spec.clone(),
            };
            insert_non_overlapping(&mut entries, key, &key_str, dated)?;
        }
    }

    Ok(CdsRegistryTables { edition, entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_asian_currency_rows_resolve_without_any_fallbacks() {
        let registry = load_registry().expect("cds registry");

        for (currency, expected_cal) in [
            (Currency::AUD, "auce"),
            (Currency::NZD, "nzau"),
            (Currency::HKD, "hkhk"),
            (Currency::SGD, "sgsi"),
        ] {
            let rows = registry
                .entries
                .get(&CdsConventionKey {
                    currency,
                    doc_clause: CdsDocClause::IsdaAs,
                })
                .expect("explicit Asian row");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].record.calendar_id, expected_cal);
            assert_eq!(rows[0].record.stub, StubKind::ShortFront);
            assert_eq!(rows[0].record.family, CdsConvention::IsdaAs);
        }
    }

    #[test]
    fn wildcard_any_rows_are_rejected() {
        let json = r#"{
            "schema": "finstack_quant.instruments.cds.conventions.registry.v2",
            "namespace": "instruments.cds.market_conventions",
            "version": 5,
            "entries": [
                {
                    "ids": ["ANY:isda_na"],
                    "effective_from": null,
                    "effective_to": null,
                    "provenance": {
                        "authority": "ISDA",
                        "source_version": "test",
                        "scope": "wildcard test"
                    },
                    "record": {
                        "doc_clause": "isda_na",
                        "family": "isda_na",
                        "day_count": "act_360",
                        "payment_frequency": "3M",
                        "business_day_convention": "following",
                        "stub_convention": "short_front",
                        "settlement_days": 3,
                        "calendar_id": "usny"
                    }
                }
            ]
        }"#;

        let err = load_registry_from_str(json).expect_err("ANY fallback must fail");
        assert!(err.to_string().contains("ANY"), "unexpected error: {err}");
    }

    #[test]
    fn malformed_registry_id_errors() {
        let json = r#"{
            "schema": "finstack_quant.instruments.cds.conventions.registry.v2",
            "namespace": "instruments.cds.market_conventions",
            "version": 5,
            "entries": [
                {
                    "ids": ["USD-isda_na"],
                    "effective_from": null,
                    "effective_to": null,
                    "provenance": {
                        "authority": "ISDA",
                        "source_version": "test",
                        "scope": "malformed id test"
                    },
                    "record": {
                        "doc_clause": "isda_na",
                        "family": "isda_na",
                        "day_count": "act_360",
                        "payment_frequency": "3M",
                        "business_day_convention": "modified_following",
                        "stub_convention": "short_front",
                        "settlement_days": 3,
                        "calendar_id": "usny"
                    }
                }
            ]
        }"#;

        let err = load_registry_from_str(json).expect_err("malformed key should fail");
        assert!(
            err.to_string()
                .contains("expected '<Currency>:<DocClause>'"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn id_doc_clause_must_match_record_doc_clause() {
        let json = r#"{
            "schema": "finstack_quant.instruments.cds.conventions.registry.v2",
            "namespace": "instruments.cds.market_conventions",
            "version": 5,
            "entries": [
                {
                    "ids": ["USD:isda_eu"],
                    "effective_from": null,
                    "effective_to": null,
                    "provenance": {
                        "authority": "ISDA",
                        "source_version": "test",
                        "scope": "mismatch test"
                    },
                    "record": {
                        "doc_clause": "isda_na",
                        "family": "isda_na",
                        "day_count": "act_360",
                        "payment_frequency": "3M",
                        "business_day_convention": "modified_following",
                        "stub_convention": "short_front",
                        "settlement_days": 3,
                        "calendar_id": "usny"
                    }
                }
            ]
        }"#;

        let err = load_registry_from_str(json).expect_err("mismatched clause should fail");
        assert!(
            err.to_string().contains("does not match record doc_clause"),
            "unexpected error: {err}"
        );
    }
}
