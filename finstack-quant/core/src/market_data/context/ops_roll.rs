//! Forward/horizon conditioning helpers for [`MarketContext`].
//!
//! These methods re-anchor term structures to an explicit `reference_date`
//! while preserving source timelines for curves conditioned forward or backward
//! (`DiscountCurve`, `ForwardCurve`, `HazardCurve`, `ParametricCurve`) and
//! keeping frozen curves (`InflationCurve`, `PriceCurve`,
//! `BaseCorrelationCurve`) on their original anchors. Vol surfaces, FX spot
//! rates, scalars, and historical fixings remain unchanged.

use crate::FxHashMap;
use std::sync::Arc;

use super::MarketContext;
use crate::dates::{Date, VolatilityClock};

impl MarketContext {
    /// Condition all term structures in this context to `reference_date`.
    ///
    /// Conditioning builds a private candidate `MarketContext` and only returns
    /// it once all curve conditioning and credit-index rebinding succeed:
    /// - `DiscountCurve`, `ForwardCurve`, `HazardCurve`, and `ParametricCurve`
    ///   re-anchor to `reference_date` while retaining their source coordinates
    ///   and continuous shocks.
    /// - `InflationCurve`, `PriceCurve`, and
    ///   `BaseCorrelationCurve` remain frozen on their original clocks and
    ///   levels after validating day-count reachability where applicable.
    /// - Vol surfaces, FX matrices, scalars, series, inflation indices,
    ///   dividends, collateral, and hierarchy metadata remain unchanged.
    ///
    /// # Arguments
    ///
    /// * `reference_date` - Target valuation anchor date for conditioned curves.
    ///
    /// # Returns
    ///
    /// A new `MarketContext` with all curves conditioned to `reference_date`
    /// and dependent credit indices rebound.
    ///
    /// # Errors
    ///
    /// Returns an error if any curve rejects `reference_date`, day-count
    /// calculation fails, normalization fails (for example under
    /// `ExtrapolationPolicy::None`), or any dependent credit index fails to
    /// rebind against the conditioned curves.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::term_structures::DiscountCurve;
    /// use time::macros::date;
    /// # fn main() -> finstack_quant_core::Result<()> {
    ///
    /// let base_date = date!(2025 - 01 - 01);
    /// let curve = DiscountCurve::builder("USD_OIS")
    ///     .base_date(base_date)
    ///     .knots(vec![(1.0, 0.98), (2.0, 0.96), (5.0, 0.90)])
    ///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
    ///     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
    ///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
    ///     .build()?;
    ///
    /// let ctx = MarketContext::new().insert(curve).expect("insert market curve");
    ///
    /// // Condition 6 months forward.
    /// let conditioned_ctx = ctx.condition(date!(2025 - 07 - 02))?;
    /// # let _ = conditioned_ctx;
    /// # Ok(())
    /// # }
    /// ```
    pub fn condition(&self, reference_date: crate::dates::Date) -> crate::Result<Self> {
        self.condition_with(reference_date, |storage| {
            storage.condition_storage(reference_date)
        })
    }

    /// Condition all term structures in this context forward from `from_date` to `reference_date`.
    ///
    /// Curves whose source base date lies strictly after `from_date` and after
    /// `reference_date` (for example settlement-dated curves in a trade-dated
    /// snapshot) remain unconditioned at their source base date instead of
    /// failing backward conditioning. Backward rolls (`reference_date < from_date`)
    /// and rolls backward from an already-reached base date continue to return
    /// an error.
    ///
    /// # Arguments
    ///
    /// * `from_date` - Opening valuation date from which the forward roll starts.
    /// * `reference_date` - Target valuation anchor date, on or after `from_date`.
    ///
    /// # Returns
    ///
    /// A new `MarketContext` with reachable curves conditioned to
    /// `reference_date`, future-based curves retained on their source anchors,
    /// and dependent credit indices rebound.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `reference_date < from_date`, if any curve
    /// rejects `reference_date`, or if credit-index rebinding fails.
    pub fn condition_from(
        &self,
        from_date: crate::dates::Date,
        reference_date: crate::dates::Date,
    ) -> crate::Result<Self> {
        if reference_date < from_date {
            return Err(crate::Error::Validation(format!(
                "MarketContext::condition_from requires reference_date ({reference_date}) on or after from_date ({from_date})"
            )));
        }
        self.condition_with(reference_date, |storage| {
            storage.condition_storage_from(from_date, reference_date)
        })
    }

