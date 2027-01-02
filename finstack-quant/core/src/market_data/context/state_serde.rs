//! Serializable state representations for [`MarketContext`].
//!
//! This submodule defines the serde-facing snapshot types used to persist and
//! restore market contexts, including typed curve state, FX state, and scalar
//! containers.

use std::sync::Arc;

use crate::FxHashSet;
use crate::contract::{
    ContractDescriptor, ContractError, Diagnostic, LoadLimits, LoadPhase, Severity,
    ValidationReport,
};
use crate::types::CurveId;
use crate::wire::SchemaVersion;

use super::{CurveStorage, MarketContext};

use crate::market_data::{
    dividends::DividendSchedule,
    hierarchy::MarketDataHierarchy,
    scalars::{InflationIndex, MarketScalar, ScalarTimeSeries},
    surfaces::{FxDeltaVolSurface, VolCube, VolSurface},
    term_structures::{
        BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
        ParametricCurve, PriceCurve,
    },
};
use crate::money::fx::{FxMatrix, FxMatrixState};

// Serde: CurveState and (De)Serialize impls

macro_rules! define_curve_state {
    ($( $variant:ident => {
        accessor: $accessor:ident,
        ty: $ty:ident,
        type_name: $type_name:literal
    } ),* $(,)?) => {
        /// Serializable state representation for any curve type.
        ///
        /// Produced when persisting market data snapshots through serde.
        #[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
        #[serde(tag = "type", rename_all = "snake_case")]
        pub enum CurveState {
            $(
                #[doc = concat!($type_name, " curve state")]
                $variant($ty),
            )*
        }

        impl CurveState {
            /// Curve identifier for this state, regardless of variant.
            ///
            /// Useful for cross-cutting code (snapshot diff, dependency
            /// graph emission, etc.) that needs the ID without dispatching
            /// on the curve type.
            pub fn id(&self) -> &CurveId {
                match self {
                    $( CurveState::$variant(curve) => curve.id(), )*
                }
            }
        }

        impl CurveStorage {
            /// Convert to serializable state.
            ///
            /// This conversion is infallible - all curve types can be converted to their state representation.
            pub fn to_state(&self) -> CurveState {
                match self {
                    $( Self::$variant(curve) => CurveState::$variant((**curve).clone()), )*
                }
            }
        }

        impl From<CurveState> for CurveStorage {
            fn from(state: CurveState) -> Self {
                match state {
                    $( CurveState::$variant(curve) => Self::$variant(Arc::new(curve)), )*
                }
            }
        }
    };
}

super::for_each_context_curve!(define_curve_state);

// Credit Index State (for serialization of CreditIndexData)

/// Complete future cash inputs and hazard reference for one identified exposure.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditMemberState {
    /// Exact issuer identifier, independent of the hazard ID.
    pub issuer_id: String,
    /// ID of a hazard curve in the same market.
    pub credit_curve_id: String,
    /// Future cash recovery fraction.
    pub recovery_rate: f64,
    /// Fraction of original pool notional.
    pub weight: f64,
}

/// Required credit pool composition. Named entries remain a list until duplicate checks.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditCompositionState {
    /// Anonymous equally weighted names with a common hazard and recovery.
    Homogeneous {
        /// Positive original pool size.
        num_constituents: u16,
        /// Future cash recovery fraction.
        recovery_rate: f64,
    },
    /// Exact identified exposures.
    Named {
        /// One complete entry per issuer, including zero-weight names.
        members: Vec<CreditMemberState>,
    },
}

/// Serializable state for credit index data.
///
/// Instead of serializing `Arc<Curve>` directly, we store curve IDs that
/// reference curves present in the `MarketContextState`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditIndexState {
    /// Unique identifier for this credit index
    pub id: String,
    /// Explicit anonymous or named exposure inputs.
    pub composition: CreditCompositionState,
    /// ID of the index hazard curve (must exist in context curves)
    pub index_credit_curve_id: String,
    /// ID of the base correlation curve (must exist in context curves)
    pub base_correlation_curve_id: String,
    /// Exact dated numeric or fitted correlation sources for tranches of this index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub correlation_bindings: Vec<crate::market_data::term_structures::TrancheCorrelationBinding>,
}

