//! Factor decomposition logic for P&L attribution.
//! Market factor manipulation for P&L attribution analysis.
//!
//! This module provides functions to selectively freeze and restore specific market
//! factors (curves, FX, volatility surfaces, scalars) while manipulating a
//! [`MarketContext`]. This is essential for attribution analysis, where we need to
//! isolate the impact of individual market moves on instrument valuations.
//!
//! # Architecture
//!
//! The module uses a **unified snapshot and restoration framework** based on bitflags
//! to eliminate code duplication. All market factors — curves, FX, volatility surfaces
//! and scalars — flow through a single pair of helpers:
//!
//! 1. **[`MarketRestoreFlags`]** - Bitflags specifying which market factor
//!    families to snapshot and restore
//! 2. **[`MarketSnapshot`]** - Unified container for curves, FX, surfaces, and scalars
//! 3. **[`MarketSnapshot::extract`]** / **[`MarketSnapshot::restore_market`]** - The
//!    canonical extract/restore entry points for every factor family
//!
//! # Semantics
//!
//! `restore_market` is **clone-and-overwrite**: the result starts as a full
//! clone of `current_market`, then each FLAGGED family is dropped and
//! replaced from the snapshot. Families the snapshot does not model — credit
//! indices (re-bound to the restored hazard curves), collateral CSA mappings,
//! hierarchy — always survive the restore unchanged. Market-held calibrated
//! models restore with their economic family: cap/floor Hull–White models
//! with `VOL`, Student-t tranche fits with `CORRELATION`.
//!
//! Every curve is owned by exactly one flag family. Attribution execution uses
//! the instrument's declared dependencies to assign scalar volatility to
//! `VOL`; the generic snapshot API uses the storage defaults below. Each
//! [`CurveStorage`] variant has one family:
//!
//! | `CurveStorage` variant | Flag family | Attribution factor |
//! |------------------------|-------------|--------------------|
//! | `Discount`             | `DISCOUNT`  | RatesCurves        |
//! | Derived overnight forward | `DISCOUNT` (with its source) | RatesCurves |
//! | Independent forward    | `FORWARD`   | RatesCurves        |
//! | `BasisSpread`          | `FORWARD`   | RatesCurves        |
//! | `Parametric`           | `FORWARD`   | RatesCurves        |
//! | `Hazard`               | `HAZARD`    | CreditCurves       |
//! | `Inflation`            | `INFLATION` | InflationCurves    |
//! | `BaseCorrelation`      | `CORRELATION` | Correlations     |
//! | `VolIndex`             | `VOL`       | Volatility         |
//! | `Price`                | `SCALARS`   | MarketScalars      |
//!
//! - **Curve families**: flagged curves are replaced from snapshot
//!   (drop-and-replace per family); unflagged curves are preserved from
//!   `current_market`. Credit indices are re-bound after a
//!   hazard/correlation restore so they resolve against the restored curves.
//! - **FX** (`FX` flag): if flagged, the snapshot's FX (possibly `None`) replaces the
//!   market's FX. If the snapshot's FX is `None` with the flag set, FX is cleared.
//!   If not flagged, FX is preserved from `current_market`.
//! - **Volatility** (`VOL` flag): if flagged, the snapshot's vol surfaces, SABR vol
//!   cubes, FX delta-quoted vol surfaces, volatility-index curves and declared
//!   scalar volatility replace the market's. Otherwise they are preserved.
//! - **Inflation** (`INFLATION` flag): inflation curves and published CPI indices
//!   restore together, regardless of their storage representation.
//! - **Scalars** (`SCALARS` flag): prices other than declared scalar volatility,
//!   non-fixing series, dividends and commodity price curves are replaced. So is a
//!   declared `FIXING:` series that records a price or an index level.
//!   CPI indices, rate fixings and scalar volatility retain their own factor roles.
//!
//! # See Also
//!
//! - [`crate::parallel`] - Parallel attribution using this module
//! - [`crate::waterfall`] - Waterfall attribution using this module

