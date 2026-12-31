//! Market-data insertion and mutation APIs.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::market_data::dividends::DividendSchedule;
use crate::market_data::scalars::{InflationIndex, MarketScalar, ScalarTimeSeries};
use crate::market_data::surfaces::{FxDeltaVolSurface, VolCube, VolSurface};
use crate::market_data::term_structures::{
    CreditIndexData, DiscountCurve, ForwardCurve, OvernightProjection, RateCalibrationCurveRole,
};
use crate::money::fx::FxMatrix;
use crate::types::CurveId;

use super::{CreditIndexState, CurveStorage, MarketContext};

/// Resolve the role declared by a calibrated discount curve.
fn calibrated_projection(curve: &DiscountCurve) -> crate::Result<Option<OvernightProjection>> {
    if let Some(recipe) = curve.rate_calibration()
        && let RateCalibrationCurveRole::LinkedOvernight {
            discount_curve_id,
            projection_curve_id,
            index_id,
        } = &recipe.role
    {
        if discount_curve_id != curve.id() {
            return Err(crate::Error::Validation(format!(
                "invalid linked overnight discount source {discount_curve_id} for {}",
                curve.id()
            )));
        }
        Ok(Some(OvernightProjection {
            projection_curve_id: projection_curve_id.clone(),
            index_id: index_id.clone(),
        }))
    } else {
        Ok(None)
    }
}

impl MarketContext {
    /// Registered overnight projections keyed by their owning discount source, including recipe-free sources.
    pub fn get_overnight_projections(&self) -> &BTreeMap<CurveId, OvernightProjection> {
        &self.overnight_projections
    }

    /// Get the discount source that supplies a registered overnight projection.
    ///
    /// # Arguments
    ///
    /// * `projection_id` - Contractual projection curve identifier. A linked projection
    ///   shares its source's rate risk, even when conditioning has removed its quote recipe.
    ///
    /// Returns the source identifier for an explicit link, including a link with the
    /// same source and projection identifier. Independent projections return `None`.
    pub fn get_overnight_projection_source(&self, projection_id: &CurveId) -> Option<&CurveId> {
        self.overnight_projections
            .iter()
            .find_map(|(source, link)| {
                (&link.projection_curve_id == projection_id).then_some(source)
            })
    }

    pub(super) fn is_overnight_alias(&self, id: &CurveId) -> bool {
        self.get_overnight_projection_source(id)
            .is_some_and(|source| source != id)
    }

    /// Verify that a projection role is authorized for the contractual fixing index.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Named source selected to project the contractual rate.
    /// * `index_id` - Exact fixing benchmark named by the contract.
    ///
    /// # Errors
    ///
    /// Returns a validation error if an explicit discount-backed overnight role is
    /// used for a different benchmark.
    pub fn validate_projection_index(
        &self,
        curve_id: &CurveId,
        index_id: &crate::types::IndexId,
    ) -> crate::Result<()> {
        if let Some((_, link)) = self
            .overnight_projections
            .iter()
            .find(|(source, link)| *source == curve_id || &link.projection_curve_id == curve_id)
            && &link.index_id != index_id
        {
            return Err(crate::Error::Validation(format!(
                "Projection {curve_id} supplies overnight benchmark {}, but the contract requires {index_id}",
                link.index_id
            )));
        }
        Ok(())
    }

    /// Check that a term-rate agreement has an independent projection source.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Projection identifier requested by a term-rate contract.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the selected curve is an explicitly linked overnight source or alias.
    pub fn validate_term_projection(&self, curve_id: &CurveId) -> crate::Result<()> {
        if self.overnight_projections.contains_key(curve_id) || self.is_overnight_alias(curve_id) {
            return Err(crate::Error::Validation(format!(
                "Term projection cannot use linked overnight evaluator {curve_id}"
            )));
        }
        Ok(())
    }

    pub(super) fn check_overnight_link(
        &self,
        source: &CurveId,
        link: &OvernightProjection,
    ) -> crate::Result<()> {
        let alias = &link.projection_curve_id;
        crate::market_data::fixings::validate_fixing_index_id(link.index_id.as_str()).map_err(
            |err| {
                crate::Error::Validation(format!(
                    "invalid linked overnight projection index for {source}: {err}"
                ))
            },
        )?;
        if alias.as_str().trim().is_empty() {
            return Err(crate::Error::Validation(format!(
                "invalid linked overnight projection identity for {source}"
            )));
        }
        let old_alias = self
            .overnight_projections
            .get(source)
            .map(|old| &old.projection_curve_id);
        if source != alias
            && self.get_curve_opt(alias.as_str()).is_some()
            && old_alias != Some(alias)
        {
            return Err(crate::Error::Validation(format!(
                "linked overnight projection {alias} conflicts with an existing curve"
            )));
        }
        Ok(())
    }