// Market Context State (complete snapshot)

/// Persistence contract for [`MarketContextState`].
pub(crate) const MARKET_CONTEXT_STATE_CONTRACT: ContractDescriptor =
    ContractDescriptor::new("finstack_quant.market_context_state");

fn deserialize_required_hierarchy<'de, D>(
    deserializer: D,
) -> core::result::Result<Option<MarketDataHierarchy>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    <Option<MarketDataHierarchy> as serde::Deserialize>::deserialize(deserializer)
}

/// Complete serializable state of a MarketContext.
///
/// Provides a stable, versioned snapshot of all market data that can be
/// persisted to JSON and reconstructed deterministically.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
// Collections without an omission policy are mandatory. `hierarchy` is listed here rather than
// carrying `#[schemars(required)]` because that attribute also strips the
// field's `null` branch, which would make the schema reject payloads serde
// accepts. `market_context_state_schema_permits_explicit_null_hierarchy` keeps
// this list in step with the field set.
#[schemars(extend("required" = [
    "schema_version",
    "curves",
    "surfaces",
    "prices",
    "series",
    "inflation_indices",
    "dividends",
    "credit_indices",
    "fx_delta_vol_surfaces",
    "vol_cubes",
    "hierarchy",
]))]
pub struct MarketContextState {
    /// Selected fixing information cutoff retained across scenario rolls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixing_cutoff: Option<crate::wire::DateWire>,
    /// Explicitly supplied complete fixing vintage for realized-cash schedules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixings_known_through: Option<crate::wire::DateWire>,
    /// Exact benchmark IDs whose scheduled publication was available on the recorded date.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[schemars(with = "std::collections::BTreeMap<String, crate::wire::DateWire>")]
    #[serde(deserialize_with = "crate::wire::DateWire::date_map")]
    pub published_fixings: std::collections::BTreeMap<String, crate::dates::Date>,
    /// Required schema version. Only version `1` is accepted.
    pub schema_version: SchemaVersion,
    /// All curves (discount, forward, hazard, inflation, base correlation)
    pub curves: Vec<CurveState>,
    /// Overnight roles by authoritative discount source, including conditioned and directly shocked curves.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub overnight_projections: std::collections::BTreeMap<
        CurveId,
        crate::market_data::term_structures::OvernightProjection,
    >,
    /// FX matrix state (optional)
    pub fx: Option<FxMatrixState>,
    /// Volatility surfaces
    pub surfaces: Vec<VolSurface>,
    /// Market scalars and prices
    pub prices: std::collections::BTreeMap<String, MarketScalar>,
    /// Dated single-tranche Student-t fits in authored ID order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub student_t_fits: Vec<super::StudentTFit>,
    /// Complete cap/floor calibrations in deterministic market-role order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cap_floor_hw1f_models: Vec<super::CapFloorHullWhiteModel>,
    /// Scoped swaption/tree Hull-White parameter blocks in curve-ID order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub swaption_hw1f_models: Vec<super::SwaptionHullWhiteModel>,
    /// Scoped stochastic-volatility parameter blocks in deterministic key order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stochastic_vol_models: Vec<super::StochasticVolModel>,
    /// Generic time series
    pub series: Vec<ScalarTimeSeries>,
    /// Inflation indices
    pub inflation_indices: Vec<InflationIndex>,
    /// Dividend schedules
    pub dividends: Vec<DividendSchedule>,
    /// Credit index aggregates (references curves by ID)
    pub credit_indices: Vec<CreditIndexState>,
    /// FX delta-quoted volatility surfaces
    pub fx_delta_vol_surfaces: Vec<FxDeltaVolSurface>,
    /// SABR volatility cubes
    pub vol_cubes: Vec<VolCube>,
    /// Market data hierarchy snapshot, or `null` when no hierarchy is configured.
    ///
    /// The key is mandatory but its value is nullable: `deserialize_with` makes
    /// serde demand the key, and the struct-level `required` extension keeps it
    /// mandatory in the schema without stripping the `null` branch.
    #[serde(deserialize_with = "deserialize_required_hierarchy")]
    pub hierarchy: Option<MarketDataHierarchy>,
}

