//! Option greeks implementation used by the traits subsystem.
//!
// Option risk metric providers

use crate::metrics::{MetricContext, MetricId};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;

/// Supported option greek requests for the consolidated provider API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionGreekKind {
    /// Cash delta in instrument metric convention.
    Delta,
    /// Cash gamma in instrument metric convention.
    Gamma,
    /// Cash vega per 1 vol point.
    Vega,
    /// Theta per instrument day-count convention.
    Theta,
    /// Domestic rho per 1bp.
    Rho,
    /// Foreign/dividend rho per 1bp.
    ForeignRho,
    /// Vanna in instrument bump convention.
    Vanna,
    /// Volga in instrument bump convention.
    Volga,
}

impl OptionGreekKind {
    /// The metric identifier this greek is reported under.
    #[must_use]
    pub fn metric_id(self) -> MetricId {
        match self {
            Self::Delta => MetricId::Delta,
            Self::Gamma => MetricId::Gamma,
            Self::Vega => MetricId::Vega,
            Self::Theta => MetricId::Theta,
            Self::Rho => MetricId::Rho,
            Self::ForeignRho => MetricId::ForeignRho,
            Self::Vanna => MetricId::Vanna,
            Self::Volga => MetricId::Volga,
        }
    }
}

/// Finite-difference bump sizes passed to every [`OptionGreeksProvider`] method.
///
/// The metric layer resolves them from the `valuations.sensitivities.v1`
/// `FinstackConfig` extension layered with
/// `metric_pricing_overrides.bump_config`, so a provider never reads bump
/// sizes from anywhere else. [`GreekBumps::default`] holds the library
/// defaults: a 1% relative spot bump, a 1 vol-point absolute volatility bump
/// and a 1bp parallel rate bump.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_core::instruments::GreekBumps;
///
/// let bumps = GreekBumps::default();
/// assert_eq!(bumps.spot_bump_decimal, 0.01);
/// assert_eq!(bumps.vol_bump_decimal, 0.01);
/// assert_eq!(bumps.rate_bump_bp, 1.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GreekBumps {
    /// Relative spot bump as a decimal fraction of spot (0.01 = 1%).
    pub spot_bump_decimal: f64,
    /// Absolute volatility bump in decimal volatility (0.01 = 1 vol point).
    pub vol_bump_decimal: f64,
    /// Parallel rate bump in basis points (1.0 = 1bp).
    pub rate_bump_bp: f64,
}

impl Default for GreekBumps {
    fn default() -> Self {
        (&crate::metrics::sensitivities::bump_config::SensitivitiesConfig::default()).into()
    }
}

/// Inputs needed to request a specific option greek.
///
/// `base_pv` is required only for [`OptionGreekKind::Volga`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionGreeksRequest {
    /// The greek being requested.
    pub greek: OptionGreekKind,
    /// Base PV required by some greeks such as volga.
    pub base_pv: Option<f64>,
    /// Finite-difference bump sizes resolved by the metric layer.
    pub bumps: GreekBumps,
}

impl OptionGreeksRequest {
    /// Return the requested base PV or an error when it is required but missing.
    pub fn require_base_pv(self) -> finstack_quant_core::Result<f64> {
        self.base_pv.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "OptionGreekKind::Volga requires base_pv in OptionGreeksRequest".to_string(),
            )
        })
    }
}

/// Sparse option greek payload returned by [`OptionGreeksProvider`].
///
/// Providers should populate the requested field when it is supported for the
/// instrument and leave unsupported greeks as `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OptionGreeks {
    /// Cash delta in instrument metric convention.
    pub delta: Option<f64>,
    /// Cash gamma in instrument metric convention.
    pub gamma: Option<f64>,
    /// Cash vega per 1 vol point.
    pub vega: Option<f64>,
    /// Theta per instrument day-count convention.
    pub theta: Option<f64>,
    /// Domestic rho per 1bp.
    pub rho_bp: Option<f64>,
    /// Foreign/dividend rho per 1bp.
    pub foreign_rho_bp: Option<f64>,
    /// Vanna in instrument bump convention.
    pub vanna: Option<f64>,
    /// Volga in instrument bump convention.
    pub volga: Option<f64>,
}