    pub(super) fn refresh_overnight_projection(&mut self, source: &CurveId) {
        if let Some(link) = self.overnight_projections.get(source)
            && &link.projection_curve_id != source
            && let Some(discount) = self
                .get_curve_opt(source.as_str())
                .and_then(CurveStorage::discount)
        {
            let alias = link.projection_curve_id.clone();
            let mut forward = ForwardCurve::from_discount_curve(alias.clone(), discount, None);
            forward.rate_calibration = discount.rate_calibration().cloned();
            let storage: CurveStorage = forward.into();
            if self
                .curves
                .as_deref()
                .is_some_and(|m| m.contains_key(alias.as_str()))
            {
                self.replace_existing_curve(alias, storage);
            } else {
                self.materialize_curves_mut().insert(alias, storage);
            }
        }
    }

    /// Insert a generic curve storage entry, failing atomically if validation or credit-index rebinding fails.
    ///
    /// # Arguments
    ///
    /// * `curve` - Any curve type convertible into [`CurveStorage`], keyed by its own id;
    ///   replaces an existing curve of the same curve type and atomically rebinds dependent credit indices.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if the curve id is empty/blank, attempts to
    /// replace a curve of a different type, or invalidates a bound credit index.
    pub fn insert<C>(mut self, curve: C) -> crate::Result<Self>
    where
        C: Into<CurveStorage>,
    {
        self.insert_mut(curve)?;
        Ok(self)
    }

    /// Insert a volatility surface.
    ///
    /// Accepts either an owned [`VolSurface`] or an `Arc<VolSurface>`.
    /// When passing an owned value, it will be wrapped in an `Arc` automatically.
    /// When passing an `Arc`, it is used directly (enabling surface sharing between contexts).
    /// Volatility identifiers are namespace-local to `surfaces`.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::surfaces::{
    /// #     VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    /// # };
    /// # use std::sync::Arc;
    /// # let surface = VolSurface::builder("IR-Swaption")
    /// #     .expiries(&[1.0, 2.0])
    /// #     .secondary_values(&[90.0, 100.0])
    /// #     .secondary_axis(VolSurfaceAxis::Strike)
    /// #     .quote_type(VolQuoteType::BlackLognormal)
    /// #     .interpolation_mode(VolInterpolationMode::Vol)
    /// #     .row(&[0.2, 0.2])
    /// #     .row(&[0.2, 0.2])
    /// #     .build()
    /// #     .expect("... builder should succeed");
    /// // Owned value (wrapped in Arc automatically)
    /// let ctx = MarketContext::new().insert_surface(surface);
    /// assert_eq!(ctx.stats().surface_count, 1);
    ///
    /// // Pre-wrapped Arc (for sharing across contexts)
    /// # let surface2 = VolSurface::builder("EQ-Vol")
    /// #     .expiries(&[1.0, 2.0])
    /// #     .secondary_values(&[90.0, 100.0])
    /// #     .secondary_axis(VolSurfaceAxis::Strike)
    /// #     .quote_type(VolQuoteType::BlackLognormal)
    /// #     .interpolation_mode(VolInterpolationMode::Vol)
    /// #     .row(&[0.2, 0.2])
    /// #     .row(&[0.2, 0.2])
    /// #     .build()
    /// #     .expect("... builder should succeed");
    /// let shared = Arc::new(surface2);
    /// let ctx2 = MarketContext::new().insert_surface(Arc::clone(&shared));
    /// ```
    ///
    /// # Arguments
    ///
    /// * `surface` - Owned or shared volatility surface stored under `surface.id()`.
    pub fn insert_surface(mut self, surface: impl Into<Arc<VolSurface>>) -> Self {
        self.insert_surface_mut(surface);
        self
    }

