//! Static envelope validator and dependency-graph utilities.
//!
//! [`validate`] runs all structural checks (missing dependencies, undefined
//! `quote_set`s) and returns a [`CalibrationValidationReport`] listing every error found
//! plus the dependency graph of the steps. No solver is invoked — the
//! validator runs in microseconds.
//!
//! Genuine cycles cannot occur in the current `CalibrationPlan` model:
//! steps execute in declared order and read only from `market_data` /
//! `prior_market` or curves produced by *earlier* steps. A self-referential
//! step would surface as a [`EnvelopeError::MissingDependency`] rather than a
//! cycle.
//!
//! [`dry_run`] parses a JSON envelope and returns the typed report.
//! [`parse_envelope`] and [`validate_calibration`]
//! are the shared strict-load and fail-fast policies every host entry point
//! uses.

// `EnvelopeError` is intentionally large (carries available-IDs lists, etc.)
// because the cross-binding consumers want all the diagnostic context in
// one shot. Boxing the error would harm ergonomics on a cold error path.
#![allow(clippy::result_large_err)]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::api::errors::EnvelopeError;
use crate::api::market_datum::MarketDatum;
use crate::api::prior_market::PriorMarketObject;
use crate::api::schema::{CALIBRATION_CONTRACT, CalibrationEnvelope, StepParams};
use crate::quotes::MarketQuote;
use finstack_quant_core::contract::{
    Diagnostic, LoadLimits, LoadPhase, Severity, ValidationReport as ContractValidationReport,
    check_json_value_limits,
};
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;

/// Result of [`validate`]. Always contains the dependency graph; `errors` is
/// empty when the envelope is structurally valid.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CalibrationValidationReport {
    /// All errors found in a single pass; empty if the envelope is valid.
    pub errors: Vec<EnvelopeError>,
    /// Topological view of the steps' inputs and outputs.
    pub dependency_graph: DependencyGraph,
}

impl CalibrationValidationReport {
    /// Whether validation found no structural errors.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    /// Export validation errors as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `kind`, nullable `step_id`, and `message`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let n = self.errors.len();
        let mut kinds = Vec::with_capacity(n);
        let mut steps = Vec::with_capacity(n);
        let mut messages = Vec::with_capacity(n);
        for error in &self.errors {
            kinds.push(error.kind_str().to_string());
            steps.push(error.step_id().map(str::to_string));
            messages.push(error.to_string());
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("kind", TableColumnData::String(kinds)),
                TableColumn::new("step_id", TableColumnData::NullableString(steps)),
                TableColumn::new("message", TableColumnData::String(messages)),
            ],
            Default::default(),
        )
    }

    /// Export the dependency graph, one row per step in plan order.
    ///
    /// Columns are `step_index`, `step_id`, `kind`, `reads` and `writes`;
    /// the last two list the market-object ids the step consumes and
    /// produces, comma-separated in graph order. An empty plan gives zero rows.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a step index exceeds the signed 64-bit
    /// column range or the table columns cannot be constructed.
    pub fn to_dependency_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let nodes = &self.dependency_graph.nodes;
        let text = |name: &str, value: &dyn Fn(&DependencyNode) -> String| {
            TableColumn::new(
                name,
                TableColumnData::String(nodes.iter().map(value).collect()),
            )
        };
        let indices = nodes
            .iter()
            .map(|node| {
                i64::try_from(node.step_index).map_err(|_| {
                    finstack_quant_core::Error::Validation("step index exceeds i64".into())
                })
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new("step_index", TableColumnData::Int64(indices)),
                text("step_id", &|node| node.step_id.clone()),
                text("kind", &|node| node.kind.clone()),
                text("reads", &|node| node.reads.join(", ")),
                text("writes", &|node| node.writes.join(", ")),
            ],
            Default::default(),
        )
    }
}

/// Static dependency graph derived from a [`CalibrationEnvelope`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DependencyGraph {
    /// Market-object IDs available at the start of execution, contributed
    /// by `market_data` and `prior_market`.
    pub initial_ids: Vec<String>,
    /// Per-step inputs and outputs in declared order.
    pub nodes: Vec<DependencyNode>,
}

