//! Portfolio materialization validation, artifact decoding, and execution.

use super::*;
use std::fmt;
use std::sync::Arc;

use super::cache::{CacheKey, CachedArtifact};
use crate::Error;
use crate::Portfolio;
use crate::dependencies::DependencyIndex;
use crate::position::Position;
use crate::types::PositionId;
use finstack_quant_core::canonical::CANONICAL_VERSION;
use finstack_quant_core::contract::{
    ContractDescriptor, ContractError, Diagnostic, LoadLimits, LoadPhase, Severity,
    ValidationReport, check_json_limits,
};
use finstack_quant_core::{FxHashMap, FxHashSet};
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

struct PreparedArtifact {
    input_index: usize,
    artifact_id: String,
    content_hash: String,
    instrument_version: u32,
    envelope: InstrumentEnvelope,
    claimed_dependencies: Option<MarketDependencies>,
}

struct ValidatedInput {
    bundle: PortfolioMaterializationEnvelope,
    unique_instruments: usize,
    decoded: FxHashMap<String, Arc<CachedArtifact>>,
    diagnostics: ValidationReport,
    parse_nanos: Option<u64>,
    validation_nanos: Option<u64>,
    decode_nanos: Option<u64>,
    cache_hits: usize,
    dependency_count: usize,
}

struct ByteCounter(usize);

impl std::io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn encoded_byte_len(envelope: &InstrumentEnvelope) -> crate::Result<usize> {
    let mut counter = ByteCounter(0);
    serde_json::to_writer(&mut counter, envelope)
        .map_err(|error| Error::invalid_input(error.to_string()))?;
    Ok(counter.0)
}

/// Allocation-free preflight counts for resource-bounded collections.
///
/// All other fields are ignored here and validated by the canonical typed
/// deserialization immediately afterward. A malformed document is likewise
/// left to that canonical pass so its structured diagnostic remains unchanged.
#[derive(Deserialize)]
struct MaterializationCollectionCounts {
    #[serde(default)]
    instruments: SequenceCount,
    #[serde(default)]
    positions: SequenceCount,
    #[serde(default)]
    portfolio: PortfolioCollectionCounts,
}

#[derive(Default, Deserialize)]
struct PortfolioCollectionCounts {
    #[serde(default)]
    books: MapCount,
}

#[derive(Default)]
struct MapCount(usize);

impl<'de> Deserialize<'de> for MapCount {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct MapCountVisitor;
        impl<'de> Visitor<'de> for MapCountVisitor {
            type Value = MapCount;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }
            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut count = 0usize;
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                    count = count.saturating_add(1);
                }
                Ok(MapCount(count))
            }
        }
        deserializer.deserialize_map(MapCountVisitor)
    }
}

#[derive(Default)]
struct SequenceCount(usize);

impl<'de> Deserialize<'de> for SequenceCount {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SequenceCountVisitor;

        impl<'de> Visitor<'de> for SequenceCountVisitor {
            type Value = SequenceCount;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON array")
            }

            fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut count = 0usize;
                while sequence.next_element::<IgnoredAny>()?.is_some() {
                    count = count.saturating_add(1);
                }
                Ok(SequenceCount(count))
            }
        }

        deserializer.deserialize_seq(SequenceCountVisitor)
    }
}

