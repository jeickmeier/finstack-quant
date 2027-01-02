//! Core [`MarketContext`] container, scratch-bump state, and identity tracking.

use super::CurveStorage;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crate::FxHashMap;
use crate::InputError;
use crate::currency::Currency;
use crate::dates::Date;
use crate::money::Money;
use crate::money::fx::{FxConversionPolicy, FxMatrix, FxQuery};
use crate::types::CurveId;

use super::super::{
    dividends::DividendSchedule,
    hierarchy::MarketDataHierarchy,
    scalars::{InflationIndex, MarketScalar, ScalarTimeSeries},
    surfaces::{FxDeltaVolSurface, VolCube, VolSurface},
    term_structures::CreditIndexData,
};

static NEXT_CONTEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_context_id() -> u64 {
    NEXT_CONTEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Outcome of [`MarketContext::convert_money`]: the converted amount and the
/// FX rate it used, so callers can stamp the applied policy (including whether
/// the rate was triangulated). `rate` is `None` when no conversion was needed.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertedMoney {
    /// The amount in the target currency.
    pub amount: Money,
    /// The rate lookup behind the conversion; `None` for a same-currency input.
    pub rate: Option<crate::money::fx::FxRateResult>,
}

/// Exact benchmark observations and the dated releases available in one market snapshot.
/// Restoring these together preserves the information set used to price floating resets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RateFixingSnapshot {
    series: FxHashMap<CurveId, ScalarTimeSeries>,
    publications: Arc<std::collections::BTreeMap<String, Date>>,
    cutoff: Option<Date>,
    known_through: Option<Date>,
}

impl RateFixingSnapshot {
    /// Whether the snapshot contains neither benchmark observations nor release markers.
    pub fn is_empty(&self) -> bool {
        self.series.is_empty() && self.publications.is_empty()
    }

    /// Replace the target market's benchmark observations and dated publication markers.
    ///
    /// # Arguments
    ///
    /// * `market` - Market whose `FIXING:` series and benchmark release cutoffs
    ///   take the snapshot's values. Other scalar series and curves retain their values.
    pub fn restore(&self, market: &mut MarketContext) {
        if market.series.is_some() || !self.series.is_empty() {
            let series = opt_map_mut(&mut market.series);
            series.retain(|id, _| {
                !id.as_str()
                    .starts_with(super::super::fixings::FIXING_PREFIX)
            });
            series.extend(self.series.clone());
        }
        market.published_fixings = Arc::clone(&self.publications);
        market.fixing_cutoff = self.cutoff;
        market.fixings_known_through = self.known_through;
    }
}

/// Reversible in-place bump token for scratch market-context workflows.
///
/// This is intended for hot-path finite-difference calculations that need to
/// apply a small number of bumps to a reusable scratch `MarketContext` and then
/// restore the previous state without cloning the full context.
pub struct ContextScratchBump {
    pub(super) context_id: u64,
    pub(super) token_id: u64,
    pub(super) state: ScratchBumpState,
}

impl std::fmt::Debug for ContextScratchBump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextScratchBump")
            .field("context_id", &self.context_id)
            .field("token_id", &self.token_id)
            .finish()
    }
}

pub(super) const CURVE_OVERLAY_CAPACITY: usize = 4;

pub(super) type CurveOverlay =
    smallvec::SmallVec<[(CurveId, CurveStorage); CURVE_OVERLAY_CAPACITY]>;

pub(super) fn opt_map_mut<K, V>(slot: &mut Option<Arc<FxHashMap<K, V>>>) -> &mut FxHashMap<K, V>
where
    K: Clone,
    V: Clone,
{
    Arc::make_mut(slot.get_or_insert_with(|| Arc::new(FxHashMap::default())))
}

pub(super) type CreditIndexMap = Option<Arc<FxHashMap<CurveId, Arc<CreditIndexData>>>>;

