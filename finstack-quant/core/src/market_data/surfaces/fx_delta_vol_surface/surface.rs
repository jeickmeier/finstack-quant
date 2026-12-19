//! FX delta volatility surface and validated inputs.

use super::super::VolQuoteType;
use super::delta_math::recover_fx_wing_vols;
use crate::{dates::VolatilityClock, error::InputError, money::fx::CurrencyPair, types::CurveId};

/// Construction parameters for [`FxDeltaVolSurface::from_params`].
#[derive(Clone, Debug, PartialEq, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FxDeltaVolSurfaceParams {
    /// Unique non-empty surface identifier.
    pub id: CurveId,
    /// Currency pair (`base/quote`) whose forward is expressed in quote units per base unit.
    pub pair: CurrencyPair,
    /// Strictly increasing positive expiry times in years.
    pub expiries: Vec<f64>,
    /// Positive ATM delta-neutral-straddle volatilities per expiry (decimal).
    pub atm_vols: Vec<f64>,
    /// 25-delta risk reversals per expiry (`sigma_call - sigma_put`, decimal).
    pub rr_25d: Vec<f64>,
    /// 25-delta arithmetic smile butterflies per expiry (decimal).
    pub bf_25d: Vec<f64>,
    /// Optional 10-delta risk reversals per expiry; must be paired with `bf_10d`.
    pub rr_10d: Option<Vec<f64>>,
    /// Optional 10-delta arithmetic smile butterflies per expiry; must be paired with `rr_10d`.
    pub bf_10d: Option<Vec<f64>>,
    /// Optional volatility clock translating calendar expiry dates into numeric expiry times.
    #[serde(default)]
    pub expiry_clock: Option<VolatilityClock>,
}

/// Delta-quoted FX volatility surface.
///
/// Stores market-standard FX vol quotes (ATM DNS, 25-delta risk-reversal,
/// 25-delta arithmetic smile butterfly, optional 10-delta wings) together with
/// an explicit currency pair and optional [`VolatilityClock`]. Models-layer
/// functions perform delta conversion and volatility evaluation.
///
/// The quote profile is fixed: wing deltas are premium-unadjusted forward
/// deltas (`Delta_call = N(d1)`), the ATM strike is the forward delta-neutral
/// straddle, and butterflies are arithmetic smile butterflies
/// (`BF = 0.5 * (sigma_call + sigma_put) - sigma_ATM`). Quotes in another
/// convention must be converted before construction.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
/// use finstack_quant_core::money::fx::CurrencyPair;
///
/// let pair = CurrencyPair::new(Currency::EUR, Currency::USD)?;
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
/// })?;
///
/// assert_eq!(surface.expiries().len(), 3);
/// assert!((surface.atm_vols()[0] - 0.08).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "FxDeltaVolSurfaceParams")]
#[schemars(try_from = "FxDeltaVolSurfaceParams")]
pub struct FxDeltaVolSurface {
    id: CurveId,
    /// Currency pair (`base/quote`) matching quoted FX forward orientation.
    pair: CurrencyPair,
    /// Expiry times in years (strictly increasing, all positive).
    expiries: Vec<f64>,
    /// ATM delta-neutral straddle vols per expiry.
    atm_vols: Vec<f64>,
    /// 25-delta risk reversal per expiry (call vol - put vol).
    rr_25d: Vec<f64>,
    /// 25-delta arithmetic smile butterfly per expiry (wing avg - ATM).
    bf_25d: Vec<f64>,
    /// Optional 10-delta risk reversal per expiry.
    rr_10d: Option<Vec<f64>>,
    /// Optional 10-delta arithmetic smile butterfly per expiry.
    bf_10d: Option<Vec<f64>>,
    /// Optional volatility clock translating calendar expiry dates to `expiries`.
    expiry_clock: Option<VolatilityClock>,
}

impl TryFrom<FxDeltaVolSurfaceParams> for FxDeltaVolSurface {
    type Error = crate::Error;

    fn try_from(params: FxDeltaVolSurfaceParams) -> crate::Result<Self> {
        Self::from_params(params)
    }
}