impl Portfolio {
    /// Materialize a portfolio from one strict, versioned bulk bundle.
    ///
    /// The outer bundle is checked by allocation-free lexical depth and
    /// collection-count scans, then parsed directly into its typed form once.
    /// Embedded instrument envelopes are serde-validated before cache lookup.
    /// Count and byte limits, references, duplicate IDs, and claimed content
    /// hashes are checked before any runtime instrument is decoded. Each cache
    /// miss is decoded sequentially once, and all positions referencing it
    /// share the same [`Arc`].
    ///
    /// Use [`Self::from_spec`] for portable embedded interchange where each
    /// position carries its own optional instrument definition.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON encoding of a
    ///   [`PortfolioMaterializationEnvelope`].
    /// * `cache` - Shared bounded cache for content-addressed runtime
    ///   instruments.
    /// * `limits` - Resource policy bounding bytes, artifacts, positions, and
    ///   retained diagnostics.
    ///
    /// # Returns
    ///
    /// A validated portfolio with rebuilt indices and a phase-instrumented
    /// materialization report.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] when a configured resource
    /// limit is exceeded, [`Error::MaterializationFailed`] for malformed JSON,
    /// contract, hash, reference, dependency, decode, or final portfolio
    /// validation findings, and [`Error::Core`] when canonical hashing fails.
    pub fn from_materialization(
        bytes: &[u8],
        cache: &InstrumentArtifactCache,
        limits: &LoadLimits,
    ) -> crate::Result<(Portfolio, MaterializationReport)> {
        let ValidatedInput {
            bundle,
            unique_instruments,
            decoded,
            mut diagnostics,
            parse_nanos,
            validation_nanos,
            decode_nanos,
            cache_hits,
            dependency_count,
        } = validate_and_decode(bytes, cache, limits)?;

        let build_started = report::start_timer();
        let book_by_position = position_book_index(&bundle);
        let position_count = bundle.positions.len();
        let mut positions = Vec::with_capacity(position_count);
        let mut position_artifacts: Vec<Arc<CachedArtifact>> = Vec::with_capacity(position_count);
        for (index, materialized) in bundle.positions.into_iter().enumerate() {
            let Some(artifact) = decoded.get(&materialized.artifact_id) else {
                // Reference validation guarantees this cannot happen unless a
                // prior decode failed, which has already returned above.
                diagnostics.push_bounded(limits, missing_artifact_diagnostic(index, &materialized));
                continue;
            };
            // A quantity the semantic check rejected is reported once, there.
            if !validate_position_semantics(
                index,
                &materialized,
                artifact,
                limits,
                &mut diagnostics,
            ) {
                continue;
            }

            let book_id = book_by_position.get(&materialized.id).cloned();
            let position_id_for_err = materialized.id.clone();
            match Position::new(
                materialized.id,
                materialized.entity_id,
                materialized.instrument_id,
                Arc::clone(&artifact.instrument),
                materialized.quantity,
                materialized.unit,
            ) {
                Ok(mut position) => {
                    position.attributes = materialized.attributes;
                    position.meta = materialized.meta;
                    position.book_id = book_id;
                    positions.push(position);
                    position_artifacts.push(Arc::clone(artifact));
                }
                Err(error) => diagnostics.push_bounded(
                    limits,
                    Diagnostic::new(
                        "portfolio/position-invalid",
                        LoadPhase::Build,
                        Severity::Error,
                        error.to_string(),
                    )
                    .with_pointer(format!("/positions/{index}"))
                    .with_position_id(position_id_for_err.to_string()),
                ),
            }
        }
        let build_nanos = report::elapsed_nanos(build_started);

        if diagnostics.has_errors() {
            return Err(Error::MaterializationFailed(Box::new(diagnostics)));
        }

        let index_started = report::start_timer();
        let mut dependency_index = DependencyIndex::default();
        for (idx, (position, artifact)) in positions.iter().zip(&position_artifacts).enumerate() {
            dependency_index.add_position_with_keys(
                idx,
                position.instrument.as_ref(),
                &artifact.flattened_keys,
                !artifact.dependencies.credit_index_ids.is_empty(),
            );
        }
        let mut portfolio = Portfolio {
            id: bundle.portfolio.id,
            name: bundle.portfolio.name,
            base_currency: bundle.portfolio.base_currency,
            as_of: bundle.portfolio.as_of,
            entities: bundle.portfolio.entities,
            positions,
            position_index: FxHashMap::default(),
            dependency_index: DependencyIndex::default(),
            books: bundle.portfolio.books,
            tags: bundle.portfolio.tags,
            meta: bundle.portfolio.meta,
            evaluation_state_id: 0,
        };
        portfolio.install_indices(dependency_index);
        if let Err(error) = portfolio.validate() {
            diagnostics.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/invariants-invalid",
                    LoadPhase::Build,
                    Severity::Error,
                    error.to_string(),
                ),
            );
            return Err(Error::MaterializationFailed(Box::new(diagnostics)));
        }
        let index_nanos = report::elapsed_nanos(index_started);

        let timing_available = parse_nanos.is_some()
            && validation_nanos.is_some()
            && decode_nanos.is_some()
            && build_nanos.is_some()
            && index_nanos.is_some();
        let report = MaterializationReport {
            report: diagnostics,
            unique_instruments,
            positions: position_count,
            dependencies: dependency_count,
            cache_hits,
            input_bytes: bytes.len(),
            timing_available,
            phase_nanos: MaterializationPhases {
                parse: parse_nanos.unwrap_or_default(),
                validate_versions: validation_nanos.unwrap_or_default(),
                decode_instruments: decode_nanos.unwrap_or_default(),
                build_positions: build_nanos.unwrap_or_default(),
                index_build: index_nanos.unwrap_or_default(),
            },
        };
        Ok((portfolio, report))
    }

    /// Strictly validate a materialization bundle without building a portfolio.
    ///
    /// This path parses the outer bundle, enforces resource and contract
    /// versions, verifies content hashes and references, resolves every
    /// artifact ID while decoding identical content only once, checks claimed
    /// dependencies and instrument semantics, and validates position values.
    /// It deliberately does not construct
    /// [`Position`] values, rebuild portfolio indices, or call
    /// [`Portfolio::validate`].
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON materialization bundle.
    /// * `cache` - Shared bounded artifact cache used while decoding.
    /// * `limits` - Resource limits for bytes, counts, and diagnostics.
    ///
    /// # Returns
    ///
    /// Validation counters and timings. `build_positions` and `index_build`
    /// are always zero because those phases are outside this API boundary.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] for resource-limit failures,
    /// [`Error::MaterializationFailed`] for malformed or semantically invalid
    /// data, and [`Error::Core`] when canonical hashing fails.
    pub fn validate_materialization(
        bytes: &[u8],
        cache: &InstrumentArtifactCache,
        limits: &LoadLimits,
    ) -> crate::Result<MaterializationReport> {
        let ValidatedInput {
            bundle,
            unique_instruments,
            decoded,
            mut diagnostics,
            parse_nanos,
            validation_nanos,
            decode_nanos,
            cache_hits,
            dependency_count,
        } = validate_and_decode(bytes, cache, limits)?;
        let semantic_started = report::start_timer();
        for (index, position) in bundle.positions.iter().enumerate() {
            let Some(artifact) = decoded.get(&position.artifact_id) else {
                diagnostics.push_bounded(limits, missing_artifact_diagnostic(index, position));
                continue;
            };
            let _ =
                validate_position_semantics(index, position, artifact, limits, &mut diagnostics);
        }
        let semantic_nanos = report::elapsed_nanos(semantic_started);
        if diagnostics.has_errors() {
            return Err(Error::MaterializationFailed(Box::new(diagnostics)));
        }

        Ok(MaterializationReport {
            report: diagnostics,
            unique_instruments,
            positions: bundle.positions.len(),
            dependencies: dependency_count,
            cache_hits,
            input_bytes: bytes.len(),
            timing_available: parse_nanos.is_some()
                && validation_nanos.is_some()
                && decode_nanos.is_some()
                && semantic_nanos.is_some(),
            phase_nanos: MaterializationPhases {
                parse: parse_nanos.unwrap_or_default(),
                validate_versions: validation_nanos
                    .unwrap_or_default()
                    .saturating_add(semantic_nanos.unwrap_or_default()),
                decode_instruments: decode_nanos.unwrap_or_default(),
                build_positions: 0,
                index_build: 0,
            },
        })
    }

    /// Export a runtime portfolio as a deduplicated materialization bundle.
    ///
    /// Instrument artifacts are emitted in first-position order and
    /// deduplicated by canonical envelope content hash. Instruments that
    /// [`instrument_json_of`] does not recognize (custom or unregistered
    /// runtime types) cause an error instead of producing a lossy `null`
    /// payload.
    ///
    /// Use [`Self::to_spec`] for the portable per-position interchange format.
    ///
    /// # Returns
    ///
    /// A strict current-version materialization envelope.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the runtime portfolio is invalid, an instrument
    /// cannot be serialized, canonical hashing or dependency extraction fails,
    /// or a strict raw instrument envelope cannot be encoded.
    pub fn to_materialization(&self) -> crate::Result<PortfolioMaterializationEnvelope> {
        self.validate()?;

        let mut instruments = Vec::new();
        let mut artifact_id_by_hash: FxHashMap<String, String> = FxHashMap::default();
        let mut positions = Vec::with_capacity(self.positions.len());
        let books = self.books.clone();

        for position in &self.positions {
            let instrument_json = instrument_json_of(position.instrument.as_ref()).ok_or_else(|| {
                Error::invalid_input(format!(
                    "instrument '{}' on position '{}' does not support materialization serialization",
                    position.instrument_id, position.position_id
                ))
            })?;
            let envelope = InstrumentEnvelope::new(instrument_json);
            let content_hash = envelope.content_hash().map_err(Error::Core)?;
            let artifact_id = if let Some(existing) = artifact_id_by_hash.get(&content_hash) {
                existing.clone()
            } else {
                let artifact_id = content_hash.clone();
                let dependencies = position
                    .instrument
                    .market_dependencies()
                    .map_err(Error::Core)?;
                instruments.push(InstrumentArtifact {
                    artifact_id: artifact_id.clone(),
                    content_hash: Some(content_hash.clone()),
                    envelope,
                    dependencies: Some(dependencies),
                });
                artifact_id_by_hash.insert(content_hash, artifact_id.clone());
                artifact_id
            };

            positions.push(MaterializedPosition {
                id: position.position_id.clone(),
                entity_id: position.entity_id.clone(),
                instrument_id: position.instrument_id.clone(),
                artifact_id,
                quantity: position.quantity,
                unit: position.unit,
                attributes: position.attributes.clone(),
                meta: position.meta.clone(),
            });
        }

        Ok(PortfolioMaterializationEnvelope {
            schema: PortfolioMaterializationSchema::Materialization,
            portfolio: PortfolioHeader {
                id: self.id.clone(),
                name: self.name.clone(),
                base_currency: self.base_currency,
                as_of: self.as_of,
                entities: self.entities.clone(),
                books,
                tags: self.tags.clone(),
                meta: self.meta.clone(),
            },
            instruments,
            positions,
        })
    }
}