fn duplicate_id_diagnostics<'a>(
    report: &mut ValidationReport,
    field: &str,
    ids: impl IntoIterator<Item = &'a str>,
) {
    let mut seen = FxHashSet::default();
    for (index, id) in ids.into_iter().enumerate() {
        if !seen.insert(id) {
            report.push(
                Diagnostic::new(
                    "market-context/duplicate-id",
                    LoadPhase::Semantic,
                    Severity::Error,
                    format!("duplicate id '{id}' in MarketContextState.{field}"),
                )
                .with_pointer(format!("/{field}/{index}"))
                .with_contract(MARKET_CONTEXT_STATE_CONTRACT.id),
            );
        }
    }
}

fn validate_restore_references(
    state: &MarketContextState,
    limits: &LoadLimits,
) -> ValidationReport {
    let mut report = ValidationReport::new(limits);
    if state.curves.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "curves",
            state.curves.iter().map(|entry| entry.id().as_str()),
        );
    }
    if state.surfaces.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "surfaces",
            state.surfaces.iter().map(|entry| entry.id().as_str()),
        );
    }
    if state.series.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "series",
            state.series.iter().map(|entry| entry.id().as_str()),
        );
    }
    if state.inflation_indices.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "inflation_indices",
            state.inflation_indices.iter().map(|entry| entry.id()),
        );
    }
    if state.dividends.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "dividends",
            state.dividends.iter().map(|entry| entry.get_id().as_str()),
        );
    }
    if state.credit_indices.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "credit_indices",
            state.credit_indices.iter().map(|entry| entry.id.as_str()),
        );
    }
    if state.fx_delta_vol_surfaces.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "fx_delta_vol_surfaces",
            state
                .fx_delta_vol_surfaces
                .iter()
                .map(|entry| entry.id().as_str()),
        );
    }
    if state.vol_cubes.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "vol_cubes",
            state.vol_cubes.iter().map(|entry| entry.id().as_str()),
        );
    }
    if state.cap_floor_hw1f_models.len() > 1 {
        let model_keys: Vec<String> = state
            .cap_floor_hw1f_models
            .iter()
            .map(|m| m.key.to_string())
            .collect();
        duplicate_id_diagnostics(
            &mut report,
            "cap_floor_hw1f_models",
            model_keys.iter().map(String::as_str),
        );
    }
    if state.swaption_hw1f_models.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "swaption_hw1f_models",
            state
                .swaption_hw1f_models
                .iter()
                .map(|m| m.curve_id.as_str()),
        );
    }
    if state.stochastic_vol_models.len() > 1 {
        let model_keys: Vec<String> = state
            .stochastic_vol_models
            .iter()
            .map(|m| m.key().to_string())
            .collect();
        duplicate_id_diagnostics(
            &mut report,
            "stochastic_vol_models",
            model_keys.iter().map(String::as_str),
        );
    }
    if state.student_t_fits.len() > 1 {
        duplicate_id_diagnostics(
            &mut report,
            "student_t_fits",
            state.student_t_fits.iter().map(|fit| fit.id.as_str()),
        );
    }

    if !state.credit_indices.is_empty() {
        let hazard_ids: FxHashSet<&str> = state
            .curves
            .iter()
            .filter_map(|entry| match entry {
                CurveState::Hazard(curve) => Some(curve.id().as_str()),
                _ => None,
            })
            .collect();
        let base_correlation_ids: FxHashSet<&str> = state
            .curves
            .iter()
            .filter_map(|entry| match entry {
                CurveState::BaseCorrelation(curve) => Some(curve.id().as_str()),
                _ => None,
            })
            .collect();

        for (index, credit_index) in state.credit_indices.iter().enumerate() {
            let mut check_reference = |curve_id: &str,
                                       expected: &str,
                                       suffix: &str,
                                       present: bool| {
                if !present {
                    report.push(Diagnostic::new(
                            "market-context/missing-credit-index-reference",
                            LoadPhase::Semantic,
                            Severity::Error,
                            format!(
                                "credit index '{}' references missing {expected} curve '{curve_id}'",
                                credit_index.id
                            ),
                        )
                        .with_pointer(format!("/credit_indices/{index}/{suffix}"))
                        .with_contract(MARKET_CONTEXT_STATE_CONTRACT.id),
                    );
                }
            };
            check_reference(
                &credit_index.index_credit_curve_id,
                "hazard",
                "index_credit_curve_id",
                hazard_ids.contains(credit_index.index_credit_curve_id.as_str()),
            );
            check_reference(
                &credit_index.base_correlation_curve_id,
                "base-correlation",
                "base_correlation_curve_id",
                base_correlation_ids.contains(credit_index.base_correlation_curve_id.as_str()),
            );
            for (i, binding) in credit_index.correlation_bindings.iter().enumerate() {
                check_reference(
                    binding.curve_id.as_str(),
                    "base-correlation",
                    &format!("correlation_bindings/{i}/curve_id"),
                    base_correlation_ids.contains(binding.curve_id.as_str()),
                );
            }
            if let CreditCompositionState::Named { members } = &credit_index.composition {
                for (i, member) in members.iter().enumerate() {
                    check_reference(
                        &member.credit_curve_id,
                        "issuer hazard",
                        &format!("composition/members/{i}/credit_curve_id"),
                        hazard_ids.contains(member.credit_curve_id.as_str()),
                    );
                }
            }
        }
    }
    report
}