use crate::AttributionFactor;
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteModel, CurveStorage, MarketContext, RateFixingSnapshot, StudentTFit,
};
use finstack_quant_core::market_data::dividends::DividendSchedule;
use finstack_quant_core::market_data::fixings::{FIXING_PREFIX, fixing_series_id};
use finstack_quant_core::market_data::scalars::InflationIndex;
use finstack_quant_core::market_data::scalars::{MarketScalar, ScalarTimeSeries};
use finstack_quant_core::market_data::surfaces::{FxDeltaVolSurface, VolCube, VolSurface};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::market_data::term_structures::OvernightProjection;
use finstack_quant_core::market_data::term_structures::ParametricCurve;
use finstack_quant_core::market_data::term_structures::PriceCurve;
use finstack_quant_core::market_data::term_structures::PriceCurveKind;
use finstack_quant_core::money::fx::FxMatrix;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{FxHashMap, FxHashSet};
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::instruments::pricing::overnight_conventions::rate_index_conventions;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Flags indicating which market factor families to restore from snapshot vs. preserve
/// from market.
///
/// Covers all market factor families: curves, FX, volatility surfaces and scalars.
///
/// # Examples
///
/// ```
/// use finstack_quant_attribution::MarketRestoreFlags;
///
/// // Restore only discount curves
/// let flags = MarketRestoreFlags::DISCOUNT;
///
/// // Restore both discount and forward curves (rates)
/// let rates = MarketRestoreFlags::RATES;
/// assert_eq!(rates, MarketRestoreFlags::DISCOUNT | MarketRestoreFlags::FORWARD);
///
/// // Restore FX and volatility surfaces together
/// let fx_vol = MarketRestoreFlags::FX | MarketRestoreFlags::VOL;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MarketRestoreFlags(u16);

impl MarketRestoreFlags {
    const DISCOUNT_BIT: u16 = 1 << 0;
    const FORWARD_BIT: u16 = 1 << 1;
    const HAZARD_BIT: u16 = 1 << 2;
    const INFLATION_BIT: u16 = 1 << 3;
    const CORRELATION_BIT: u16 = 1 << 4;
    const FX_BIT: u16 = 1 << 5;
    const VOL_BIT: u16 = 1 << 6;
    const SCALARS_BIT: u16 = 1 << 7;
    const ALL_BITS: u16 = Self::DISCOUNT_BIT
        | Self::FORWARD_BIT
        | Self::HAZARD_BIT
        | Self::INFLATION_BIT
        | Self::CORRELATION_BIT
        | Self::FX_BIT
        | Self::VOL_BIT
        | Self::SCALARS_BIT;

    /// Restore discount sources and all of their derived overnight projections.
    pub const DISCOUNT: Self = Self(Self::DISCOUNT_BIT);

    /// Restore independent forward curves and benchmark rate fixings.
    ///
    /// Basis-spread and parametric (Nelson-Siegel) curves are rate
    /// projection term structures, so they restore with this family too.
    pub const FORWARD: Self = Self(Self::FORWARD_BIT);

    /// Restore hazard curves from snapshot
    pub const HAZARD: Self = Self(Self::HAZARD_BIT);

    /// Restore inflation curves and published CPI indices from snapshot.
    pub const INFLATION: Self = Self(Self::INFLATION_BIT);

    /// Restore base correlation curves from snapshot
    pub const CORRELATION: Self = Self(Self::CORRELATION_BIT);

    /// Restore FX matrix from snapshot.
    ///
    /// If the snapshot has `fx = None`, this flag intentionally clears FX from
    /// the restored market instead of preserving the current market's FX.
    pub const FX: Self = Self(Self::FX_BIT);

    /// Restore volatility surfaces, SABR cubes, FX delta-quoted surfaces,
    /// volatility-index curves, and declared scalar volatility from snapshot.
    pub const VOL: Self = Self(Self::VOL_BIT);

    /// Restore non-volatility prices, non-fixing series, dividend schedules and
    /// commodity price curves. Members of this family absent from the snapshot
    /// are dropped. Published CPI indices and declared scalar volatility belong
    /// to `INFLATION` and `VOL`, respectively.
    pub const SCALARS: Self = Self(Self::SCALARS_BIT);

    /// Convenience combination: restore both discount and forward curves (rates family)
    pub const RATES: Self = Self(Self::DISCOUNT_BIT | Self::FORWARD_BIT);