fn validate_and_decode(
    bytes: &[u8],
    cache: &InstrumentArtifactCache,
    limits: &LoadLimits,
) -> crate::Result<ValidatedInput> {
    let parse_started = report::start_timer();
    check_json_limits(bytes, limits).map_err(materialization_contract_error)?;
    enforce_materialization_collection_limits(bytes, limits)?;
    let mut bundle: PortfolioMaterializationEnvelope =
        serde_json::from_slice(bytes).map_err(|error| {
            let mut report = ValidationReport::default();
            let diagnostic = match error.classify() {
                serde_json::error::Category::Data => Diagnostic::new(
                    "contract/structure-invalid",
                    LoadPhase::Structure,
                    Severity::Error,
                    error.to_string(),
                ),
                serde_json::error::Category::Io
                | serde_json::error::Category::Syntax
                | serde_json::error::Category::Eof => Diagnostic::from_parse_error(&error, None),
            };
            report.push_bounded(limits, diagnostic);
            Error::MaterializationFailed(Box::new(report))
        })?;
    let parse_nanos = report::elapsed_nanos(parse_started);

    let validation_started = report::start_timer();
    let mut diagnostics = ValidationReport::default();
    validate_references(&bundle, limits, &mut diagnostics);
    let unique_instruments = bundle.instruments.len();
    let prepared = prepare_artifacts(
        std::mem::take(&mut bundle.instruments),
        limits,
        &mut diagnostics,
    )?;
    if diagnostics.has_errors() {
        return Err(Error::MaterializationFailed(Box::new(diagnostics)));
    }
    let validation_nanos = report::elapsed_nanos(validation_started);

    let decode_started = report::start_timer();
    let mut decoded: FxHashMap<String, Arc<CachedArtifact>> = FxHashMap::default();
    let mut cache_hits = 0usize;
    let mut dependency_count = 0usize;
    for artifact in prepared {
        let PreparedArtifact {
            input_index,
            artifact_id,
            content_hash,
            instrument_version,
            envelope,
            claimed_dependencies,
        } = artifact;
        let key = CacheKey::new(content_hash.clone(), instrument_version, CANONICAL_VERSION);
        let decode_result = cache.get_or_decode(key, || {
            let encoded_bytes = encoded_byte_len(&envelope)?;
            let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> =
                Arc::from(envelope.instrument.into_boxed().map_err(Error::Core)?);
            let dependencies = instrument.market_dependencies().map_err(Error::Core)?;
            let flattened_keys = crate::dependencies::flatten_dependencies(&dependencies)
                .into_iter()
                .collect();
            Ok((
                CachedArtifact {
                    instrument,
                    dependencies,
                    flattened_keys,
                },
                encoded_bytes,
            ))
        });

        let (cached, hit) = match decode_result {
            Ok(result) => result,
            Err(error) => {
                diagnostics.push_bounded(
                    limits,
                    Diagnostic::new(
                        "portfolio/instrument-invalid",
                        LoadPhase::Build,
                        Severity::Error,
                        error.to_string(),
                    )
                    .with_pointer(format!("/instruments/{input_index}/envelope"))
                    .with_revision_id(artifact_id),
                );
                continue;
            }
        };
        if hit {
            cache_hits += 1;
        }
        dependency_count = dependency_count.saturating_add(cached.flattened_keys.len());
        if let Some(claimed) = claimed_dependencies
            && claimed != cached.dependencies
        {
            diagnostics.push_bounded(
                    limits,
                    Diagnostic::new(
                        "portfolio/dependencies-mismatch",
                        LoadPhase::Semantic,
                        Severity::Error,
                        format!(
                            "artifact '{artifact_id}' dependency claim does not match runtime extraction"
                        ),
                    )
                    .with_revision_id(artifact_id.clone())
                    .with_artifact_hash(content_hash),
                );
        }
        decoded.insert(artifact_id, cached);
    }
    let decode_nanos = report::elapsed_nanos(decode_started);
    if diagnostics.has_errors() {
        return Err(Error::MaterializationFailed(Box::new(diagnostics)));
    }

    Ok(ValidatedInput {
        bundle,
        unique_instruments,
        decoded,
        diagnostics,
        parse_nanos,
        validation_nanos,
        decode_nanos,
        cache_hits,
        dependency_count,
    })
}

