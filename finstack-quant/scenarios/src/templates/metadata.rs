//! Template metadata types for the stress test template library.

use serde::{Deserialize, Serialize};

/// Severity classification for stress scenarios.
///
/// This label is intended for discovery and filtering rather than for pricing
/// logic. Registries and UIs can use it to group historical events by the
/// magnitude of the modeled dislocation.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TemplateSeverity {
    /// Mild stress with limited market dislocation.
    Mild,
    /// Moderate stress with broader but contained market impact.
    Moderate,
    /// Severe systemic stress with large cross-asset dislocations.
    Severe,
}

/// Asset class categories affected by a stress template.
///
/// These values describe the primary risk buckets touched by a historical
/// scenario so registries can expose coarse filtering and search.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    /// Interest rates and fixed income.
    Rates,
    /// Credit spreads and default risk.
    Credit,
    /// Equity prices and dividends.
    Equity,
    /// Foreign exchange rates.
    #[serde(rename = "fx")]
    FX,
    /// Implied and realized volatility.
    Volatility,
    /// Commodity prices.
    Commodity,
}

/// Evidence basis of the catalogue's fixed shocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateClassification {
    /// Descriptive stress inspired by an event, without empirical calibration.
    StylizedEventInspired,
}

/// Provenance of a contiguous built-in template block in an authored scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemplateLineage {
    /// Version of the admitted template document.
    pub schema: crate::ScenarioTemplateSchema,
    /// Evidence basis of the selected shocks.
    pub classification: TemplateClassification,
    /// Exact identifier of the catalogue document.
    pub template_id: String,
    /// Canonical serialization version used for the document digest.
    #[schemars(extend("const" = "c2"))]
    pub canonical_version: String,
    /// Canonical digest of the complete admitted document before selection or binding.
    pub content_hash: String,
    /// Exact selected component IDs in execution order.
    pub components: Vec<String>,
    /// Zero-based start in the scenario's authored operations.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub operation_start: usize,
    /// Effective identifier of each selected market role, including unchanged identifiers.
    #[serde(deserialize_with = "crate::spec::operations::deserialize_unique_strings")]
    pub bindings: indexmap::IndexMap<String, String>,
}

/// Discovery metadata for a stylized event-inspired stress template.
///
/// A template registry stores this metadata alongside a clonable builder. The
/// fields are intentionally discovery-oriented: they identify the historical
/// event, the affected asset classes, and any component templates that can be
/// built separately from the composite scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemplateMetadata {
    /// Evidence basis of these shock magnitudes and labels.
    pub classification: TemplateClassification,
    /// Stable identifier for the template.
    pub id: String,
    /// Human-readable template name.
    pub name: String,
    /// Description of the historical event and modeled effects.
    pub description: String,
    /// Primary date associated with the historical event.
    ///
    /// This is typically the date of the market dislocation rather than the
    /// valuation date used when the template is later executed.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub event_date: finstack_quant_core::dates::Date,
    /// Asset classes materially affected by the scenario.
    pub asset_classes: Vec<AssetClass>,
    /// Freeform tags used for filtering and discovery.
    pub tags: Vec<String>,
    /// Severity classification for the template.
    pub severity: TemplateSeverity,
    /// IDs of composable sub-component templates.
    ///
    /// Empty when the template is atomic rather than a composite built from
    /// multiple reusable scenario fragments.
    pub components: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use time::macros::date;

    #[test]
    fn test_metadata_construction() {
        let meta = TemplateMetadata {
            classification: crate::TemplateClassification::StylizedEventInspired,
            id: "gfc_2008".into(),
            name: "Global Financial Crisis 2008".into(),
            description: "Lehman collapse scenario".into(),
            event_date: date!(2008 - 09 - 15),
            asset_classes: vec![AssetClass::Rates, AssetClass::Credit],
            tags: vec!["systemic".into(), "credit".into()],
            severity: TemplateSeverity::Severe,
            components: vec!["gfc_2008_rates".into(), "gfc_2008_credit".into()],
        };

        assert_eq!(meta.id, "gfc_2008");
        assert_eq!(meta.severity, TemplateSeverity::Severe);
        assert_eq!(meta.asset_classes.len(), 2);
    }

    #[test]
    fn test_metadata_serde_roundtrip() {
        let meta = TemplateMetadata {
            classification: crate::TemplateClassification::StylizedEventInspired,
            id: "test".into(),
            name: "Test".into(),
            description: "A test template".into(),
            event_date: date!(2020 - 03 - 16),
            asset_classes: vec![AssetClass::Equity],
            tags: vec!["test".into()],
            severity: TemplateSeverity::Mild,
            components: vec![],
        };

        let json = serde_json::to_string(&meta).expect("serialize");
        let deser: TemplateMetadata = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(meta.id, deser.id);
        assert_eq!(meta.severity, deser.severity);
        assert_eq!(meta.event_date, deser.event_date);
    }

    #[test]
    fn test_metadata_serde_contract() {
        let meta = TemplateMetadata {
            classification: crate::TemplateClassification::StylizedEventInspired,
            id: "test".into(),
            name: "Test".into(),
            description: "A test template".into(),
            event_date: date!(2020 - 03 - 16),
            asset_classes: vec![AssetClass::Equity, AssetClass::FX],
            tags: vec!["systemic".into()],
            severity: TemplateSeverity::Mild,
            components: vec!["equity".into()],
        };

        let json = serde_json::to_value(&meta).expect("serialize");

        assert_eq!(json["severity"], "mild");
        assert_eq!(json["asset_classes"], serde_json::json!(["equity", "fx"]));
        assert_eq!(json["tags"], serde_json::json!(["systemic"]));
        assert_eq!(json["components"], serde_json::json!(["equity"]));
    }

    #[test]
    fn test_metadata_rejects_unknown_fields() {
        let json = serde_json::json!({
            "id": "test",
            "name": "Test",
            "description": "A test template",
            "event_date": "2020-03-16",
            "asset_classes": ["equity"],
            "tags": ["systemic"],
            "severity": "mild",
            "components": [],
            "classification": "stylized_event_inspired",
            "unexpected": true
        });

        let result = serde_json::from_value::<TemplateMetadata>(json);

        assert!(result.is_err());
    }

    #[test]
    fn test_severity_ordering() {
        assert!(TemplateSeverity::Mild < TemplateSeverity::Moderate);
        assert!(TemplateSeverity::Moderate < TemplateSeverity::Severe);
    }

    #[test]
    fn test_asset_class_ordering() {
        assert!(AssetClass::Rates < AssetClass::Credit);
    }

    #[test]
    fn test_asset_class_set_coverage() {
        let classes: HashSet<_> = [
            AssetClass::Rates,
            AssetClass::Credit,
            AssetClass::Equity,
            AssetClass::FX,
            AssetClass::Volatility,
            AssetClass::Commodity,
        ]
        .into_iter()
        .collect();

        assert_eq!(classes.len(), 6);
        assert!(classes.contains(&AssetClass::Rates));
        assert!(classes.contains(&AssetClass::Credit));
        assert!(classes.contains(&AssetClass::Equity));
        assert!(classes.contains(&AssetClass::FX));
        assert!(classes.contains(&AssetClass::Volatility));
        assert!(classes.contains(&AssetClass::Commodity));
    }
}
