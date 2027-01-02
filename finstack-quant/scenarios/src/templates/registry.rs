//! Template registry for stress test metadata and scenario specs.

use super::{TemplateMetadata, json::JsonTemplateDocument};
use crate::{Error, OperationSpec, Result, ScenarioSpec, TemplateLineage};
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash};
use indexmap::IndexMap;

/// One registered template: its metadata, the composite scenario and the
/// component scenarios keyed by id, all validated when the registry is built.
struct RegisteredTemplate {
    metadata: TemplateMetadata,
    composite: ScenarioSpec,
    components: IndexMap<String, ScenarioSpec>,
}

impl RegisteredTemplate {
    /// Assemble the composite scenario from a template document with
    /// [`compose_scenarios`](crate::compose_scenarios): operations sorted by
    /// component priority (preserving metadata order on ties), the components'
    /// shared resolution mode, and at most one time roll. Id and name come
    /// from metadata. The composer supplies the minimum component priority.
    fn from_document(document: JsonTemplateDocument) -> Result<Self> {
        document.validate()?;
        let digest = content_hash(&document)?;

        let JsonTemplateDocument {
            metadata,
            mut components,
            composite,
            schema,
        } = document;

        let mut composite_spec = ScenarioSpec {
            name: Some(metadata.name.clone()),
            description: composite.description,
            ..crate::spec::scenario::compose_blocks(&metadata.id, components.clone())?
        };

        let lineage = |spec: &ScenarioSpec, selected| -> Result<TemplateLineage> {
            Ok(TemplateLineage {
                schema,
                classification: metadata.classification,
                template_id: metadata.id.clone(),
                canonical_version: CANONICAL_VERSION.to_string(),
                content_hash: digest.clone(),
                components: selected,
                operation_start: 0,
                bindings: template_bindings(&spec.operations)?,
            })
        };
        // Attach only after checking all source blocks. Admission never
        // consults the registry that is still being initialized.
        composite_spec
            .template_lineage
            .push(lineage(&composite_spec, metadata.components.clone())?);
        for spec in &mut components {
            spec.template_lineage
                .push(lineage(spec, vec![spec.id.clone()])?);
        }
        let components = components
            .into_iter()
            .map(|spec| (spec.id.clone(), spec))
            .collect();

        Ok(Self {
            metadata,
            composite: composite_spec,
            components,
        })
    }
}

// FX pairs, their policy and fixed instrument selectors are immutable
// parts of the source block. Only market identifiers can be retargeted.
fn template_bindings(operations: &[OperationSpec]) -> Result<IndexMap<String, String>> {
    let mut bindings = IndexMap::new();
    let mut register = |id: &str| {
        bindings.insert(id.to_owned(), id.to_owned());
    };
    for op in operations {
        match op {
            OperationSpec::CurveParallelBp {
                curve_id,
                discount_curve_id,
                ..
            }
            | OperationSpec::CurveNodeBp {
                curve_id,
                discount_curve_id,
                ..
            } => {
                register(curve_id.as_str());
                if let Some(discount) = discount_curve_id {
                    register(discount.as_str());
                }
            }
            OperationSpec::EquityPricePct { ids, .. } => {
                for id in ids {
                    register(id);
                }
            }
            OperationSpec::VolSurfaceParallelPct { vol_surface_id, .. } => {
                register(vol_surface_id.as_str())
            }
            OperationSpec::MarketFxPct { .. } | OperationSpec::InstrumentSpreadBpByAttr { .. } => {}
            _ => {
                return Err(Error::Validation(format!(
                    "unsupported template operation '{}'",
                    op.kind()
                )));
            }
        }
    }
    Ok(bindings)
}