fn enforce_materialization_collection_limits(
    bytes: &[u8],
    limits: &LoadLimits,
) -> crate::Result<()> {
    let Ok(counts) = serde_json::from_slice::<MaterializationCollectionCounts>(bytes) else {
        return Ok(());
    };
    enforce_count_limit("artifacts", counts.instruments.0, limits.max_artifacts)?;
    enforce_count_limit("positions", counts.positions.0, limits.max_positions)?;
    enforce_count_limit("books", counts.portfolio.books.0, crate::book::MAX_BOOKS)
}

/// Record semantic diagnostics for one position; returns `false` when its
/// quantity is invalid, so the build phase does not report it a second time.
fn validate_position_semantics(
    index: usize,
    position: &MaterializedPosition,
    artifact: &CachedArtifact,
    limits: &LoadLimits,
    diagnostics: &mut ValidationReport,
) -> bool {
    if artifact.instrument.id() != position.instrument_id {
        diagnostics.push_bounded(
            limits,
            Diagnostic::new(
                "portfolio/instrument-id-mismatch",
                LoadPhase::Semantic,
                Severity::Error,
                format!(
                    "position '{}' names instrument '{}' but artifact '{}' contains '{}'",
                    position.id,
                    position.instrument_id,
                    position.artifact_id,
                    artifact.instrument.id()
                ),
            )
            .with_pointer(format!("/positions/{index}/instrument_id"))
            .with_position_id(position.id.to_string())
            .with_instrument_id(position.instrument_id.clone())
            .with_revision_id(position.artifact_id.clone()),
        );
    }
    let invalid_quantity =
        crate::position::validate_position_quantity(position.quantity, position.unit).is_err();
    if invalid_quantity {
        diagnostics.push_bounded(
            limits,
            Diagnostic::new(
                "portfolio/position-invalid",
                LoadPhase::Semantic,
                Severity::Error,
                format!(
                    "invalid quantity {} for position '{}'",
                    position.quantity, position.id
                ),
            )
            .with_pointer(format!("/positions/{index}/quantity"))
            .with_position_id(position.id.to_string()),
        );
    }
    !invalid_quantity
}

