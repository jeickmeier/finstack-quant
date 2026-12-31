//! Shared JSON registry loader helpers.

use crate::market::conventions::{ConventionProvenance, DatedConvention};
use finstack_quant_core::Error;
use finstack_quant_core::contract::{LoadLimits, parse_json_value};
use finstack_quant_core::dates::{Date, Tenor, calendar_by_id_strict};
use finstack_quant_core::{FxHashMap, FxHashSet};

const SUPPORTED_REGISTRY_SCHEMA_MAJOR: u32 = 2;

pub(crate) type DatedRegistryMap<Id, V> = FxHashMap<Id, Vec<DatedConvention<V>>>;
pub(crate) type LoadedRegistry<Id, V> = (u32, DatedRegistryMap<Id, V>);
type DateInterval = (Option<Date>, Option<Date>);

/// Expected identity metadata for a single embedded convention registry family.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RegistrySpec {
    /// Human-readable registry name for diagnostics.
    pub(crate) name: &'static str,
    /// Exact accepted schema identifier for this family.
    pub(crate) schema: &'static str,
    /// Exact accepted namespace identifier for this family.
    pub(crate) namespace: &'static str,
}

/// Parsed registry edition plus validated raw entries before domain conversion.
#[derive(Debug, Clone)]
pub(crate) struct ParsedRegistry<R> {
    /// Positive data edition separate from the schema major version.
    pub(crate) edition: u32,
    /// Entries with validated exact IDs, intervals, and provenance.
    pub(crate) entries: Vec<ParsedEntry<R>>,
}

/// One validated registry entry with its exact IDs, half-open validity interval,
/// provenance, and decoded payload record.
#[derive(Debug, Clone)]
pub(crate) struct ParsedEntry<R> {
    /// Exact non-blank canonical IDs and aliases.
    pub(crate) ids: Vec<String>,
    /// Inclusive lower bound (`None` = open lower bound).
    pub(crate) effective_from: Option<Date>,
    /// Exclusive upper bound (`None` = open upper bound).
    pub(crate) effective_to: Option<Date>,
    /// Validated authority, source version, and scope.
    pub(crate) provenance: ConventionProvenance,
    /// Deserialized record payload.
    pub(crate) record: R,
}

/// A registry JSON file containing entries with alias IDs.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistryFile<R> {
    /// Schema identifier.
    pub(crate) schema: String,
    /// Namespace identifier.
    pub(crate) namespace: String,
    /// Data edition number (positive, separate from schema version).
    pub(crate) version: u32,
    /// Registry entries.
    pub(crate) entries: Vec<RegistryEntry<R>>,
}

impl<R> RegistryFile<R> {
    /// Validate registry metadata strictly against `spec` before consuming entries.
    pub(crate) fn validate_metadata(&self, spec: RegistrySpec) -> Result<(), Error> {
        let registry_name = spec.name;
        require_exact_nonblank(&self.schema, "schema", registry_name)?;

        let schema_major = parse_schema_major(&self.schema).ok_or_else(|| {
            Error::Validation(format!(
                "Embedded {registry_name} conventions registry has unsupported schema identifier `{}`",
                self.schema
            ))
        })?;
        if schema_major == 0 {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry schema major version must be positive (got 0)"
            )));
        }
        if schema_major > SUPPORTED_REGISTRY_SCHEMA_MAJOR {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry schema major version {schema_major} exceeds supported version {SUPPORTED_REGISTRY_SCHEMA_MAJOR}"
            )));
        }
        if self.schema != spec.schema {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry schema `{}` does not match expected `{}`",
                self.schema, spec.schema
            )));
        }

        require_exact_nonblank(&self.namespace, "namespace", registry_name)?;
        if self.namespace != spec.namespace {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry namespace `{}` does not match expected `{}`",
                self.namespace, spec.namespace
            )));
        }

        if self.version == 0 {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry `version` (edition) must be positive"
            )));
        }

        Ok(())
    }
}