pub(in super::super) enum ScratchBumpState {
    /// A bumped curve plus the credit-index snapshot needed to restore it.
    Curve {
        /// Curve identifier that was bumped.
        id: CurveId,
        /// Pre-bump curve storage.
        previous: CurveStorage,
        /// Whether this scratch bump inserted a fresh entry into `curve_overlay`
        /// (meaning revert should remove it from the overlay if still present).
        was_overlay_insert: bool,
        /// Pre-bump credit-index snapshot, captured only when the bumped curve
        /// actually feeds a credit index. `None` means no credit indices were
        /// rebound, so the snapshot is skipped on the common rates path. The
        /// snapshot is a cheap `Option<Arc>` clone of the whole map (copy-on-write).
        previous_credit_indices: Option<CreditIndexMap>,
    },
    /// A bumped volatility surface.
    Surface {
        /// Surface identifier that was bumped.
        id: CurveId,
        /// Pre-bump surface.
        previous: Arc<VolSurface>,
    },
    /// A bumped scalar/price.
    Price {
        /// Scalar identifier that was bumped.
        id: CurveId,
        /// Pre-bump scalar value.
        previous: MarketScalar,
    },
}

/// Unified market data context with enum-based storage.
///
/// The context is constructed fluently (each `insert_*` returns a new context)
/// and is cheap to clone thanks to pervasive `Arc` usage. Typical workflows
/// construct a base context at scenario initialisation and reuse it across
/// pricing engines.
pub struct MarketContext {
    /// Benchmark releases explicitly available at a given same-day valuation cutoff.
    pub(super) published_fixings: Arc<std::collections::BTreeMap<String, Date>>,
    /// Selected closing information date on a frozen or hypothetical market.
    pub(super) fixing_cutoff: Option<Date>,
    /// Date through which the fixing series are declared complete; cash
    /// schedules built for an earlier date realize observations up to it.
    pub(super) fixings_known_through: Option<Date>,
    // Each map is lazily allocated in `Option<Arc<...>>` so empty contexts do
    // zero heap allocations, cloning skips atomic refcount traffic on empty
    // stores, and mutators copy-on-write only the touched store.
    /// All curves stored in unified enum-based map
    pub(super) curves: Option<Arc<FxHashMap<CurveId, CurveStorage>>>,

    /// Small copy-on-write override layer for bumped curves when `curves` is shared.
    ///
    /// Invariant: every key in `curve_overlay` already exists in `self.curves`
    /// (overrides only, never insertions or deletions), and overlay keys are
    /// unique. Stored behind `Option<Arc<...>>` so unbumped contexts stay compact
    /// (8 bytes) and single/few-curve bumps stay O(1) without cloning `curves`.
    pub(super) curve_overlay: Option<Arc<CurveOverlay>>,

    /// Overnight benchmark and alias supplied by each explicitly linked discount source.
    pub(super) overnight_projections: Arc<
        std::collections::BTreeMap<
            CurveId,
            crate::market_data::term_structures::OvernightProjection,
        >,
    >,

    /// Foreign-exchange matrix
    pub(super) fx: Option<Arc<FxMatrix>>,

    /// Volatility surfaces
    pub(super) surfaces: Option<Arc<FxHashMap<CurveId, Arc<VolSurface>>>>,

    /// Market scalars and prices
    pub(super) prices: Option<Arc<FxHashMap<CurveId, MarketScalar>>>,

    /// Atomic cap/floor Hull-White model states by exact market roles.
    pub(super) cap_floor_hw1f_models:
        Arc<std::collections::BTreeMap<super::CapFloorHullWhiteKey, super::CapFloorHullWhiteModel>>,

    /// Scoped swaption/tree Hull-White parameter blocks by discount curve ID.
    pub(super) swaption_hw1f_models:
        Arc<std::collections::BTreeMap<CurveId, super::SwaptionHullWhiteModel>>,

    /// Scoped stochastic-volatility parameter blocks by `(model, underlying)`.
    pub(super) stochastic_vol_models:
        Arc<std::collections::BTreeMap<super::StochasticVolModelKey, super::StochasticVolModel>>,

    /// Exact, atomic single-tranche Student-t fits by authored ID.
    pub(super) student_t_fits: Arc<std::collections::BTreeMap<String, super::StudentTFit>>,
    /// Generic time series
    pub(super) series: Option<Arc<FxHashMap<CurveId, ScalarTimeSeries>>>,