fn enforce_count_limit(what: &'static str, found: usize, limit: usize) -> crate::Result<()> {
    if found > limit {
        return Err(Error::contract_limit_exceeded(what, found, limit));
    }
    Ok(())
}

fn materialization_contract_error(error: ContractError) -> Error {
    match error {
        ContractError::LimitExceeded { what, found, limit } => {
            Error::contract_limit_exceeded(what, found, limit)
        }
        ContractError::Report(report) => Error::MaterializationFailed(report),
        ContractError::Core(error) => Error::Core(error),
        other => Error::invalid_input(other.to_string()),
    }
}

fn validate_references(
    bundle: &PortfolioMaterializationEnvelope,
    limits: &LoadLimits,
    report: &mut ValidationReport,
) {
    let mut artifacts: FxHashMap<&str, usize> = FxHashMap::default();
    for (index, artifact) in bundle.instruments.iter().enumerate() {
        if let Some(first) = artifacts.insert(&artifact.artifact_id, index) {
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/duplicate-artifact-id",
                    LoadPhase::Semantic,
                    Severity::Error,
                    format!(
                        "duplicate artifact_id '{}' at indices {first} and {index}",
                        artifact.artifact_id
                    ),
                )
                .with_pointer(format!("/instruments/{index}/artifact_id"))
                .with_revision_id(artifact.artifact_id.clone()),
            );
        }
    }

    let mut positions: FxHashMap<&PositionId, usize> = FxHashMap::default();
    for (index, position) in bundle.positions.iter().enumerate() {
        if let Some(first) = positions.insert(&position.id, index) {
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/duplicate-position-id",
                    LoadPhase::Semantic,
                    Severity::Error,
                    format!(
                        "duplicate position id '{}' at indices {first} and {index}",
                        position.id
                    ),
                )
                .with_pointer(format!("/positions/{index}/id"))
                .with_position_id(position.id.to_string()),
            );
        }
        if !artifacts.contains_key(position.artifact_id.as_str()) {
            report.push_bounded(limits, missing_artifact_diagnostic(index, position));
        }
    }
    validate_portfolio_envelope_invariants(bundle, &positions, limits, report);
}