/// Check every claimed block against the admitted catalogue, including
/// source version, selected roles, authored order and actual bound targets.
pub(crate) fn validate_lineage(spec: &ScenarioSpec) -> Result<()> {
    if let Some(canonical) =
        validate_identity(&spec.id, &spec.template_lineage, spec.operations.len())?
        && (spec.priority != canonical.priority
            || spec.name != canonical.name
            || spec.description != canonical.description)
    {
        return Err(Error::Validation(format!(
            "custom template selection requires a distinct scenario ID, got '{}'",
            spec.id
        )));
    }
    validate_blocks(
        &spec.template_lineage,
        spec.operations.len(),
        |index, bound, original| {
            if spec.resolution_mode != original.resolution_mode || spec.operations[index] != *bound
            {
                return Err(Error::Validation(format!(
                    "scenario '{}' conflicts with template lineage at operation {index}",
                    spec.id
                )));
            }
            Ok(())
        },
    )
}

/// Reserved scenario identifiers require the corresponding complete source
/// selection, even in a standalone report without the original specification.
pub(crate) fn validate_identity(
    id: &str,
    sources: &[TemplateLineage],
    operation_count: usize,
) -> Result<Option<&'static ScenarioSpec>> {
    let catalogue = TemplateRegistry::embedded_builtins()?;
    for entry in catalogue.entries.values() {
        let registered = if entry.metadata.id == id {
            Some(&entry.composite)
        } else {
            entry.components.get(id)
        };
        if let Some(canonical) = registered {
            if sources.len() != 1
                || sources[0].template_id != entry.metadata.id
                || sources[0].components != canonical.template_lineage[0].components
                || operation_count != canonical.operations.len()
            {
                return Err(Error::Validation(format!(
                    "custom template selection requires a distinct scenario ID, got '{id}'"
                )));
            }
            return Ok(Some(canonical));
        }
    }
    Ok(None)
}

/// Reconstruct each claimed operation from its admitted source and bindings.
/// Reports can check these blocks even without the enclosing spec.
pub(crate) fn validate_blocks(
    sources: &[TemplateLineage],
    operation_count: usize,
    mut check: impl FnMut(usize, &OperationSpec, &ScenarioSpec) -> Result<()>,
) -> Result<()> {
    let catalogue = TemplateRegistry::embedded_builtins()?;
    let mut previous_end = 0;
    for source in sources {
        let mismatch = || {
            Error::Validation(format!(
                "invalid template lineage for '{}' at operation {}",
                source.template_id, source.operation_start
            ))
        };
        let entry = catalogue
            .entries
            .get(&source.template_id)
            .ok_or_else(mismatch)?;
        let original = match source.components.as_slice() {
            [id] => entry.components.get(id).ok_or_else(mismatch)?,
            ids if ids == entry.metadata.components => &entry.composite,
            _ => return Err(mismatch()),
        };
        let reference = original.template_lineage.first().ok_or_else(mismatch)?;
        if source.schema != reference.schema
            || source.canonical_version != reference.canonical_version
            || source.content_hash != reference.content_hash
            || source.classification != reference.classification
            || source.bindings.len() != reference.bindings.len()
            || !reference
                .bindings
                .keys()
                .all(|id| source.bindings.contains_key(id))
            || source.operation_start < previous_end
        {
            return Err(mismatch());
        }
        let end = source
            .operation_start
            .checked_add(original.operations.len())
            .ok_or_else(mismatch)?;
        if end > operation_count {
            return Err(mismatch());
        }
        for (index, authored) in (source.operation_start..end).zip(&original.operations) {
            let mut bound = authored.clone();
            bound.retarget(&source.bindings);
            bound.validate()?;
            check(index, &bound, original)?;
        }
        previous_end = end;
    }
    Ok(())
}

/// Registry of template metadata and clonable scenario specs.
///
/// The registry preserves insertion order for listing and filtering operations
/// so discovery APIs remain deterministic across runs.
struct TemplateRegistry {
    entries: IndexMap<String, RegisteredTemplate>,
}

impl TemplateRegistry {
    /// Admit each template identifier exactly once in deterministic document order.
    fn from_documents(documents: Vec<JsonTemplateDocument>) -> Result<Self> {
        let mut entries = IndexMap::with_capacity(documents.len());
        for document in documents {
            let entry = RegisteredTemplate::from_document(document)?;
            if entries.contains_key(&entry.metadata.id) {
                return Err(Error::Validation(format!(
                    "duplicate template '{}'",
                    entry.metadata.id
                )));
            }
            entries.insert(entry.metadata.id.clone(), entry);
        }
        Ok(Self { entries })
    }