/// Consolidated option greek provider.
///
/// Implementations return a sparse [`OptionGreeks`] payload keyed by the
/// requested [`OptionGreekKind`]. Callers should interpret `None` as "not
/// supported for this instrument" rather than as a zero-valued greek.
pub trait OptionGreeksProvider: Send + Sync {
    /// Return the requested greek in a sparse [`OptionGreeks`] payload.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data used for base and bumped repricing.
    /// * `as_of` - Valuation date.
    /// * `request` - Requested greek, optional base PV (required for volga) and
    ///   the resolved finite-difference bump sizes.
    fn option_greeks(
        &self,
        market: &MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks>;

    /// Compute a native Greek using any model state retained by the base pricer.
    ///
    /// # Arguments
    ///
    /// * `context` - The current valuation's market, effective date and private pricing
    ///   state. The default implementation requires only its market and date.
    /// * `request` - Selected Greek and its resolved finite-difference widths, in the
    ///   same units as [`Self::option_greeks`].
    fn option_greeks_with_context(
        &self,
        context: &MetricContext,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        self.option_greeks(&context.curves, context.as_of, request)
    }

    /// Price `kind` under a pricing model other than the instrument's native
    /// one.
    ///
    /// The generic option-greek calculator calls this when the metric context
    /// selected a model that differs from the instrument's default model;
    /// [`OptionGreeksProvider::option_greeks`] answers only for the native
    /// model. Providers that can differentiate a selected valuation function
    /// (holding its explicit model parameters fixed) override it.
    ///
    /// # Arguments
    ///
    /// * `kind` - The greek requested.
    /// * `context` - Metric context carrying the selected model dispatch, the
    ///   market, the valuation date and the bump configuration.
    ///
    /// # Returns
    ///
    /// `Some(value)` when the provider priced the greek under the selected
    /// model; `None` when the native greeks apply after all (for example once
    /// an exercise resolved the option's remaining claim).
    ///
    /// # Errors
    ///
    /// The default rejects every selected model: the provider implements its
    /// native model only.
    fn selected_model_greek(
        &self,
        kind: OptionGreekKind,
        context: &mut MetricContext,
    ) -> finstack_quant_core::Result<Option<f64>> {
        Err(finstack_quant_core::Error::Validation(format!(
            "Native {} is unavailable for selected model {:?} on {}; use a selected-model market sensitivity",
            kind.metric_id(),
            context.pricing_model(),
            context.instrument.id()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct DeltaOnlyProvider;

    impl OptionGreeksProvider for DeltaOnlyProvider {
        fn option_greeks(
            &self,
            market: &finstack_quant_core::market_data::context::MarketContext,
            as_of: finstack_quant_core::dates::Date,
            request: &crate::instruments::OptionGreeksRequest,
        ) -> finstack_quant_core::Result<crate::instruments::OptionGreeks> {
            let mut greeks = crate::instruments::OptionGreeks::default();
            if request.greek == OptionGreekKind::Delta {
                greeks.delta = self.option_delta(market, as_of, request.bumps)?;
            }
            Ok(greeks)
        }
    }
    impl DeltaOnlyProvider {
        fn option_delta(
            &self,
            _market: &MarketContext,
            _as_of: Date,
            _bumps: GreekBumps,
        ) -> finstack_quant_core::Result<Option<f64>> {
            Ok(Some(42.0))
        }
    }

    #[test]
    fn provider_returns_requested_sparse_greek() {
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2026, time::Month::January, 1).expect("valid date");
        let greeks = DeltaOnlyProvider
            .option_greeks(
                &market,
                as_of,
                &OptionGreeksRequest {
                    greek: OptionGreekKind::Delta,
                    base_pv: None,
                    bumps: GreekBumps::default(),
                },
            )
            .expect("delta should compute");

        assert_eq!(greeks.delta, Some(42.0));
        assert_eq!(greeks.gamma, None);
    }
}