fn validate_portfolio_envelope_invariants(
    bundle: &PortfolioMaterializationEnvelope,
    positions: &FxHashMap<&PositionId, usize>,
    limits: &LoadLimits,
    report: &mut ValidationReport,
) {
    for (entity_id, entity) in &bundle.portfolio.entities {
        if entity_id != &entity.id {
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/entity-id-mismatch",
                    LoadPhase::Semantic,
                    Severity::Error,
                    format!(
                        "entity map key '{entity_id}' does not match embedded id '{}'",
                        entity.id
                    ),
                )
                .with_pointer(format!("/portfolio/entities/{entity_id}/id")),
            );
        }
    }
    for (index, position) in bundle.positions.iter().enumerate() {
        if !bundle.portfolio.entities.contains_key(&position.entity_id) {
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/unknown-entity",
                    LoadPhase::Semantic,
                    Severity::Error,
                    format!(
                        "position '{}' references unknown entity '{}'",
                        position.id, position.entity_id
                    ),
                )
                .with_pointer(format!("/positions/{index}/entity_id"))
                .with_position_id(position.id.to_string()),
            );
        }
    }

    let position_ids: FxHashSet<_> = positions.keys().copied().collect();
    crate::book::validate_books(&bundle.portfolio.books, &position_ids, |diagnostic| {
        report.push_bounded(limits, diagnostic);
    });
}

fn missing_artifact_diagnostic(index: usize, position: &MaterializedPosition) -> Diagnostic {
    Diagnostic::new(
        "portfolio/missing-artifact",
        LoadPhase::Semantic,
        Severity::Error,
        format!(
            "position '{}' references missing artifact '{}'",
            position.id, position.artifact_id
        ),
    )
    .with_pointer(format!("/positions/{index}/artifact_id"))
    .with_position_id(position.id.to_string())
    .with_revision_id(position.artifact_id.clone())
}

fn prepare_artifacts(
    instruments: Vec<InstrumentArtifact>,
    limits: &LoadLimits,
    report: &mut ValidationReport,
) -> crate::Result<Vec<PreparedArtifact>> {
    let mut prepared = Vec::with_capacity(instruments.len());
    let mut hashes: FxHashMap<String, (usize, String)> = FxHashMap::default();

    for (index, artifact) in instruments.into_iter().enumerate() {
        let content_hash = artifact.envelope.content_hash().map_err(Error::Core)?;
        let hash_valid = artifact.content_hash.as_ref().is_none_or(|claimed| {
            if claimed == &content_hash {
                return true;
            }
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/content-hash-mismatch",
                    LoadPhase::Hash,
                    Severity::Error,
                    format!(
                        "artifact '{}' claims hash '{}' but canonical envelope hash is '{}'",
                        artifact.artifact_id, claimed, content_hash
                    ),
                )
                .with_pointer(format!("/instruments/{index}/content_hash"))
                .with_revision_id(artifact.artifact_id.clone())
                .with_artifact_hash(content_hash.clone()),
            );
            false
        });

        if let Some((first_index, first_id)) =
            hashes.insert(content_hash.clone(), (index, artifact.artifact_id.clone()))
        {
            report.push_bounded(
                limits,
                Diagnostic::new(
                    "portfolio/duplicate-artifact-content",
                    LoadPhase::Semantic,
                    Severity::Warning,
                    format!(
                        "artifacts '{first_id}' and '{}' at indices {first_index} and {index} have identical content",
                        artifact.artifact_id
                    ),
                )
                .with_pointer(format!("/instruments/{index}/envelope"))
                .with_revision_id(artifact.artifact_id.clone())
                .with_artifact_hash(content_hash.clone()),
            );
        }

        if hash_valid {
            prepared.push(PreparedArtifact {
                input_index: index,
                artifact_id: artifact.artifact_id,
                content_hash,
                instrument_version: ContractDescriptor::VERSION,
                envelope: artifact.envelope,
                claimed_dependencies: artifact.dependencies,
            });
        }
    }

    Ok(prepared)
}