/// A single step's view of the dependency graph.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DependencyNode {
    /// Zero-based index in `plan.steps`.
    pub step_index: usize,
    /// Step identifier.
    pub step_id: String,
    /// Step kind (`"discount"`, `"forward"`, ...).
    pub kind: String,
    /// Market-object IDs the step depends on, including quote-derived curve
    /// roles and selected spot/carry inputs. Each must be either in
    /// `initial_ids` or produced by an earlier step.
    pub reads: Vec<String>,
    /// Market-object IDs the step produces, including scalar and series outputs.
    pub writes: Vec<String>,
}

/// Run all static validation checks.
///
/// Always returns a [`CalibrationValidationReport`]; inspect `errors` to see what failed.
/// The validator is solver-free — runs in microseconds, suitable as a
/// pre-flight check before invoking [`engine::calibrate`](super::engine::calibrate).
///
/// # Arguments
///
/// * `envelope` - Typed calibration plan, market data, prior market objects,
///   quote sets, and solver settings to validate without executing solvers.
pub fn validate(envelope: &CalibrationEnvelope) -> CalibrationValidationReport {
    let mut errors = Vec::new();
    let initial_ids = collect_initial_ids(envelope);
    let nodes = build_nodes(envelope, &mut errors);

    check_step_id_uniqueness(envelope, &mut errors);
    check_quote_sets(envelope, &mut errors);
    check_market_data_uniqueness(envelope, &mut errors);
    check_quote_sets_resolve(envelope, &mut errors);
    check_quote_data(envelope, &mut errors);
    check_fx_spot_data(envelope, &mut errors);
    check_dependencies(&initial_ids, &nodes, &mut errors);

    let mut sorted_initial: Vec<String> = initial_ids.into_iter().collect();
    sorted_initial.sort();

    CalibrationValidationReport {
        errors,
        dependency_graph: DependencyGraph {
            initial_ids: sorted_initial,
            nodes,
        },
    }
}

pub(crate) fn append_contract_diagnostics(
    report: &mut ContractValidationReport,
    errors: impl IntoIterator<Item = EnvelopeError>,
    limits: &LoadLimits,
) {
    for error in errors {
        report.push_bounded(limits, contract_diagnostic(&error));
    }
}

fn contract_diagnostic(error: &EnvelopeError) -> Diagnostic {
    let pointer = match error {
        EnvelopeError::MissingDependency { step_index, .. } => {
            format!("/plan/steps/{step_index}")
        }
        EnvelopeError::DuplicateStepId {
            duplicate_index, ..
        } => format!("/plan/steps/{duplicate_index}/id"),
        EnvelopeError::UndefinedQuoteSet { step_index, .. } => {
            format!("/plan/steps/{step_index}/quote_set")
        }
        EnvelopeError::QuoteDataInvalid { .. } | EnvelopeError::DuplicateMarketDatumId { .. } => {
            "/market_data".to_string()
        }
        EnvelopeError::InvalidFxSpotDatum { datum_index, .. } => {
            format!("/market_data/{datum_index}")
        }
        EnvelopeError::QuoteIdNotInMarketData { quote_set, .. } => {
            format!("/plan/quote_sets/{}", escape_json_pointer(quote_set))
        }
        EnvelopeError::JsonSerialize { .. }
        | EnvelopeError::StrictLoad { .. }
        | EnvelopeError::SolverNotConverged { .. } => "/".to_string(),
    };
    Diagnostic::new(
        format!("calibration/{}", error.kind_str().replace('_', "-")),
        LoadPhase::Semantic,
        Severity::Error,
        error.to_string(),
    )
    .with_pointer(pointer)
    .with_contract(CALIBRATION_CONTRACT.id)
}