    /// Re-anchor every volatility clock that starts on `from_date` to `to_date`.
    ///
    /// Covers strike surfaces, volatility cubes and FX delta surfaces. The
    /// quotes, expiry axes, day count and calendar context stay unchanged, so a
    /// quoted expiry keeps its distance from the clock's reference date. A clock
    /// anchored on any other date and an object without a clock are left alone.
    ///
    /// # Arguments
    ///
    /// * `from_date` - Reference date a clock must hold to be re-anchored,
    ///   normally the opening valuation date.
    /// * `to_date` - New reference date, normally the rolled valuation date.
    ///
    /// # Errors
    ///
    /// Returns the clock's construction error when its day count and context do
    /// not accept `to_date`; the context is then unchanged.
    pub fn roll_volatility_clocks(&mut self, from_date: Date, to_date: Date) -> crate::Result<()> {
        let roll = |clock: Option<&VolatilityClock>| {
            clock
                .filter(|clock| clock.get_reference_date() == from_date)
                .map(|clock| {
                    VolatilityClock::new(
                        to_date,
                        clock.get_day_count(),
                        clock.get_context().clone(),
                    )
                })
                .transpose()
        };
        let mut surfaces = Vec::new();
        for (_, surface) in self.surfaces_iter() {
            if let Some(clock) = roll(surface.expiry_clock())? {
                surfaces.push(surface.as_ref().clone().with_expiry_clock(clock));
            }
        }
        let mut cubes = Vec::new();
        for (_, cube) in self.vol_cubes_iter() {
            if let Some(clock) = roll(cube.expiry_clock())? {
                cubes.push(cube.as_ref().clone().with_expiry_clock(clock));
            }
        }
        let mut fx_surfaces = Vec::new();
        for (_, surface) in self.fx_delta_vol_surfaces_iter() {
            if let Some(clock) = roll(surface.expiry_clock())? {
                fx_surfaces.push(surface.as_ref().clone().with_expiry_clock(clock));
            }
        }
        for surface in surfaces {
            self.insert_surface_mut(surface);
        }
        for cube in cubes {
            self.insert_vol_cube_mut(cube);
        }
        for surface in fx_surfaces {
            self.insert_fx_delta_vol_surface_mut(surface);
        }
        Ok(())
    }