fn position_book_index(
    bundle: &PortfolioMaterializationEnvelope,
) -> FxHashMap<PositionId, crate::book::BookId> {
    let mut by_position = FxHashMap::default();
    for (book_id, book) in &bundle.portfolio.books {
        for position_id in &book.position_ids {
            by_position.insert(position_id.clone(), book_id.clone());
        }
    }
    by_position
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dependencies::MarketFactorKey;
    use crate::position::PositionUnit;
    use crate::types::Entity;
    use crate::valuation::{
        PortfolioValuationOptions, RequestedMetrics, revalue_affected, value_portfolio,
    };
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, TrancheCorrelationBinding,
    };
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
        CdsTranche, TrancheCopula,
    };
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    #[test]
    fn byte_counter_matches_serde_json_to_vec_exact_length() {
        let mut deposit = Deposit::example().expect("deposit");
        deposit.id = "DEP \"escaped\" \\ \n\t".into();
        let bond = Bond::example().expect("bond");
        let cms = CmsSwap::example().expect("cms");
        let tranche = CdsTranche::example().expect("tranche");

        let instruments: [&dyn Instrument; 4] = [&deposit, &bond, &cms, &tranche];
        for instrument in instruments {
            let json = instrument_json_of(instrument).expect("serializable instrument");
            let envelope = InstrumentEnvelope::new(json);
            let expected = serde_json::to_vec(&envelope).expect("to_vec").len();
            let actual = encoded_byte_len(&envelope).expect("ByteCounter");
            assert_eq!(actual, expected, "mismatch for {}", instrument.id());
        }
    }

    #[test]
    fn materialized_dependency_index_matches_rebuild_index_including_cds_tranche() {
        let (long, market, as_of) = crate::dependencies::tests::credit_index_fixture();
        let mut short = long.clone();
        short.id = "SHORT-TRANCHE".into();
        short.maturity = time::macros::date!(2027 - 12 - 20);
        let TrancheCopula::Explicit { spec } = &long.copula else {
            panic!("expected explicit copula");
        };
        let fingerprint = finstack_quant_core::canonical::content_hash(spec).expect("copula hash");
        let binding = |maturity, curve_id: &str| TrancheCorrelationBinding {
            series: long.series,
            index_version: long.index_version,
            maturity,
            copula_fingerprint: fingerprint.clone(),
            curve_id: curve_id.into(),
        };
        let make_bc = |id: &str, rho: f64| {
            BaseCorrelationCurve::builder(id)
                .knots([
                    (3.0, rho),
                    (7.0, 0.45),
                    (10.0, 0.47),
                    (15.0, 0.48),
                    (30.0, 0.50),
                ])
                .build()
                .expect("base correlation curve")
        };
        let index = market.get_credit_index("INDEX").expect("index");
        let bind_index = index
            .to_builder()
            .correlation_bindings(vec![
                binding(long.maturity, "INDEX-BC"),
                binding(short.maturity, "SHORT-BC"),
            ])
            .build()
            .expect("bound index");
        let opening = market
            .insert(make_bc("SHORT-BC", 0.26))
            .expect("insert short bc")
            .insert_credit_index("INDEX", bind_index)
            .expect("insert bound index");

        let mut deposit = Deposit::example().expect("deposit");
        deposit.discount_curve_id = "USD-OIS".into();
        let dep_arc: Arc<dyn Instrument> = Arc::new(deposit.clone());

        let original = Portfolio::builder("tranche-materialization")
            .as_of(as_of)
            .base_currency(Currency::USD)
            .entity(Entity::new("DESK"))
            .position(
                Position::new(
                    "DEP-1",
                    "DESK",
                    deposit.id(),
                    Arc::clone(&dep_arc),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("dep 1"),
            )
            .position(
                Position::new(
                    "DEP-2",
                    "DESK",
                    deposit.id(),
                    dep_arc,
                    2.0,
                    PositionUnit::Units,
                )
                .expect("dep 2"),
            )
            .position(
                Position::new(
                    "TRANCHE-LONG",
                    "DESK",
                    long.id().to_owned(),
                    Arc::new(long),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("long tranche"),
            )
            .position(
                Position::new(
                    "TRANCHE-SHORT",
                    "DESK",
                    short.id().to_owned(),
                    Arc::new(short),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("short tranche"),
            )
            .build()
            .expect("original portfolio");

        let bundle = original.to_materialization().expect("to_materialization");
        let bytes = serde_json::to_vec(&bundle).expect("serialize bundle");
        let cache = InstrumentArtifactCache::default();

        // Verify both cold decode and warm cache hit paths produce identical DependencyIndex.
        let (cold, cold_report) =
            Portfolio::from_materialization(&bytes, &cache, &LoadLimits::default())
                .expect("cold materialization");
        let (warm, warm_report) =
            Portfolio::from_materialization(&bytes, &cache, &LoadLimits::default())
                .expect("warm materialization");
        assert_eq!(cold_report.cache_hits, 0);
        assert_eq!(warm_report.cache_hits, 3);
        assert_ne!(cold.evaluation_state_id, 0);
        assert_ne!(warm.evaluation_state_id, 0);
        assert_ne!(cold.evaluation_state_id, warm.evaluation_state_id);

        let mut rebuilt = cold.clone();
        rebuilt.rebuild_index();

        use finstack_quant_valuations::instruments::RatesCurveKind;
        let probe_keys = [
            MarketFactorKey::curve(CurveId::new("USD-OIS"), RatesCurveKind::Discount),
            MarketFactorKey::CreditIndex(CurveId::new("INDEX")),
            MarketFactorKey::curve(CurveId::new("INDEX-HZ"), RatesCurveKind::Credit),
            MarketFactorKey::BaseCorrelation(CurveId::new("INDEX-BC")),
            MarketFactorKey::BaseCorrelation(CurveId::new("SHORT-BC")),
            MarketFactorKey::curve(CurveId::new("UNRELATED"), RatesCurveKind::Discount),
        ];
        for portfolio in [&cold, &warm] {
            assert_eq!(
                portfolio.dependency_index().indexed_position_count(),
                portfolio.positions().len()
            );
            for key in &probe_keys {
                assert_eq!(
                    portfolio
                        .dependency_index()
                        .affected_positions(std::slice::from_ref(key), &opening)
                        .expect("materialized affected_positions"),
                    rebuilt
                        .dependency_index()
                        .affected_positions(std::slice::from_ref(key), &opening)
                        .expect("rebuilt affected_positions"),
                    "affected positions diverged for key {key:?}"
                );
            }
            // SHORT-BC affects ONLY position 3 (TRANCHE-SHORT), proving TrancheContract was indexed!
            assert_eq!(
                portfolio
                    .dependency_index()
                    .affected_positions(
                        &[MarketFactorKey::BaseCorrelation(CurveId::new("SHORT-BC"))],
                        &opening
                    )
                    .expect("SHORT-BC affected_positions"),
                vec![3]
            );
        }

        // Verify selective revalue_affected on SHORT-BC bump updates ONLY TRANCHE-SHORT and matches full valuation.
        let bumped = opening
            .clone()
            .insert(make_bc("SHORT-BC", 0.32))
            .expect("bumped short bc");
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        };
        let base_val = value_portfolio(&warm, &opening, &config, &options).expect("base valuation");
        let selective = revalue_affected(
            &warm,
            &bumped,
            &config,
            &options,
            &base_val,
            &[MarketFactorKey::BaseCorrelation(CurveId::new("SHORT-BC"))],
        )
        .expect("selective revalue");
        let full = value_portfolio(&warm, &bumped, &config, &options).expect("full valuation");
        assert_eq!(selective.total_base_currency, full.total_base_currency);
        assert_ne!(
            selective.position_values["TRANCHE-SHORT"].value_base,
            base_val.position_values["TRANCHE-SHORT"].value_base
        );
        assert_eq!(
            selective.position_values["TRANCHE-LONG"].value_base,
            base_val.position_values["TRANCHE-LONG"].value_base
        );
    }
}