/// Reject empty, whitespace-only, or padded identifiers without trimming.
pub(crate) fn require_exact_nonblank(
    value: &str,
    field: &str,
    registry_name: &str,
) -> Result<(), Error> {
    if value.is_empty() || value.trim().is_empty() {
        return Err(Error::Validation(format!(
            "Embedded {registry_name} conventions registry `{field}` must not be empty or blank"
        )));
    }
    if value != value.trim() {
        return Err(Error::Validation(format!(
            "Embedded {registry_name} conventions registry `{field}` must not contain leading or trailing whitespace: '{value}'"
        )));
    }
    Ok(())
}

/// Require a non-blank exact calendar identifier that resolves in the strict registry.
pub(crate) fn validate_calendar_id(
    calendar_id: &str,
    field: &str,
    registry_name: &str,
) -> Result<(), Error> {
    require_exact_nonblank(calendar_id, field, registry_name)?;
    calendar_by_id_strict(calendar_id).map(|_| ()).map_err(|e| {
        Error::Validation(format!(
            "Invalid `{field}` in {registry_name} conventions registry: '{calendar_id}': {e}"
        ))
    })
}

/// Parse a tenor string from an embedded convention registry with field context.
pub(crate) fn parse_tenor_field(
    raw: &str,
    field: &str,
    registry_name: &str,
) -> Result<Tenor, Error> {
    require_exact_nonblank(raw, field, registry_name)?;
    Tenor::parse(raw).map_err(|e| {
        Error::Validation(format!(
            "Invalid `{field}` in {registry_name} conventions registry: '{raw}': {e}"
        ))
    })
}

fn parse_schema_major(schema: &str) -> Option<u32> {
    let (_, suffix) = schema.rsplit_once(".registry.v")?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    suffix.parse().ok()
}

/// Returns `true` when two half-open intervals `[a_from, a_to)` and `[b_from, b_to)` overlap.
/// `None` represents an unbounded lower (`-inf`) or upper (`+inf`) endpoint.
pub(crate) fn intervals_overlap(
    a_from: Option<Date>,
    a_to: Option<Date>,
    b_from: Option<Date>,
    b_to: Option<Date>,
) -> bool {
    let a_before_b_end = match (a_from, b_to) {
        (Some(af), Some(bt)) => af < bt,
        _ => true,
    };
    let b_before_a_end = match (b_from, a_to) {
        (Some(bf), Some(at)) => bf < at,
        _ => true,
    };
    a_before_b_end && b_before_a_end
}

/// Push a dated convention into `map[key]`, rejecting overlapping intervals.
pub(crate) fn insert_non_overlapping<Id, V>(
    map: &mut FxHashMap<Id, Vec<DatedConvention<V>>>,
    key: Id,
    key_label: &str,
    entry: DatedConvention<V>,
) -> Result<(), Error>
where
    Id: std::hash::Hash + Eq,
{
    let rows = map.entry(key).or_default();
    for existing in rows.iter() {
        if intervals_overlap(
            existing.effective_from,
            existing.effective_to,
            entry.effective_from,
            entry.effective_to,
        ) {
            return Err(Error::Validation(format!(
                "Overlapping effective intervals for convention '{key_label}': [{:?}, {:?}) overlaps [{:?}, {:?})",
                existing.effective_from,
                existing.effective_to,
                entry.effective_from,
                entry.effective_to
            )));
        }
    }
    rows.push(entry);
    rows.sort_by_key(|row| row.effective_from);
    Ok(())
}

/// One registry record plus its set of alias IDs, effective interval, and provenance.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistryEntry<R> {
    /// List of exact non-blank IDs and aliases.
    pub(crate) ids: Vec<String>,
    /// Inclusive lower bound (`None` = open lower bound).
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_optional")]
    pub(crate) effective_from: Option<Date>,
    /// Exclusive upper bound (`None` = open upper bound).
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_optional")]
    pub(crate) effective_to: Option<Date>,
    /// Authority, source version, and applicability scope.
    pub(crate) provenance: ConventionProvenance,
    /// The record content.
    pub(crate) record: R,
}