    /// Inflation indices
    pub(super) inflation_indices: Option<Arc<FxHashMap<CurveId, Arc<InflationIndex>>>>,

    /// Credit index aggregates
    pub(super) credit_indices: Option<Arc<FxHashMap<CurveId, Arc<CreditIndexData>>>>,

    /// Shared dividend schedules keyed by `CurveId` (e.g., "AAPL-DIVS")
    pub(super) dividends: Option<Arc<FxHashMap<CurveId, Arc<DividendSchedule>>>>,

    /// FX delta-quoted volatility surfaces
    pub(super) fx_delta_vol_surfaces: Option<Arc<FxHashMap<CurveId, Arc<FxDeltaVolSurface>>>>,

    /// SABR volatility cubes (expiry x tenor x strike)
    pub(super) vol_cubes: Option<Arc<FxHashMap<CurveId, Arc<VolCube>>>>,

    /// Optional market data hierarchy for organizational grouping.
    pub(super) hierarchy: Option<MarketDataHierarchy>,

    /// Unique identifier for scratch-token ownership verification.
    pub(super) context_id: u64,

    /// Monotonic token counter for in-place scratch bumps.
    pub(super) next_scratch_token: u64,

    /// LIFO stack of active scratch bump token IDs on this context instance.
    pub(super) active_scratch_tokens: Vec<u64>,
}

impl Default for MarketContext {
    fn default() -> Self {
        Self {
            published_fixings: Arc::default(),
            fixing_cutoff: None,
            fixings_known_through: None,
            curves: None,
            curve_overlay: None,
            overnight_projections: Arc::default(),
            fx: None,
            surfaces: None,
            prices: None,
            cap_floor_hw1f_models: Arc::default(),
            swaption_hw1f_models: Arc::default(),
            stochastic_vol_models: Arc::default(),
            student_t_fits: Arc::default(),
            series: None,
            inflation_indices: None,
            credit_indices: None,
            dividends: None,
            fx_delta_vol_surfaces: None,
            vol_cubes: None,
            hierarchy: None,
            context_id: next_context_id(),
            next_scratch_token: 0,
            active_scratch_tokens: Vec::new(),
        }
    }
}

impl Clone for MarketContext {
    fn clone(&self) -> Self {
        Self {
            curves: self.curves.clone(),
            curve_overlay: self.curve_overlay.clone(),
            ..self.clone_without_curves()
        }
    }
}

impl std::fmt::Debug for MarketContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarketContext")
            .field("stats", &self.stats())
            .field("hierarchy", &self.hierarchy.is_some())
            .finish()
    }
}

impl MarketContext {
    /// Create an empty market context.
    pub fn new() -> Self {
        Self::default()
    }

    /// Select benchmark releases that are already available on a valuation date.
    ///
    /// An unmarked index is before its scheduled release on that date. Past
    /// publication dates always require their exact observations. This selection
    /// replaces previous same-day release markers without modifying fixing values.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date to which this publication selection applies.
    /// * `index_ids` - Exact contractual benchmark identifiers, without a FIXING prefix.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a blank, untrimmed, or prefixed identifier.
    pub fn with_published_fixings(
        mut self,
        as_of: Date,
        index_ids: Vec<String>,
    ) -> crate::Result<Self> {
        let mut published = std::collections::BTreeMap::new();
        for id in index_ids {
            crate::market_data::fixings::validate_fixing_index_id(&id)?;
            published.insert(id, as_of);
        }
        self.published_fixings = Arc::new(published);
        Ok(self)
    }

    /// Declare the fixing series complete through `date`.
    ///
    /// A cash schedule built for an earlier valuation date then realizes every
    /// benchmark observation published by `date` from this market's fixings,
    /// instead of projecting it, while still listing flows from its own
    /// valuation date. This values the cash a period actually paid: build the
    /// opening schedule on a market holding the closing fixing vintage, known
    /// through the closing date. A date on or before the valuation date
    /// changes nothing unless a scenario has frozen an earlier cutoff.
    ///
    /// # Arguments
    ///
    /// * `date` - Last date whose benchmark publications this market's
    ///   `FIXING:` series and release markers hold; every observation
    ///   published before it (and on it, when marked released) must be present.
    pub fn with_fixings_known_through(mut self, date: Date) -> Self {
        self.fixings_known_through = Some(date);
        self
    }