/// Values of `map` in ascending key order, each mapped through `f`.
///
/// Persisted snapshots must not depend on hash-map iteration order.
fn sorted_by_id<V, T>(
    map: Option<&Arc<crate::FxHashMap<CurveId, V>>>,
    f: impl Fn(&CurveId, &V) -> T,
) -> Vec<T> {
    let Some(map) = map else {
        return Vec::new();
    };
    if map.is_empty() {
        return Vec::new();
    }
    let mut entries: Vec<(&CurveId, &V)> = map.iter().collect();
    entries.sort_unstable_by_key(|(a, _)| *a);
    entries.into_iter().map(|(id, v)| f(id, v)).collect()
}

impl TryFrom<&MarketContext> for MarketContextState {
    type Error = crate::Error;

    /// Capture a market snapshot whose FX quotes belong to one provider revision.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Market context whose curves, scalars, metadata, and coherent FX
    ///   quotes are copied into a deterministic persisted snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when the FX provider cannot supply a coherent snapshot.
    fn try_from(ctx: &MarketContext) -> crate::Result<Self> {
        // Linked overnight views are materialized by inserting their authoritative
        // discount curve. Persisting a second evaluator would permit divergence.
        let curves = if let Some(map) = ctx.curves.as_deref() {
            let mut entries: Vec<(&CurveId, &CurveStorage)> = map
                .iter()
                .filter(|(id, _)| !ctx.is_overnight_alias(id))
                .collect();
            entries.sort_unstable_by_key(|(id, _)| *id);
            entries
                .into_iter()
                .map(|(id, storage)| ctx.resolve_curve(id, storage).to_state())
                .collect()
        } else {
            Vec::new()
        };

        let fx = ctx
            .fx
            .as_ref()
            .map(|fx| fx.get_serializable_state())
            .transpose()?;

        let surfaces = sorted_by_id(ctx.surfaces.as_ref(), |_, surf| (**surf).clone());

        let prices: std::collections::BTreeMap<String, _> = ctx
            .prices
            .as_deref()
            .into_iter()
            .flat_map(|m| m.iter())
            .map(|(id, scalar)| (id.to_string(), scalar.clone()))
            .collect();

        let series = sorted_by_id(ctx.series.as_ref(), |_, series| series.clone());

        let inflation_indices =
            sorted_by_id(ctx.inflation_indices.as_ref(), |_, idx| (**idx).clone());

        let credit_indices = sorted_by_id(ctx.credit_indices.as_ref(), |id, data| {
            use crate::market_data::term_structures::Composition;
            let composition = match &data.composition {
                Composition::Homogeneous {
                    num_constituents,
                    recovery_rate,
                } => CreditCompositionState::Homogeneous {
                    num_constituents: *num_constituents,
                    recovery_rate: *recovery_rate,
                },
                Composition::Named(members) => CreditCompositionState::Named {
                    members: members
                        .iter()
                        .map(|(id, m)| CreditMemberState {
                            issuer_id: id.clone(),
                            credit_curve_id: m.curve.id().to_string(),
                            recovery_rate: m.recovery_rate,
                            weight: m.weight,
                        })
                        .collect(),
                },
            };
            CreditIndexState {
                id: id.to_string(),
                composition,
                index_credit_curve_id: data.index_credit_curve.id().to_string(),
                correlation_bindings: data.correlation_bindings.clone(),
                base_correlation_curve_id: data.base_correlation_curve.id().to_string(),
            }
        });

        let dividends = sorted_by_id(ctx.dividends.as_ref(), |_, divs| (**divs).clone());

        let fx_delta_vol_surfaces = sorted_by_id(ctx.fx_delta_vol_surfaces.as_ref(), |_, surf| {
            (**surf).clone()
        });

        let vol_cubes = sorted_by_id(ctx.vol_cubes.as_ref(), |_, cube| (**cube).clone());

        Ok(MarketContextState {
            fixing_cutoff: ctx.fixing_cutoff.map(crate::wire::DateWire),
            fixings_known_through: ctx.fixings_known_through.map(crate::wire::DateWire),
            published_fixings: (*ctx.published_fixings).clone(),
            schema_version: SchemaVersion::CURRENT,
            curves,
            overnight_projections: (*ctx.overnight_projections).clone(),
            fx,
            surfaces,
            prices,
            student_t_fits: ctx.student_t_fits.values().cloned().collect(),
            cap_floor_hw1f_models: ctx.cap_floor_hw1f_models.values().cloned().collect(),
            swaption_hw1f_models: ctx.swaption_hw1f_models.values().cloned().collect(),
            stochastic_vol_models: ctx.stochastic_vol_models.values().cloned().collect(),
            series,
            inflation_indices,
            dividends,
            credit_indices,
            fx_delta_vol_surfaces,
            vol_cubes,
            hierarchy: ctx.hierarchy.clone(),
        })
    }
}