    /// Insert an FX delta-quoted volatility surface.
    ///
    /// Accepts either an owned [`FxDeltaVolSurface`] or an `Arc<FxDeltaVolSurface>`.
    /// Volatility identifiers are namespace-local to `fx_delta_vol_surfaces`.
    ///
    /// # Arguments
    ///
    /// * `surface` - Owned or shared FX delta-vol surface stored under `surface.id()`.
    pub fn insert_fx_delta_vol_surface(
        mut self,
        surface: impl Into<Arc<FxDeltaVolSurface>>,
    ) -> Self {
        self.insert_fx_delta_vol_surface_mut(surface);
        self
    }

    /// Insert a SABR volatility cube.
    ///
    /// Accepts either an owned [`VolCube`] or an `Arc<VolCube>`.
    /// When passing an owned value, it will be wrapped in an `Arc` automatically.
    /// When passing an `Arc`, it is used directly (enabling cube sharing between contexts).
    /// Volatility identifiers are namespace-local to `vol_cubes`.
    ///
    /// # Arguments
    ///
    /// * `cube` - Owned or shared SABR vol cube stored under `cube.id()`.
    pub fn insert_vol_cube(mut self, cube: impl Into<Arc<VolCube>>) -> Self {
        self.insert_vol_cube_mut(cube);
        self
    }

    /// Insert a dividend schedule.
    ///
    /// Accepts either an owned [`DividendSchedule`] or an `Arc<DividendSchedule>`.
    /// When passing an owned value, it will be wrapped in an `Arc` automatically.
    /// When passing an `Arc`, it is used directly (enabling schedule sharing between contexts).
    ///
    /// # Arguments
    ///
    /// * `schedule` - Owned or shared dividend schedule stored under `schedule.get_id()`.
    pub fn insert_dividends(mut self, schedule: impl Into<Arc<DividendSchedule>>) -> Self {
        self.insert_dividends_mut(schedule);
        self
    }

    /// Insert a market scalar/price.
    ///
    /// # Arguments
    ///
    /// * `id` - Lookup key stored as [`CurveId`].
    /// * `price` - Scalar observable such as a spot price, spread, or unitless parameter.
    pub fn insert_price(mut self, id: impl AsRef<str>, price: MarketScalar) -> Self {
        self.insert_price_mut(id, price);
        self
    }

    /// Insert a scalar time series.
    ///
    /// # Arguments
    ///
    /// * `series` - Dated scalar series stored under `series.id()`.
    pub fn insert_series(mut self, series: ScalarTimeSeries) -> Self {
        self.insert_series_mut(series);
        self
    }

    /// Insert an inflation index.
    ///
    /// Accepts either an owned [`InflationIndex`] or an `Arc<InflationIndex>`.
    /// When passing an owned value, it will be wrapped in an `Arc` automatically.
    /// When passing an `Arc`, it is used directly (enabling index sharing between contexts).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::scalars::{InflationIndex, InflationObservation};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::Date;
    /// use std::sync::Arc;
    /// use time::Month;
    ///
    /// let observations = vec![
    ///     InflationObservation {
    ///         reference_month: Date::from_calendar_date(2024, Month::January, 1).expect("Valid date"),
    ///         value: 100.0,
    ///         available_on: Date::from_calendar_date(2024, Month::February, 13).expect("Valid date"),
    ///     },
    ///     InflationObservation {
    ///         reference_month: Date::from_calendar_date(2024, Month::February, 1).expect("Valid date"),
    ///         value: 101.0,
    ///         available_on: Date::from_calendar_date(2024, Month::March, 12).expect("Valid date"),
    ///     },
    /// ];
    /// let cutoff = Date::from_calendar_date(2024, Month::April, 1).expect("Valid date");
    /// let series = finstack_quant_core::market_data::scalars::InflationSeries::new(
    ///     "US-CPI-U", "fixture=100", false, Currency::USD, "first",
    /// );
    /// let index = InflationIndex::new("US-CPI", observations, series, cutoff)
    ///     .expect("InflationIndex creation should succeed");
    /// let ctx = MarketContext::new().insert_inflation_index(index);
    /// assert!(ctx.get_inflation_index("US-CPI").is_ok());
    ///
    /// // With Arc for sharing
    /// # let observations2 = vec![
    /// #     InflationObservation {
    /// #         reference_month: Date::from_calendar_date(2024, Month::January, 1).expect("Valid date"),
    /// #         value: 100.0,
    /// #         available_on: Date::from_calendar_date(2024, Month::February, 13).expect("Valid date"),
    /// #     },
    /// #     InflationObservation {
    /// #         reference_month: Date::from_calendar_date(2024, Month::February, 1).expect("Valid date"),
    /// #         value: 101.0,
    /// #         available_on: Date::from_calendar_date(2024, Month::March, 12).expect("Valid date"),
    /// #     },
    /// # ];
    /// # let series = finstack_quant_core::market_data::scalars::InflationSeries::new(
    /// #     "EU-HICP", "fixture=100", false, Currency::EUR, "first",
    /// # );
    /// # let index2 = InflationIndex::new("EU-HICP", observations2, series, cutoff)
    /// #     .expect("InflationIndex creation should succeed");
    /// let shared = Arc::new(index2);
    /// let ctx2 = MarketContext::new().insert_inflation_index(Arc::clone(&shared));
    /// ```
    ///
    /// # Arguments
    ///
    /// * `index` - Owned or shared inflation index, stored under its embedded `id`; replaces any index with the same ID.
    pub fn insert_inflation_index(mut self, index: impl Into<Arc<InflationIndex>>) -> Self {
        self.insert_inflation_index_mut(index);
        self
    }