    /// Returns flags with all market factor families enabled.
    #[inline]
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Returns flags with no factor families enabled.
    #[inline]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// These flags without the families in `other`.
    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Returns true if the specified flags are all set.
    #[inline]
    pub const fn contains(&self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Market family restored for one attribution factor.
    ///
    /// Carry and model parameters are not market restores and map to `None`.
    pub(crate) const fn for_factor(factor: &AttributionFactor) -> Option<Self> {
        match factor {
            AttributionFactor::Carry | AttributionFactor::ModelParameters => None,
            AttributionFactor::RatesCurves => Some(Self::RATES),
            AttributionFactor::CreditCurves => Some(Self::HAZARD),
            AttributionFactor::InflationCurves => Some(Self::INFLATION),
            AttributionFactor::Correlations => Some(Self::CORRELATION),
            AttributionFactor::Fx => Some(Self::FX),
            AttributionFactor::Volatility => Some(Self::VOL),
            AttributionFactor::MarketScalars => Some(Self::SCALARS),
        }
    }
}

impl std::ops::BitOr for MarketRestoreFlags {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

/// Unified market snapshot that can hold any combination of factor families.
///
/// Holds curves, FX, volatility surfaces, and market scalars. Extract only the
/// families whose flags are set via [`MarketSnapshot::extract`]; the remaining
/// fields stay empty/`None`.
#[derive(Clone, Default)]
pub struct MarketSnapshot {
    /// Discount curves indexed by curve ID
    pub discount_curves: FxHashMap<CurveId, Arc<DiscountCurve>>,
    /// Overnight benchmark roles keyed by discount source, captured for either rates family.
    ///
    /// A `DISCOUNT` restore installs exactly these roles on the restored discount
    /// curves. A snapshot built by hand must copy them from its market
    /// ([`MarketContext::get_overnight_projections`]): left empty, the restore
    /// removes every derived projection, and fails for a discount curve whose
    /// calibration recipe declares one.
    pub overnight_projections: BTreeMap<CurveId, OvernightProjection>,
    /// IDs of the independent forward and parametric curves in a `DISCOUNT`-only
    /// snapshot (their curves are not captured).
    ///
    /// Used only to refuse a split restore in which one of these IDs is a
    /// derived projection in the target market. [`MarketSnapshot::extract`]
    /// fills it; a hand-built snapshot may leave it empty, which skips that check.
    pub independent_forward_ids: FxHashSet<CurveId>,
    /// Independent forward curves indexed by curve ID
    pub forward_curves: FxHashMap<CurveId, Arc<ForwardCurve>>,
    /// Hazard curves indexed by curve ID
    pub hazard_curves: FxHashMap<CurveId, Arc<HazardCurve>>,
    /// Inflation curves indexed by curve ID
    pub inflation_curves: FxHashMap<CurveId, Arc<InflationCurve>>,
    /// Base correlation curves indexed by curve ID
    pub base_correlation_curves: FxHashMap<CurveId, Arc<BaseCorrelationCurve>>,
    /// Parametric (Nelson-Siegel) curves indexed by curve ID (populated with
    /// the `FORWARD` flag — rates family).
    pub parametric_curves: FxHashMap<CurveId, Arc<ParametricCurve>>,
    /// Volatility-index curves indexed by curve ID (populated when the `VOL`
    /// flag is set).
    pub vol_index_curves: FxHashMap<CurveId, Arc<PriceCurve>>,
    /// Commodity/price curves indexed by curve ID (populated when the
    /// `SCALARS` flag is set).
    pub price_curves: FxHashMap<CurveId, Arc<PriceCurve>>,
    /// FX matrix (populated when the `FX` flag is set during extract).
    ///
    /// `None` is a meaningful value on restore: with `FX` flagged it clears FX
    /// from the target market.
    pub fx: Option<Arc<FxMatrix>>,
    /// Volatility surfaces (populated when the `VOL` flag is set during extract).
    pub surfaces: FxHashMap<CurveId, Arc<VolSurface>>,
    /// SABR volatility cubes (populated when the `VOL` flag is set during extract).
    pub vol_cubes: FxHashMap<CurveId, Arc<VolCube>>,
    /// FX delta-quoted volatility surfaces (populated when the `VOL` flag is set).
    pub fx_delta_vol_surfaces: FxHashMap<CurveId, Arc<FxDeltaVolSurface>>,
    /// Market-held cap/floor Hull–White calibrations (populated when the `VOL`
    /// flag is set): their volatility is a volatility input.
    pub cap_floor_hw1f_models: Vec<CapFloorHullWhiteModel>,
    /// Market-held Student-t tranche fits (populated when the `CORRELATION`
    /// flag is set): their degrees of freedom and correlation are dependence
    /// inputs.
    pub student_t_fits: Vec<StudentTFit>,
    /// Declared volatility IDs that do not also identify their underlying spot.
    /// Retained even when absent from the snapshot to preserve removal semantics.
    pub volatility_scalar_ids: Vec<CurveId>,
    /// Scalar volatility quotes (populated when the `VOL` flag is set).
    pub volatility_scalars: FxHashMap<CurveId, MarketScalar>,
    /// Market scalar prices excluding declared volatility (populated with `SCALARS`).
    pub prices: FxHashMap<CurveId, MarketScalar>,
    /// Declared `FIXING:` series that record a price or an index level instead
    /// of a rate. They restore with `SCALARS`, as the quote they record does.
    pub price_fixing_ids: Vec<CurveId>,
    /// Scalar time series excluding rate fixings (populated when the
    /// `SCALARS` flag is set). `FIXING:`-prefixed series belong to the rates
    /// family — see [`Self::rate_fixings`] — except [`Self::price_fixing_ids`].
    pub series: FxHashMap<CurveId, ScalarTimeSeries>,
    /// Exact benchmark observations and their dated publication cutoffs. Both
    /// restore with forward curves so a newly published reset contributes to rates.
    pub rate_fixings: RateFixingSnapshot,
    /// Published inflation indices (populated when the `INFLATION` flag is set).
    pub inflation_indices: FxHashMap<CurveId, Arc<InflationIndex>>,
    /// Dividend schedules (populated when the `SCALARS` flag is set)
    pub dividends: FxHashMap<CurveId, Arc<DividendSchedule>>,
}

impl MarketSnapshot {
    /// True when any family selected by `flags` holds data in this snapshot.
    pub(crate) fn has_data(&self, flags: MarketRestoreFlags) -> bool {
        let selected = |flag| flags.contains(flag);
        (selected(MarketRestoreFlags::DISCOUNT) && !self.discount_curves.is_empty())
            || (selected(MarketRestoreFlags::FORWARD)
                && (!self.forward_curves.is_empty()
                    || !self.parametric_curves.is_empty()
                    || !self.rate_fixings.is_empty()))
            || (selected(MarketRestoreFlags::HAZARD) && !self.hazard_curves.is_empty())
            || (selected(MarketRestoreFlags::INFLATION)
                && (!self.inflation_curves.is_empty() || !self.inflation_indices.is_empty()))
            || (selected(MarketRestoreFlags::CORRELATION)
                && (!self.base_correlation_curves.is_empty() || !self.student_t_fits.is_empty()))
            || (selected(MarketRestoreFlags::FX) && self.fx.is_some())
            || (selected(MarketRestoreFlags::VOL)
                && (!self.surfaces.is_empty()
                    || !self.vol_cubes.is_empty()
                    || !self.fx_delta_vol_surfaces.is_empty()
                    || !self.vol_index_curves.is_empty()
                    || !self.cap_floor_hw1f_models.is_empty()
                    || !self.volatility_scalars.is_empty()))
            || (selected(MarketRestoreFlags::SCALARS)
                && (!self.prices.is_empty()
                    || !self.series.is_empty()
                    || !self.dividends.is_empty()
                    || !self.price_curves.is_empty()))
    }

