//! Scenario bump operations for [`MarketContext`].
//!
//! This submodule implements the canonical heterogeneous bump entry points used
//! for risk and scenario analysis across curves, surfaces, market scalars, and FX.

use crate::Result;
use crate::market_data::bumps::{BumpSpec, Bumpable, MarketBump};
use crate::market_data::fixings::FIXING_PREFIX;
use crate::market_data::surfaces::VolSurface;
use crate::market_data::term_structures::PriceCurveKind;
use crate::types::CurveId;
use std::sync::Arc;

use super::{ContextScratchBump, CurveStorage, MarketContext, ScratchBumpState};

impl MarketContext {
    /// Apply a scalar price bump in place and return a token that restores the
    /// original value.
    ///
    /// Money arithmetic preserves the stored Decimal amount. Invalid inputs,
    /// `FIXING:*` identifiers, non-positive multipliers (`1.0 + bump_fraction <= 0.0`),
    /// non-finite scalar results, and Decimal overflow leave the context unchanged.
    ///
    /// # Arguments
    ///
    /// * `price_id` - Identifier of the scalar in `self.prices` to shock.
    /// * `bump_fraction` - Finite relative price change as a decimal fraction;
    ///   `0.01` adds 1% (`multiplier = 1.01`) and `1.0 + bump_fraction` must be strictly positive.
    ///
    /// # Errors
    ///
    /// Returns an error for a `FIXING:*` identifier, a missing scalar, a non-finite
    /// input or result, a shock with `1.0 + bump_fraction <= 0.0`, or a Money amount
    /// that exceeds Decimal's representable range after the shock.
    pub fn apply_price_bump_fraction_in_place(
        &mut self,
        price_id: &str,
        bump_fraction: f64,
    ) -> Result<ContextScratchBump> {
        if price_id.starts_with(FIXING_PREFIX) {
            return Err(crate::Error::Validation(format!(
                "Cannot bump historical fixing identifier '{price_id}' via scalar scratch bump"
            )));
        }
        if !bump_fraction.is_finite() {
            return Err(crate::Error::Validation(format!(
                "price bump fraction must be finite, got {bump_fraction}"
            )));
        }
        let multiplier = 1.0 + bump_fraction;
        if !multiplier.is_finite() || multiplier <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "price bump fraction must satisfy 1.0 + bump_fraction > 0.0, got {bump_fraction}"
            )));
        }
        let key = CurveId::from(price_id);
        let current = self.get_price(price_id)?.clone();
        let bumped = current.apply_bump(BumpSpec::multiplier(multiplier))?;
        super::market_context::opt_map_mut(&mut self.prices).insert(key.clone(), bumped);
        Ok(self.allocate_scratch_token(ScratchBumpState::Price {
            id: key,
            previous: current,
        }))
    }

    /// Apply an absolute parallel volatility bump in place and return a token
    /// that restores the original surface.
    ///
    /// # Arguments
    ///
    /// * `vol_surface_id` - Identifier of the [`VolSurface`](crate::market_data::surfaces::VolSurface) to shock.
    /// * `spec` - Additive or multiplicative bump specification applied across the surface grid.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if `vol_surface_id` resolves only to a
    /// `VolCube` or `FxDeltaVolSurface` or if the bump drives any volatility negative,
    /// and [`crate::InputError::NotFound`] if no volatility surface is registered under `vol_surface_id`.
    pub fn apply_surface_bump_in_place(
        &mut self,
        vol_surface_id: &str,
        spec: BumpSpec,
    ) -> Result<ContextScratchBump> {
        self.bump_scratch_surface(vol_surface_id, "surface bump", |surface| {
            surface.apply_bump(spec)
        })
    }

    /// Apply an additive volatility bump to one exact surface grid node in place.
    ///
    /// # Arguments
    ///
    /// * `vol_surface_id` - Identifier of the volatility surface to mutate.
    /// * `expiry` - Exact stored expiry coordinate in years.
    /// * `secondary_value` - Exact stored secondary-axis coordinate (strike or tenor).
    /// * `bump_abs` - Volatility delta in the surface's native annual quote units.
    pub fn apply_surface_point_absolute_bump_in_place(
        &mut self,
        vol_surface_id: &str,
        expiry: f64,
        secondary_value: f64,
        bump_abs: f64,
    ) -> Result<ContextScratchBump> {
        if !(expiry.is_finite() && secondary_value.is_finite() && bump_abs.is_finite()) {
            return Err(crate::Error::Validation(format!(
                "volatility point bump inputs must be finite, got expiry={expiry}, \
                 secondary={secondary_value}, bump_abs={bump_abs}"
            )));
        }
        self.bump_scratch_surface(vol_surface_id, "absolute surface point bump", |surface| {
            let mut bumped = surface.clone();
            bumped.bump_point_absolute_in_place(expiry, secondary_value, bump_abs)?;
            Ok(bumped)
        })
    }

    fn bump_scratch_surface(
        &mut self,
        vol_surface_id: &str,
        operation: &str,
        bump: impl FnOnce(&VolSurface) -> Result<VolSurface>,
    ) -> Result<ContextScratchBump> {
        if let Some(err) = self.unsupported_vol_surface_bump_error(vol_surface_id, operation) {
            return Err(err);
        }
        let key = CurveId::from(vol_surface_id);
        let previous = self.get_surface(vol_surface_id)?;
        let bumped = bump(&previous)?;
        super::market_context::opt_map_mut(&mut self.surfaces)
            .insert(key.clone(), Arc::new(bumped));
        Ok(self.allocate_scratch_token(ScratchBumpState::Surface { id: key, previous }))
    }

    /// Apply a curve bump in place and return a token that restores the
    /// original curve and any credit indices that were rebound.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Identifier of the curve in `self.curves` to shock.
    /// * `spec` - Bump specification applied via `CurveStorage::apply_bump_preserving_id`.
    pub fn apply_curve_bump_in_place(
        &mut self,
        curve_id: &CurveId,
        spec: BumpSpec,
    ) -> Result<ContextScratchBump> {
        if self.is_overnight_alias(curve_id) {
            return Err(crate::Error::Validation(format!(
                "shock the source discount curve of linked overnight projection {curve_id}"
            )));
        }
        let cid = curve_id.as_str();
        // Snapshot the credit-index map only when this curve actually feeds one;
        // the common rates DV01/CS01 bucket-bump case touches no credit indices
        // and should not clone the (possibly large) map per bucket.
        let affects_credit = self.curve_affects_credit_indices(curve_id);
        let previous_credit_indices = if affects_credit {
            Some(self.credit_indices.clone())
        } else {
            None
        };

        let (previous, was_overlay_insert) = if let Some(pos) = self.curve_overlay_pos(cid) {
            let overlay = self.curve_overlay_mut();
            let previous = overlay[pos].1.clone();
            if let Err(err) = overlay[pos].1.apply_bump_preserving_id(spec) {
                overlay[pos].1 = previous;
                return Err(err);
            }
            if affects_credit && let Err(err) = self.rebind_all_credit_indices() {
                self.curve_overlay_mut()[pos].1 = previous;
                return Err(err);
            }
            (previous, false)
        } else {
            let curves_shared = self
                .curves
                .as_ref()
                .is_some_and(|arc| Arc::strong_count(arc) > 1);
            if curves_shared
                && self.curve_overlay_len() < super::market_context::CURVE_OVERLAY_CAPACITY
            {
                let previous = self
                    .curves
                    .as_deref()
                    .and_then(|m| m.get(cid))
                    .cloned()
                    .ok_or_else(|| crate::InputError::NotFound {
                        id: curve_id.to_string(),
                    })?;
                let mut bumped = previous.clone();
                bumped.apply_bump_preserving_id(spec)?;
                self.curve_overlay_mut().push((curve_id.clone(), bumped));
                if affects_credit && let Err(err) = self.rebind_all_credit_indices() {
                    let overlay = self.curve_overlay_mut();
                    overlay.pop();
                    if overlay.is_empty() {
                        self.curve_overlay = None;
                    }
                    return Err(err);
                }
                (previous, true)
            } else {
                // Unique ownership fast path (or overlay overflow): single lookup in `curves`.
                let map = self.materialize_curves_mut();
                let storage = map
                    .get_mut(cid)
                    .ok_or_else(|| crate::InputError::NotFound {
                        id: curve_id.to_string(),
                    })?;
                let previous = storage.clone();
                if let Err(err) = storage.apply_bump_preserving_id(spec) {
                    *storage = previous;
                    return Err(err);
                }
                if affects_credit && let Err(err) = self.rebind_all_credit_indices() {
                    if let Some(slot) = self.materialize_curves_mut().get_mut(cid) {
                        *slot = previous;
                    }
                    return Err(err);
                }
                (previous, false)
            }
        };

        self.refresh_overnight_projection(curve_id);
        Ok(self.allocate_scratch_token(ScratchBumpState::Curve {
            id: curve_id.clone(),
            previous,
            was_overlay_insert,
            previous_credit_indices,
        }))
    }

    /// Revert a scratch bump token produced by one of the in-place bump helpers.
    ///
    /// # Arguments
    ///
    /// * `bump` - Exclusive token returned by an `apply_*_in_place` call on this
    ///   context instance, reverted in strict LIFO order.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if the token belongs to a different or
    /// cloned context, was invalidated by an intervening mutation, or is reverted
    /// out of LIFO order.
    pub fn revert_scratch_bump(&mut self, bump: ContextScratchBump) -> Result<()> {
        self.pop_scratch_token(bump.context_id, bump.token_id)?;
        match bump.state {
            ScratchBumpState::Price { id, previous } => {
                super::market_context::opt_map_mut(&mut self.prices).insert(id, previous);
            }
            ScratchBumpState::Surface { id, previous } => {
                super::market_context::opt_map_mut(&mut self.surfaces).insert(id, previous);
            }
            ScratchBumpState::Curve {
                id,
                previous,
                was_overlay_insert,
                previous_credit_indices,
            } => {
                if let Some(pos) = self.curve_overlay_pos(id.as_str()) {
                    let overlay = self.curve_overlay_mut();
                    if was_overlay_insert {
                        overlay.swap_remove(pos);
                        if overlay.is_empty() {
                            self.curve_overlay = None;
                        }
                    } else {
                        overlay[pos].1 = previous;
                    }
                } else {
                    let map = self.materialize_curves_mut();
                    if let Some(slot) = map.get_mut(id.as_str()) {
                        *slot = previous;
                    } else {
                        map.insert(id.clone(), previous);
                    }
                }
                self.refresh_overnight_projection(&id);
                // Only restore the credit-index map if it was actually rebound
                // during the bump (see `apply_curve_bump_in_place`).
                if let Some(previous_credit_indices) = previous_credit_indices {
                    self.credit_indices = previous_credit_indices;
                }
            }
        }
        Ok(())
    }

    /// Apply a heterogeneous list of market bumps (curves, surfaces, scalars, series, FX).
    ///
    /// This is the **single canonical** entry point for market bumping. It supports:
    /// - Family-typed curve, surface, scalar, and series bumps (`DiscountCurve`, `ForwardCurve`,
    ///   `ParametricCurve`, `HazardCurve`, `InflationCurve`, `PriceCurve`,
    ///   `VolIndexCurve`, `BaseCorrelation`, `VolSurface`, `PriceScalar`, `UnitlessScalar`, `Series`)
    /// - FX percentage shocks (via [`MarketBump::FxPct`])
    /// - Volatility surface bucket bumps (via [`MarketBump::VolBucketPct`])
    /// - Base correlation bucket bumps (via [`MarketBump::BaseCorrBucketPts`])
    ///
    /// # Errors
    ///
    /// Returns an error if any bumped entry is missing, resolves to a different kind
    /// than declared, targets a `FIXING:*` series, or reconstruction fails.
    ///
    /// # Arguments
    ///
    /// * `bumps` - Typed market shocks applied in iterator order on a cloned context.
    ///   Repeated targets compose in that order; for example, factors `1.1` and `1.2`
    ///   multiply to `1.32`.
    pub fn bump<I>(&self, bumps: I) -> Result<Self>
    where
        I: IntoIterator<Item = MarketBump>,
    {
        let mut ctx = self.clone();
        let mut needs_credit_rebind = false;
        let mut processed_bumps = 0usize;

        for bump in bumps {
            processed_bumps += 1;
            match bump {
                MarketBump::DiscountCurve { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "DiscountCurve", |storage| {
                            matches!(storage, CurveStorage::Discount(_))
                        })?;
                }
                MarketBump::ForwardCurve { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "ForwardCurve", |storage| {
                            matches!(storage, CurveStorage::Forward(_))
                        })?;
                }
                MarketBump::ParametricCurve { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "ParametricCurve", |storage| {
                            matches!(storage, CurveStorage::Parametric(_))
                        })?;
                }
                MarketBump::HazardCurve { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "HazardCurve", |storage| {
                            matches!(storage, CurveStorage::Hazard(_))
                        })?;
                }
                MarketBump::InflationCurve { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "InflationCurve", |storage| {
                            matches!(storage, CurveStorage::Inflation(_))
                        })?;
                }
                MarketBump::PriceCurve { id, spec } => {
                    needs_credit_rebind |= ctx.apply_typed_curve_bump(
                        id,
                        spec,
                        "PriceCurve",
                        |storage| matches!(storage, CurveStorage::Price(c) if c.kind() == PriceCurveKind::Price),
                    )?;
                }
                MarketBump::VolIndexCurve { id, spec } => {
                    needs_credit_rebind |= ctx.apply_typed_curve_bump(
                        id,
                        spec,
                        "VolIndexCurve",
                        |storage| matches!(storage, CurveStorage::Price(c) if c.kind() == PriceCurveKind::VolIndex),
                    )?;
                }
                MarketBump::BaseCorrelation { id, spec } => {
                    needs_credit_rebind |=
                        ctx.apply_typed_curve_bump(id, spec, "BaseCorrelation", |storage| {
                            matches!(storage, CurveStorage::BaseCorrelation(_))
                        })?;
                }
                MarketBump::VolSurface { id, spec } => {
                    if let Some(err) = ctx
                        .unsupported_vol_surface_bump_error(id.as_str(), "volatility surface bump")
                    {
                        return Err(err);
                    }
                    let original = ctx.get_surface(id.as_str())?;
                    let bumped = original.apply_bump(spec)?;
                    super::market_context::opt_map_mut(&mut ctx.surfaces)
                        .insert(id, Arc::new(bumped));
                }
                MarketBump::PriceScalar { id, spec } => {
                    ctx.apply_typed_scalar_bump(id, spec, true)?;
                }
                MarketBump::UnitlessScalar { id, spec } => {
                    ctx.apply_typed_scalar_bump(id, spec, false)?;
                }
                MarketBump::Series { id, spec } => {
                    if id.as_str().starts_with(FIXING_PREFIX) {
                        return Err(crate::Error::Validation(format!(
                            "Cannot bump historical fixing series '{id}'"
                        )));
                    }
                    let original = ctx.get_series(id.as_str())?;
                    let bumped = original.apply_bump(spec)?;
                    super::market_context::opt_map_mut(&mut ctx.series).insert(id, bumped);
                }
                MarketBump::FxPct {
                    base,
                    quote,
                    pct,
                    as_of,
                    policy,
                } => {
                    let fx = ctx.fx_required()?;
                    let reference = crate::money::fx::FxQuery::new(base, quote, as_of, policy);
                    let bumped = fx.with_bumped_rate(reference, pct / 100.0)?;
                    ctx.fx = Some(Arc::new(bumped));
                }
                MarketBump::VolBucketPct {
                    vol_surface_id,
                    expiries,
                    secondary_values,
                    pct,
                } => {
                    if let Some(err) = ctx.unsupported_vol_surface_bump_error(
                        vol_surface_id.as_str(),
                        "volatility bucket bump",
                    ) {
                        return Err(err);
                    }
                    if !pct.is_finite() {
                        return Err(crate::Error::Validation(format!(
                            "volatility bucket bump percentage must be finite, got {pct}"
                        )));
                    }
                    let factor = (100.0 + pct) / 100.0;
                    if !factor.is_finite() || factor < 0.0 {
                        return Err(crate::Error::Validation(format!(
                            "volatility bucket bump percentage must be at least -100%, got {pct}"
                        )));
                    }
                    // `None` filters mean "all buckets"; route through the same
                    // multiplicative `apply_bucket_bump` kernel as parallel scaling.
                    let surface = ctx.get_surface(vol_surface_id.as_str())?;
                    let bumped = surface.apply_bucket_bump(
                        expiries.as_deref(),
                        secondary_values.as_deref(),
                        BumpSpec::multiplier(factor),
                    )?;
                    super::market_context::opt_map_mut(&mut ctx.surfaces)
                        .insert(vol_surface_id, Arc::new(bumped));
                }
                MarketBump::BaseCorrBucketPts {
                    surface_id,
                    detachments,
                    points,
                } => {
                    let curve = ctx.get_base_correlation(surface_id.as_str())?;
                    let bumped = curve.apply_bucket_bump(detachments.as_deref(), points)?;
                    needs_credit_rebind |= ctx.curve_affects_credit_indices(&surface_id);
                    ctx.replace_existing_curve(
                        surface_id,
                        CurveStorage::BaseCorrelation(Arc::new(bumped)),
                    );
                }
            }
        }

        if needs_credit_rebind {
            ctx.rebind_all_credit_indices()?;
        }

        tracing::debug!(
            processed_bumps,
            needs_credit_rebind,
            "applied MarketContext bumps"
        );

        Ok(ctx)
    }

    fn curve_type_mismatch_error(
        cid: &str,
        expected: &'static str,
        existing: &CurveStorage,
    ) -> crate::Error {
        let actual = match existing {
            CurveStorage::Price(curve) if curve.kind() == PriceCurveKind::VolIndex => {
                "VolIndexCurve"
            }
            CurveStorage::Price(_) => "PriceCurve",
            other => other.curve_type(),
        };
        crate::Error::Validation(format!(
            "MarketBump target '{cid}' expected {expected}, found {actual}"
        ))
    }

    pub(super) fn replace_existing_curve(&mut self, id: CurveId, storage: CurveStorage) {
        if let Some(pos) = self.curve_overlay_pos(id.as_str()) {
            self.curve_overlay_mut()[pos].1 = storage;
            return;
        }
        let curves_shared = self
            .curves
            .as_ref()
            .is_some_and(|arc| Arc::strong_count(arc) > 1);
        if curves_shared && self.curve_overlay_len() < super::market_context::CURVE_OVERLAY_CAPACITY
        {
            self.curve_overlay_mut().push((id, storage));
        } else {
            self.materialize_curves_mut().insert(id, storage);
        }
    }

    fn apply_typed_curve_bump(
        &mut self,
        curve_id: CurveId,
        bump_spec: BumpSpec,
        expected: &'static str,
        matches_storage: fn(&CurveStorage) -> bool,
    ) -> Result<bool> {
        if self.is_overnight_alias(&curve_id) {
            return Err(crate::Error::Validation(format!(
                "shock the source discount curve of linked overnight projection {curve_id}"
            )));
        }
        let cid = curve_id.as_str();
        if let Some(overlay) = self.curve_overlay.as_deref()
            && let Some(pos) = overlay.iter().position(|(key, _)| key.as_str() == cid)
        {
            let existing = &overlay[pos].1;
            if !matches_storage(existing) {
                return Err(Self::curve_type_mismatch_error(cid, expected, existing));
            }
            self.curve_overlay_mut()[pos]
                .1
                .apply_bump_preserving_id(bump_spec)?;
            self.refresh_overnight_projection(&curve_id);
            return Ok(self.curve_affects_credit_indices(&curve_id));
        }

        let existing = self
            .curves
            .as_deref()
            .and_then(|m| m.get(cid))
            .ok_or_else(|| crate::InputError::NotFound {
                id: cid.to_string(),
            })?;
        if !matches_storage(existing) {
            return Err(Self::curve_type_mismatch_error(cid, expected, existing));
        }

        // Keep the backing curve map shared for small bump batches (<= 4 curves).
        let curves_shared = self
            .curves
            .as_ref()
            .is_some_and(|arc| Arc::strong_count(arc) > 1);
        if curves_shared && self.curve_overlay_len() < super::market_context::CURVE_OVERLAY_CAPACITY
        {
            let mut bumped = existing.clone();
            bumped.apply_bump_preserving_id(bump_spec)?;
            self.curve_overlay_mut().push((curve_id.clone(), bumped));
            self.refresh_overnight_projection(&curve_id);
            return Ok(self.curve_affects_credit_indices(&curve_id));
        }

        #[cfg(test)]
        super::context_bump_work::record_generic_curves_make_mut(self, cid);

        let storage = self.materialize_curves_mut().get_mut(cid).ok_or_else(|| {
            crate::InputError::NotFound {
                id: cid.to_string(),
            }
        })?;
        storage.apply_bump_preserving_id(bump_spec)?;
        self.refresh_overnight_projection(&curve_id);
        Ok(self.curve_affects_credit_indices(&curve_id))
    }

    fn apply_typed_scalar_bump(
        &mut self,
        id: CurveId,
        spec: BumpSpec,
        expect_price: bool,
    ) -> Result<()> {
        if id.as_str().starts_with(FIXING_PREFIX) {
            return Err(crate::Error::Validation(format!(
                "Cannot bump historical fixing identifier '{id}'"
            )));
        }
        let original = self.get_price(id.as_str())?;
        if expect_price && original.is_unitless() {
            return Err(crate::Error::Validation(format!(
                "MarketBump::PriceScalar target '{id}' expected Price scalar, found Unitless"
            )));
        }
        if !expect_price && original.is_price() {
            return Err(crate::Error::Validation(format!(
                "MarketBump::UnitlessScalar target '{id}' expected Unitless scalar, found Price"
            )));
        }
        let bumped = original.apply_bump(spec)?;
        super::market_context::opt_map_mut(&mut self.prices).insert(id, bumped);
        Ok(())
    }
}