    /// Insert a credit index aggregate using the context's canonical curves.
    ///
    /// Hazard, base-correlation, and issuer references are resolved by ID from
    /// curves already in this context. The supplied references identify those
    /// curves; their embedded values do not replace the canonical curves.
    /// Insert replacement curves before inserting an updated index aggregate.
    ///
    /// # Errors
    ///
    /// Returns an error if a referenced curve is absent or has the wrong type
    /// (the aggregate's own invariants were checked by its builder).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, CreditIndexData, HazardCurve};
    /// use finstack_quant_core::dates::Date;
    /// use std::sync::Arc;
    /// use time::Month;
    ///
    /// let hazard = Arc::new(HazardCurve::builder("CDX")
    ///     .base_date(Date::from_calendar_date(2024, Month::January, 1).expect("Valid date"))
    ///     .recovery_rate(0.40)
    ///     .knots([(1.0, 0.01), (5.0, 0.015)])
    ///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
    ///     .build()
    ///     .expect("HazardCurve builder should succeed"));
    /// let base_corr = Arc::new(BaseCorrelationCurve::builder("CDX-BC")
    ///     .knots([(3.0, 0.25), (10.0, 0.55)])
    ///     .build()
    ///     .expect("BaseCorrelationCurve builder should succeed"));
    /// let data = CreditIndexData::builder()
    ///     .homogeneous(125, 0.4)
    ///     .index_credit_curve(Arc::clone(&hazard))
    ///     .base_correlation_curve(Arc::clone(&base_corr))
    ///     .build()
    ///     .expect("CreditIndexData builder should succeed");
    /// let ctx = MarketContext::new()
    ///     .insert(hazard).expect("insert market curve")
    ///     .insert(base_corr).expect("insert market curve")
    ///     .insert_credit_index("CDX-IG", data)
    ///     .expect("index dependencies are present");
    /// assert!(ctx.get_credit_index("CDX-IG").is_ok());
    /// ```
    ///
    /// # Arguments
    ///
    /// * `id` - Lookup key stored as [`CurveId`].
    /// * `data` - Constituent count, recovery, and curve references. Each curve
    ///   ID must resolve to the matching curve type already in this context.
    pub fn insert_credit_index(
        mut self,
        id: impl AsRef<str>,
        data: CreditIndexData,
    ) -> crate::Result<Self> {
        self.insert_credit_index_mut(id, data)?;
        Ok(self)
    }

    /// Insert an FX matrix.
    ///
    /// Accepts either an owned [`FxMatrix`] or an `Arc<FxMatrix>`.
    /// When passing an owned value, it will be wrapped in an `Arc` automatically.
    /// When passing an `Arc`, it is used directly (enabling FX matrix sharing between contexts).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider, FxConversionPolicy, FxQuery};
    /// use finstack_quant_core::currency::Currency;
    /// use std::sync::Arc;
    /// use time::macros::date;
    ///
    /// let query = FxQuery::new(Currency::EUR, Currency::USD, date!(2024-03-01), FxConversionPolicy::CashflowDate);
    /// let provider = SimpleFxProvider::new();
    /// provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])?;
    /// let fx = FxMatrix::new(Arc::new(provider), None);
    /// let ctx = MarketContext::new().insert_fx(fx);
    /// assert_eq!(ctx.fx().expect("owned matrix").rate(query)?.rate, 1.1);
    ///
    /// let other = SimpleFxProvider::new();
    /// other.set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])?;
    /// let shared_fx = Arc::new(FxMatrix::new(Arc::new(other), None));
    /// let ctx2 = MarketContext::new().insert_fx(Arc::clone(&shared_fx));
    /// assert_eq!(ctx2.fx().expect("shared matrix").rate(query)?.rate, 1.2);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    ///
    /// # Arguments
    ///
    /// * `fx` - Owned or shared FX matrix used for currency conversion.
    pub fn insert_fx(mut self, fx: impl Into<Arc<FxMatrix>>) -> Self {
        self.insert_fx_mut(fx);
        self
    }