/// Escape one RFC 6901 JSON-pointer segment (`~` -> `~0`, `/` -> `~1`).
pub(super) fn escape_json_pointer(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// Return the first static validation error of `envelope`, if any.
///
/// Host bindings use this fail-fast
/// policy; [`engine::calibrate`](super::engine::calibrate) applies the same
/// first-error rule while building its dependency graph, and [`validate`]
/// reports every error instead.
///
/// # Arguments
///
/// * `envelope` - Typed calibration envelope to check with the same static,
///   solver-free rules as [`validate`].
///
/// # Errors
///
/// Returns the first [`EnvelopeError`] of [`validate`]'s report (duplicate
/// step ids, undefined or unresolved quote sets, duplicate or invalid market
/// data, missing dependencies).
pub fn validate_calibration(envelope: &CalibrationEnvelope) -> Result<(), EnvelopeError> {
    match validate(envelope).errors.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Parse a JSON envelope and run [`validate`] without invoking a solver.
///
/// # Arguments
///
/// * `envelope_json` - UTF-8 JSON calibration-envelope document to parse and
///   run through static, solver-free validation.
///
/// # Errors
///
/// Returns [`EnvelopeError::StrictLoad`] if strict contract ingestion
/// rejects the envelope. Static findings are returned in the report, never
/// as an error.
pub fn dry_run(envelope_json: &str) -> Result<CalibrationValidationReport, EnvelopeError> {
    Ok(validate(&parse_envelope(envelope_json)?))
}

impl CalibrationValidationReport {
    /// Serialize this report as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::JsonSerialize`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, EnvelopeError> {
        serialize_pretty_json(self, "CalibrationValidationReport")
    }
}

pub(crate) fn serialize_pretty_json<T: Serialize>(
    value: &T,
    target: &str,
) -> Result<String, EnvelopeError> {
    serde_json::to_string_pretty(value).map_err(|err| EnvelopeError::JsonSerialize {
        target: target.to_string(),
        message: err.to_string(),
    })
}

/// Strictly parse a JSON envelope, enforcing its calibration schema marker.
///
/// Uses [`LoadLimits::default`] and rejects duplicate object keys before
/// decoding the request shape.
///
/// # Arguments
///
/// * `json` - UTF-8 JSON calibration-envelope document in the canonical v1
///   flat-market shape.
///
/// # Errors
///
/// Returns [`EnvelopeError::StrictLoad`] (carrying structured diagnostics)
/// for malformed JSON, a missing, malformed or unsupported schema marker,
/// unknown fields, resource limits, or an invalid v1 envelope structure.
pub fn parse_envelope(json: &str) -> Result<CalibrationEnvelope, EnvelopeError> {
    CalibrationEnvelope::parse_shape(json.as_bytes(), &LoadLimits::default())
        .map_err(|error| EnvelopeError::strict_load(&error))
}

/// Decode an already parsed calibration envelope using the canonical request shape.
///
/// # Arguments
///
/// * `value` - Decoded calibration document in the canonical v1 flat-market
///   shape. Its compact UTF-8 encoding must meet the default byte and depth limits.
///
/// # Errors
///
/// Returns [`EnvelopeError::StrictLoad`] if the document exceeds resource limits
/// or fails schema-marker or envelope-shape validation. Validation failures include
/// the contract diagnostics.
pub fn parse_envelope_from_value(
    value: serde_json::Value,
) -> Result<CalibrationEnvelope, EnvelopeError> {
    let limits = LoadLimits::default();
    check_json_value_limits(&value, &limits)
        .and_then(|()| CalibrationEnvelope::decode_shape(value, &limits))
        .map_err(|error| EnvelopeError::strict_load(&error))
}

fn collect_initial_ids(envelope: &CalibrationEnvelope) -> HashSet<String> {
    let mut ids = HashSet::new();
    for object in &envelope.prior_market {
        ids.insert(object.id().to_string());
        if let PriorMarketObject::DiscountCurve(curve) = object
            && let Some(recipe) = curve.rate_calibration()
            && let finstack_quant_core::market_data::term_structures::RateCalibrationCurveRole::LinkedOvernight { projection_curve_id, .. } = &recipe.role
        {
            ids.insert(projection_curve_id.to_string());
        }
    }
    for datum in &envelope.market_data {
        if !datum.is_quote() {
            ids.insert(datum.id().to_string());
        }
    }
    ids
}

fn build_nodes(
    envelope: &CalibrationEnvelope,
    errors: &mut Vec<EnvelopeError>,
) -> Vec<DependencyNode> {
    let quote_by_id: HashMap<&str, &MarketDatum> = envelope
        .market_data
        .iter()
        .filter(|datum| datum.is_quote())
        .map(|datum| (datum.id(), datum))
        .collect();
    let credit_indices: HashMap<_, _> = envelope
        .market_data
        .iter()
        .filter_map(|datum| match datum {
            MarketDatum::CreditIndex(index) => Some((index.id.as_str(), index)),
            _ => None,
        })
        .collect();
    let mut nodes = Vec::with_capacity(envelope.plan.steps.len());

    for (step_index, step) in envelope.plan.steps.iter().enumerate() {
        let mut io = step.params.io();
        let mut index_ids = Vec::new();
        match &step.params {
            StepParams::VolSurface(params) if params.dividend_yield_override.is_none() => {
                add_equity_carry_reads(envelope, &params.underlying_ticker, true, &mut io.reads);
            }
            StepParams::SviSurface(params) if params.dividend_yield_override.is_none() => {
                add_equity_carry_reads(
                    envelope,
                    &params.underlying_ticker,
                    params.discount_curve_id.is_some(),
                    &mut io.reads,
                );
            }
            _ => {}
        }
        if let StepParams::BaseCorrelation(params) = &step.params {
            index_ids.push(params.index_id.clone());
        }
        if let Some(quote_ids) = envelope.plan.quote_sets.get(&step.quote_set) {
            for quote_id in quote_ids {
                match (&step.params, quote_by_id.get(quote_id.as_str()).copied()) {
                    (
                        StepParams::XccyBasis(_),
                        Some(MarketDatum::RateQuote(crate::quotes::RateQuote::Swap {
                            index, ..
                        })),
                    ) => io.reads.push(index.to_string()),
                    (StepParams::XccyBasis(_), Some(MarketDatum::XccyQuote(quote))) => {
                        match ConventionRegistry::try_global()
                            .and_then(|registry| registry.require_xccy(&quote.convention))
                        {
                            Ok(convention) => {
                                io.reads.push(convention.base_index_id.to_string());
                                io.reads.push(convention.quote_index_id.to_string());
                            }
                            Err(error) => errors.push(EnvelopeError::QuoteDataInvalid {
                                step_id: step.id.clone(),
                                quote_id: quote_id.to_string(),
                                reason: error.to_string(),
                            }),
                        }
                    }
                    (StepParams::StudentT(params), Some(MarketDatum::CdsTrancheQuote(quote)))
                        if quote.id().as_str() == params.tranche_instrument_id =>
                    {
                        io.reads.push(quote.index.clone());
                        index_ids.push(quote.index.clone());
                    }
                    _ => {}
                }
            }
        }
        for index_id in index_ids {
            if let Some(index) = credit_indices.get(index_id.as_str()) {
                io.reads.push(index.index_credit_curve_id.clone());
                if let Some(issuer_curves) = &index.issuer_credit_curve_ids {
                    io.reads.extend(issuer_curves.values().cloned());
                }
            }
        }
        io.reads.sort();
        io.reads.dedup();
        io.writes.sort();
        io.writes.dedup();
        nodes.push(DependencyNode {
            step_index,
            step_id: step.id.clone(),
            kind: step.params.kind_str().to_string(),
            reads: io.reads,
            writes: io.writes,
        });
    }
    nodes
}

fn add_equity_carry_reads(
    envelope: &CalibrationEnvelope,
    ticker: &str,
    accepts_schedule: bool,
    reads: &mut Vec<String>,
) {
    let scalar_id = format!("{ticker}-DIVYIELD");
    if !accepts_schedule
        || envelope
            .market_data
            .iter()
            .any(|datum| matches!(datum, MarketDatum::Price(price) if price.id == scalar_id))
    {
        reads.push(scalar_id);
        return;
    }
    let schedules: Vec<String> = envelope
        .market_data
        .iter()
        .filter_map(|datum| match datum {
            MarketDatum::DividendSchedule(datum) if datum.get_underlying().as_str() == ticker => {
                Some(datum.get_id().to_string())
            }
            _ => None,
        })
        .collect();
    if schedules.is_empty() {
        reads.push(scalar_id);
    } else {
        reads.extend(schedules);
    }
}

fn check_step_id_uniqueness(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    let mut first_indices = HashMap::new();
    for (index, step) in envelope.plan.steps.iter().enumerate() {
        if let Some(first_index) = first_indices.get(&step.id) {
            errors.push(EnvelopeError::DuplicateStepId {
                step_id: step.id.clone(),
                first_index: *first_index,
                duplicate_index: index,
            });
        } else {
            first_indices.insert(step.id.clone(), index);
        }
    }
}

fn check_quote_sets(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    let mut available: Vec<String> = envelope.plan.quote_sets.keys().cloned().collect();
    available.sort();
    for (idx, step) in envelope.plan.steps.iter().enumerate() {
        if !envelope.plan.quote_sets.contains_key(&step.quote_set) {
            errors.push(EnvelopeError::UndefinedQuoteSet {
                step_index: idx,
                step_id: step.id.clone(),
                ref_name: step.quote_set.clone(),
                available: available.clone(),
                suggestion: closest_match(&step.quote_set, &available),
            });
        }
    }
}

fn check_market_data_uniqueness(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    use std::collections::HashMap;
    let mut seen: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for datum in &envelope.market_data {
        let key = if datum.is_quote() {
            "quote"
        } else {
            datum.kind_name()
        };
        if !seen.entry(key).or_default().insert(datum.id().to_string()) {
            errors.push(EnvelopeError::DuplicateMarketDatumId {
                datum_kind: key.to_string(),
                id: datum.id().to_string(),
            });
        }
    }
}

fn check_quote_sets_resolve(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    let quote_ids: HashSet<&str> = envelope
        .market_data
        .iter()
        .filter(|d| d.is_quote())
        .map(|d| d.id())
        .collect();
    for (set_name, ids) in &envelope.plan.quote_sets {
        for qid in ids {
            if !quote_ids.contains(qid.as_str()) {
                errors.push(EnvelopeError::QuoteIdNotInMarketData {
                    quote_set: set_name.clone(),
                    id: qid.to_string(),
                });
            }
        }
    }
}

fn check_quote_data(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    let quote_by_id: std::collections::HashMap<&str, MarketQuote> = envelope
        .market_data
        .iter()
        .filter_map(|datum| datum.as_quote().map(|quote| (datum.id(), quote)))
        .collect();

    for step in &envelope.plan.steps {
        let Some(quote_ids) = envelope.plan.quote_sets.get(&step.quote_set) else {
            continue;
        };
        for quote_id in quote_ids {
            if let Some(quote) = quote_by_id.get(quote_id.as_str()) {
                validate_quote_payload(&step.id, quote, errors);
            }
        }
    }
}

fn validate_quote_payload(step_id: &str, quote: &MarketQuote, errors: &mut Vec<EnvelopeError>) {
    if let Err(error) = quote.validate() {
        errors.push(EnvelopeError::QuoteDataInvalid {
            step_id: step_id.to_string(),
            quote_id: quote.id().to_string(),
            reason: error.to_string(),
        });
    }
}

fn check_fx_spot_data(envelope: &CalibrationEnvelope, errors: &mut Vec<EnvelopeError>) {
    for (datum_index, datum) in envelope.market_data.iter().enumerate() {
        if let MarketDatum::FxSpot(quote) = datum
            && let Err(error) = quote.validate()
        {
            errors.push(EnvelopeError::InvalidFxSpotDatum {
                datum_index,
                id: quote.id.clone(),
                reason: error.to_string(),
            });
        }
    }
}

fn check_dependencies(
    initial_ids: &HashSet<String>,
    nodes: &[DependencyNode],
    errors: &mut Vec<EnvelopeError>,
) {
    let mut available: BTreeSet<String> = initial_ids.iter().cloned().collect();
    for node in nodes {
        for read_id in &node.reads {
            if !available.contains(read_id) {
                errors.push(EnvelopeError::MissingDependency {
                    step_index: node.step_index,
                    step_id: node.step_id.clone(),
                    step_kind: node.kind.clone(),
                    missing_id: read_id.clone(),
                    available: available.iter().cloned().collect(),
                });
            }
        }
        for write_id in &node.writes {
            available.insert(write_id.clone());
        }
    }
}

/// Closest-match suggestion for a misspelled identifier (Levenshtein ≤ 3).
fn closest_match(target: &str, candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .map(|c| (c, levenshtein(target, c)))
        .filter(|(_, d)| *d > 0 && *d <= 3)
        .min_by_key(|(_, d)| *d)
        .map(|(c, _)| c.clone())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}
