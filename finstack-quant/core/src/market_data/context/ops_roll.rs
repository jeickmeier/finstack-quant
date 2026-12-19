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
    use crate::dates::DayCount;
    use crate::market_data::term_structures::DiscountCurve;
    use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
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