    // Insert methods (mutable variants for binding layers)
    //
    // These `&mut self` variants mirror the consuming `insert_*` methods above but
    // mutate in place. They exist primarily so that Python/WASM binding wrappers
    // can avoid the `self.inner = std::mem::take(&mut self.inner).insert(..)?` dance
    // that is required to bridge a fluent builder API across an FFI boundary.
    //
    // The behaviour is identical to the fluent variants — same storage layout,
    // same credit-index rebinding — just with `&mut self` instead of `mut self`.
    /// Insert a generic curve storage entry in place, failing atomically if validation or credit-index rebinding fails.
    ///
    /// # Arguments
    ///
    /// * `curve` - Any curve type convertible into [`CurveStorage`], keyed by its own id;
    ///   replaces an existing curve of the same type and atomically rebinds dependent credit indices.
    ///   A discount curve without a calibration recipe retains the registered overnight role.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if the curve id is empty/blank, attempts to replace
    /// a curve of a different type, or invalidates a bound credit index.
    pub fn insert_mut<C>(&mut self, curve: C) -> crate::Result<&mut Self>
    where
        C: Into<CurveStorage>,
    {
        let curve: CurveStorage = curve.into();
        let next_link = match curve.discount() {
            Some(source) if source.rate_calibration().is_some() => calibrated_projection(source)?,
            Some(source) => self.overnight_projections.get(source.id()).cloned(),
            None => None,
        };
        self.insert_storage(curve, next_link)
    }

    /// Install a discount source and its exact overnight benchmark role from a snapshot.
    ///
    /// # Arguments
    ///
    /// * `source` - Discount evaluator to publish under its own curve identifier.
    /// * `projection` - Exact benchmark and projection ID to publish, or `None` to clear the role.
    ///   A present calibration recipe must agree with this choice.
    ///
    /// # Errors
    ///
    /// Returns a validation error on a conflicting recipe, occupied alias, invalid identifier
    /// or invalid credit-index dependency, leaving the market unchanged.
    pub fn insert_discount_with_projection(
        &mut self,
        source: Arc<DiscountCurve>,
        projection: Option<OvernightProjection>,
    ) -> crate::Result<&mut Self> {
        if source.rate_calibration().is_some() && calibrated_projection(&source)? != projection {
            return Err(crate::Error::Validation(format!(
                "overnight projection conflicts with calibration role for {}",
                source.id()
            )));
        }
        self.insert_storage(source.into(), projection)
    }