impl FxDeltaVolSurface {
    /// Construct and validate an [`FxDeltaVolSurface`] from explicit [`FxDeltaVolSurfaceParams`].
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, pair, expiry/quote vectors, and optional clock.
    ///
    /// # Errors
    ///
    /// Returns an error if `id` is empty, `pair` has identical base and quote currencies,
    /// `rr_10d`/`bf_10d` are unpaired, any quote vector is empty or mismatched in length,
    /// `expiries` are non-positive/non-finite/non-increasing, or any ATM/wing volatility
    /// recovered via [`recover_fx_wing_vols`] is non-positive or non-finite.
    pub fn from_params(params: FxDeltaVolSurfaceParams) -> crate::Result<Self> {
        if params.id.as_str().trim().is_empty() {
            return Err(crate::Error::Validation(
                "FX delta vol surface id cannot be empty".to_string(),
            ));
        }
        let pair = CurrencyPair::new(params.pair.base, params.pair.quote)?;
        Self::validate(
            &params.expiries,
            &params.atm_vols,
            &params.rr_25d,
            &params.bf_25d,
            params.rr_10d.as_deref(),
            params.bf_10d.as_deref(),
        )?;
        Ok(Self {
            id: params.id,
            pair,
            expiries: params.expiries,
            atm_vols: params.atm_vols,
            rr_25d: params.rr_25d,
            bf_25d: params.bf_25d,
            rr_10d: params.rr_10d,
            bf_10d: params.bf_10d,
            expiry_clock: params.expiry_clock,
        })
    }

    /// Surface identifier.
    #[inline]
    pub fn id(&self) -> &CurveId {
        &self.id
    }

    /// Currency pair (`base/quote`) whose forwards are quoted in `quote` per `base`.
    #[inline]
    pub const fn pair(&self) -> CurrencyPair {
        self.pair
    }

    /// Expiry times (years).
    #[inline]
    pub fn expiries(&self) -> &[f64] {
        &self.expiries
    }

    /// Return the ATM delta-neutral-straddle volatility nodes.
    pub fn atm_vols(&self) -> &[f64] {
        &self.atm_vols
    }

    /// Return the 25-delta risk-reversal quote nodes.
    pub fn rr_25d(&self) -> &[f64] {
        &self.rr_25d
    }

    /// Return the 25-delta butterfly quote nodes.
    pub fn bf_25d(&self) -> &[f64] {
        &self.bf_25d
    }

    /// Return the optional 10-delta risk-reversal quote nodes.
    pub fn rr_10d(&self) -> Option<&[f64]> {
        self.rr_10d.as_deref()
    }

    /// Return the optional 10-delta butterfly quote nodes.
    pub fn bf_10d(&self) -> Option<&[f64]> {
        self.bf_10d.as_deref()
    }

    /// Quoting convention of the stored implied volatilities (`black_lognormal`).
    #[inline]
    pub fn quote_type(&self) -> VolQuoteType {
        VolQuoteType::BlackLognormal
    }

    /// Optional volatility clock recording the date-to-expiry basis.
    #[inline]
    pub const fn expiry_clock(&self) -> Option<&VolatilityClock> {
        self.expiry_clock.as_ref()
    }

    /// Attach or replace the source volatility clock without transforming stored quotes.
    ///
    /// # Arguments
    ///
    /// * `clock` - Volatility clock defining the reference date and day-count convention
    ///   used to map option expiry dates to grid expiry times.
    pub fn with_expiry_clock(mut self, clock: VolatilityClock) -> Self {
        self.expiry_clock = Some(clock);
        self
    }

    fn validate(
        expiries: &[f64],
        atm_vols: &[f64],
        rr_25d: &[f64],
        bf_25d: &[f64],
        rr_10d: Option<&[f64]>,
        bf_10d: Option<&[f64]>,
    ) -> crate::Result<()> {
        if rr_10d.is_some() != bf_10d.is_some() {
            return Err(crate::Error::Validation(
                "rr_10d and bf_10d must both be provided or both omitted".into(),
            ));
        }
        if expiries.is_empty() || atm_vols.is_empty() {
            return Err(InputError::TooFewPoints.into());
        }

        let n = expiries.len();
        if atm_vols.len() != n || rr_25d.len() != n || bf_25d.len() != n {
            return Err(InputError::DimensionMismatch.into());
        }
        if let Some(rr) = rr_10d
            && rr.len() != n
        {
            return Err(InputError::DimensionMismatch.into());
        }
        if let Some(bf) = bf_10d
            && bf.len() != n
        {
            return Err(InputError::DimensionMismatch.into());
        }

        for &t in expiries {
            if !t.is_finite() || t <= 0.0 {
                return Err(InputError::NonPositiveValue.into());
            }
        }
        for w in expiries.windows(2) {
            if w[1] <= w[0] {
                return Err(InputError::NonMonotonicKnots.into());
            }
        }

        for &v in atm_vols {
            if !v.is_finite() || v <= 0.0 {
                return Err(InputError::NonPositiveValue.into());
            }
        }

        for ((&atm, &rr), &bf) in atm_vols.iter().zip(rr_25d.iter()).zip(bf_25d.iter()) {
            recover_fx_wing_vols(atm, rr, bf)?;
        }
        if let (Some(rr10), Some(bf10)) = (rr_10d, bf_10d) {
            for ((&atm, &rr), &bf) in atm_vols.iter().zip(rr10.iter()).zip(bf10.iter()) {
                recover_fx_wing_vols(atm, rr, bf)?;
            }
        }

        Ok(())
    }
}