fn restore_market_context(
    state: MarketContextState,
    limits: &LoadLimits,
) -> Result<(MarketContext, ValidationReport), ContractError> {
    let report = validate_restore_references(&state, limits);
    if report.has_errors() {
        return Err(report.into_error());
    }
    let mut ctx = MarketContext::new();

    if !state.curves.is_empty() {
        ctx.curves = Some(Arc::new(crate::FxHashMap::with_capacity_and_hasher(
            state.curves.len(),
            Default::default(),
        )));
    }
    for curve_state in state.curves {
        ctx.insert_mut(curve_state)?;
    }

    for (source, link) in state.overnight_projections {
        let discount = ctx.get_discount(&source)?;
        ctx.insert_discount_with_projection(discount, Some(link))?;
    }

    if !state.surfaces.is_empty() {
        ctx.surfaces = Some(Arc::new(crate::FxHashMap::with_capacity_and_hasher(
            state.surfaces.len(),
            Default::default(),
        )));
    }
    for surface in state.surfaces {
        ctx.insert_surface_mut(surface);
    }

    // Persisted state does not encode the original live FX provider, only the
    // captured global, pinned, and provider quotes.
    if let Some(fx_state) = state.fx {
        tracing::info!(
            explicit_quote_count = fx_state.quotes.len(),
            "restoring MarketContext FX as quote-only snapshot"
        );
        ctx.insert_fx_mut(FxMatrix::from_state(&fx_state)?);
    }

    if !state.prices.is_empty() {
        ctx.prices = Some(Arc::new(crate::FxHashMap::with_capacity_and_hasher(
            state.prices.len(),
            Default::default(),
        )));
    }
    for (id_str, scalar) in state.prices {
        ctx.insert_price_mut(id_str, scalar);
    }

    for model in state.cap_floor_hw1f_models {
        ctx.insert_cap_floor_hw1f_mut(model)?;
    }

    for model in state.swaption_hw1f_models {
        ctx.insert_swaption_hw1f_mut(model)?;
    }

    for model in state.stochastic_vol_models {
        ctx.insert_stochastic_vol_model_mut(model)?;
    }

    if !state.series.is_empty() {
        ctx.series = Some(Arc::new(crate::FxHashMap::with_capacity_and_hasher(
            state.series.len(),
            Default::default(),
        )));
    }
    for series in state.series {
        ctx.insert_series_mut(series);
    }

    for idx in state.inflation_indices {
        ctx.insert_inflation_index_mut(idx);
    }

    for schedule in state.dividends {
        ctx.insert_dividends_mut(schedule);
    }

    for credit_state in state.credit_indices {
        ctx.insert_credit_index_state(&credit_state)?;
    }

    for fit in state.student_t_fits {
        ctx.insert_student_t_fit_mut(fit)?;
    }

    for surface in state.fx_delta_vol_surfaces {
        ctx.insert_fx_delta_vol_surface_mut(surface);
    }

    for cube in state.vol_cubes {
        ctx.insert_vol_cube_mut(cube);
    }

    for id in state.published_fixings.keys() {
        crate::market_data::fixings::validate_fixing_index_id(id)?;
    }
    ctx.fixing_cutoff = state.fixing_cutoff.map(|date| date.0);
    ctx.fixings_known_through = state.fixings_known_through.map(|date| date.0);
    ctx.published_fixings = Arc::new(state.published_fixings);
    ctx.hierarchy = state.hierarchy;

    Ok((ctx, report))
}