    /// Extract factor families from a market context based on which flags are set.
    ///
    /// Only the families corresponding to set flags are populated into the snapshot;
    /// other fields remain empty (or `None` for FX).
    ///
    /// # Arguments
    ///
    /// * `market` - Market context providing curves, surfaces, and fixing data for pricing
    /// * `flags` - Feature flags controlling optional attribution components.
    pub fn extract(market: &MarketContext, flags: MarketRestoreFlags) -> Self {
        Self::extract_with_dependencies(market, flags, &MarketDependencies::new())
    }

    /// Extract economic factor families using the instrument's declared input roles.
    pub(crate) fn extract_with_dependencies(
        market: &MarketContext,
        flags: MarketRestoreFlags,
        dependencies: &MarketDependencies,
    ) -> Self {
        let volatility_scalar_ids = dependencies
            .volatility_dependencies
            .iter()
            .filter(|dependency| {
                dependency.spot_id.as_ref().is_none_or(|underlying| {
                    underlying.as_str() != dependency.vol_surface_id.as_str()
                })
            })
            .map(|dependency| dependency.vol_surface_id.clone())
            .collect();
        let mut snapshot = Self {
            volatility_scalar_ids,
            price_fixing_ids: price_fixing_ids(dependencies),
            ..Self::default()
        };

        let discount = flags.contains(MarketRestoreFlags::DISCOUNT);
        let forward = flags.contains(MarketRestoreFlags::FORWARD);
        if discount || forward {
            snapshot.overnight_projections = market.get_overnight_projections().clone();
        }
        let extract_curves = discount
            || forward
            || flags.contains(MarketRestoreFlags::HAZARD)
            || flags.contains(MarketRestoreFlags::INFLATION)
            || flags.contains(MarketRestoreFlags::CORRELATION)
            || flags.contains(MarketRestoreFlags::VOL)
            || flags.contains(MarketRestoreFlags::SCALARS);
        if extract_curves {
            for (curve_id, storage) in market.iter_curves() {
                if (discount || forward)
                    && matches!(
                        storage,
                        CurveStorage::Forward(_) | CurveStorage::Parametric(_)
                    )
                {
                    if market.get_overnight_projection_source(curve_id).is_some() {
                        continue;
                    }
                    if discount && !forward {
                        snapshot.independent_forward_ids.insert(curve_id.clone());
                    }
                }
                match storage {
                    CurveStorage::Discount(curve)
                        if flags.contains(MarketRestoreFlags::DISCOUNT) =>
                    {
                        snapshot
                            .discount_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Forward(curve) if flags.contains(MarketRestoreFlags::FORWARD) => {
                        snapshot
                            .forward_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Parametric(curve)
                        if flags.contains(MarketRestoreFlags::FORWARD) =>
                    {
                        snapshot
                            .parametric_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Hazard(curve) if flags.contains(MarketRestoreFlags::HAZARD) => {
                        snapshot
                            .hazard_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Inflation(curve)
                        if flags.contains(MarketRestoreFlags::INFLATION) =>
                    {
                        snapshot
                            .inflation_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::BaseCorrelation(curve)
                        if flags.contains(MarketRestoreFlags::CORRELATION) =>
                    {
                        snapshot
                            .base_correlation_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Price(curve)
                        if curve.kind() == PriceCurveKind::VolIndex
                            && flags.contains(MarketRestoreFlags::VOL) =>
                    {
                        snapshot
                            .vol_index_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    CurveStorage::Price(curve)
                        if curve.kind() == PriceCurveKind::Price
                            && flags.contains(MarketRestoreFlags::SCALARS) =>
                    {
                        snapshot
                            .price_curves
                            .insert(curve_id.clone(), Arc::clone(curve));
                    }
                    _ => {}
                }
            }
        }

        if flags.contains(MarketRestoreFlags::FX) {
            snapshot.fx = market.fx().cloned();
        }

        if flags.contains(MarketRestoreFlags::VOL) {
            snapshot.surfaces = market
                .surfaces_iter()
                .map(|(k, v)| (k.clone(), Arc::clone(v)))
                .collect();
            snapshot.vol_cubes = market
                .vol_cubes_iter()
                .map(|(k, v)| (k.clone(), Arc::clone(v)))
                .collect();
            snapshot.fx_delta_vol_surfaces = market
                .fx_delta_vol_surfaces_iter()
                .map(|(k, v)| (k.clone(), Arc::clone(v)))
                .collect();
            snapshot.volatility_scalars = market
                .prices()
                .filter(|(id, _)| snapshot.volatility_scalar_ids.contains(id))
                .map(|(id, value)| (id.clone(), value.clone()))
                .collect();
        }

        if flags.contains(MarketRestoreFlags::INFLATION) {
            snapshot.inflation_indices = market
                .inflation_indices_iter()
                .map(|(id, index)| (id.clone(), Arc::clone(index)))
                .collect();
        }

        if flags.contains(MarketRestoreFlags::FORWARD) {
            snapshot.rate_fixings = market.get_rate_fixings();
        }

        if flags.contains(MarketRestoreFlags::SCALARS) {
            snapshot.prices = market
                .prices()
                .filter(|(id, _)| !snapshot.volatility_scalar_ids.contains(id))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            snapshot.series = market
                .series_iter()
                .filter(|(k, _)| {
                    !k.as_str().starts_with(FIXING_PREFIX) || snapshot.price_fixing_ids.contains(k)
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            snapshot.dividends = market
                .dividends_iter()
                .map(|(k, v)| (k.clone(), Arc::clone(v)))
                .collect();
        }
        if flags.contains(MarketRestoreFlags::VOL) {
            snapshot.cap_floor_hw1f_models = market.cap_floor_hw1f_models().cloned().collect();
        }
        if flags.contains(MarketRestoreFlags::CORRELATION) {
            snapshot.student_t_fits = market.student_t_fits().cloned().collect();
        }

        snapshot
    }

    /// The projection ID a split rates restore would move between economic owners.
    ///
    /// Returns `None` when `flags` restore both rate families or neither, or when
    /// no projection is derived from a discount curve in one market and
    /// independent in the other.
    pub(crate) fn rate_ownership_conflict(
        &self,
        current: &MarketContext,
        flags: MarketRestoreFlags,
    ) -> Option<CurveId> {
        if flags.contains(MarketRestoreFlags::DISCOUNT)
            == flags.contains(MarketRestoreFlags::FORWARD)
        {
            return None;
        }
        self.overnight_projections
            .values()
            .map(|link| &link.projection_curve_id)
            .find(|id| {
                matches!(
                    current.curve(id),
                    Some(CurveStorage::Forward(_) | CurveStorage::Parametric(_))
                ) && current.get_overnight_projection_source(id).is_none()
            })
            .or_else(|| {
                current
                    .get_overnight_projections()
                    .values()
                    .map(|link| &link.projection_curve_id)
                    .find(|id| {
                        self.forward_curves.contains_key(*id)
                            || self.parametric_curves.contains_key(*id)
                            || self.independent_forward_ids.contains(*id)
                    })
            })
            .cloned()
    }

    /// Restore market by applying snapshot factors and preserving non-snapshot factors.
    ///
    /// Clone-and-overwrite: the result starts as a full clone of
    /// `current_market`, so stores the snapshot does not model are preserved.
    /// Credit-index references must remain valid in the restored market.
    ///
    /// - Each selected curve family takes its snapshot values. Discount sources own
    ///   their overnight projections. Independent forwards, parametric curves and fixings
    ///   restore with `FORWARD`. A change between linked and independent projection
    ///   requires `RATES` so both families can be replaced together.
    /// - **FX**: if flagged, replaced by `snapshot.fx` (which may be `None`,
    ///   clearing FX); otherwise preserved from `current_market`.
    /// - **Volatility**: if flagged, vol surfaces, SABR cubes, FX-delta
    ///   surfaces, vol-index curves and declared scalar volatility are replaced;
    ///   otherwise preserved from `current_market`.
    /// - **Inflation**: curves and published CPI indices are replaced together.
    /// - **Scalars**: non-volatility prices, non-fixing series, dividends and
    ///   price curves are replaced. Other scalar-store families are preserved.
    ///
    /// # Arguments
    ///
    /// * `current_market` - Market whose unflagged economic factors are preserved.
    /// * `snapshot` - Replacement factor values and declared input roles. A
    ///   missing value removes that input when its family is flagged, except
    ///   a curve a credit index still references, which keeps its current
    ///   state.
    /// * `restore_flags` - Economic families to replace from `snapshot`.
    /// # Errors
    ///
    /// Returns an error if inserting or retaining restored curves leaves a credit index with a
    /// dangling curve reference, a split rates restore crosses economic owners,
    /// a discount role conflicts with its calibration recipe, or volatility replacement fails.
    pub fn restore_market(
        current_market: &MarketContext,
        snapshot: &MarketSnapshot,
        restore_flags: MarketRestoreFlags,
    ) -> finstack_quant_core::Result<MarketContext> {
        if let Some(id) = snapshot.rate_ownership_conflict(current_market, restore_flags) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "projection {id} changed ownership between discount and forward families; restore combined RATES"
            )));
        }
        let mut new_market = current_market.clone();
        let restore_discounts = restore_flags.contains(MarketRestoreFlags::DISCOUNT);
        let restore_forwards = restore_flags.contains(MarketRestoreFlags::FORWARD);
        // Free old rate IDs together before installing changed roles. Other families,
        // including all credit-index dependencies, stay in place.
        if restore_discounts
            && current_market.get_overnight_projections() != &snapshot.overnight_projections
        {
            new_market.retain_curves_mut(|id, curve| match curve {
                CurveStorage::Discount(_) => false,
                CurveStorage::Forward(_) | CurveStorage::Parametric(_) => {
                    !restore_forwards
                        && current_market.get_overnight_projection_source(id).is_none()
                }
                _ => true,
            })?;
        }

        // Install replacements before removing obsolete curves: dependent
        // credit indices must never see a temporary hole in the curve map.
        if restore_flags.contains(MarketRestoreFlags::DISCOUNT) {
            for (source, curve) in &snapshot.discount_curves {
                new_market.insert_discount_with_projection(
                    Arc::clone(curve),
                    snapshot.overnight_projections.get(source).cloned(),
                )?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::FORWARD) {
            for curve in snapshot.forward_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
            for curve in snapshot.parametric_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::HAZARD) {
            for curve in snapshot.hazard_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::INFLATION) {
            for curve in snapshot.inflation_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::CORRELATION) {
            for curve in snapshot.base_correlation_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::VOL) {
            for curve in snapshot.vol_index_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::SCALARS) {
            for curve in snapshot.price_curves.values() {
                new_market.insert_mut(Arc::clone(curve))?;
            }
        }

        // Every variant belongs to exactly one factor family. Retention
        // atomically validates that dependent credit indices remain complete.
        let alias_ids: FxHashSet<_> = new_market
            .get_overnight_projections()
            .values()
            .map(|link| link.projection_curve_id.clone())
            .collect();
        // A member the opening snapshot lacks is removed, restoring the
        // opening state exactly, unless a credit index still references it:
        // that member exists only at T₁ and keeps its closing state rather
        // than failing the restore with a dangling index reference.
        let index_member = |id: &CurveId| current_market.is_credit_index_curve(id);
        new_market.retain_curves_mut(|id, curve| match curve {
            CurveStorage::Discount(_) => {
                !restore_flags.contains(MarketRestoreFlags::DISCOUNT)
                    || snapshot.discount_curves.contains_key(id)
                    || index_member(id)
            }
            CurveStorage::Forward(_) if alias_ids.contains(id) => true,
            CurveStorage::Forward(_) => {
                !restore_flags.contains(MarketRestoreFlags::FORWARD)
                    || snapshot.forward_curves.contains_key(id)
            }
            CurveStorage::Parametric(_) => {
                !restore_flags.contains(MarketRestoreFlags::FORWARD)
                    || snapshot.parametric_curves.contains_key(id)
            }
            CurveStorage::Hazard(_) => {
                !restore_flags.contains(MarketRestoreFlags::HAZARD)
                    || snapshot.hazard_curves.contains_key(id)
                    || index_member(id)
            }
            CurveStorage::Inflation(_) => {
                !restore_flags.contains(MarketRestoreFlags::INFLATION)
                    || snapshot.inflation_curves.contains_key(id)
            }
            CurveStorage::BaseCorrelation(_) => {
                !restore_flags.contains(MarketRestoreFlags::CORRELATION)
                    || snapshot.base_correlation_curves.contains_key(id)
                    || index_member(id)
            }
            CurveStorage::Price(curve) if curve.kind() == PriceCurveKind::VolIndex => {
                !restore_flags.contains(MarketRestoreFlags::VOL)
                    || snapshot.vol_index_curves.contains_key(id)
            }
            CurveStorage::Price(_) => {
                !restore_flags.contains(MarketRestoreFlags::SCALARS)
                    || snapshot.price_curves.contains_key(id)
            }
        })?;

        // --- FX ---
        if restore_flags.contains(MarketRestoreFlags::FX) {
            match &snapshot.fx {
                Some(fx) => {
                    new_market.insert_fx_mut(Arc::clone(fx));
                }
                None => {
                    new_market.clear_fx_mut();
                }
            }
        }

        // --- Volatility: surfaces, SABR cubes and FX-delta surfaces all
        // belong to the VOL family.
        if restore_flags.contains(MarketRestoreFlags::VOL) {
            new_market.replace_surfaces_mut(snapshot.surfaces.clone())?;
            new_market.replace_vol_cubes_mut(
                snapshot
                    .vol_cubes
                    .iter()
                    .map(|(k, v)| (k.clone(), Arc::clone(v))),
            )?;
            new_market.replace_fx_delta_vol_surfaces_mut(
                snapshot
                    .fx_delta_vol_surfaces
                    .iter()
                    .map(|(k, v)| (k.clone(), Arc::clone(v))),
            )?;
            new_market.clear_cap_floor_hw1f_models_mut();
            for model in &snapshot.cap_floor_hw1f_models {
                new_market.insert_cap_floor_hw1f_mut(model.clone())?;
            }
        }
        if restore_flags.contains(MarketRestoreFlags::CORRELATION) {
            new_market.clear_student_t_fits_mut();
            for fit in &snapshot.student_t_fits {
                new_market.insert_student_t_fit_mut(fit.clone())?;
            }
        }

        // --- Scalar stores: replace only the flagged economic families.
        let restore_scalars = restore_flags.contains(MarketRestoreFlags::SCALARS);
        let restore_inflation = restore_flags.contains(MarketRestoreFlags::INFLATION);
        let restore_scalar_vol = restore_flags.contains(MarketRestoreFlags::VOL)
            && !snapshot.volatility_scalar_ids.is_empty();
        if restore_scalars || restore_scalar_vol {
            new_market.clear_prices_mut();
            for (id, price) in current_market.prices() {
                let replace = if snapshot.volatility_scalar_ids.contains(id) {
                    restore_scalar_vol
                } else {
                    restore_scalars
                };
                if !replace {
                    new_market.insert_price_mut(id.as_str(), price.clone());
                }
            }
            if restore_scalars {
                for (id, price) in &snapshot.prices {
                    new_market.insert_price_mut(id.as_str(), price.clone());
                }
            }
            if restore_scalar_vol {
                for (id, price) in &snapshot.volatility_scalars {
                    new_market.insert_price_mut(id.as_str(), price.clone());
                }
            }
        }
        // Rate fixings are restored by FORWARD below, independently of SCALARS.
        if restore_scalars {
            new_market.retain_series_mut(|id, _| {
                id.as_str().starts_with(FIXING_PREFIX) && !snapshot.price_fixing_ids.contains(id)
            });
            for series in snapshot.series.values() {
                new_market.insert_series_mut(series.clone());
            }
            new_market.clear_dividends_mut();
            for schedule in snapshot.dividends.values() {
                new_market.insert_dividends_mut(Arc::clone(schedule));
            }
        }
        if restore_inflation {
            new_market.clear_inflation_indices_mut();
            for index in snapshot.inflation_indices.values() {
                new_market.insert_inflation_index_mut(Arc::clone(index));
            }
        }

        // --- Rate fixings: restored with the FORWARD (rates) family so a
        // floating-rate reset between T0 and T1 is attributed to rates, not
        // market scalars.
        if restore_flags.contains(MarketRestoreFlags::FORWARD) {
            restore_rate_fixings(
                &mut new_market,
                &snapshot.rate_fixings,
                &snapshot.price_fixing_ids,
            );
        }

        Ok(new_market)
    }
}

/// Declared `FIXING:` series that record a price or an index level.
///
/// A spot's own series qualifies. So does a series declared next to market
/// scalars whose index has no registered rate convention, such as the reset
/// levels of a total return swap. Every other `FIXING:` series is a rate.
pub(crate) fn price_fixing_ids(dependencies: &MarketDependencies) -> Vec<CurveId> {
    let scalars = &dependencies.market_scalar_ids;
    let spots = scalars.iter().map(|id| fixing_series_id(id));
    let levels = dependencies.series_ids.iter().filter(|id| {
        !scalars.is_empty()
            && id
                .strip_prefix(FIXING_PREFIX)
                .is_some_and(|index| matches!(rate_index_conventions(index), Ok(None)))
    });
    spots.chain(levels.cloned()).map(CurveId::from).collect()
}

/// Replace the rate fixings and publication markers of `market` with `fixings`.
/// The series in `price_fixing_ids` keep their state.
pub(crate) fn restore_rate_fixings(
    market: &mut MarketContext,
    fixings: &RateFixingSnapshot,
    price_fixing_ids: &[CurveId],
) {
    let kept: Vec<_> = price_fixing_ids
        .iter()
        .filter_map(|id| market.get_series(id.as_str()).ok().cloned())
        .collect();
    fixings.restore(market);
    market.retain_series_mut(|id, _| !price_fixing_ids.contains(id));
    for series in kept {
        market.insert_series_mut(series);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::types::PriceId;
    use finstack_quant_valuations::instruments::VolatilityDependency;
    use time::macros::date;

    fn dependencies() -> MarketDependencies {
        let mut dependencies = MarketDependencies::new();
        dependencies.add_volatility_dependency(VolatilityDependency::new(
            "EQ-VOL",
            Some(PriceId::new("EQ")),
            None,
        ));
        dependencies.add_volatility_dependency(VolatilityDependency::new(
            "EQ",
            Some(PriceId::new("EQ")),
            None,
        ));
        dependencies
    }

    fn market(spot: f64, vol: f64, cpi: f64) -> MarketContext {
        MarketContext::new()
            .insert_price("EQ", MarketScalar::unitless(spot).expect("valid scalar"))
            .insert_price("EQ-VOL", MarketScalar::unitless(vol).expect("valid scalar"))
            .insert_inflation_index(
                InflationIndex::new(
                    "CPI",
                    vec![
                        finstack_quant_core::market_data::scalars::InflationObservation {
                            reference_month: date!(2025 - 01 - 01),
                            value: cpi,
                            available_on: date!(2025 - 02 - 15),
                        },
                    ],
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        Currency::USD,
                        "first",
                    ),
                    date!(2025 - 02 - 15),
                )
                .unwrap(),
            )
    }

    fn scalar(market: &MarketContext, id: &str) -> f64 {
        market
            .get_price(id)
            .unwrap()
            .get_unitless()
            .expect("expected unitless scalar")
    }

    #[test]
    fn scalar_stores_restore_only_their_economic_factors() {
        let opening = market(100.0, 0.2, 300.0);
        let closing = market(110.0, 0.3, 310.0);
        let dependencies = dependencies();
        for mask in 0..8u8 {
            let mut flags = MarketRestoreFlags::empty();
            if mask & 1 != 0 {
                flags = flags | MarketRestoreFlags::SCALARS;
            }
            if mask & 2 != 0 {
                flags = flags | MarketRestoreFlags::VOL;
            }
            if mask & 4 != 0 {
                flags = flags | MarketRestoreFlags::INFLATION;
            }
            let snapshot =
                MarketSnapshot::extract_with_dependencies(&opening, flags, &dependencies);
            let restored = MarketSnapshot::restore_market(&closing, &snapshot, flags)
                .expect("restore_market should succeed");
            assert_eq!(
                scalar(&restored, "EQ"),
                if flags.contains(MarketRestoreFlags::SCALARS) {
                    100.0
                } else {
                    110.0
                }
            );
            assert_eq!(
                scalar(&restored, "EQ-VOL"),
                if flags.contains(MarketRestoreFlags::VOL) {
                    0.2
                } else {
                    0.3
                }
            );
            assert_eq!(
                restored
                    .get_inflation_index("CPI")
                    .unwrap()
                    .get_observation(date!(2025 - 01 - 01))
                    .unwrap()
                    .value,
                if flags.contains(MarketRestoreFlags::INFLATION) {
                    300.0
                } else {
                    310.0
                }
            );
        }
    }

    #[test]
    fn missing_opening_quotes_are_removed_only_by_their_own_factor() {
        let closing = market(110.0, 0.3, 310.0);
        let dependencies = dependencies();
        for flags in [
            MarketRestoreFlags::SCALARS,
            MarketRestoreFlags::VOL,
            MarketRestoreFlags::INFLATION,
        ] {
            let snapshot = MarketSnapshot::extract_with_dependencies(
                &MarketContext::new(),
                flags,
                &dependencies,
            );
            let restored = MarketSnapshot::restore_market(&closing, &snapshot, flags)
                .expect("restore_market should succeed");
            assert_eq!(
                restored.get_price("EQ").is_err(),
                flags.contains(MarketRestoreFlags::SCALARS)
            );
            assert_eq!(
                restored.get_price("EQ-VOL").is_err(),
                flags.contains(MarketRestoreFlags::VOL)
            );
            assert_eq!(
                restored.get_inflation_index("CPI").is_err(),
                flags.contains(MarketRestoreFlags::INFLATION)
            );
        }
    }
}
