//! Typed market-data retrieval APIs.

use std::sync::Arc;

use crate::FxHashMap;
use crate::Result;
use crate::market_data::scalars::{InflationIndex, MarketScalar, ScalarTimeSeries};
use crate::market_data::surfaces::{FxDeltaVolSurface, VolCube, VolSurface};
use crate::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, ForwardCurve, HazardCurve,
    InflationCurve, PriceCurve, PriceCurveKind,
};
use crate::types::CurveId;

use super::{CurveStorage, MarketContext};
use crate::market_data::bumps::MarketDataTarget;

impl MarketContext {
    /// Resolve the typed [`MarketDataTarget`] for an existing curve in `self.curves`.
    ///
    /// Inspects only the curve store (`curves`) so bare identifiers never
    /// probe unrelated stores such as surfaces, prices, or time series.
    ///
    /// # Arguments
    ///
    /// * `id` - Curve identifier to inspect inside the curve registry.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::NotFound`](crate::InputError::NotFound) if no
    /// curve with `id` exists in `self.curves`.
    pub fn curve_target(&self, id: impl AsRef<str>) -> Result<MarketDataTarget> {
        let id_str = id.as_ref();
        self.get_curve_opt(id_str)
            .map(CurveStorage::target)
            .ok_or_else(|| self.missing_curve_error(id_str))
    }
    #[inline]
    fn not_found_error(id: &str) -> crate::Error {
        crate::InputError::NotFound { id: id.to_string() }.into()
    }

    fn missing_curve_error(&self, id: &str) -> crate::Error {
        // Sort for deterministic error messages (FxHashMap iteration order varies).
        let mut available: Vec<&str> = self
            .curves
            .as_deref()
            .into_iter()
            .flat_map(|m| m.keys())
            .map(|k| k.as_str())
            .collect();
        available.sort_unstable();
        crate::Error::missing_curve_with_suggestions(id, &available)
    }

    #[inline]
    fn get_cloned<T>(
        &self,
        map: Option<&Arc<FxHashMap<CurveId, Arc<T>>>>,
        id: &str,
    ) -> Result<Arc<T>> {
        map.and_then(|m| m.get(id))
            .cloned()
            .ok_or_else(|| Self::not_found_error(id))
    }