    /// Process-wide registry of the embedded built-in templates.
    ///
    /// The embedded JSON documents are parsed and validated once, on first
    /// access, and the resulting registry is shared for the lifetime of the
    /// process. Hosts that only read templates (list, build, decompose) should
    /// share this registry across calls.
    ///
    /// # Errors
    ///
    /// Returns the (cached) parse or validation error when the embedded
    /// documents are malformed.
    fn embedded_builtins() -> Result<&'static Self> {
        static REGISTRY: std::sync::OnceLock<Result<TemplateRegistry>> = std::sync::OnceLock::new();
        REGISTRY
            .get_or_init(|| super::json::load_embedded_documents().and_then(Self::from_documents))
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Look up a registered template, naming the identifier when it is unknown.
    fn entry(&self, template_id: &str) -> Result<&RegisteredTemplate> {
        self.entries
            .get(template_id)
            .ok_or_else(|| Error::TemplateNotFound {
                template_id: template_id.to_string(),
            })
    }

    /// Build a registered scenario template by identifier.
    ///
    /// # Arguments
    ///
    /// - `template_id`: Identifier returned by [`Self::list`].
    ///
    /// # Returns
    ///
    /// A validated, independently owned scenario specification.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TemplateNotFound`] when `template_id` is unknown.
    fn build(&self, template_id: &str) -> Result<ScenarioSpec> {
        Ok(self.entry(template_id)?.composite.clone())
    }

    /// Build one component of a registered scenario template.
    ///
    /// # Arguments
    ///
    /// - `template_id`: Identifier returned by [`Self::list`].
    /// - `component_id`: Component identifier in the template's metadata
    ///   from [`Self::list`].
    ///
    /// # Returns
    ///
    /// A validated, independently owned scenario specification for the selected
    /// component.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TemplateNotFound`] when `template_id` is unknown or
    /// [`Error::TemplateComponentNotFound`] when `component_id` is unknown.
    fn build_component(&self, template_id: &str, component_id: &str) -> Result<ScenarioSpec> {
        self.entry(template_id)?
            .components
            .get(component_id)
            .cloned()
            .ok_or_else(|| Error::TemplateComponentNotFound {
                template_id: template_id.to_string(),
                component_id: component_id.to_string(),
            })
    }

    /// List all registered template metadata in deterministic insertion order.
    ///
    /// # Returns
    ///
    /// Metadata references in the order the templates were registered.
    #[must_use]
    fn list(&self) -> Vec<&TemplateMetadata> {
        self.entries.values().map(|entry| &entry.metadata).collect()
    }
}

/// Build a validated, independently owned scenario from a built-in stress template.
///
/// # Arguments
///
/// - `template_id`: Identifier returned by [`list_builtin_template_metadata`].
///
/// # Errors
///
/// Returns [`Error::TemplateNotFound`] when `template_id` is unknown, or a
/// parse/validation error when the embedded templates fail to load.
pub fn build_from_template(template_id: &str) -> Result<ScenarioSpec> {
    TemplateRegistry::embedded_builtins()?.build(template_id)
}

/// Build one validated, independently owned component of a built-in stress template.
///
/// # Arguments
///
/// - `template_id`: Identifier returned by [`list_builtin_template_metadata`].
/// - `component_id`: Component identifier from that template's metadata.
///
/// # Errors
///
/// Returns [`Error::TemplateNotFound`] when `template_id` is unknown,
/// [`Error::TemplateComponentNotFound`] when `component_id` is unknown, or a
/// parse/validation error when the embedded templates fail to load.
pub fn build_template_component(template_id: &str, component_id: &str) -> Result<ScenarioSpec> {
    TemplateRegistry::embedded_builtins()?.build_component(template_id, component_id)
}

