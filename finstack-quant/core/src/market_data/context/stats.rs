//! Introspection and summary statistics for [`MarketContext`].
//!
//! This submodule exposes lightweight queries over stored market data, such as
//! counts, grouped identifiers, and other read-only diagnostics intended for
//! validation, debugging, and tests.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::FxHashMap;
use crate::types::CurveId;

use super::{CurveStorage, MarketContext};

use crate::market_data::{
    dividends::DividendSchedule,
    scalars::InflationIndex,
    scalars::{MarketScalar, ScalarTimeSeries},
    surfaces::{FxDeltaVolSurface, VolCube, VolSurface},
};

/// Id-keyed store of a [`MarketContext`], viewed for counting and lookup.
trait KeyedMap {
    /// Number of stored entries.
    fn count(&self) -> usize;
    /// Whether an entry is stored under `id`.
    fn has(&self, id: &str) -> bool;
}

impl<K, V> KeyedMap for Option<Arc<FxHashMap<K, V>>>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq,
{
    fn count(&self) -> usize {
        self.as_ref().map_or(0, |m| m.len())
    }

    fn has(&self, id: &str) -> bool {
        self.as_ref().is_some_and(|m| m.contains_key(id))
    }
}

fn build_validated_vol_map<V>(
    kind: &'static str,
    entries: impl IntoIterator<Item = (CurveId, Arc<V>)>,
    id_of: impl Fn(&V) -> &CurveId,
) -> crate::Result<FxHashMap<CurveId, Arc<V>>> {
    let mut map = FxHashMap::default();
    for (key, value) in entries {
        if key.as_str().trim().is_empty() {
            return Err(crate::Error::Validation(format!(
                "Cannot replace {kind}: entry key cannot be empty or blank"
            )));
        }
        let embedded = id_of(&value);
        if key.as_str() != embedded.as_str() {
            return Err(crate::Error::Validation(format!(
                "Cannot replace {kind}: key '{key}' does not match embedded id '{embedded}'"
            )));
        }
        if map.insert(key.clone(), value).is_some() {
            return Err(crate::Error::Validation(format!(
                "Cannot replace {kind}: duplicate key '{key}'"
            )));
        }
    }
    Ok(map)
}

impl MarketContext {
    // Introspection and statistics

    /// Check snapshot inputs outside the ordinary curve, scalar, surface,
    /// series, credit-index and FX stores. Callers comparing those stores
    /// separately must still invalidate a result when this returns false.
    /// Shared immutable stores establish identity without serializing model data.
    ///
    /// # Arguments
    ///
    /// * `other` - Target snapshot to compare with the opening context, including
    ///   fixing cutoffs, fitted models, inflation indices, dividends, specialist
    ///   volatility stores and market hierarchy.
    pub fn has_same_auxiliary_inputs(&self, other: &Self) -> bool {
        fn shared<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.fixing_cutoff == other.fixing_cutoff
            && self.fixings_known_through == other.fixings_known_through
            && self.published_fixings == other.published_fixings
            && self.cap_floor_hw1f_models == other.cap_floor_hw1f_models
            && self.swaption_hw1f_models == other.swaption_hw1f_models
            && self.stochastic_vol_models == other.stochastic_vol_models
            && self.student_t_fits == other.student_t_fits
            && self.hierarchy == other.hierarchy
            && shared(&self.inflation_indices, &other.inflation_indices)
            && shared(&self.dividends, &other.dividends)
            && shared(&self.fx_delta_vol_surfaces, &other.fx_delta_vol_surfaces)
            && shared(&self.vol_cubes, &other.vol_cubes)
    }

    /// Get curve storage by ID (for generic access)
    pub fn curve(&self, id: impl AsRef<str>) -> Option<&CurveStorage> {
        self.get_curve_opt(id.as_ref())
    }

    /// Identifiers of every stored term-structure curve, sorted.
    pub fn curve_ids(&self) -> Vec<&CurveId> {
        let mut ids: Vec<&CurveId> = self
            .curves
            .as_deref()
            .into_iter()
            .flat_map(|m| m.keys())
            .collect();
        ids.sort();
        ids
    }