    /// Date through which this market's fixings are declared complete, if set
    /// by [`Self::with_fixings_known_through`].
    pub fn get_fixings_known_through(&self) -> Option<Date> {
        self.fixings_known_through
    }

    /// Select the information date through which a scenario admits fixings.
    /// Publication markers and the actual or model origin of each exact quote
    /// are unchanged. A declared complete fixing vintage still takes precedence.
    ///
    /// # Arguments
    ///
    /// * `cutoff` - Last date considered for release eligibility. Same-day releases
    ///   also require their benchmark publication marker.
    pub fn with_fixing_cutoff(mut self, cutoff: Date) -> Self {
        self.fixing_cutoff = Some(cutoff);
        self
    }

    /// Observation date used by a valuation at `as_of`. A selected scenario
    /// cutoff caps the valuation date. An explicitly declared later fixing vintage
    /// can supply actual realized cash to a schedule built at an earlier date.
    ///
    /// Cash built for an opening date on a market holding the closing vintage
    /// reads recorded fixings, resets and exercises through this date.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date of the schedule or price being built.
    pub fn get_information_date(&self, as_of: Date) -> Date {
        let selected = self.fixing_cutoff.map_or(as_of, |date| date.min(as_of));
        self.fixings_known_through
            .map_or(selected, |known| known.max(selected))
    }

    /// Capture the exact benchmark observations and their same-day release cutoffs.
    pub fn get_rate_fixings(&self) -> RateFixingSnapshot {
        RateFixingSnapshot {
            series: self
                .series_iter()
                .filter(|(id, _)| {
                    id.as_str()
                        .starts_with(super::super::fixings::FIXING_PREFIX)
                })
                .map(|(id, value)| (id.clone(), value.clone()))
                .collect(),
            publications: Arc::clone(&self.published_fixings),
            cutoff: self.fixing_cutoff,
            known_through: self.fixings_known_through,
        }
    }

    /// Whether the benchmark has released its fixing scheduled for this valuation date.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Exact contractual benchmark identifier, without a FIXING prefix.
    /// * `as_of` - Date of the selected information cutoff.
    pub fn get_fixing_published(&self, index_id: &str, as_of: Date) -> bool {
        self.get_information_date(as_of) >= as_of
            && self.published_fixings.get(index_id) == Some(&as_of)
    }

    /// Carry an explicitly selected publication phase to a realized-forward scenario date.
    ///
    /// # Arguments
    ///
    /// * `from` - Opening valuation date whose benchmark release phase is being simulated.
    /// * `to` - Closing valuation date evaluated at the corresponding benchmark phase.
    pub fn roll_fixing_publications(&self, from: Date, to: Date) -> Self {
        let mut rolled = self.clone();
        if self.fixing_cutoff.is_some() {
            rolled.fixing_cutoff = Some(to);
        }
        for date in Arc::make_mut(&mut rolled.published_fixings).values_mut() {
            if *date == from {
                *date = to;
            }
        }
        rolled
    }

    #[inline]
    pub(super) fn curves_len(&self) -> usize {
        self.curves.as_ref().map_or(0, |m| m.len())
    }

    #[inline]
    pub(super) fn curve_overlay_len(&self) -> usize {
        self.curve_overlay.as_ref().map_or(0, |o| o.len())
    }

    #[inline]
    pub(super) fn curve_overlay_pos(&self, id: &str) -> Option<usize> {
        self.curve_overlay
            .as_deref()?
            .iter()
            .position(|(key, _)| key.as_str() == id)
    }

    #[inline]
    pub(super) fn curve_overlay_mut(&mut self) -> &mut CurveOverlay {
        Arc::make_mut(
            self.curve_overlay
                .get_or_insert_with(|| Arc::new(CurveOverlay::new())),
        )
    }

