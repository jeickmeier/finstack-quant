//! Portfolio-level dependency index for selective repricing.
//!
//! Provides a normalized key model ([`MarketFactorKey`]) and an inverted index
//! ([`DependencyIndex`]) that maps market factor keys to the set of portfolio
//! positions that depend on them. The index is built from each instrument's
//! [`finstack_quant_valuations::instruments::MarketDependencies`] and enables
//! efficient lookup of affected positions
//! when a subset of market data changes.

use finstack_quant_core::FxHashMap;
use finstack_quant_core::FxHashSet;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::instruments::RatesCurveKind;
use std::sync::Arc;

/// Normalized market factor key for portfolio-level dependency tracking.
///
/// Each variant captures enough information to uniquely identify one atomic
/// market data input.  The key space is intentionally broader than curves
/// alone so the index can route spot, vol, FX, and series changes without
/// a second abstraction layer.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MarketFactorKey {
    /// A curve-like factor identified by ID and kind.
    Curve {
        /// Curve identifier matching [`CurveId`] in market data.
        id: CurveId,
        /// Curve kind (discount, forward, credit, or inflation).
        kind: RatesCurveKind,
    },
    /// Base-correlation curve used by credit-index loss pricing.
    BaseCorrelation(CurveId),
    /// Composite credit-index data resolved against the request market.
    CreditIndex(CurveId),
    /// Equity, commodity, or other spot price identifier.
    Spot(String),
    /// Volatility surface identifier.
    VolSurface(String),
    /// FX pair (base/quote currencies).
    Fx {
        /// Base currency.
        base: Currency,
        /// Quote currency.
        quote: Currency,
    },
    /// Scalar time series identifier (e.g., OHLC history for realized variance).
    Series(String),
}

impl MarketFactorKey {
    /// Create a curve key from a `CurveId` and [`RatesCurveKind`].
    ///
    /// # Arguments
    ///
    /// * `id` - Exact curve identifier used by the instrument and market snapshot.
    /// * `kind` - Curve role distinguishing discount, forward, credit, and inflation inputs.
    ///
    /// # Returns
    ///
    /// Curve market-factor key.
    pub fn curve(id: CurveId, kind: RatesCurveKind) -> Self {
        Self::Curve { id, kind }
    }

    /// Create a spot key.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact scalar identifier for the equity, commodity, or other spot input.
    ///
    /// # Returns
    ///
    /// Spot market-factor key.
    pub fn spot(id: impl Into<String>) -> Self {
        Self::Spot(id.into())
    }

    /// Create a vol-surface key.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact volatility-surface identifier in market data.
    ///
    /// # Returns
    ///
    /// Volatility-surface market-factor key.
    pub fn vol_surface(id: impl Into<String>) -> Self {
        Self::VolSurface(id.into())
    }

    /// Create an FX-pair key.
    ///
    /// # Arguments
    ///
    /// * `base` - Currency whose unit is quoted by the FX rate.
    /// * `quote` - Currency in which one unit of `base` is expressed.
    ///
    /// # Returns
    ///
    /// FX market-factor key.
    pub fn fx(base: Currency, quote: Currency) -> Self {
        Self::Fx { base, quote }
    }

    /// Create a time-series key.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact scalar time-series identifier in market data.
    ///
    /// # Returns
    ///
    /// Scalar-series market-factor key.
    pub fn series(id: impl Into<String>) -> Self {
        Self::Series(id.into())
    }
}

/// Flatten a [`MarketDependencies`] into a deduplicated set of [`MarketFactorKey`]s.
///
/// # Arguments
///
/// * `deps` - Instrument dependency description to normalize.
///
/// # Returns
///
/// Deduplicated normalized key set.
pub fn flatten_dependencies(deps: &MarketDependencies) -> FxHashSet<MarketFactorKey> {
    let mut keys = FxHashSet::default();

    for (curve_id, kind) in deps.curves.all_with_kind() {
        keys.insert(MarketFactorKey::curve(curve_id, kind));
    }
    for index_id in &deps.credit_index_ids {
        keys.insert(MarketFactorKey::CreditIndex(index_id.clone()));
    }
    for spot_id in &deps.market_scalar_ids {
        keys.insert(MarketFactorKey::Spot(spot_id.clone()));
    }
    for vol_id in deps.unique_vol_surface_ids() {
        keys.insert(MarketFactorKey::VolSurface(vol_id.as_str().to_string()));
    }
    for pair in &deps.fx_pairs {
        keys.insert(MarketFactorKey::Fx {
            base: pair.base,
            quote: pair.quote,
        });
    }
    for series_id in &deps.series_ids {
        keys.insert(MarketFactorKey::Series(series_id.clone()));
    }

    keys
}