    /// Iterate every stored curve as `(id, storage)` without typed lookups.
    #[inline]
    pub fn iter_curves(&self) -> impl Iterator<Item = (&CurveId, &CurveStorage)> {
        self.curves
            .as_deref()
            .into_iter()
            .flat_map(|m| m.iter())
            .map(|(id, storage)| (id, self.resolve_curve(id, storage)))
    }

    /// Curve counts keyed by curve type, feeding [`ContextStats::curve_counts`].
    fn count_by_type(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for (_, storage) in self.iter_curves() {
            *counts.entry(storage.curve_type()).or_insert(0) += 1;
        }
        counts
    }

    /// Compute aggregate statistics about the context contents.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # let stats = MarketContext::new().stats();
    /// assert_eq!(stats.total_curves, 0);
    /// ```
    pub fn stats(&self) -> ContextStats {
        ContextStats {
            curve_counts: self.count_by_type(),
            total_curves: self.curves.count(),
            has_fx: self.fx.is_some(),
            surface_count: self.surfaces.count(),
            vol_cube_count: self.vol_cubes.count(),
            price_count: self.prices.count(),
            series_count: self.series.count(),
            student_t_fit_count: self.student_t_fits.len(),
            cap_floor_hw1f_model_count: self.cap_floor_hw1f_models.len(),
            swaption_hw1f_model_count: self.swaption_hw1f_models.len(),
            stochastic_vol_model_count: self.stochastic_vol_models.len(),
            inflation_index_count: self.inflation_indices.count(),
            credit_index_count: self.credit_indices.count(),
            dividend_schedule_count: self.dividends.count(),
            fx_delta_vol_surface_count: self.fx_delta_vol_surfaces.count(),
        }
    }

    /// Check whether any data (curve, surface, price, series, index, or dividend) is registered under the given id.
    pub fn contains(&self, id: impl AsRef<str>) -> bool {
        let id = id.as_ref();
        self.keyed_maps().iter().any(|map| map.has(id))
            || self.student_t_fits.contains_key(id)
            || (id.starts_with("cap_floor_hw1f/")
                && self
                    .cap_floor_hw1f_models
                    .keys()
                    .any(|key| key.to_string() == id))
            || (id.starts_with("swaption_hw1f/")
                && self
                    .swaption_hw1f_models
                    .keys()
                    .any(|key| format!("swaption_hw1f/{}", key.as_str()) == id))
            || (id.starts_with("stochastic_vol/")
                && self
                    .stochastic_vol_models
                    .keys()
                    .any(|key| key.to_string() == id))
    }