    #[inline]
    pub(super) fn get_curve_opt(&self, id: &str) -> Option<&CurveStorage> {
        if let Some(overlay) = self.curve_overlay.as_deref()
            && let Some((_, storage)) = overlay.iter().find(|(key, _)| key.as_str() == id)
        {
            return Some(storage);
        }
        self.curves.as_deref()?.get(id)
    }

    #[inline]
    pub(super) fn resolve_curve<'a>(
        &'a self,
        id: &CurveId,
        base: &'a CurveStorage,
    ) -> &'a CurveStorage {
        if let Some(overlay) = self.curve_overlay.as_deref()
            && let Some((_, storage)) = overlay.iter().find(|(key, _)| key.as_str() == id.as_str())
        {
            return storage;
        }
        base
    }

    pub(super) fn materialize_curves_mut(&mut self) -> &mut FxHashMap<CurveId, CurveStorage> {
        let map = opt_map_mut(&mut self.curves);
        if let Some(overlay_arc) = self.curve_overlay.take() {
            match Arc::try_unwrap(overlay_arc) {
                Ok(mut overlay) => {
                    for (id, storage) in overlay.drain(..) {
                        map.insert(id, storage);
                    }
                }
                Err(shared) => {
                    for (id, storage) in shared.iter() {
                        map.insert(id.clone(), storage.clone());
                    }
                }
            }
        }
        map
    }

    /// Cloning and conditioning both start with a fresh scratch-token owner.
    pub(super) fn clone_without_curves(&self) -> Self {
        Self {
            published_fixings: Arc::clone(&self.published_fixings),
            fixing_cutoff: self.fixing_cutoff,
            fixings_known_through: self.fixings_known_through,
            curves: None,
            curve_overlay: None,
            overnight_projections: Arc::clone(&self.overnight_projections),
            fx: self.fx.clone(),
            surfaces: self.surfaces.clone(),
            prices: self.prices.clone(),
            cap_floor_hw1f_models: Arc::clone(&self.cap_floor_hw1f_models),
            swaption_hw1f_models: Arc::clone(&self.swaption_hw1f_models),
            stochastic_vol_models: Arc::clone(&self.stochastic_vol_models),
            student_t_fits: Arc::clone(&self.student_t_fits),
            series: self.series.clone(),
            inflation_indices: self.inflation_indices.clone(),
            credit_indices: self.credit_indices.clone(),
            dividends: self.dividends.clone(),
            fx_delta_vol_surfaces: self.fx_delta_vol_surfaces.clone(),
            vol_cubes: self.vol_cubes.clone(),
            hierarchy: self.hierarchy.clone(),
            context_id: next_context_id(),
            next_scratch_token: 0,
            active_scratch_tokens: Vec::new(),
        }
    }

    /// Copy the context for independent market updates. Immutable market data
    /// stays shared until modified. An attached FX matrix is rebuilt from a
    /// coherent snapshot of its configuration, provider quotes and matrix quotes.
    ///
    /// # Errors
    ///
    /// Returns an error if the FX provider cannot supply a coherent quote snapshot.
    pub fn copy(&self) -> crate::Result<Self> {
        let mut copy = self.clone();
        if let Some(fx) = &self.fx {
            let state = fx.get_serializable_state()?;
            copy.fx = Some(Arc::new(FxMatrix::from_state(&state)?));
        }
        Ok(copy)
    }

    /// Borrow the FX matrix if present.
    #[inline]
    pub fn fx(&self) -> Option<&Arc<FxMatrix>> {
        self.fx.as_ref()
    }

    /// Borrow the FX matrix, returning a `NotFound` error if absent.
    ///
    /// Convenience wrapper around [`Self::fx`] for the common case where an
    /// absent FX matrix should surface as a `NotFound` error keyed by
    /// `"fx_matrix"`. Use this to avoid repeating the
    /// `fx().ok_or_else(|| InputError::NotFound { id: "fx_matrix".into() })`
    /// pattern.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::NotFound`] with id `"fx_matrix"` when this
    /// context has no FX matrix attached.
    #[inline]
    pub fn fx_required(&self) -> crate::Result<&Arc<FxMatrix>> {
        self.fx.as_ref().ok_or_else(|| {
            InputError::NotFound {
                id: "fx_matrix".to_string(),
            }
            .into()
        })
    }

    /// Convert a [`Money`] amount into `target_currency` using the embedded FX matrix.
    ///
    /// Centralizes the "same-ccy shortcut → FX matrix lookup → rate application"
    /// pattern used across valuations, portfolio, margin, and cashflow aggregation.
    /// Returns the input unchanged (with no rate) when it is already denominated
    /// in `target_currency`.
    ///
    /// Callers that need a different error taxonomy (e.g. portfolio's
    /// `MissingMarketData` / `FxConversionFailed` split) should perform their own
    /// [`Self::fx_required`] check and call [`FxMatrix::rate`] directly, preserving
    /// the domain-specific error mapping while still sharing the rate lookup
    /// machinery.
    ///
    /// # Arguments
    ///
    /// * `amount` - Monetary amount to convert.
    /// * `target_currency` - Destination currency.
    /// * `as_of` - Date used for the FX rate lookup.
    /// * `policy` - Point-date FX provider-selection policy, either
    ///   [`FxConversionPolicy::CashflowDate`] or [`FxConversionPolicy::PeriodEnd`].
    ///
    /// # Errors
    ///
    /// * [`InputError::NotFound`] (id `"fx_matrix"`) when no FX matrix is attached.
    /// * Any error surfaced by [`FxMatrix::rate`] when the requested pair is
    ///   unavailable.
    pub fn convert_money(
        &self,
        amount: Money,
        target_currency: Currency,
        as_of: Date,
        policy: FxConversionPolicy,
    ) -> crate::Result<ConvertedMoney> {
        if amount.currency() == target_currency {
            return Ok(ConvertedMoney { amount, rate: None });
        }
        let fx = self.fx_required()?;
        let rate = fx.rate(FxQuery::new(
            amount.currency(),
            target_currency,
            as_of,
            policy,
        ))?;
        Ok(ConvertedMoney {
            amount: amount.convert_at_rate_f64(target_currency, rate.rate)?,
            rate: Some(rate),
        })
    }

    pub(super) fn validate_credit_bindings(
        &self,
        index_id: &str,
        data: &CreditIndexData,
    ) -> crate::Result<()> {
        for fit in self.student_t_fits().filter(|fit| fit.index_id == index_id) {
            fit.validate_pool(data)?;
        }
        for binding in data.correlation_bindings() {
            self.get_base_correlation(&binding.curve_id)?
                .validate_binding(index_id, data, binding)?;
        }
        Ok(())
    }

    pub(crate) fn rebind_credit_index_data(
        &self,
        index_id: &str,
        data: &CreditIndexData,
    ) -> crate::Result<CreditIndexData> {
        self.validate_credit_bindings(index_id, data)?;
        let mut rebuilt = data.clone();

        rebuilt.index_credit_curve = self.get_hazard(rebuilt.index_credit_curve.id().as_str())?;
        rebuilt.base_correlation_curve =
            self.get_base_correlation(rebuilt.base_correlation_curve.id().as_str())?;
        if let crate::market_data::term_structures::Composition::Named(members) =
            &mut rebuilt.composition
        {
            for member in members.values_mut() {
                member.curve = self.get_hazard(member.curve.id().as_str())?;
            }
        }
        Ok(rebuilt)
    }

    /// Get the attached hierarchy, if any.
    pub fn hierarchy(&self) -> Option<&MarketDataHierarchy> {
        self.hierarchy.as_ref()
    }

    /// Attach a market data hierarchy, replacing any hierarchy already attached.
    ///
    /// The curves, surfaces and prices in this context are unchanged, and target
    /// ids are not checked against them here.
    ///
    /// # Arguments
    ///
    /// * `h` - Validated tree whose nodes tag typed market-data targets; scenario
    ///   operations select curves, surfaces and prices through those tags.
    pub fn set_hierarchy(&mut self, h: MarketDataHierarchy) {
        self.invalidate_scratch_tokens();
        self.hierarchy = Some(h);
    }

    pub(super) fn invalidate_scratch_tokens(&mut self) {
        self.active_scratch_tokens.clear();
    }

    pub(super) fn allocate_scratch_token(&mut self, state: ScratchBumpState) -> ContextScratchBump {
        let token_id = self.next_scratch_token;
        self.next_scratch_token = self.next_scratch_token.wrapping_add(1);
        self.active_scratch_tokens.push(token_id);
        ContextScratchBump {
            context_id: self.context_id,
            token_id,
            state,
        }
    }

    pub(super) fn pop_scratch_token(
        &mut self,
        context_id: u64,
        token_id: u64,
    ) -> crate::Result<()> {
        if context_id != self.context_id {
            return Err(crate::Error::Validation(format!(
                "Cannot revert scratch bump token {token_id} from context {context_id} on context {}",
                self.context_id
            )));
        }
        if self.active_scratch_tokens.last().copied() != Some(token_id) {
            return Err(crate::Error::Validation(format!(
                "Cannot revert scratch bump token {token_id} on context {}: token is stale, already reverted, or out of LIFO order",
                self.context_id
            )));
        }
        self.active_scratch_tokens.pop();
        Ok(())
    }

    /// Whether a credit index in this market references `curve_id`.
    ///
    /// Such a curve cannot be removed while the index is present: the index
    /// would be left with a dangling reference.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Curve identifier checked against every index's hazard
    ///   curve, base correlation curve, correlation bindings and issuer curves.
    pub fn is_credit_index_curve(&self, curve_id: &CurveId) -> bool {
        self.curve_affects_credit_indices(curve_id)
    }

    /// Returns `true` if any credit index references the given curve ID
    /// as its hazard curve, base correlation curve, or issuer curve.
    pub(super) fn curve_affects_credit_indices(&self, curve_id: &CurveId) -> bool {
        let Some(credit_indices) = self.credit_indices.as_ref() else {
            return false;
        };
        let id_str = curve_id.as_str();
        credit_indices.values().any(|data| {
            data.index_credit_curve.id().as_str() == id_str
                || data.base_correlation_curve.id().as_str() == id_str
                || data
                    .correlation_bindings
                    .iter()
                    .any(|binding| binding.curve_id.as_str() == id_str)
                || data
                    .members()
                    .is_some_and(|curves| curves.values().any(|m| m.curve.id().as_str() == id_str))
        })
    }
}