/// Resolve a credit-index aggregate to every curve its pricing data references.
///
/// Index and issuer hazards are included together because instrument dependency
/// declarations do not encode which loss model reads each curve. Issuer curves
/// are sorted and deduplicated so assignment reports remain deterministic.
///
/// # Arguments
///
/// * `market` - Request market snapshot containing the referenced credit-index data.
/// * `index_id` - Exact credit-index identifier used to look up its hazard and correlation curves.
///
/// # Errors
///
/// Propagates a missing credit-index lookup error.
pub(crate) fn credit_index_keys(
    market: &MarketContext,
    index_id: &CurveId,
) -> finstack_quant_core::Result<Vec<MarketFactorKey>> {
    let index = market.get_credit_index(index_id.as_str())?;
    let mut hazards = std::collections::BTreeSet::from([index.index_credit_curve().id().clone()]);
    if let Some(issuers) = index.members() {
        hazards.extend(issuers.values().map(|m| m.curve.id().clone()));
    }
    let mut keys: Vec<_> = hazards
        .into_iter()
        .map(|id| MarketFactorKey::curve(id, RatesCurveKind::Credit))
        .collect();
    keys.push(MarketFactorKey::BaseCorrelation(
        index.base_correlation_curve().id().clone(),
    ));
    for binding in index.correlation_bindings() {
        let key = MarketFactorKey::BaseCorrelation(binding.curve_id.clone());
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// Normalize instrument dependencies and resolve composite credit-index inputs.
///
/// # Arguments
///
/// * `deps` - Instrument dependency description; credit-index inputs expand to all
///   aggregate and issuer hazards plus the base-correlation curve.
/// * `market` - Request market snapshot supplying the current credit-index constituents.
///
/// # Errors
///
/// Propagates a missing credit-index lookup error.
pub(crate) fn resolved_dependencies(
    deps: &MarketDependencies,
    market: &MarketContext,
) -> finstack_quant_core::Result<FxHashSet<MarketFactorKey>> {
    let mut keys = flatten_dependencies(deps);
    for index_id in &deps.credit_index_ids {
        keys.remove(&MarketFactorKey::CreditIndex(index_id.clone()));
        keys.extend(credit_index_keys(market, index_id)?);
    }
    Ok(keys)
}

/// Add the derived curves a change to `keys` also moves in `market`.
///
/// A discount curve registered with a linked overnight projection rebuilds
/// that projection's forward curve whenever it changes, so a change to the
/// discount source `Curve{source, Discount}` also reaches every position that
/// projects off `Curve{projection, Forward}`, even one discounting elsewhere.
///
/// # Arguments
///
/// * `keys` - Changed market inputs.
/// * `market` - Market whose overnight-projection links decide the aliases.
///
/// # Returns
///
/// `keys` followed by the alias forward keys they reach, without duplicates.
pub(crate) fn with_overnight_aliases(
    mut keys: Vec<MarketFactorKey>,
    market: &MarketContext,
) -> Vec<MarketFactorKey> {
    for i in 0..keys.len() {
        let MarketFactorKey::Curve {
            id,
            kind: RatesCurveKind::Discount,
        } = &keys[i]
        else {
            continue;
        };
        // A link under the source's own id still adds the forward key: a
        // position declaring the projection as a forward dependency reads the
        // source curve through it.
        if let Some(link) = market.get_overnight_projections().get(id) {
            let alias =
                MarketFactorKey::curve(link.projection_curve_id.clone(), RatesCurveKind::Forward);
            if !keys.contains(&alias) {
                keys.push(alias);
            }
        }
    }
    keys
}

/// Provider revisions are scoped to a matrix instance. An unversioned
/// provider can change even when the opening and target matrices are shared.
pub(crate) fn fx_changed(
    opening: &MarketContext,
    revision: Option<(u64, u64)>,
    target: &MarketContext,
) -> bool {
    match (opening.fx(), target.fx()) {
        (None, None) => false,
        (Some(before), Some(after)) => {
            !Arc::ptr_eq(before, after)
                || revision.is_none()
                || revision != after.get_quote_revision()
        }
        _ => true,
    }
}

/// Only the same immutable curve allocation proves reuse. A reconstructed
/// curve can have different interpolation, calibration or transformations
/// even if its displayed knots are identical.
fn same_curve(opening: &MarketContext, target: &MarketContext, id: &CurveId) -> bool {
    use CurveStorage::*;
    match (opening.curve(id), target.curve(id)) {
        (Some(Discount(a)), Some(Discount(b))) => Arc::ptr_eq(a, b),
        (Some(Forward(a)), Some(Forward(b))) => Arc::ptr_eq(a, b),
        (Some(Parametric(a)), Some(Parametric(b))) => Arc::ptr_eq(a, b),
        (Some(Hazard(a)), Some(Hazard(b))) => Arc::ptr_eq(a, b),
        (Some(Inflation(a)), Some(Inflation(b))) => Arc::ptr_eq(a, b),
        (Some(BaseCorrelation(a)), Some(BaseCorrelation(b))) => Arc::ptr_eq(a, b),
        (Some(Price(a)), Some(Price(b))) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn unchanged(key: &MarketFactorKey, opening: &MarketContext, target: &MarketContext) -> bool {
    match key {
        MarketFactorKey::Curve { id, .. } | MarketFactorKey::BaseCorrelation(id) => {
            same_curve(opening, target, id)
        }
        MarketFactorKey::CreditIndex(id) => {
            match (opening.get_credit_index(id), target.get_credit_index(id)) {
                // Curve bumps rebind every index, including unrelated ones.
                // Secondary correlation sources are checked separately below.
                (Ok(a), Ok(b)) => {
                    Arc::ptr_eq(&a, &b)
                        || (a.num_constituents() == b.num_constituents()
                            && a.recovery_rate().map(f64::to_bits)
                                == b.recovery_rate().map(f64::to_bits)
                            && a.correlation_bindings() == b.correlation_bindings()
                            && a.members().is_none()
                            && b.members().is_none()
                            && Arc::ptr_eq(a.index_credit_curve(), b.index_credit_curve())
                            && Arc::ptr_eq(a.base_correlation_curve(), b.base_correlation_curve()))
                }
                _ => false,
            }
        }
        MarketFactorKey::Spot(id) => opening.get_price(id).ok() == target.get_price(id).ok(),
        MarketFactorKey::VolSurface(id) => {
            match (opening.get_surface(id), target.get_surface(id)) {
                (Ok(a), Ok(b)) => Arc::ptr_eq(&a, &b),
                (Err(_), Err(_)) => true,
                _ => false,
            }
        }
        MarketFactorKey::Series(id) => opening.get_series(id).ok() == target.get_series(id).ok(),
        // Matrix and provider revisions are checked separately at admission.
        MarketFactorKey::Fx { .. } => true,
    }
}

/// Inverted index mapping market factor keys to affected position indices.
///
/// Stored alongside the `position_index` on [`Portfolio`](crate::Portfolio)
/// as a derived, non-serialized cache.  The index maps each [`MarketFactorKey`]
/// to the position indices whose instruments depend on that key.
///
/// Positions whose `market_dependencies()` returned an error are tracked
/// separately as unresolved positions and are conservatively
/// included in every `affected_positions` query. An empty dependency set is
/// no longer treated as unresolved: `market_dependencies` is a required trait
/// method, so empty means the instrument genuinely reads no market data.
#[derive(Debug, Clone, Default)]
pub struct DependencyIndex {
    inner: FxHashMap<MarketFactorKey, Vec<usize>>,
    /// Composite keys need live market lookups even when only a constituent
    /// changed. Track their IDs so a spot query never scans unrelated keys.
    credit_indices: Vec<CurveId>,
    /// Direct, explicit-copula tranches have enough contractual information
    /// to select one fitted curve. Nested and opaque users stay conservative.
    tranche_contracts:
        FxHashMap<usize, finstack_quant_valuations::instruments::CreditIndexTrancheContract>,
    /// Position indices whose instruments failed to report dependencies.
    /// These are always included in any affected-position query as a
    /// conservative fallback.
    unresolved: Vec<usize>,
    /// Number of positions this index was built/extended for. Lets callers
    /// detect a stale index (positions mutated without a matching index
    /// update) before trusting a selective-repricing query.
    indexed_positions: usize,
}

impl DependencyIndex {
    /// Engine manifests are authoritative, but an instrument can stop using
    /// an old alias or credit-index constituent in the target snapshot.
    pub(crate) fn affected_between(
        &self,
        keys: &[MarketFactorKey],
        opening: &MarketContext,
        target: &MarketContext,
    ) -> crate::Result<Vec<usize>> {
        let mut changed = self.affected_positions(keys, target)?;
        if !self.credit_indices.is_empty() || !opening.get_overnight_projections().is_empty() {
            changed.extend(self.affected_positions(keys, opening)?);
            changed.sort_unstable();
            changed.dedup();
        }
        Ok(changed)
    }

    /// Direct callers supply hints, not a certified market change manifest.
    /// Verify each distinct declared dependency against the opening snapshot.
    /// Unknown changes need fresh pricing, including its ordered error reporting.
    pub(crate) fn verified_positions(
        &self,
        hints: &[MarketFactorKey],
        opening: &MarketContext,
        target: &MarketContext,
        fx_changed: bool,
    ) -> Option<Vec<usize>> {
        if !opening.has_same_auxiliary_inputs(target) {
            return None;
        }
        let mut keys: FxHashSet<_> = hints.iter().cloned().collect();
        for id in &self.credit_indices {
            let index = opening.get_credit_index(id).ok()?;
            for curve_id in std::iter::once(index.base_correlation_curve().id()).chain(
                index
                    .correlation_bindings()
                    .iter()
                    .map(|binding| &binding.curve_id),
            ) {
                if !same_curve(opening, target, curve_id) {
                    keys.insert(MarketFactorKey::BaseCorrelation(curve_id.clone()));
                }
            }
        }
        for (a, b) in [(opening, target), (target, opening)] {
            for (source, link) in a.get_overnight_projections() {
                if b.get_overnight_projections().get(source) != Some(link) {
                    keys.insert(MarketFactorKey::curve(
                        source.clone(),
                        RatesCurveKind::Discount,
                    ));
                    keys.insert(MarketFactorKey::curve(
                        link.projection_curve_id.clone(),
                        RatesCurveKind::Forward,
                    ));
                }
            }
        }
        for key in self.inner.keys() {
            if !keys.contains(key)
                && ((fx_changed && matches!(key, MarketFactorKey::Fx { .. }))
                    || !unchanged(key, opening, target))
            {
                keys.insert(key.clone());
            }
        }
        self.affected_between(&keys.into_iter().collect::<Vec<_>>(), opening, target)
            .ok()
    }

    /// Build the dependency index from a slice of positions.
    ///
    /// Iterates all positions, calls `instrument.market_dependencies()`,
    /// flattens each into normalized keys, and records the position index.
    /// Instruments that return an error from `market_dependencies()` are
    /// tracked as unresolved and conservatively included in every query.
    ///
    /// # Arguments
    ///
    /// * `positions` - Ordered portfolio positions whose instrument dependencies
    ///   determine the resulting zero-based position indices.
    ///
    /// # Returns
    ///
    /// Newly built dependency index.
    pub fn build(positions: &[crate::position::Position]) -> Self {
        let mut index = Self::default();
        for (idx, position) in positions.iter().enumerate() {
            index.add_position(idx, position);
        }
        index
    }

    /// Incrementally index a single appended position (avoids full rebuild).
    ///
    /// `idx` must equal the current [`indexed_position_count`](Self::indexed_position_count)
    /// — the index only supports appends, never in-place replacement, because
    /// replacing a position would leave its old dependency keys behind.
    ///
    /// # Arguments
    ///
    /// * `idx` - Positional index in the portfolio's position vector.
    /// * `position` - The position to index.
    pub(crate) fn add_position(&mut self, idx: usize, position: &crate::position::Position) {
        debug_assert_eq!(
            idx, self.indexed_positions,
            "DependencyIndex only supports appends; idx must equal the indexed \
             position count (got {idx}, expected {})",
            self.indexed_positions
        );
        self.indexed_positions = self.indexed_positions.max(idx + 1);

        let Ok(deps) = position.instrument.market_dependencies() else {
            self.unresolved.push(idx);
            return;
        };

        let keys = flatten_dependencies(&deps);
        self.add_position_keys(
            idx,
            position.instrument.as_ref(),
            keys,
            !deps.credit_index_ids.is_empty(),
        );
    }

    /// Incrementally index a single appended position using pre-flattened
    /// deduplicated factor keys extracted from `instrument`.
    ///
    /// # Arguments
    ///
    /// * `idx` - Positional index in the portfolio's position vector (must equal
    ///   [`Self::indexed_position_count`]).
    /// * `instrument` - Runtime instrument at `idx`, consulted when
    ///   `has_credit_index` is true to record explicit tranche contracts.
    /// * `keys` - Pre-flattened, deduplicated market factor keys produced by
    ///   [`flatten_dependencies`].
    /// * `has_credit_index` - Whether the instrument declared at least one
    ///   credit-index dependency.
    pub(crate) fn add_position_with_keys(
        &mut self,
        idx: usize,
        instrument: &dyn finstack_quant_valuations::instruments::Instrument,
        keys: &[MarketFactorKey],
        has_credit_index: bool,
    ) {
        debug_assert_eq!(
            idx, self.indexed_positions,
            "DependencyIndex only supports appends; idx must equal the indexed \
             position count (got {idx}, expected {})",
            self.indexed_positions
        );
        self.indexed_positions = self.indexed_positions.max(idx + 1);
        self.add_position_keys(idx, instrument, keys.iter().cloned(), has_credit_index);
    }

    fn add_position_keys(
        &mut self,
        idx: usize,
        instrument: &dyn finstack_quant_valuations::instruments::Instrument,
        keys: impl IntoIterator<Item = MarketFactorKey>,
        has_credit_index: bool,
    ) {
        if has_credit_index && let Some(contract) = instrument.credit_index_tranche_contract() {
            self.tranche_contracts.insert(idx, contract);
        }

        // `idx` is the new, strictly-increasing appended index (enforced by the
        // append-only contract asserted above) and `flatten_dependencies` yields
        // each key at most once per call, so `idx` can never already be present
        // in an entry. Push unconditionally: the previous `entry.contains(&idx)`
        // guard was a dead O(entry_len) scan that made repeated `add_position`
        // calls O(n²) for a widely-shared factor. Each entry therefore stays
        // sorted and duplicate-free, matching the bulk construction path.
        for key in keys {
            if let MarketFactorKey::CreditIndex(id) = &key
                && !self.inner.contains_key(&key)
            {
                self.credit_indices.push(id.clone());
            }
            self.inner.entry(key).or_default().push(idx);
        }
    }

    /// Number of positions this index currently covers.
    ///
    /// Selective-repricing callers should check this equals
    /// `portfolio.positions().len()` before trusting an affected-position
    /// query; a mismatch means the index is stale.
    ///
    /// # Returns
    ///
    /// Count of positions reflected in the index.
    pub fn indexed_position_count(&self) -> usize {
        self.indexed_positions
    }

    /// Look up position indices affected by a single market factor key.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact normalized market input to look up. Composite credit-index
    ///   keys remain indexed by identity; use `affected_positions` to resolve
    ///   their underlying curves against a request market.
    ///
    /// # Returns
    ///
    /// Slice of matching position indices, or an empty slice when the key is absent.
    pub(crate) fn positions_for_key(&self, key: &MarketFactorKey) -> &[usize] {
        self.inner.get(key).map_or(&[], |v| v.as_slice())
    }

    /// Collect the deduplicated, sorted union of position indices affected by
    /// any of the supplied keys, plus all unresolved positions.
    ///
    /// Composite credit-index dependencies are resolved against `market`, so
    /// changing an index or issuer hazard reaches every consumer. Correlation
    /// changes follow the selected tranche tenor, or all index users when the
    /// contract is unknown. Linked discount sources include their forward aliases.
    ///
    /// # Arguments
    ///
    /// * `keys` - Changed market inputs, including composite index replacements.
    /// * `market` - Request market snapshot supplying the current credit-index
    ///   curve references; missing referenced indices return an error.
    ///
    /// # Returns
    ///
    /// Sorted affected-position indices.
    ///
    /// # Errors
    ///
    /// Returns the market-data lookup error if a tracked credit-index aggregate
    /// is absent from the request market.
    pub fn affected_positions(
        &self,
        keys: &[MarketFactorKey],
        market: &MarketContext,
    ) -> crate::Result<Vec<usize>> {
        let expanded;
        let keys = if market.get_overnight_projections().is_empty() {
            keys
        } else {
            expanded = with_overnight_aliases(keys.to_vec(), market);
            &expanded
        };
        let mut matches = Vec::new();
        if !self.unresolved.is_empty() {
            matches.push(self.unresolved.as_slice());
        }

        let mut has_fx_change = false;
        for key in keys {
            if matches!(key, MarketFactorKey::Fx { .. }) {
                has_fx_change = true;
            } else if let Some(indices) = self.inner.get(key) {
                matches.push(indices.as_slice());
            }
        }
        let mut selected = Vec::new();
        for index_id in &self.credit_indices {
            let index_key = MarketFactorKey::CreditIndex(index_id.clone());
            // Direct replacements were already included and need no lookup.
            if keys.contains(&index_key) {
                continue;
            }
            let constituents = credit_index_keys(market, index_id)?;
            let mut changed = constituents
                .iter()
                .filter(|key| keys.contains(key))
                .peekable();
            if changed.peek().is_none() {
                continue;
            }
            let users = self.positions_for_key(&index_key);
            if changed.any(|key| !matches!(key, MarketFactorKey::BaseCorrelation(_))) {
                matches.push(users);
                continue;
            }
            // Only correlation moved. The pricing selector is authoritative
            // for series, version and maturity. An unknown selection stays dirty.
            for &i in users {
                let curve = self.tranche_contracts.get(&i).and_then(|contract| {
                    market
                        .get_tranche_index(
                            index_id,
                            contract.series,
                            contract.index_version,
                            contract.maturity,
                        )
                        .ok()
                });
                if curve.is_none_or(|index| {
                    keys.contains(&MarketFactorKey::BaseCorrelation(
                        index.base_correlation_curve().id().clone(),
                    ))
                }) {
                    selected.push(i);
                }
            }
        }
        if !selected.is_empty() {
            selected.sort_unstable();
            selected.dedup();
            matches.push(selected.as_slice());
        }
        if has_fx_change {
            // An observed FX quote can feed any triangulated cross through the
            // matrix pivot. Bumped matrices also discard derived observations
            // before rebuilding. Without a stable, authoritative path
            // manifest, every FX-dependent instrument is therefore potentially
            // affected by any FX quote change. Scan the index once even when a
            // stress manifest contains multiple FX pairs.
            for (indexed_key, indices) in &self.inner {
                if matches!(indexed_key, MarketFactorKey::Fx { .. }) {
                    matches.push(indices.as_slice());
                }
            }
        }

        Ok(union_positions(&matches, self.indexed_positions))
    }
}

/// Each posting is sorted and unique. Sparse unions only touch matching
/// indices. A dense mask bounds temporary storage when many factors overlap.
fn union_positions(postings: &[&[usize]], position_count: usize) -> Vec<usize> {
    match postings {
        [] => return Vec::new(),
        [only] => return only.to_vec(),
        _ => {}
    }
    let count = postings
        .iter()
        .fold(0usize, |count, indices| count.saturating_add(indices.len()));
    if count <= position_count {
        let mut indices = postings.concat();
        indices.sort_unstable();
        indices.dedup();
        return indices;
    }

    let mut marked = vec![false; position_count];
    for &indices in postings {
        for &index in indices {
            marked[index] = true;
        }
    }
    marked
        .into_iter()
        .enumerate()
        .filter_map(|(index, hit)| hit.then_some(index))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn credit_index_fixture() -> (
        finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche,
        MarketContext,
        finstack_quant_core::dates::Date,
    ) {
        use finstack_quant_core::market_data::term_structures::{
            BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
        };
        use std::sync::Arc;
        let as_of = time::macros::date!(2025 - 01 - 01);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.8), (10.0, 0.6)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let hazard = HazardCurve::builder("INDEX-HZ")
            .base_date(as_of)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01), (3.0, 0.015), (5.0, 0.02), (10.0, 0.025)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard");
        let correlation = BaseCorrelationCurve::builder("INDEX-BC")
            .knots([
                (3.0, 0.25),
                (7.0, 0.30),
                (10.0, 0.34),
                (15.0, 0.40),
                (30.0, 0.50),
            ])
            .build()
            .expect("base correlation");
        let index = CreditIndexData::builder()
            .numeric_tranche(
                42,
                1,
                time::macros::date!(2029 - 12 - 20),
                as_of,
                finstack_quant_models::correlation::CopulaSpec::Gaussian
                    .fingerprint()
                    .expect("Gaussian copula fingerprint"),
            )
            .homogeneous(125, 0.4)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(correlation.clone()))
            .build()
            .expect("index");
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
            .insert(correlation)
            .expect("insert market curve")
            .insert_credit_index("INDEX", index)
            .expect("credit index dependencies");
        let mut tranche =
            finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::example().expect("tranche");
        tranche.credit_index_id = "INDEX".into();
        (tranche, market, as_of)
    }

    #[test]
    fn two_tenors_follow_the_pricers_selected_correlation_and_survive_relinks() {
        use crate::position::{Position, PositionUnit};
        use crate::types::Entity;
        use crate::valuation::{
            PortfolioValuationOptions, RequestedMetrics, revalue_affected, value_portfolio,
        };
        use finstack_quant_core::config::FinstackConfig;
        use finstack_quant_core::market_data::term_structures::{
            BaseCorrelationCurve, TrancheCorrelationBinding,
        };
        use finstack_quant_valuations::instruments::Instrument;
        use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::TrancheCopula;
        use finstack_quant_valuations::instruments::equity::spot::Equity;

        let (long, market, as_of) = credit_index_fixture();
        let mut short = long.clone();
        short.id = "SHORT".into();
        short.maturity = time::macros::date!(2027 - 12 - 20);
        let TrancheCopula::Explicit { spec } = &long.copula else {
            unreachable!()
        };
        let fingerprint = spec.fingerprint().expect("copula");
        let binding = |maturity, curve_id: &str| TrancheCorrelationBinding {
            market_origin: as_of,
            quote_ids: Vec::new(),
            series: long.series,
            index_version: long.index_version,
            maturity,
            copula_fingerprint: fingerprint.clone(),
            curve_id: curve_id.into(),
        };
        let short_curve = |id: &str, rho| {
            BaseCorrelationCurve::builder(id)
                .knots([
                    (3.0, rho),
                    (7.0, 0.45),
                    (10.0, 0.47),
                    (15.0, 0.48),
                    (30.0, 0.50),
                ])
                .build()
                .expect("tenor correlation")
        };
        let index = market.get_credit_index("INDEX").expect("index");
        let bind = |id: &str| {
            index
                .to_builder()
                .correlation_bindings(vec![
                    binding(long.maturity, "INDEX-BC"),
                    binding(short.maturity, id),
                ])
                .build()
                .expect("two bindings")
        };
        let opening = market
            .clone()
            .insert(short_curve("SHORT-BC", 0.26))
            .expect("short")
            .insert_credit_index("INDEX", bind("SHORT-BC"))
            .expect("two tenors");
        let book = crate::Portfolio::builder("CREDIT")
            .as_of(as_of)
            .base_currency(Currency::USD)
            .entity(Entity::new("E"))
            .position(
                Position::new(
                    "LONG",
                    "E",
                    long.id(),
                    Arc::new(long.clone()),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("long"),
            )
            .position(
                Position::new(
                    "SHORT",
                    "E",
                    short.id(),
                    Arc::new(short.clone()),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("short"),
            )
            .position(
                Position::new(
                    "OTHER",
                    "E",
                    "OTHER",
                    Arc::new(
                        Equity::new("OTHER", "OTHER", Currency::USD, 1.0, "USD")
                            .with_quantity(1.0)
                            .with_quoted_spot(100.0),
                    ),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("other"),
            )
            .build()
            .expect("credit book");
        let child = MarketFactorKey::BaseCorrelation("SHORT-BC".into());
        assert_eq!(
            opening
                .get_tranche_index("INDEX", short.series, short.index_version, short.maturity)
                .expect("short index")
                .base_correlation_curve()
                .id()
                .as_str(),
            "SHORT-BC"
        );
        assert_eq!(
            book.dependency_index()
                .affected_positions(std::slice::from_ref(&child), &opening)
                .expect("short binding"),
            [1]
        );
        assert_eq!(
            book.dependency_index()
                .affected_positions(
                    &[MarketFactorKey::BaseCorrelation("INDEX-BC".into())],
                    &opening
                )
                .expect("default binding"),
            [0]
        );
        let cfg = FinstackConfig::default();
        let opts = PortfolioValuationOptions {
            metrics: RequestedMetrics::Only(vec![]),
            strict_risk: true,
        };
        let prior = value_portfolio(&book, &opening, &cfg, &opts).expect("prior");
        let changed = opening
            .clone()
            .insert(short_curve("SHORT-BC", 0.35))
            .expect("replace short");
        let relinked = market
            .insert(short_curve("OTHER-BC", 0.38))
            .expect("new short")
            .insert_credit_index("INDEX", bind("OTHER-BC"))
            .expect("relink short");
        for target in [&changed, &relinked] {
            let fresh = value_portfolio(&book, target, &cfg, &opts).expect("fresh");
            assert_ne!(
                prior.position_values["SHORT"].value_native,
                fresh.position_values["SHORT"].value_native
            );
            assert_eq!(
                prior.position_values["LONG"].value_native,
                fresh.position_values["LONG"].value_native
            );
            for changes in [std::slice::from_ref(&child), &[]] {
                let next = revalue_affected(&book, target, &cfg, &opts, &prior, changes)
                    .expect("selective");
                assert_eq!(next.total_base_currency, fresh.total_base_currency);
                assert_eq!(next.by_entity, fresh.by_entity);
                for (id, row) in &fresh.position_values {
                    assert_eq!(next.position_values[id].value_native, row.value_native);
                    assert_eq!(next.position_values[id].value_base, row.value_base);
                }
                assert!(Arc::ptr_eq(
                    prior.position_values["OTHER"]
                        .valuation_result
                        .as_ref()
                        .expect("old"),
                    next.position_values["OTHER"]
                        .valuation_result
                        .as_ref()
                        .expect("new")
                ));
            }
        }
        let mut missing_state =
            finstack_quant_core::market_data::context::MarketContextState::try_from(&opening)
                .expect("state");
        missing_state.credit_indices.clear();
        let missing = MarketContext::try_from(missing_state).expect("market without index");
        let actual = revalue_affected(&book, &missing, &cfg, &opts, &prior, &[child])
            .expect_err("missing index");
        assert_eq!(
            actual.to_string(),
            value_portfolio(&book, &missing, &cfg, &opts)
                .expect_err("fresh error")
                .to_string()
        );
    }

    #[test]
    fn credit_index_routing_resolves_hazard_issuer_and_correlation_on_request_market() {
        use crate::position::{Position, PositionUnit};
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use std::sync::Arc;
        let (tranche, market, as_of) = credit_index_fixture();
        let instrument_id = tranche.id.as_str().to_owned();
        let position = Position::new(
            "tranche",
            crate::types::DUMMY_ENTITY_ID,
            instrument_id,
            Arc::new(tranche),
            1.0,
            PositionUnit::Units,
        )
        .expect("position");
        let dependency_index = DependencyIndex::build(&[position]);
        assert_eq!(
            dependency_index
                .affected_positions(
                    &[MarketFactorKey::CreditIndex("INDEX".into())],
                    &MarketContext::new()
                )
                .expect("direct replacement needs no credit-index lookup"),
            vec![0]
        );
        let issuer = HazardCurve::builder("ISSUER-HZ")
            .base_date(as_of)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01), (5.0, 0.02)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("issuer");
        let original = market.get_credit_index("INDEX").expect("index");
        let members = [("issuer".to_string(), Arc::new(issuer.clone()))];
        let err = original
            .to_builder()
            .equal_weighted(members.clone(), 0.4)
            .build()
            .expect_err("the named pool cannot inherit the homogeneous election");
        assert!(
            err.to_string()
                .contains("cannot inherit tranche correlation")
        );

        // Explicitly elect the same numeric source for the new issuer pool.
        let index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
            .index_credit_curve(Arc::clone(original.index_credit_curve()))
            .base_correlation_curve(Arc::clone(original.base_correlation_curve()))
            .equal_weighted(members, 0.4)
            .numeric_tranche(
                42,
                1,
                time::macros::date!(2029 - 12 - 20),
                as_of,
                finstack_quant_models::correlation::CopulaSpec::Gaussian
                    .fingerprint()
                    .expect("Gaussian copula fingerprint"),
            )
            .build()
            .expect("credit index");
        let market = market
            .insert(issuer)
            .expect("insert market curve")
            .insert_credit_index("INDEX", index)
            .expect("credit index dependencies");
        for key in [
            MarketFactorKey::curve("INDEX-HZ".into(), RatesCurveKind::Credit),
            MarketFactorKey::curve("ISSUER-HZ".into(), RatesCurveKind::Credit),
            MarketFactorKey::BaseCorrelation("INDEX-BC".into()),
            MarketFactorKey::CreditIndex("INDEX".into()),
        ] {
            assert_eq!(
                dependency_index
                    .affected_positions(&[key], &market)
                    .expect("routing"),
                vec![0]
            );
        }
        assert!(
            dependency_index
                .affected_positions(
                    &[MarketFactorKey::curve(
                        "INDEX-HZ".into(),
                        RatesCurveKind::Credit
                    )],
                    &MarketContext::new(),
                )
                .is_err()
        );
    }

    #[test]
    fn flatten_empty_deps() {
        let deps = MarketDependencies::new();
        let keys = flatten_dependencies(&deps);
        assert!(keys.is_empty());
    }

    #[test]
    fn flatten_deduplicates() {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve("USD");
        deps.add_forward_curve("USD");
        deps.add_discount_curve("USD");
        deps.add_forward_curve("USD");
        deps.add_market_scalar_id("SPX");
        deps.add_market_scalar_id("SPX");

        let keys = flatten_dependencies(&deps);
        let curve_count = keys
            .iter()
            .filter(|k| matches!(k, MarketFactorKey::Curve { .. }))
            .count();
        let spot_count = keys
            .iter()
            .filter(|k| matches!(k, MarketFactorKey::Spot(_)))
            .count();
        assert_eq!(curve_count, 2, "discount + forward for USD");
        assert_eq!(spot_count, 1, "SPX deduplicated");
        assert_eq!(keys.len(), 3, "2 curves + 1 spot");
    }

    #[test]
    fn flatten_preserves_inflation_curve_kind() {
        let mut deps = MarketDependencies::new();
        deps.add_inflation_curve("US-CPI");

        let keys = flatten_dependencies(&deps);
        assert!(keys.contains(&MarketFactorKey::curve(
            "US-CPI".into(),
            RatesCurveKind::Inflation,
        )));
        assert!(!keys.contains(&MarketFactorKey::curve(
            "US-CPI".into(),
            RatesCurveKind::Forward,
        )));
    }

    #[test]
    fn dependency_index_empty_portfolio() {
        let index = DependencyIndex::build(&[]);
        assert!(index.inner.is_empty());
        assert!(index.unresolved.is_empty());
    }

    #[test]
    fn affected_positions_unions_sparse_and_heavily_overlapping_keys_in_order() {
        let a = MarketFactorKey::spot("A");
        let b = MarketFactorKey::spot("B");
        let index = DependencyIndex {
            inner: FxHashMap::from_iter([(a.clone(), vec![1, 4]), (b.clone(), vec![0, 4])]),
            unresolved: vec![3],
            indexed_positions: 6,
            ..Default::default()
        };
        let market = MarketContext::new();
        assert_eq!(
            index.affected_positions(&[], &market).expect("unresolved"),
            vec![3]
        );
        for keys in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone(), b, a]] {
            assert_eq!(
                index.affected_positions(&keys, &market).expect("union"),
                vec![0, 1, 3, 4],
            );
        }
    }

    #[test]
    fn affected_positions_conservatively_includes_all_fx_dependencies() {
        let direct = MarketFactorKey::fx(Currency::EUR, Currency::USD);
        let triangulated_cross = MarketFactorKey::fx(Currency::EUR, Currency::JPY);
        let inner = FxHashMap::from_iter([(direct, vec![7]), (triangulated_cross, vec![11])]);
        let index = DependencyIndex {
            inner,
            unresolved: Vec::new(),
            indexed_positions: 12,
            ..Default::default()
        };

        assert_eq!(
            index
                .affected_positions(
                    &[MarketFactorKey::fx(Currency::USD, Currency::EUR)],
                    &MarketContext::new()
                )
                .expect("dependency routing"),
            vec![7, 11],
        );
    }

    #[test]
    fn unchanged_detects_in_place_base_correlation_replacement_with_same_id() {
        use crate::position::{Position, PositionUnit};
        use crate::types::Entity;
        use crate::valuation::{
            PortfolioValuationOptions, RequestedMetrics, revalue_affected, value_portfolio,
        };
        use finstack_quant_core::config::FinstackConfig;
        use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
        use finstack_quant_valuations::instruments::Instrument;

        let (tranche, opening, as_of) = credit_index_fixture();
        let bumped_correlation = BaseCorrelationCurve::builder("INDEX-BC")
            .knots([
                (3.0, 0.35),
                (7.0, 0.40),
                (10.0, 0.44),
                (15.0, 0.50),
                (30.0, 0.60),
            ])
            .build()
            .expect("bumped base correlation");
        let target = opening
            .clone()
            .insert(bumped_correlation)
            .expect("replace base correlation under same id");

        assert!(
            !unchanged(
                &MarketFactorKey::CreditIndex("INDEX".into()),
                &opening,
                &target
            ),
            "replacing INDEX-BC under the same ID must invalidate CreditIndex reuse"
        );

        let instrument_id = tranche.id().to_owned();
        let portfolio = crate::Portfolio::builder("TRANCHE_BC")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("DESK"))
            .position(
                Position::new(
                    "POS_TRANCHE",
                    "DESK",
                    instrument_id,
                    Arc::new(tranche),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("tranche position"),
            )
            .build()
            .expect("tranche portfolio");
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        };

        let prior = value_portfolio(&portfolio, &opening, &config, &options).expect("opening");
        let fresh = value_portfolio(&portfolio, &target, &config, &options).expect("target fresh");
        let selective = revalue_affected(&portfolio, &target, &config, &options, &prior, &[])
            .expect("selective revalue with empty hints");

        assert_ne!(prior.total_base_currency, fresh.total_base_currency);
        assert_eq!(selective.total_base_currency, fresh.total_base_currency);
        assert_eq!(
            selective.position_values["POS_TRANCHE"].value_native,
            fresh.position_values["POS_TRANCHE"].value_native
        );
    }
}