/// Parse a raw JSON convention registry with duplicate-key rejection, validate
/// metadata against `spec`, and check exact IDs, intervals, and provenance.
///
/// # Errors
///
/// Returns [`Error::Validation`] if raw JSON parsing fails (including duplicate
/// keys), metadata validation fails, any ID or provenance field is blank or
/// padded, any interval is inverted (`effective_from >= effective_to`), or two
/// entries for the same exact ID have overlapping effective intervals.
pub(crate) fn parse_entries<R>(json: &str, spec: RegistrySpec) -> Result<ParsedRegistry<R>, Error>
where
    R: for<'de> serde::Deserialize<'de>,
{
    let registry_name = spec.name;
    let raw = parse_json_value(json.as_bytes(), &LoadLimits::default()).map_err(|e| {
        Error::Validation(format!(
            "Failed to parse embedded {registry_name} conventions registry JSON: {e}"
        ))
    })?;
    let file: RegistryFile<R> = serde_json::from_value(raw).map_err(|e| {
        Error::Validation(format!(
            "Failed to decode embedded {registry_name} conventions registry: {e}"
        ))
    })?;
    file.validate_metadata(spec)?;

    let mut seen_intervals: FxHashMap<String, Vec<DateInterval>> = FxHashMap::default();
    let mut parsed = Vec::with_capacity(file.entries.len());
    for entry in file.entries {
        if entry.ids.is_empty() {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry entry must declare at least one id"
            )));
        }
        if let (Some(from), Some(to)) = (entry.effective_from, entry.effective_to)
            && from >= to
        {
            return Err(Error::Validation(format!(
                "Embedded {registry_name} conventions registry entry for {:?} has invalid interval [{from}, {to}): effective_from must be strictly before effective_to",
                entry.ids
            )));
        }
        require_exact_nonblank(
            &entry.provenance.authority,
            "provenance.authority",
            registry_name,
        )?;
        require_exact_nonblank(
            &entry.provenance.source_version,
            "provenance.source_version",
            registry_name,
        )?;
        require_exact_nonblank(&entry.provenance.scope, "provenance.scope", registry_name)?;

        let mut entry_ids: FxHashSet<String> = FxHashSet::default();
        let mut exact_ids = Vec::with_capacity(entry.ids.len());
        for id in entry.ids {
            require_exact_nonblank(&id, "ids[]", registry_name)?;
            if !entry_ids.insert(id.clone()) {
                return Err(Error::Validation(format!(
                    "Duplicate registry id within {registry_name} entry: '{id}'"
                )));
            }
            let intervals = seen_intervals.entry(id.clone()).or_default();
            for &(prev_from, prev_to) in intervals.iter() {
                if intervals_overlap(prev_from, prev_to, entry.effective_from, entry.effective_to) {
                    return Err(Error::Validation(format!(
                        "Duplicate or overlapping registry id '{id}' in {registry_name}: [{prev_from:?}, {prev_to:?}) overlaps [{:?}, {:?})",
                        entry.effective_from, entry.effective_to
                    )));
                }
            }
            intervals.push((entry.effective_from, entry.effective_to));
            exact_ids.push(id);
        }
        parsed.push(ParsedEntry {
            ids: exact_ids,
            effective_from: entry.effective_from,
            effective_to: entry.effective_to,
            provenance: entry.provenance,
            record: entry.record,
        });
    }
    Ok(ParsedRegistry {
        edition: file.version,
        entries: parsed,
    })
}

/// Parse a JSON convention registry, convert each record, and re-key using a typed domain ID.
pub(crate) fn parse_and_rekey<R, Id, V>(
    json: &str,
    spec: RegistrySpec,
    make_id: impl Fn(String) -> Id,
    map_record: impl Fn(R) -> Result<V, Error>,
) -> Result<LoadedRegistry<Id, V>, Error>
where
    R: for<'de> serde::Deserialize<'de>,
    Id: std::hash::Hash + Eq,
    V: Clone,
{
    let parsed = parse_entries::<R>(json, spec)?;
    let edition = parsed.edition;
    let mut final_map: FxHashMap<Id, Vec<DatedConvention<V>>> = FxHashMap::default();
    for entry in parsed.entries {
        let value = map_record(entry.record)?;
        for key in entry.ids {
            let dated = DatedConvention {
                edition,
                effective_from: entry.effective_from,
                effective_to: entry.effective_to,
                provenance: entry.provenance.clone(),
                record: value.clone(),
            };
            insert_non_overlapping(&mut final_map, make_id(key.clone()), &key, dated)?;
        }
    }

    Ok((edition, final_map))
}
