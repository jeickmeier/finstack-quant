//! Scenario bump operations for [`MarketContext`].
//!
//! This submodule implements the canonical heterogeneous bump entry points used
//! for risk and scenario analysis across curves, surfaces, market scalars, and FX.

use crate::Result;
use crate::market_data::bumps::{BumpSpec, Bumpable, MarketBump, MarketDataTarget};
use crate::market_data::fixings::FIXING_PREFIX;
use crate::market_data::surfaces::VolSurface;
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
        self.apply_price_multiplier_in_place(price_id, multiplier)
    }

    /// Apply a strictly positive multiplicative shock directly in place and
    /// return a token that restores the original scalar.
    ///
    /// Prefer this entry point over [`Self::apply_price_bump_fraction_in_place`]
    /// when the caller computes a percentage factor such as `(100.0 + pct) / 100.0`
    /// directly without losing precision near `-100%`.
    ///
    /// # Arguments
    ///
    /// * `price_id` - Identifier of the scalar in `self.prices` to shock.
    /// * `multiplier` - Finite strictly positive multiplicative factor applied to the scalar.
    ///
    /// # Errors
    ///
    /// Returns an error for a `FIXING:*` identifier, a missing scalar, a non-finite
    /// or non-positive `multiplier`, or a Money amount that exceeds Decimal's
    /// representable range after the shock.
    pub fn apply_price_multiplier_in_place(
        &mut self,
        price_id: &str,
        multiplier: f64,
    ) -> Result<ContextScratchBump> {
        if price_id.starts_with(FIXING_PREFIX) {
            return Err(crate::Error::Validation(format!(
                "Cannot bump historical fixing identifier '{price_id}' via scalar scratch bump"
            )));
        }
        if !multiplier.is_finite() || multiplier <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "price multiplier must be finite and strictly positive, got {multiplier}"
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
    /// * `vol_surface_id` - Identifier of the [`VolSurface`] to shock.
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
        let id = CurveId::from(vol_surface_id);
        let previous = self.bump_surface(&id, operation, bump)?;
        Ok(self.allocate_scratch_token(ScratchBumpState::Surface { id, previous }))
    }

    /// Replace one volatility surface with its bumped version and return the original.
    ///
    /// An error leaves the context unchanged.
    fn bump_surface(
        &mut self,
        id: &CurveId,
        operation: &str,
        bump: impl FnOnce(&VolSurface) -> Result<VolSurface>,
    ) -> Result<Arc<VolSurface>> {
        if let Some(err) = self.unsupported_vol_surface_bump_error(id.as_str(), operation) {
            return Err(err);
        }
        let previous = self.get_surface(id.as_str())?;
        let bumped = Arc::new(bump(&previous)?);
        super::market_context::opt_map_mut(&mut self.surfaces).insert(id.clone(), bumped);
        Ok(previous)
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
        // Snapshot the credit-index map only when this curve feeds one, so the
        // common rates bump never clones it.
        let previous_credit_indices = self
            .curve_affects_credit_indices(curve_id)
            .then(|| self.credit_indices.clone());
        let (previous, was_overlay_insert) = self.bump_curve(curve_id, spec, None)?;
        if previous_credit_indices.is_some()
            && let Err(err) = self.rebind_all_credit_indices()
        {
            self.restore_curve(curve_id, previous, was_overlay_insert);
            return Err(err);
        }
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
                self.restore_curve(&id, previous, was_overlay_insert);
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
    /// - Curve, surface, scalar and series bumps (via [`MarketBump::Target`], for every
    ///   [`MarketDataTarget`] kind)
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
                MarketBump::Target { target, spec } => match target {
                    MarketDataTarget::DiscountCurve(_)
                    | MarketDataTarget::ForwardCurve(_)
                    | MarketDataTarget::ParametricCurve(_)
                    | MarketDataTarget::HazardCurve(_)
                    | MarketDataTarget::InflationCurve(_)
                    | MarketDataTarget::PriceCurve(_)
                    | MarketDataTarget::VolIndexCurve(_)
                    | MarketDataTarget::BaseCorrelation(_) => {
                        needs_credit_rebind |= ctx.bump_typed_curve(&target, spec)?;
                    }
                    MarketDataTarget::VolSurface(id) => {
                        ctx.bump_surface(&id, "volatility surface bump", |surface| {
                            surface.apply_bump(spec)
                        })?;
                    }
                    MarketDataTarget::PriceScalar(id) => {
                        ctx.apply_typed_scalar_bump(id, spec, true)?;
                    }
                    MarketDataTarget::UnitlessScalar(id) => {
                        ctx.apply_typed_scalar_bump(id, spec, false)?;
                    }
                    MarketDataTarget::Series(id) => {
                        if id.as_str().starts_with(FIXING_PREFIX) {
                            return Err(crate::Error::Validation(format!(
                                "Cannot bump historical fixing series '{id}'"
                            )));
                        }
                        let bumped = ctx.get_series(id.as_str())?.apply_bump(spec)?;
                        super::market_context::opt_map_mut(&mut ctx.series).insert(id, bumped);
                    }
                },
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
                    // `None` filters mean "all buckets".
                    ctx.bump_surface(&vol_surface_id, "volatility bucket bump", |surface| {
                        surface.apply_bucket_bump(
                            expiries.as_deref(),
                            secondary_values.as_deref(),
                            BumpSpec::multiplier(factor),
                        )
                    })?;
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

    /// Bump one stored curve and refresh the overnight curve linked to it.
    ///
    /// `expected` rejects a stored curve of another kind; its id is not read.
    /// Returns the original curve and whether the bump added a `curve_overlay`
    /// entry; [`Self::restore_curve`] takes both. Dependent credit indices are
    /// left to the caller. An error leaves the context unchanged.
    fn bump_curve(
        &mut self,
        id: &CurveId,
        spec: BumpSpec,
        expected: Option<&MarketDataTarget>,
    ) -> Result<(CurveStorage, bool)> {
        if self.is_overnight_alias(id) {
            return Err(crate::Error::Validation(format!(
                "shock the source discount curve of linked overnight projection {id}"
            )));
        }
        let previous = self
            .get_curve_opt(id.as_str())
            .ok_or_else(|| crate::InputError::NotFound { id: id.to_string() })?
            .clone();
        if let Some(expected) = expected {
            let actual = previous.target();
            if std::mem::discriminant(&actual) != std::mem::discriminant(expected) {
                return Err(crate::Error::Validation(format!(
                    "MarketBump target '{id}' expected {}, found {}",
                    expected.kind_name(),
                    actual.kind_name()
                )));
            }
        }
        let mut bumped = previous.clone();
        bumped.apply_bump_preserving_id(spec)?;
        let was_overlay_insert = self.replace_existing_curve(id.clone(), bumped);
        self.refresh_overnight_projection(id);
        Ok((previous, was_overlay_insert))
    }

    /// Undo one [`Self::bump_curve`].
    fn restore_curve(&mut self, id: &CurveId, previous: CurveStorage, was_overlay_insert: bool) {
        match self.curve_overlay_pos(id.as_str()) {
            Some(pos) if was_overlay_insert => {
                let overlay = self.curve_overlay_mut();
                overlay.swap_remove(pos);
                if overlay.is_empty() {
                    self.curve_overlay = None;
                }
            }
            Some(pos) => self.curve_overlay_mut()[pos].1 = previous,
            None => {
                self.materialize_curves_mut().insert(id.clone(), previous);
            }
        }
        self.refresh_overnight_projection(id);
    }

    /// Replace the stored curve `id` and return whether that added a
    /// `curve_overlay` entry.
    ///
    /// A few replacements go to the overlay so that a `curves` map shared with
    /// another context is not copied.
    pub(super) fn replace_existing_curve(&mut self, id: CurveId, storage: CurveStorage) -> bool {
        if let Some(pos) = self.curve_overlay_pos(id.as_str()) {
            self.curve_overlay_mut()[pos].1 = storage;
            return false;
        }
        let curves_shared = self
            .curves
            .as_ref()
            .is_some_and(|arc| Arc::strong_count(arc) > 1);
        if curves_shared && self.curve_overlay_len() < super::market_context::CURVE_OVERLAY_CAPACITY
        {
            self.curve_overlay_mut().push((id, storage));
            return true;
        }
        #[cfg(test)]
        super::context_bump_work::record_curves_make_mut(self, id.as_str());
        self.materialize_curves_mut().insert(id, storage);
        false
    }

    /// Bump the curve named by `target` and return whether credit indices use it.
    fn bump_typed_curve(&mut self, target: &MarketDataTarget, spec: BumpSpec) -> Result<bool> {
        self.bump_curve(target.id(), spec, Some(target))?;
        Ok(self.curve_affects_credit_indices(target.id()))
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
                "MarketBump target '{id}' expected Price scalar, found Unitless"
            )));
        }
        if !expect_price && original.is_price() {
            return Err(crate::Error::Validation(format!(
                "MarketBump target '{id}' expected Unitless scalar, found Price"
            )));
        }
        let bumped = original.apply_bump(spec)?;
        super::market_context::opt_map_mut(&mut self.prices).insert(id, bumped);
        Ok(())
    }
}