    fn insert_storage(
        &mut self,
        curve: CurveStorage,
        next_link: Option<OvernightProjection>,
    ) -> crate::Result<&mut Self> {
        let id = curve.id().to_owned();
        if id.as_str().trim().is_empty() {
            return Err(crate::Error::Validation(
                "MarketContext curve id cannot be empty or blank".to_string(),
            ));
        }
        if let Some(existing) = self.get_curve_opt(id.as_str())
            && existing.curve_type() != curve.curve_type()
        {
            return Err(crate::Error::Validation(format!(
                "Cannot replace curve '{id}' of type '{}' with curve of type '{}'",
                existing.curve_type(),
                curve.curve_type(),
            )));
        }
        // A published overnight alias has no independent parameters. Updating its
        // source refreshes the alias atomically; writing the alias directly is invalid.
        let orphaned_link = curve
            .forward()
            .and_then(|f| f.rate_calibration())
            .is_some_and(|r| matches!(r.role, RateCalibrationCurveRole::LinkedOvernight { .. }));
        if self.is_overnight_alias(&id) || orphaned_link {
            return Err(crate::Error::Validation(format!(
                "linked overnight projection {id} can only be published by its source discount curve"
            )));
        }
        if let Some(link) = &next_link {
            self.check_overnight_link(&id, link)?;
        }
        let affects_credit_indices = self.curve_affects_credit_indices(&id);
        let previous = self.materialize_curves_mut().insert(id.clone(), curve);
        if affects_credit_indices && let Err(err) = self.rebind_all_credit_indices() {
            let curves = self.materialize_curves_mut();
            match previous {
                Some(prev) => {
                    curves.insert(id, prev);
                }
                None => {
                    curves.remove(id.as_str());
                }
            }
            return Err(err);
        }
        if self.overnight_projections.contains_key(&id)
            && let Some(previous) = Arc::make_mut(&mut self.overnight_projections).remove(&id)
            && previous.projection_curve_id != id
        {
            self.materialize_curves_mut()
                .remove(&previous.projection_curve_id);
        }
        if let Some(link) = next_link {
            Arc::make_mut(&mut self.overnight_projections).insert(id.clone(), link);
            self.refresh_overnight_projection(&id);
        }
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    /// Insert a volatility surface, mutating in place.
    ///
    /// Mirrors [`Self::insert_surface`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `surface` - Owned or shared volatility surface stored under `surface.id()`.
    pub fn insert_surface_mut(&mut self, surface: impl Into<Arc<VolSurface>>) -> &mut Self {
        let surface = surface.into();
        super::market_context::opt_map_mut(&mut self.surfaces)
            .insert(surface.id().to_owned(), surface);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert an FX delta-quoted volatility surface, mutating in place.
    ///
    /// Accepts either an owned [`FxDeltaVolSurface`] or an `Arc<FxDeltaVolSurface>`;
    /// an owned value is wrapped in an `Arc`, a shared one is stored as is.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::currency::Currency;
    /// # use finstack_quant_core::market_data::surfaces::{
    /// #     FxDeltaVolSurface,
    /// # };
    /// # use finstack_quant_core::money::fx::CurrencyPair;
    /// # let pair = CurrencyPair::new(Currency::EUR, Currency::USD).expect("valid pair");
    /// let surface = FxDeltaVolSurface::from_params(finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
    ///     id: "EURUSD-DELTA-VOL".into(),
    ///     pair,
    ///     expiries: vec![0.25, 0.5, 1.0],
    ///     atm_vols: vec![0.08, 0.085, 0.09],
    ///     rr_25d: vec![0.01, 0.012, 0.015],
    ///     bf_25d: vec![0.005, 0.006, 0.007],
    ///     rr_10d: None,
    ///     bf_10d: None,
    ///     expiry_clock: None,
    /// })
    ///     .expect("surface should build");
    /// let mut ctx = MarketContext::new();
    /// ctx.insert_fx_delta_vol_surface_mut(surface);
    /// assert!(ctx.get_fx_delta_vol_surface("EURUSD-DELTA-VOL").is_ok());
    /// ```
    ///
    /// # Arguments
    ///
    /// * `surface` - Owned or shared FX delta-vol surface stored under `surface.id()`.
    pub fn insert_fx_delta_vol_surface_mut(
        &mut self,
        surface: impl Into<Arc<FxDeltaVolSurface>>,
    ) -> &mut Self {
        let surface = surface.into();
        super::market_context::opt_map_mut(&mut self.fx_delta_vol_surfaces)
            .insert(surface.id().to_owned(), surface);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert a SABR volatility cube, mutating in place.
    ///
    /// Mirrors [`Self::insert_vol_cube`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `cube` - Owned or shared SABR vol cube stored under `cube.id()`.
    pub fn insert_vol_cube_mut(&mut self, cube: impl Into<Arc<VolCube>>) -> &mut Self {
        let cube = cube.into();
        super::market_context::opt_map_mut(&mut self.vol_cubes).insert(cube.id().to_owned(), cube);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert a dividend schedule, mutating in place.
    ///
    /// Mirrors [`Self::insert_dividends`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Owned or shared dividend schedule stored under `schedule.get_id()`.
    pub fn insert_dividends_mut(
        &mut self,
        schedule: impl Into<Arc<DividendSchedule>>,
    ) -> &mut Self {
        let arc_schedule = schedule.into();
        let id = arc_schedule.get_id().to_owned();
        super::market_context::opt_map_mut(&mut self.dividends).insert(id, arc_schedule);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert a market scalar/price, mutating in place.
    ///
    /// Mirrors [`Self::insert_price`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `id` - Lookup key stored as [`CurveId`].
    /// * `price` - Scalar observable such as a spot price, spread, or unitless parameter.
    pub fn insert_price_mut(&mut self, id: impl AsRef<str>, price: MarketScalar) -> &mut Self {
        let id = CurveId::from(id.as_ref());
        super::market_context::opt_map_mut(&mut self.prices).insert(id, price);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert a scalar time series, mutating in place.
    ///
    /// Mirrors [`Self::insert_series`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `series` - Dated scalar series stored under `series.id()`.
    pub fn insert_series_mut(&mut self, series: ScalarTimeSeries) -> &mut Self {
        let id = series.id().to_owned();
        super::market_context::opt_map_mut(&mut self.series).insert(id, series);
        self.invalidate_scratch_tokens();
        self
    }

    /// Store a series of historical observations under a contractual fixing index.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Trimmed contractual rate or benchmark name without the
    ///   `FIXING:` prefix.
    /// * `series` - Dated observations, stored under the derived
    ///   `FIXING:{index_id}` identifier. Replaces an existing series under that key.
    ///
    /// # Errors
    ///
    /// Returns a validation error for empty, untrimmed, or prefixed index names
    /// or if assigning a different index to previously realized model quotes.
    pub fn insert_fixing(
        &mut self,
        index_id: &str,
        series: ScalarTimeSeries,
    ) -> crate::Result<&mut Self> {
        use crate::market_data::fixings::{fixing_series_id, validate_fixing_index_id};
        let id = fixing_series_id(validate_fixing_index_id(index_id)?);
        if !series.model_fixings().is_empty() && id != series.id().as_str() {
            return Err(crate::Error::Validation(
                "cannot relabel retained hypothetical fixing history".into(),
            ));
        }
        Ok(self.insert_series_mut(series.with_id(id.into())))
    }

    /// Insert an inflation index, mutating in place.
    ///
    /// Mirrors [`Self::insert_inflation_index`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `index` - Owned or shared inflation index, stored under its embedded `id`; replaces any index with the same ID.
    pub fn insert_inflation_index_mut(
        &mut self,
        index: impl Into<Arc<InflationIndex>>,
    ) -> &mut Self {
        let index = index.into();
        let key = CurveId::from(index.id());
        super::market_context::opt_map_mut(&mut self.inflation_indices).insert(key, index);
        self.invalidate_scratch_tokens();
        self
    }

    /// Insert a credit index aggregate, mutating in place.
    ///
    /// Resolves every curve reference against the canonical context before
    /// changing the index map. Failure leaves the context unchanged.
    ///
    /// # Arguments
    ///
    /// * `id` - Lookup key for the credit index aggregate.
    /// * `data` - Constituent data whose hazard, base-correlation, and issuer
    ///   curve IDs must already resolve in this context to the matching types.
    ///   Embedded curve values are replaced by those canonical references.
    ///
    /// # Errors
    ///
    /// Returns an error when `id` is empty/blank or a required curve is absent or has
    /// the wrong type; the aggregate's own invariants were checked by its builder.
    pub fn insert_credit_index_mut(
        &mut self,
        id: impl AsRef<str>,
        data: CreditIndexData,
    ) -> crate::Result<&mut Self> {
        let key = id.as_ref();
        if key.trim().is_empty() {
            return Err(crate::Error::Validation(
                "MarketContext credit index id cannot be empty or blank".to_string(),
            ));
        }
        self.validate_correlation_ownership(key, &data)?;
        let data = self.rebind_credit_index_data(&data)?;
        let key = CurveId::from(key);
        super::market_context::opt_map_mut(&mut self.credit_indices).insert(key, Arc::new(data));
        self.invalidate_scratch_tokens();
        Ok(self)
    }

    fn validate_correlation_ownership(
        &self,
        index_id: &str,
        data: &CreditIndexData,
    ) -> crate::Result<()> {
        for (other_id, other) in self
            .credit_indices
            .as_deref()
            .into_iter()
            .flat_map(|m| m.iter())
        {
            if other_id.as_str() == index_id {
                for previous in other
                    .correlation_bindings()
                    .iter()
                    .filter(|b| !b.quote_ids.is_empty())
                {
                    if let Some(next) = data
                        .correlation_bindings()
                        .iter()
                        .find(|b| b.curve_id == previous.curve_id)
                        && (next.quote_ids.is_empty()
                            || next.series != previous.series
                            || next.index_version != previous.index_version
                            || next.maturity != previous.maturity
                            || next.copula_fingerprint != previous.copula_fingerprint
                            || next.market_origin != previous.market_origin
                            || !other.same_exposures(data))
                    {
                        return Err(crate::Error::Validation(format!(
                            "Cannot reassign fitted correlation {} to a different pool or contract",
                            previous.curve_id
                        )));
                    }
                }
                continue;
            }
            if other
                .correlation_bindings()
                .iter()
                .any(|binding| &binding.curve_id == data.base_correlation_curve().id())
            {
                return Err(crate::Error::Validation(format!(
                    "Correlation source {} is already bound to credit index {other_id}",
                    data.base_correlation_curve().id()
                )));
            }
            for binding in data.correlation_bindings() {
                if other.base_correlation_curve().id() == &binding.curve_id
                    || other
                        .correlation_bindings()
                        .iter()
                        .any(|b| b.curve_id == binding.curve_id)
                {
                    return Err(crate::Error::Validation(format!(
                        "Correlation source {} is already bound to credit index {other_id}",
                        binding.curve_id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Restore and insert a credit index from its persisted curve references.
    ///
    /// Every referenced curve must already exist in this context. Resolves the
    /// canonical curve handles, validates constituent data, and then inserts the
    /// aggregate under `state.id`. Failure leaves the context unchanged.
    ///
    /// # Arguments
    ///
    /// * `state` - Composite market ID, hazard and correlation references,
    ///   and explicit anonymous or named composition with decimal fractions.
    ///
    /// # Errors
    ///
    /// Returns an error if a referenced curve is absent or has the wrong type,
    /// or constituent counts, recoveries, issuer IDs or weights are invalid.
    pub fn insert_credit_index_state(&mut self, state: &CreditIndexState) -> crate::Result<()> {
        if state.id.trim().is_empty() {
            return Err(crate::Error::Validation(
                "MarketContext credit index state id cannot be empty or blank".to_string(),
            ));
        }
        let index_curve = self.get_hazard(&state.index_credit_curve_id)?;
        let base_corr = self.get_base_correlation(&state.base_correlation_curve_id)?;
        for binding in &state.correlation_bindings {
            self.get_base_correlation(&binding.curve_id)?;
        }
        use super::CreditCompositionState;
        use crate::market_data::term_structures::CreditMember;
        let builder = CreditIndexData::builder()
            .index_credit_curve(index_curve)
            .correlation_bindings(state.correlation_bindings.clone())
            .base_correlation_curve(base_corr);
        let builder = match &state.composition {
            CreditCompositionState::Homogeneous {
                num_constituents,
                recovery_rate,
            } => builder.homogeneous(*num_constituents, *recovery_rate),
            CreditCompositionState::Named { members } => builder.named(
                members
                    .iter()
                    .map(|m| {
                        Ok((
                            m.issuer_id.clone(),
                            CreditMember {
                                curve: self.get_hazard(&m.credit_curve_id)?,
                                recovery_rate: m.recovery_rate,
                                weight: m.weight,
                            },
                        ))
                    })
                    .collect::<crate::Result<Vec<_>>>()?,
            ),
        };
        // The curves were resolved above; insert directly rather than rebinding
        // them a second time through `insert_credit_index_mut`.
        let data = builder.build()?;
        self.validate_correlation_ownership(&state.id, &data)?;
        super::market_context::opt_map_mut(&mut self.credit_indices)
            .insert(CurveId::from(state.id.as_str()), Arc::new(data));
        self.invalidate_scratch_tokens();
        Ok(())
    }

    /// Insert an FX matrix, mutating in place.
    ///
    /// Mirrors [`Self::insert_fx`] but takes `&mut self`.
    ///
    /// # Arguments
    ///
    /// * `fx` - Owned or shared FX matrix used for currency conversion.
    pub fn insert_fx_mut(&mut self, fx: impl Into<Arc<FxMatrix>>) -> &mut Self {
        self.fx = Some(fx.into());
        self.invalidate_scratch_tokens();
        self
    }

    /// Clear the FX matrix, mutating in place.
    pub fn clear_fx_mut(&mut self) -> &mut Self {
        self.fx = None;
        self.invalidate_scratch_tokens();
        self
    }
}