    fn condition_with(
        &self,
        reference_date: crate::dates::Date,
        condition_one: impl Fn(&super::CurveStorage) -> crate::Result<super::CurveStorage>,
    ) -> crate::Result<Self> {
        let curve_count = self.curves_len();
        tracing::debug!(
            %reference_date,
            curve_count,
            credit_index_count = self.credit_indices.as_ref().map_or(0, |m| m.len()),
            "conditioning MarketContext"
        );
        let conditioned_curves = if curve_count == 0 {
            None
        } else {
            let mut map = FxHashMap::with_capacity_and_hasher(curve_count, Default::default());
            for (id, storage) in self.iter_curves() {
                // Linked forwards are rebuilt below from their conditioned source.
                if storage.forward().is_some() && self.is_overnight_alias(id) {
                    continue;
                }
                let conditioned_storage = condition_one(storage)?;
                map.insert(id.clone(), conditioned_storage);
            }
            Some(Arc::new(map))
        };

        let mut new_ctx = self.clone_without_curves();
        new_ctx.curves = conditioned_curves;

        for source in self.overnight_projections.keys() {
            new_ctx.refresh_overnight_projection(source);
        }
        new_ctx.rebind_all_credit_indices()?;

        Ok(new_ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;
    use crate::dates::{DayCount, DayCountContextState};
    use crate::market_data::surfaces::{
        FxDeltaVolSurface, FxDeltaVolSurfaceParams, SabrParameterData, VolCube, VolQuoteType,
        VolSurface, VolSurfaceAxis,
    };
    use crate::market_data::term_structures::DiscountCurve;
    use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
    use crate::money::fx::CurrencyPair;
    use time::macros::date;

    fn curve_at(id: &str, base: crate::dates::Date) -> DiscountCurve {
        DiscountCurve::builder(id)
            .base_date(base)
            .knots(vec![(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve")
    }

    /// Clocks of a strike surface, a volatility cube and an FX delta surface.
    type Clocks = [Option<VolatilityClock>; 3];

    /// Insert one volatility object of each kind under `id`.
    fn insert_vol_objects(market: &mut MarketContext, id: &str, clocks: Clocks) {
        let mut surface = VolSurface::flat(
            id,
            0.20,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal,
        )
        .expect("surface");
        let node = SabrParameterData::new(0.03, 0.5, 0.3, -0.2, None).expect("SABR node");
        let mut cube = VolCube::from_grid(id, &[1.0], &[5.0], &[node], &[0.03]).expect("cube");
        let [surface_clock, cube_clock, fx_clock] = clocks;
        if let Some(clock) = surface_clock {
            surface = surface.with_expiry_clock(clock);
        }
        if let Some(clock) = cube_clock {
            cube = cube.with_expiry_clock(clock);
        }
        let fx_surface = FxDeltaVolSurface::from_params(FxDeltaVolSurfaceParams {
            id: id.into(),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).expect("pair"),
            expiries: vec![1.0],
            atm_vols: vec![0.09],
            rr_25d: vec![0.015],
            bf_25d: vec![0.007],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: fx_clock,
        })
        .expect("FX surface");
        market.insert_surface_mut(surface);
        market.insert_vol_cube_mut(cube);
        market.insert_fx_delta_vol_surface_mut(fx_surface);
    }

    fn clocks(market: &MarketContext, id: &str) -> Clocks {
        let surface = market.get_surface(id).expect("surface");
        let cube = market.get_vol_cube(id).expect("cube");
        let fx_surface = market.get_fx_delta_vol_surface(id).expect("FX surface");
        [
            surface.expiry_clock().cloned(),
            cube.expiry_clock().cloned(),
            fx_surface.expiry_clock().cloned(),
        ]
    }

    fn act365f_clocks(reference: Date) -> Clocks {
        let clock = VolatilityClock::new(
            reference,
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("clock");
        [Some(clock.clone()), Some(clock.clone()), Some(clock)]
    }

    #[test]
    fn roll_volatility_clocks_moves_only_clocks_on_the_opening_date() {
        let opening = date!(2026 - 05 - 01);
        let rolled = date!(2026 - 06 - 01);
        let other = date!(2026 - 04 - 01);
        let mut market = MarketContext::new();
        insert_vol_objects(&mut market, "OPENING", act365f_clocks(opening));
        insert_vol_objects(&mut market, "OTHER", act365f_clocks(other));
        insert_vol_objects(&mut market, "UNDATED", [None, None, None]);

        market
            .roll_volatility_clocks(opening, rolled)
            .expect("roll clocks");

        assert_eq!(clocks(&market, "OPENING"), act365f_clocks(rolled));
        assert_eq!(clocks(&market, "OTHER"), act365f_clocks(other));
        assert_eq!(clocks(&market, "UNDATED"), [None, None, None]);
    }

    #[test]
    fn roll_volatility_clocks_changes_nothing_when_one_clock_rejects_the_date() {
        let opening = date!(2026 - 05 - 01);
        let rolled = date!(2026 - 06 - 01);
        // ACT/365L needs a coupon period that contains the reference date; this
        // one contains the opening date and ends before the rolled date.
        let coupon_period = (date!(2026 - 04 - 15), date!(2026 - 05 - 15));
        let context = DayCountContextState::new(None, None, None, Some(coupon_period), None)
            .expect("coupon context");
        let coupon_clock =
            VolatilityClock::new(opening, DayCount::Act365L, context).expect("coupon clock");

        // Each kind of object rejects the date in turn, so the objects handled
        // before it could already have moved.
        for rejecting in 0..3 {
            let mut original = act365f_clocks(opening);
            original[rejecting] = Some(coupon_clock.clone());
            let mut market = MarketContext::new();
            insert_vol_objects(&mut market, "VOL", original.clone());

            market
                .roll_volatility_clocks(opening, rolled)
                .expect_err("the coupon clock is undefined on the rolled date");

            assert_eq!(clocks(&market, "VOL"), original);
        }
    }

    #[test]
    fn condition_from_handles_forward_settlement_dated_and_backward_rolls() {
        let trade = date!(2026 - 05 - 01);
        let settle = date!(2026 - 05 - 05);
        let short = date!(2026 - 05 - 02);
        let long = date!(2026 - 06 - 01);
        let ctx = MarketContext::new()
            .insert(curve_at("USD-DISC", settle))
            .expect("insert curve");

        // Normal forward roll from base date matches `condition`.
        let normal = ctx.condition_from(settle, long).expect("forward from base");
        let direct = ctx.condition(long).expect("direct condition");
        assert_eq!(
            normal.get_discount("USD-DISC").expect("curve").base_date(),
            direct.get_discount("USD-DISC").expect("curve").base_date()
        );

        // Short roll from trade date before settlement keeps curve unconditioned.
        let kept = ctx.condition_from(trade, short).expect("short roll");
        assert_eq!(
            kept.get_discount("USD-DISC").expect("curve").base_date(),
            settle
        );

        // Long roll from trade date crossing settlement conditions onto target date.
        let rolled = ctx.condition_from(trade, long).expect("long roll");
        assert_eq!(
            rolled.get_discount("USD-DISC").expect("curve").base_date(),
            long
        );

        // Backward rolls remain errors.
        assert!(ctx.condition_from(short, trade).is_err());
        assert!(ctx.condition_from(settle, short).is_err());
        assert!(ctx.condition(short).is_err());
    }
}