    /// Number of stored market-data objects.
    ///
    /// Counts every curve, volatility surface, volatility cube, price/scalar,
    /// time series, inflation index, credit index, dividend schedule and FX
    /// delta-vol surface and fitted cap/floor model, plus one for an attached FX matrix. The optional data hierarchy is metadata and is not counted.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::scalars::MarketScalar;
    ///
    /// let ctx = MarketContext::new().insert_price("USD-RATE", MarketScalar::unitless(0.05)?);
    /// assert_eq!(ctx.len(), 1);
    /// assert!(!ctx.is_empty());
    /// assert_eq!(MarketContext::new().len(), 0);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn len(&self) -> usize {
        usize::from(self.fx.is_some())
            + self.cap_floor_hw1f_models.len()
            + self.swaption_hw1f_models.len()
            + self.stochastic_vol_models.len()
            + self.student_t_fits.len()
            + self
                .keyed_maps()
                .iter()
                .map(|map| map.count())
                .sum::<usize>()
    }

    /// Every id-keyed store, in one list shared by [`Self::len`] and
    /// [`Self::contains`].
    fn keyed_maps(&self) -> [&dyn KeyedMap; 9] {
        [
            &self.curves,
            &self.surfaces,
            &self.vol_cubes,
            &self.prices,
            &self.series,
            &self.inflation_indices,
            &self.credit_indices,
            &self.dividends,
            &self.fx_delta_vol_surfaces,
        ]
    }

    /// Return `true` when no market data has been inserted (`len() == 0`).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    // Iterators for Market Scalars (P&L Attribution Support)

    /// Iterate over all market prices/scalars.
    ///
    /// Returns an iterator over (CurveId, MarketScalar) pairs.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::scalars::MarketScalar;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let ctx = MarketContext::new()
    ///     .insert_price("AAPL", MarketScalar::price(Money::from((180_i64, Currency::USD))));
    ///
    /// for (id, scalar) in ctx.prices() {
    ///     println!("{}: {:?}", id, scalar);
    /// }
    /// ```
    pub fn prices(&self) -> impl Iterator<Item = (&CurveId, &MarketScalar)> {
        self.prices.as_deref().into_iter().flat_map(|m| m.iter())
    }

    /// Iterate over all time series.
    ///
    /// Returns an iterator over (CurveId, ScalarTimeSeries) pairs.
    pub fn series_iter(&self) -> impl Iterator<Item = (&CurveId, &ScalarTimeSeries)> {
        self.series.as_deref().into_iter().flat_map(|m| m.iter())
    }

    /// Iterate over all inflation indices.
    ///
    /// Returns an iterator over `(CurveId, Arc<InflationIndex>)` pairs.
    pub fn inflation_indices_iter(&self) -> impl Iterator<Item = (&CurveId, &Arc<InflationIndex>)> {
        self.inflation_indices
            .as_deref()
            .into_iter()
            .flat_map(|m| m.iter())
    }

    /// Iterate over all dividend schedules.
    ///
    /// Returns an iterator over `(CurveId, Arc<DividendSchedule>)` pairs.
    pub fn dividends_iter(&self) -> impl Iterator<Item = (&CurveId, &Arc<DividendSchedule>)> {
        self.dividends.as_deref().into_iter().flat_map(|m| m.iter())
    }

    /// Iterate over all volatility surfaces.
    pub fn surfaces_iter(&self) -> impl Iterator<Item = (&CurveId, &Arc<VolSurface>)> {
        self.surfaces.as_deref().into_iter().flat_map(|m| m.iter())
    }

    /// Replace all volatility surfaces atomically (mutable).
    ///
    /// # Arguments
    ///
    /// * `surfaces` - Sequence of `(key, surface)` pairs whose keys must be nonblank,
    ///   unique, and equal to each surface's embedded id.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if any key is empty/blank, mismatches its
    /// surface's embedded id, or appears more than once; leaves `self` unchanged on error.
    pub fn replace_surfaces_mut<I>(&mut self, surfaces: I) -> crate::Result<&mut Self>
    where
        I: IntoIterator<Item = (CurveId, Arc<VolSurface>)>,
    {
        let map = build_validated_vol_map("surfaces", surfaces, |s| s.id())?;
        self.surfaces = if map.is_empty() {
            None
        } else {
            Some(Arc::new(map))
        };
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    /// Retain only the curves for which `pred` returns `true` atomically (mutable).
    ///
    /// Any registered credit index whose referenced curves are affected must still
    /// rebind validly after retention; otherwise the curve map is restored and an
    /// error is returned.
    ///
    /// # Arguments
    ///
    /// * `pred` - Predicate called once per curve; `true` retains that ID and
    ///   `false` removes it. No iteration order is guaranteed.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if only one member of a linked overnight pair is retained,
    /// or if retaining removes or breaks a curve
    /// referenced by any registered [`CreditIndexData`](crate::market_data::term_structures::CreditIndexData).
    pub fn retain_curves_mut(
        &mut self,
        mut pred: impl FnMut(&CurveId, &CurveStorage) -> bool,
    ) -> crate::Result<&mut Self> {
        if self.curves.is_none() {
            self.invalidate_scratch_tokens();
            return Ok(self);
        }
        let prior_curves = self.curves.clone();
        let prior_overlay = self.curve_overlay.clone();
        self.materialize_curves_mut()
            .retain(|id, curve| pred(id, curve));
        let retained = self.curves.as_deref();
        let contains = |id: &CurveId| retained.is_some_and(|curves| curves.contains_key(id));
        let split = self
            .overnight_projections
            .iter()
            .find(|(source, link)| contains(source) != contains(&link.projection_curve_id));
        let result = match split {
            Some((source, link)) => Err(crate::Error::Validation(format!(
                "retain or remove overnight source {source} and its projection {} together",
                link.projection_curve_id
            ))),
            None => self.rebind_all_credit_indices(),
        };
        if let Err(err) = result {
            self.curves = prior_curves;
            self.curve_overlay = prior_overlay;
            return Err(err);
        }
        if !self.overnight_projections.is_empty() {
            Arc::make_mut(&mut self.overnight_projections).retain(|source, _| {
                self.curves
                    .as_deref()
                    .is_some_and(|curves| curves.contains_key(source))
            });
        }
        if self.curves.as_ref().is_some_and(|m| m.is_empty()) {
            self.curves = None;
        }
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    /// Iterate over the SABR volatility cubes.
    pub fn vol_cubes_iter(&self) -> impl Iterator<Item = (&CurveId, &Arc<VolCube>)> {
        self.vol_cubes.as_deref().into_iter().flat_map(|m| m.iter())
    }

    /// Iterate over the FX delta-quoted volatility surfaces.
    pub fn fx_delta_vol_surfaces_iter(
        &self,
    ) -> impl Iterator<Item = (&CurveId, &Arc<FxDeltaVolSurface>)> {
        self.fx_delta_vol_surfaces
            .as_deref()
            .into_iter()
            .flat_map(|m| m.iter())
    }

    /// Replace all SABR volatility cubes atomically (mutable).
    ///
    /// # Arguments
    ///
    /// * `cubes` - Sequence of `(key, cube)` pairs whose keys must be nonblank,
    ///   unique, and equal to each cube's embedded id.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if any key is empty/blank, mismatches its
    /// cube's embedded id, or appears more than once; leaves `self` unchanged on error.
    pub fn replace_vol_cubes_mut<I>(&mut self, cubes: I) -> crate::Result<&mut Self>
    where
        I: IntoIterator<Item = (CurveId, Arc<VolCube>)>,
    {
        let map = build_validated_vol_map("vol_cubes", cubes, |c| c.id())?;
        self.vol_cubes = if map.is_empty() {
            None
        } else {
            Some(Arc::new(map))
        };
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    /// Replace all FX delta-quoted volatility surfaces atomically (mutable).
    ///
    /// # Arguments
    ///
    /// * `surfaces` - Sequence of `(key, surface)` pairs whose keys must be nonblank,
    ///   unique, and equal to each surface's embedded id.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if any key is empty/blank, mismatches its
    /// surface's embedded id, or appears more than once; leaves `self` unchanged on error.
    pub fn replace_fx_delta_vol_surfaces_mut<I>(&mut self, surfaces: I) -> crate::Result<&mut Self>
    where
        I: IntoIterator<Item = (CurveId, Arc<FxDeltaVolSurface>)>,
    {
        let map = build_validated_vol_map("fx_delta_vol_surfaces", surfaces, |s| s.id())?;
        self.fx_delta_vol_surfaces = if map.is_empty() {
            None
        } else {
            Some(Arc::new(map))
        };
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    /// Retain only the scalar time series for which `pred` returns `true`
    /// (mutable).
    ///
    /// # Arguments
    ///
    /// * `pred` - Predicate called once per series; `true` keeps the series and `false` removes it.
    pub fn retain_series_mut(
        &mut self,
        mut pred: impl FnMut(&CurveId, &ScalarTimeSeries) -> bool,
    ) -> &mut Self {
        if let Some(series) = self.series.as_mut() {
            Arc::make_mut(series).retain(|id, s| pred(id, s));
            if series.is_empty() {
                self.series = None;
            }
        }
        self.invalidate_scratch_tokens();
        self
    }

    /// Clear all stored scalar prices and unitless scalars (mutable).
    ///
    /// Does not remove time series, `FIXING:*` observations, inflation indices, or
    /// dividend schedules.
    pub fn clear_prices_mut(&mut self) -> &mut Self {
        self.prices = None;
        self.invalidate_scratch_tokens();
        self
    }

    /// Clear all stored inflation indices (mutable).
    pub fn clear_inflation_indices_mut(&mut self) -> &mut Self {
        self.inflation_indices = None;
        self.invalidate_scratch_tokens();
        self
    }

    /// Clear all stored dividend schedules (mutable).
    pub fn clear_dividends_mut(&mut self) -> &mut Self {
        self.dividends = None;
        self.invalidate_scratch_tokens();
        self
    }
}

/// Statistics about the contents of a [`MarketContext`].
///
/// Obtain via [`MarketContext::stats`] to feed dashboards or diagnostics.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::market_data::context::MarketContext;
///
/// let stats = MarketContext::new().stats();
/// assert_eq!(stats.total_curves, 0);
/// assert!(!stats.has_fx);
/// ```
///
/// Serializes with these field names; host bindings return that shape.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ContextStats {
    /// Count of curves by type
    pub curve_counts: BTreeMap<&'static str, usize>,
    /// Total number of curves
    pub total_curves: usize,
    /// Whether FX matrix is present
    pub has_fx: bool,
    /// Number of volatility surfaces
    pub surface_count: usize,
    /// Number of SABR volatility cubes
    pub vol_cube_count: usize,
    /// Number of market prices/scalars
    pub price_count: usize,
    /// Number of time series
    pub series_count: usize,
    /// Number of dated single-tranche Student-t fits.
    pub student_t_fit_count: usize,
    /// Number of complete cap/floor Hull-White model calibrations.
    pub cap_floor_hw1f_model_count: usize,
    /// Number of complete swaption/tree Hull-White parameter blocks.
    pub swaption_hw1f_model_count: usize,
    /// Number of complete stochastic-volatility parameter blocks.
    pub stochastic_vol_model_count: usize,
    /// Number of inflation indices
    pub inflation_index_count: usize,
    /// Number of credit indices
    pub credit_index_count: usize,
    /// Number of dividend schedules
    pub dividend_schedule_count: usize,
    /// Number of FX delta-quoted volatility surfaces
    pub fx_delta_vol_surface_count: usize,
}

impl core::fmt::Display for ContextStats {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(f, "MarketContext Statistics:")?;
        writeln!(f, "  Total curves: {}", self.total_curves)?;
        for (curve_type, count) in &self.curve_counts {
            writeln!(f, "    {}: {}", curve_type, count)?;
        }
        writeln!(f, "  Surfaces: {}", self.surface_count)?;
        writeln!(f, "  Vol cubes: {}", self.vol_cube_count)?;
        writeln!(f, "  Prices: {}", self.price_count)?;
        writeln!(f, "  Series: {}", self.series_count)?;
        writeln!(
            f,
            "  Cap/floor HW1F models: {}",
            self.cap_floor_hw1f_model_count
        )?;
        writeln!(
            f,
            "  Swaption HW1F models: {}",
            self.swaption_hw1f_model_count
        )?;
        writeln!(
            f,
            "  Stochastic vol models: {}",
            self.stochastic_vol_model_count
        )?;
        writeln!(f, "  Student-t fits: {}", self.student_t_fit_count)?;
        writeln!(f, "  Inflation indices: {}", self.inflation_index_count)?;
        writeln!(f, "  Credit indices: {}", self.credit_index_count)?;
        writeln!(f, "  Dividend schedules: {}", self.dividend_schedule_count)?;
        writeln!(
            f,
            "  FX delta vol surfaces: {}",
            self.fx_delta_vol_surface_count
        )?;
        writeln!(f, "  Has FX: {}", self.has_fx)?;
        Ok(())
    }
}

#[cfg(test)]
mod stats_serde_tests {
    use super::*;

    #[test]
    fn context_stats_serializes_every_count_by_field_name() {
        let value = serde_json::to_value(MarketContext::new().stats()).expect("serializable");
        let object = value.as_object().expect("an object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "cap_floor_hw1f_model_count",
                "credit_index_count",
                "curve_counts",
                "dividend_schedule_count",
                "fx_delta_vol_surface_count",
                "has_fx",
                "inflation_index_count",
                "price_count",
                "series_count",
                "stochastic_vol_model_count",
                "student_t_fit_count",
                "surface_count",
                "swaption_hw1f_model_count",
                "total_curves",
                "vol_cube_count",
            ]
        );
        assert_eq!(object["total_curves"], 0);
        assert_eq!(object["has_fx"], false);
    }
}