    #[inline]
    fn get_ref<'a, T>(
        &self,
        map: Option<&'a Arc<FxHashMap<CurveId, T>>>,
        id: &str,
    ) -> Result<&'a T> {
        map.and_then(|m| m.get(id))
            .ok_or_else(|| Self::not_found_error(id))
    }

    /// Borrow stored curve data without choosing a financial interpretation.
    pub(in crate::market_data) fn get_curve(&self, id: &str) -> Result<&CurveStorage> {
        self.get_curve_opt(id)
            .ok_or_else(|| self.missing_curve_error(id))
    }

    /// Helper method to extract curve with type checking and error handling
    fn get_curve_with_type_check<T, F>(
        &self,
        id: &str,
        expected_type: &'static str,
        extractor: F,
    ) -> Result<T>
    where
        F: FnOnce(&CurveStorage) -> Option<T>,
    {
        let storage = self.get_curve(id)?;
        extractor(storage).ok_or_else(|| {
            crate::InputError::WrongCurveType {
                id: id.to_string(),
                expected: expected_type.to_string(),
                actual: storage.curve_type().to_string(),
            }
            .into()
        })
    }

    /// Get a discount curve by identifier.
    ///
    /// Returns an [`Arc`] clone of the stored curve so callers can retain the
    /// curve independently of the context. The identifier should match the
    /// curve's logical market-data key such as `"USD-OIS"`.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or exists under a different
    /// curve type.
    pub fn get_discount(&self, id: impl AsRef<str>) -> Result<Arc<DiscountCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "Discount", |storage| {
            storage.discount().map(Arc::clone)
        })
    }

    /// Resolve the discounting role to its native nodal or analytic evaluator.
    ///
    /// # Arguments
    ///
    /// * `id` - Market identifier of the discount-factor source used to value dated cashflows.
    ///
    /// # Errors
    ///
    /// Returns an input error for an absent key or a source without a discount role.
    pub fn get_discounting(
        &self,
        id: impl AsRef<str>,
    ) -> Result<Arc<dyn crate::market_data::traits::Discounting>> {
        self.get_curve_with_type_check(id.as_ref(), "Discount or Parametric", |storage| {
            match storage {
                CurveStorage::Discount(c) => {
                    Some(Arc::clone(c) as Arc<dyn crate::market_data::traits::Discounting>)
                }
                CurveStorage::Parametric(c) => {
                    Some(Arc::clone(c) as Arc<dyn crate::market_data::traits::Discounting>)
                }
                _ => None,
            }
        })
    }

    /// Get a forward curve by identifier.
    ///
    /// Forward-curve identifiers usually encode both the market and tenor, such
    /// as `"USD-SOFR3M"` or `"EUR-EURIBOR6M"`.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or refers to a non-forward curve.
    pub fn get_forward(&self, id: impl AsRef<str>) -> Result<Arc<ForwardCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "Forward", |storage| {
            storage.forward().map(Arc::clone)
        })
    }

    /// Get a hazard curve by identifier.
    ///
    /// Hazard curves are stored as annualized default intensities keyed by a
    /// credit-specific identifier.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or refers to a different curve type.
    pub fn get_hazard(&self, id: impl AsRef<str>) -> Result<Arc<HazardCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "Hazard", |storage| storage.hazard().map(Arc::clone))
    }

    /// Get an inflation curve by identifier.
    ///
    /// Inflation curves are typically keyed by an index family such as
    /// `"US-CPI"` or `"UK-RPI"` and represent CPI-linked term structures rather
    /// than spot index observations.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or refers to a different curve type.
    pub fn get_inflation_curve(&self, id: impl AsRef<str>) -> Result<Arc<InflationCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "Inflation", |storage| {
            storage.inflation().map(Arc::clone)
        })
    }

    /// Get a base correlation curve by identifier.
    ///
    /// Use this for tranche-style credit workflows where correlation is quoted
    /// by detachment point.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or refers to a different curve type.
    pub fn get_base_correlation(&self, id: impl AsRef<str>) -> Result<Arc<BaseCorrelationCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "BaseCorrelation", |storage| {
            storage.base_correlation().map(Arc::clone)
        })
    }

    /// Get a volatility index curve by identifier.
    ///
    /// These curves typically store forward levels for instruments such as VIX futures.
    ///
    /// # Arguments
    ///
    /// * `id` - Curve identifier of a [`PriceCurve`] of kind
    ///   [`PriceCurveKind::VolIndex`]; a signed price curve under the same id
    ///   is a type mismatch.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is missing or refers to a different curve type.
    pub fn get_vol_index_curve(&self, id: impl AsRef<str>) -> Result<Arc<PriceCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "VolIndex", |storage| {
            storage
                .price()
                .filter(|curve| curve.kind() == PriceCurveKind::VolIndex)
                .map(Arc::clone)
        })
    }

    /// Get a price curve by identifier.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::term_structures::PriceCurve;
    /// # use finstack_quant_core::dates::Date;
    /// # use time::Month;
    /// # let base = Date::from_calendar_date(2024, Month::January, 1).expect("Valid date");
    /// # let curve = PriceCurve::builder("WTI-FORWARD")
    /// #     .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
    /// #     .day_count(finstack_quant_core::dates::DayCount::Act365F)
    /// #     .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
    /// #     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
    /// #     .base_date(base)
    /// #     .knots([(0.0, 75.0), (0.5, 77.0)])
    /// #     .build()
    /// #     .expect("PriceCurve builder should succeed");
    /// # let ctx = MarketContext::new().insert(curve).expect("insert market curve");
    /// let price_curve = ctx.get_price_curve("WTI-FORWARD").expect("Price curve should exist");
    /// assert!(price_curve.price(0.25).expect("valid pillar") > 0.0);
    /// ```
    pub fn get_price_curve(&self, id: impl AsRef<str>) -> Result<Arc<PriceCurve>> {
        let id_str = id.as_ref();
        self.get_curve_with_type_check(id_str, "Price", |storage| {
            storage
                .price()
                .filter(|curve| curve.kind() == PriceCurveKind::Price)
                .map(Arc::clone)
        })
    }

    /// Clone a volatility surface by identifier.
    ///
    /// Returns the strike-grid surface stored under `id`. Use
    /// [`Self::get_fx_delta_vol_surface`] for FX smiles quoted in delta space.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is not present.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::surfaces::{
    /// #     VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    /// # };
    /// # use finstack_quant_core::types::CurveId;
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
    /// # let ctx = MarketContext::new().insert_surface(surface);
    /// let surface = ctx.get_surface("IR-Swaption").expect("Surface should exist");
    /// assert_eq!(surface.id(), &CurveId::from("IR-Swaption"));
    /// assert_eq!(surface.grid_shape(), (2, 2));
    /// ```
    pub fn get_surface(&self, id: impl AsRef<str>) -> Result<Arc<VolSurface>> {
        self.get_cloned(self.surfaces.as_ref(), id.as_ref())
    }

    /// Borrow a market price/scalar by identifier.
    ///
    /// Scalars are borrowed rather than cloned because they are typically small
    /// immutable values already owned by the context.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is not present.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::scalars::MarketScalar;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let ctx = MarketContext::new()
    ///     .insert_price("AAPL", MarketScalar::price(Money::from((180_i64, Currency::USD))));
    /// let price = ctx.get_price("AAPL").expect("Price should exist").get_price().expect("currency price");
    /// assert_eq!(price.currency(), Currency::USD);
    /// assert_eq!(price.amount(), 180.0);
    /// ```
    pub fn get_price(&self, id: impl AsRef<str>) -> Result<&MarketScalar> {
        self.get_ref(self.prices.as_ref(), id.as_ref())
    }

    /// Borrow a scalar time series by identifier.
    ///
    /// Time series remain borrowed so callers can inspect them without copying
    /// the stored observation history.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is not present.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::scalars::{ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation};
    /// # use finstack_quant_core::dates::Date;
    /// # use time::Month;
    /// # let series = ScalarTimeSeries::new(
    /// #     "VOL-TS",
    /// #     vec![
    /// #         (Date::from_calendar_date(2024, Month::January, 1).expect("Valid date"), 0.2),
    /// #         (Date::from_calendar_date(2024, Month::February, 1).expect("Valid date"), 0.25),
    /// #     ],
    /// #     None,
    /// #     SeriesInterpolation::Step,
    /// #     SeriesExtrapolation::Error,
    /// # ).expect("... creation should succeed");
    /// # let ctx = MarketContext::new().insert_series(series);
    /// let series = ctx.get_series("VOL-TS").expect("Series should exist");
    /// assert_eq!(series.id().as_str(), "VOL-TS");
    /// ```
    pub fn get_series(&self, id: impl AsRef<str>) -> Result<&ScalarTimeSeries> {
        self.get_ref(self.series.as_ref(), id.as_ref())
    }

    /// Clone an inflation index by identifier.
    ///
    /// Inflation indices represent historical CPI-style observations, not
    /// forward-looking inflation curves.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is not present.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::scalars::{InflationIndex, InflationObservation};
    /// # use finstack_quant_core::currency::Currency;
    /// # use finstack_quant_core::dates::Date;
    /// # use time::Month;
    /// # let observations = vec![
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
    /// # let index = InflationIndex::new(
    /// #     "US-CPI",
    /// #     observations,
    /// #     finstack_quant_core::market_data::scalars::InflationSeries::new("US-CPI-U", "fixture=100", false, Currency::USD, "first"),
    /// #     Date::from_calendar_date(2024, Month::April, 1).expect("Valid date"),
    /// # )
    /// #     .expect("... creation should succeed");
    /// # let ctx = MarketContext::new().insert_inflation_index(index);
    /// let idx = ctx.get_inflation_index("US-CPI").expect("Inflation index should exist");
    /// assert_eq!(idx.id(), "US-CPI");
    /// ```
    pub fn get_inflation_index(&self, id: impl AsRef<str>) -> Result<Arc<InflationIndex>> {
        self.get_cloned(self.inflation_indices.as_ref(), id.as_ref())
    }

    /// Clone an FX delta-quoted volatility surface by identifier.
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
    /// # let surface = FxDeltaVolSurface::from_params(finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
    /// #     id: "EURUSD-DELTA-VOL".into(),
    /// #     pair,
    /// #     expiries: vec![0.25, 0.5, 1.0],
    /// #     atm_vols: vec![0.08, 0.085, 0.09],
    /// #     rr_25d: vec![0.01, 0.012, 0.015],
    /// #     bf_25d: vec![0.005, 0.006, 0.007],
    /// #     rr_10d: None,
    /// #     bf_10d: None,
    /// #     expiry_clock: None,
    /// # })
    /// #     .expect("surface should build");
    /// # let mut ctx = MarketContext::new();
    /// # ctx.insert_fx_delta_vol_surface_mut(surface);
    /// let surf = ctx.get_fx_delta_vol_surface("EURUSD-DELTA-VOL")
    ///     .expect("surface should exist");
    /// assert_eq!(surf.id().as_str(), "EURUSD-DELTA-VOL");
    /// ```
    ///
    /// # Arguments
    ///
    /// * `id` - Identifier used when the surface was inserted.
    pub fn get_fx_delta_vol_surface(&self, id: impl AsRef<str>) -> Result<Arc<FxDeltaVolSurface>> {
        self.get_cloned(self.fx_delta_vol_surfaces.as_ref(), id.as_ref())
    }

    /// Clone a credit index aggregate by identifier.
    ///
    /// # Examples
    /// ```rust
    /// # use finstack_quant_core::market_data::context::MarketContext;
    /// # use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, CreditIndexData, HazardCurve};
    /// # use finstack_quant_core::dates::Date;
    /// # use std::sync::Arc;
    /// # use time::Month;
    /// # let hazard = Arc::new(HazardCurve::builder("CDX")
    /// #     .base_date(Date::from_calendar_date(2024, Month::January, 1).expect("Valid date"))
    /// #     .recovery_rate(0.40)
    /// #     .knots([(1.0, 0.01), (5.0, 0.015)])
    /// .day_count(finstack_quant_core::dates::DayCount::Act365F)
    /// #     .build()
    /// #     .expect("... creation should succeed"));
    /// # let base_corr = Arc::new(BaseCorrelationCurve::builder("CDX-BC")
    /// #     .knots([(3.0, 0.25), (10.0, 0.55)])
    /// #     .build()
    /// #     .expect("... creation should succeed"));
    /// # let data = CreditIndexData::builder()
    /// #     .homogeneous(125, 0.4)
    /// #     .index_credit_curve(Arc::clone(&hazard))
    /// #     .base_correlation_curve(Arc::clone(&base_corr))
    /// #     .build()
    /// #     .expect("... builder should succeed");
    /// # let ctx = MarketContext::new().insert(hazard).expect("insert market curve").insert(base_corr).expect("insert market curve")
    /// #     .insert_credit_index("CDX-IG", data).expect("index dependencies are present");
    /// let idx = ctx.get_credit_index("CDX-IG").expect("Credit index should exist");
    /// assert_eq!(idx.num_constituents(), 125);
    /// ```
    pub fn get_credit_index(&self, id: impl AsRef<str>) -> Result<Arc<CreditIndexData>> {
        self.get_cloned(self.credit_indices.as_ref(), id.as_ref())
    }

    /// Resolve the owner of a correlation curve and all its authorized uses.
    ///
    /// A numeric curve can back multiple contracts in one pool. A parameter
    /// shock affects all of them. Registration enforces one owner and a
    /// common origin across the curve's bindings.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Exact base correlation curve ID in the curve store.
    /// * `as_of` - Effective market date. No selected binding may originate later.
    ///
    /// # Errors
    ///
    /// Rejects an unbound curve or an origin after the effective market date.
    pub fn get_tranche_correlation_scope(
        &self,
        curve_id: &CurveId,
        as_of: crate::dates::Date,
    ) -> Result<(
        CurveId,
        Vec<crate::market_data::term_structures::TrancheCorrelationBinding>,
    )> {
        for (id, index) in self
            .credit_indices
            .as_deref()
            .into_iter()
            .flat_map(|map| map.iter())
        {
            let bindings: Vec<_> = index
                .correlation_bindings()
                .iter()
                .filter(|binding| &binding.curve_id == curve_id)
                .cloned()
                .collect();
            if bindings.iter().any(|binding| binding.market_origin > as_of) {
                return Err(crate::Error::Validation(format!(
                    "base correlation {curve_id} originates after {as_of}"
                )));
            }
            if !bindings.is_empty() {
                return Ok((id.clone(), bindings));
            }
        }
        Err(crate::Error::Validation(format!(
            "base correlation {curve_id} has no qualified tranche binding"
        )))
    }

    /// Resolve the pool and correlation for a tranche's exact contract.
    ///
    /// # Arguments
    ///
    /// * `id` - Market ID of the credit index and its constituent pool.
    /// * `series` - Published index series.
    /// * `index_version` - Published version within the series, starting at one.
    /// * `maturity` - Literal contractual maturity before business-day adjustment.
    ///
    /// # Errors
    ///
    /// Returns an error if the index or its dated correlation binding is missing.
    pub fn get_tranche_index(
        &self,
        id: impl AsRef<str>,
        series: u16,
        index_version: u16,
        maturity: crate::dates::Date,
    ) -> Result<Arc<CreditIndexData>> {
        let index = self.get_credit_index(id.as_ref())?;
        let binding = index.correlation_bindings.iter().find(|b| b.series == series && b.index_version == index_version && b.maturity == maturity)
            .ok_or_else(|| crate::Error::Validation(format!("No correlation binding for {} series {series} version {index_version} maturing {maturity}", id.as_ref())))?;
        let curve = self.get_base_correlation(&binding.curve_id)?;
        if Arc::ptr_eq(&index.base_correlation_curve, &curve) {
            return Ok(index);
        }
        let mut selected = index.as_ref().clone();
        selected.base_correlation_curve = curve;
        Ok(Arc::new(selected))
    }

    /// Clone a SABR volatility cube by identifier.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier is not present.
    pub fn get_vol_cube(&self, id: impl AsRef<str>) -> Result<Arc<VolCube>> {
        self.get_cloned(self.vol_cubes.as_ref(), id.as_ref())
    }
}