impl TryFrom<MarketContextState> for MarketContext {
    type Error = crate::Error;

    fn try_from(state: MarketContextState) -> crate::Result<Self> {
        match restore_market_context(state, &LoadLimits::default()) {
            Ok((context, _report)) => Ok(context),
            Err(ContractError::Core(error)) => Err(error),
            Err(ContractError::Report(report)) => Err(crate::Error::Validation(format!(
                "MarketContextState restore failed: {}",
                report.summary()
            ))),
            Err(error) => Err(crate::Error::Validation(error.to_string())),
        }
    }
}

impl MarketContext {
    /// Load a persisted market-context state under strict contract policy.
    ///
    /// Unlike ordinary serde deserialization, this entry point requires an
    /// explicit `schema_version` key. It enforces encoded byte and JSON-depth limits,
    /// validates the version, and then restores the complete
    /// market context.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Complete UTF-8 JSON encoding of a
    ///   [`MarketContextState`].
    /// * `limits` - Resource policy bounding input size, JSON depth, and
    ///   retained diagnostics.
    ///
    /// # Errors
    ///
    /// Returns [`ContractError`] for malformed JSON, resource-limit failures,
    /// missing or unsupported versions, invalid state shape, duplicate IDs,
    /// unresolved credit-index references, or failed market
    /// context reconstruction. Semantic findings are retained up to
    /// [`LoadLimits::max_diagnostics`].
    pub fn from_state_slice(
        bytes: &[u8],
        limits: &LoadLimits,
    ) -> Result<(Self, ValidationReport), ContractError> {
        let state: MarketContextState =
            MARKET_CONTEXT_STATE_CONTRACT.decode_versioned(bytes, limits)?;
        restore_market_context(state, limits)
    }
}

// Optional Serialize/Deserialize for MarketContext (via State)

impl serde::Serialize for MarketContext {
    fn serialize<S>(&self, serializer: S) -> core::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let state = MarketContextState::try_from(self).map_err(serde::ser::Error::custom)?;
        state.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for MarketContext {
    fn deserialize<D>(deserializer: D) -> core::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let state = MarketContextState::deserialize(deserializer)?;
        Self::try_from(state).map_err(serde::de::Error::custom)
    }
}