impl MarketContext {
    pub(crate) fn unsupported_vol_surface_bump_error(
        &self,
        id: &str,
        operation: &str,
    ) -> Option<crate::Error> {
        if self.surfaces.as_ref().is_some_and(|m| m.contains_key(id)) {
            return None;
        }
        if self.vol_cubes.as_ref().is_some_and(|m| m.contains_key(id)) {
            return Some(crate::Error::Validation(format!(
                "Cannot apply {operation} to '{id}': registered as VolCube, which does not support VolSurface grid bumps"
            )));
        }
        if self
            .fx_delta_vol_surfaces
            .as_ref()
            .is_some_and(|m| m.contains_key(id))
        {
            return Some(crate::Error::Validation(format!(
                "Cannot apply {operation} to '{id}': registered as FxDeltaVolSurface, which does not support VolSurface grid bumps"
            )));
        }
        None
    }

    /// Rebind all credit indices to current curves atomically.
    ///
    /// Returns an error without mutating `self.credit_indices` if any credit
    /// index fails to rebind against the updated curves.
    pub(crate) fn rebind_all_credit_indices(&mut self) -> crate::Result<()> {
        let Some(credit_indices) = self.credit_indices.as_ref() else {
            return Ok(());
        };
        if credit_indices.is_empty() {
            return Ok(());
        }
        let mut rebuilt =
            FxHashMap::with_capacity_and_hasher(credit_indices.len(), Default::default());

        for (id, data) in credit_indices.iter() {
            let index = self
                .rebind_credit_index_data(id.as_str(), data)
                .map_err(|err| {
                    crate::Error::Validation(format!("Failed to rebind credit index '{id}': {err}"))
                })?;
            rebuilt.insert(id.clone(), Arc::new(index));
        }

        self.credit_indices = Some(Arc::new(rebuilt));
        Ok(())
    }
}