/// List metadata for all stylized event-inspired stresses in registration order.
///
/// References are shared from the cached registry of embedded templates.
///
/// # Errors
///
/// Returns an error when an embedded template fails parsing or validation.
pub fn list_builtin_template_metadata() -> Result<Vec<&'static TemplateMetadata>> {
    Ok(TemplateRegistry::embedded_builtins()?.list())
}

/// Tabulate the built-in event-inspired stress templates, one row each in
/// registration order.
///
/// Columns: `id`, `classification`, `name`, `event_date`, `severity` (`mild`, `moderate` or
/// `severe`), `asset_classes` and `tags` (comma-separated serde
/// labels), `components` (comma-separated component ids, empty for an atomic
/// template) and `description`.
///
/// # Errors
///
/// Returns an error when an embedded template fails parsing or validation.
pub fn builtin_template_table() -> Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    use finstack_quant_core::wire::serde_label;
    let rows = list_builtin_template_metadata()?;
    let text = |name: &str, value: &dyn Fn(&TemplateMetadata) -> String| {
        TableColumn::new(
            name,
            TableColumnData::String(rows.iter().map(|row| value(row)).collect()),
        )
    };
    let severities = rows
        .iter()
        .map(|row| serde_label(&row.severity))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    let asset_classes = rows
        .iter()
        .map(|row| {
            row.asset_classes
                .iter()
                .map(serde_label)
                .collect::<finstack_quant_core::Result<Vec<_>>>()
                .map(|labels| labels.join(", "))
        })
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    Ok(TableEnvelope::new(
        vec![
            text("id", &|row| row.id.clone()),
            TableColumn::new(
                "classification",
                TableColumnData::String(
                    rows.iter()
                        .map(|row| serde_label(&row.classification))
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?,
                ),
            ),
            text("name", &|row| row.name.clone()),
            TableColumn::new(
                "event_date",
                TableColumnData::Date(rows.iter().map(|row| row.event_date).collect()),
            ),
            TableColumn::new("severity", TableColumnData::String(severities)),
            TableColumn::new("asset_classes", TableColumnData::String(asset_classes)),
            text("tags", &|row| row.tags.join(", ")),
            text("components", &|row| row.components.join(", ")),
            text("description", &|row| row.description.clone()),
        ],
        Default::default(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::TemplateRegistry;
    use crate::templates::json::{
        JsonCompositeTemplate, JsonTemplateDocument, ScenarioTemplateSchema,
    };
    use crate::{
        AssetClass, CurveKind, OperationSpec, ScenarioSpec, TemplateMetadata, TemplateSeverity,
    };
    use time::macros::date;

    fn template_document(
        id: &str,
        tag: &str,
        asset_class: AssetClass,
        severity: TemplateSeverity,
        components: Vec<ScenarioSpec>,
    ) -> JsonTemplateDocument {
        let description = format!("Description for {id}");
        JsonTemplateDocument {
            schema: ScenarioTemplateSchema::ScenarioTemplate,
            metadata: TemplateMetadata {
                classification: crate::TemplateClassification::StylizedEventInspired,
                id: id.into(),
                name: format!("Template {id}"),
                description: description.clone(),
                event_date: date!(2008 - 09 - 15),
                asset_classes: vec![asset_class],
                tags: vec![tag.into()],
                severity,
                components: components.iter().map(|spec| spec.id.clone()).collect(),
            },
            components,
            composite: JsonCompositeTemplate {
                description: Some(description),
            },
        }
    }

    fn empty_component_spec(id: &str) -> ScenarioSpec {
        ScenarioSpec {
            id: id.into(),
            name: None,
            description: None,
            operations: Vec::new(),
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        }
    }

    fn registry_with_templates() -> TemplateRegistry {
        TemplateRegistry::from_documents(vec![
            template_document(
                "rates_shock",
                "systemic",
                AssetClass::Rates,
                TemplateSeverity::Severe,
                vec![json_component_spec(
                    "rates_shock_component",
                    "USD-SOFR",
                    100.0,
                )],
            ),
            template_document(
                "equity_shock",
                "equity",
                AssetClass::Equity,
                TemplateSeverity::Moderate,
                vec![empty_component_spec("equity_shock_component")],
            ),
            template_document(
                "hybrid_shock",
                "systemic",
                AssetClass::Credit,
                TemplateSeverity::Mild,
                vec![
                    json_component_spec("rates_shock", "USD-SOFR", 100.0),
                    empty_component_spec("equity_shock"),
                ],
            ),
        ])
        .expect("test templates should register")
    }

    fn registry_with(document: JsonTemplateDocument) -> TemplateRegistry {
        TemplateRegistry::from_documents(vec![document]).expect("json document should register")
    }

    fn collected_ids(entries: Vec<&TemplateMetadata>) -> Vec<&str> {
        entries.into_iter().map(|entry| entry.id.as_str()).collect()
    }

    fn json_component_spec(id: &str, curve_id: &str, bp: f64) -> ScenarioSpec {
        ScenarioSpec {
            id: id.to_string(),
            name: Some(format!("Component {id}")),
            description: Some(format!("Description for {id}")),
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: curve_id.into(),
                discount_curve_id: None,
                bp,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        }
    }

    fn json_component_spec_with_priority(
        id: &str,
        curve_id: &str,
        bp: f64,
        priority: i32,
    ) -> ScenarioSpec {
        let mut spec = json_component_spec(id, curve_id, bp);
        spec.priority = priority;
        spec
    }

    fn json_document() -> JsonTemplateDocument {
        JsonTemplateDocument {
            schema: ScenarioTemplateSchema::ScenarioTemplate,
            metadata: TemplateMetadata {
                classification: crate::TemplateClassification::StylizedEventInspired,
                id: "json_template".into(),
                name: "JSON Template".into(),
                description: "Template registered from JSON".into(),
                event_date: date!(2020 - 03 - 16),
                asset_classes: vec![AssetClass::Rates, AssetClass::Equity],
                tags: vec!["systemic".into(), "json".into()],
                severity: TemplateSeverity::Severe,
                components: vec!["component_b".into(), "component_a".into()],
            },
            components: vec![
                json_component_spec_with_priority("component_b", "B-CURVE", -25.0, 7),
                json_component_spec_with_priority("component_a", "A-CURVE", 50.0, 7),
            ],
            composite: JsonCompositeTemplate {
                description: Some("Composite description from JSON".into()),
            },
        }
    }

    fn json_document_with_priority_order_conflict() -> JsonTemplateDocument {
        JsonTemplateDocument {
            schema: ScenarioTemplateSchema::ScenarioTemplate,
            metadata: TemplateMetadata {
                classification: crate::TemplateClassification::StylizedEventInspired,
                id: "priority_order_conflict".into(),
                name: "Priority Order Conflict".into(),
                description: "JSON order should beat component priority".into(),
                event_date: date!(2020 - 03 - 16),
                asset_classes: vec![AssetClass::Rates],
                tags: vec!["json".into()],
                severity: TemplateSeverity::Moderate,
                components: vec!["late_priority".into(), "early_priority".into()],
            },
            components: vec![
                json_component_spec_with_priority("late_priority", "LATE-CURVE", 10.0, 10),
                json_component_spec_with_priority("early_priority", "EARLY-CURVE", 20.0, -10),
            ],
            composite: JsonCompositeTemplate {
                description: Some("Composite order should follow metadata.components".into()),
            },
        }
    }

    fn curve_ids(scenario: &ScenarioSpec) -> Vec<&str> {
        scenario
            .operations
            .iter()
            .map(|operation| match operation {
                OperationSpec::CurveParallelBp { curve_id, .. } => curve_id.as_str(),
                _ => panic!("unexpected operation"),
            })
            .collect()
    }

    #[test]
    fn get_registered_template() {
        let registry = registry_with_templates();

        let template = registry
            .entries
            .get("rates_shock")
            .expect("template should exist");

        assert_eq!(template.metadata.name, "Template rates_shock");
        assert_eq!(template.metadata.tags, vec!["systemic"]);
        assert!(registry.entries.get("missing").is_none());
    }

    #[test]
    fn builtin_table_has_one_row_per_listed_template() {
        let listed = super::list_builtin_template_metadata().expect("builtins");
        let table = super::builtin_template_table().expect("table");
        assert_eq!(table.get_row_count(), listed.len());
        assert_eq!(
            table.column("id").map(|column| &column.data),
            Some(&finstack_quant_core::table::TableColumnData::String(
                listed.iter().map(|row| row.id.clone()).collect()
            )),
        );
        assert_eq!(
            table.column("event_date").map(|column| &column.data),
            Some(&finstack_quant_core::table::TableColumnData::Date(
                listed.iter().map(|row| row.event_date).collect()
            )),
        );
    }

    #[test]
    fn list() {
        let registry = registry_with_templates();

        assert_eq!(
            collected_ids(registry.list()),
            vec!["rates_shock", "equity_shock", "hybrid_shock"]
        );
    }

    #[test]
    fn filter_by_tag_equivalent_via_list() {
        let registry = registry_with_templates();

        let ids = collected_ids(
            registry
                .list()
                .into_iter()
                .filter(|metadata| metadata.tags.iter().any(|tag| tag == "systemic"))
                .collect(),
        );
        assert_eq!(ids, vec!["rates_shock", "hybrid_shock"]);
    }

    #[test]
    fn filter_by_asset_class_equivalent_via_list() {
        let registry = registry_with_templates();

        let ids = collected_ids(
            registry
                .list()
                .into_iter()
                .filter(|metadata| metadata.asset_classes.contains(&AssetClass::Equity))
                .collect(),
        );
        assert_eq!(ids, vec!["equity_shock"]);
    }

    #[test]
    fn filter_by_severity_equivalent_via_list() {
        let registry = registry_with_templates();

        let ids = collected_ids(
            registry
                .list()
                .into_iter()
                .filter(|metadata| metadata.severity == TemplateSeverity::Severe)
                .collect(),
        );
        assert_eq!(ids, vec!["rates_shock"]);
    }

    #[test]
    fn registry_builds_templates_and_components_by_id() {
        let registry = registry_with_templates();

        let composite = registry
            .build("hybrid_shock")
            .expect("template should build");
        let rates = registry
            .build_component("hybrid_shock", "rates_shock")
            .expect("rates component should build");
        let equity = registry
            .build_component("hybrid_shock", "equity_shock")
            .expect("equity component should build");

        assert_eq!(composite.id, "hybrid_shock");
        assert_eq!(rates.id, "rates_shock");
        assert_eq!(equity.id, "equity_shock");
    }

    #[test]
    fn registry_build_operations_reject_unknown_ids() {
        use crate::Error;
        use finstack_quant_core::ErrorKind;

        let registry = registry_with_templates();

        let Err(template_err) = registry.build("missing") else {
            panic!("missing template must fail");
        };
        assert!(
            matches!(&template_err, Error::TemplateNotFound { template_id } if template_id == "missing"),
            "{template_err}"
        );
        assert_eq!(template_err.kind(), ErrorKind::NotFound);

        let Err(component_err) = registry.build_component("hybrid_shock", "missing") else {
            panic!("missing component must fail");
        };
        assert!(
            matches!(
                &component_err,
                Error::TemplateComponentNotFound { template_id, component_id }
                if template_id == "hybrid_shock" && component_id == "missing"
            ),
            "{component_err}"
        );
        assert_eq!(component_err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn embedded_builtins_register_all_builtins_in_order() {
        let registry =
            TemplateRegistry::embedded_builtins().expect("embedded builtins should load");

        assert_eq!(
            collected_ids(registry.list()),
            vec![
                "gfc_2008",
                "covid_2020",
                "rate_shock_2022",
                "svb_2023",
                "ltcm_1998",
            ]
        );
    }

    #[test]
    fn composite_uses_metadata_identity_and_component_order() {
        let registry = registry_with(json_document());
        let scenario = registry
            .build("json_template")
            .expect("json template should build");

        assert_eq!(scenario.id, "json_template");
        assert_eq!(scenario.name.as_deref(), Some("JSON Template"));
        assert_eq!(
            scenario.description.as_deref(),
            Some("Composite description from JSON")
        );
        assert_eq!(scenario.priority, 7);
        assert_eq!(curve_ids(&scenario), vec!["B-CURVE", "A-CURVE"]);
    }

    #[test]
    fn composite_order_follows_component_priority() {
        let document = json_document_with_priority_order_conflict();
        let scenario =
            crate::compose_scenarios("priority_order_conflict", document.components.clone())
                .expect("generic composition sorts the supplied blocks");
        assert_eq!(curve_ids(&scenario), vec!["EARLY-CURVE", "LATE-CURVE"]);
        assert_eq!(scenario.priority, -10);

        let invalid = TemplateRegistry::from_documents(vec![document]);
        assert!(
            matches!(invalid, Err(crate::Error::Validation(message)) if message.contains("component order conflicts"))
        );

        let mut ordered = json_document_with_priority_order_conflict();
        ordered.components.reverse();
        ordered.metadata.components.reverse();
        let built = registry_with(ordered)
            .build("priority_order_conflict")
            .expect("ordered template");
        assert_eq!(curve_ids(&built), vec!["EARLY-CURVE", "LATE-CURVE"]);
        assert_eq!(built.priority, -10);
    }

    #[test]
    fn registered_template_exposes_component_ids_and_metadata() {
        let registry = registry_with(json_document());
        let entry = registry
            .entries
            .get("json_template")
            .expect("json template should exist");

        assert_eq!(
            entry.metadata.components,
            vec!["component_b", "component_a"]
        );
        assert_eq!(entry.metadata.description, "Template registered from JSON");
        assert_eq!(entry.metadata.event_date, date!(2020 - 03 - 16));
        assert_eq!(
            entry.metadata.asset_classes,
            vec![AssetClass::Rates, AssetClass::Equity]
        );
        assert_eq!(entry.metadata.tags, vec!["systemic", "json"]);
        assert_eq!(entry.metadata.severity, TemplateSeverity::Severe);
    }

    #[test]
    fn repeated_template_role_cannot_hide_an_earlier_binding() {
        let equity = crate::build_template_component("gfc_2008", "gfc_2008_equity").unwrap();
        let encoded = serde_json::to_string(&equity).unwrap();
        let duplicate = encoded.replacen(r#""SPX":"SPX""#, r#""SPX":"BOGUS","SPX":"SPX""#, 1);
        assert_ne!(duplicate, encoded);
        let error = serde_json::from_str::<ScenarioSpec>(&duplicate).unwrap_err();
        assert!(error.to_string().contains("duplicate key 'SPX'"), "{error}");
        assert!(ScenarioSpec::from_json(&duplicate).is_err());
    }

    #[test]
    fn duplicate_and_padded_identifiers_are_rejected() {
        let result = TemplateRegistry::from_documents(vec![json_document(), json_document()]);
        assert!(
            matches!(result, Err(crate::Error::Validation(message)) if message.contains("duplicate template"))
        );
        let mut padded = json_document();
        padded.metadata.id = " json_template".into();
        assert!(TemplateRegistry::from_documents(vec![padded]).is_err());
        let mut padded = json_document();
        padded.metadata.components[0] = "component_b ".into();
        padded.components[0].id = "component_b ".into();
        assert!(TemplateRegistry::from_documents(vec![padded]).is_err());
    }

    #[test]
    fn from_documents_rejects_invalid_documents() {
        let mut document = json_document();
        document.metadata.components = vec!["wrong_component".into()];

        let Err(error) = TemplateRegistry::from_documents(vec![document]) else {
            panic!("invalid document should be rejected");
        };

        assert!(matches!(error, crate::Error::Validation(_)));
        assert!(error.to_string().contains("must match metadata.components"));
    }
}
