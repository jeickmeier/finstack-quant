//! Traits for marginable instruments.
//!
//! Defines the common interface for instruments that support margin calculations,
//! enabling uniform margin metric calculation and portfolio aggregation.

use crate::types::OtcMarginSpec;
use crate::types::{NettingSetId, SimmSensitivities};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Trait for instruments that support margin calculations.
///
/// This is a standalone trait so `finstack-quant-margin` has no dependency on
/// `finstack-quant-valuations`. Concrete implementations live in valuations as a
/// bridge layer.
///
/// # Conventions
///
/// - [`Self::mtm_for_vm`] returns the current mark-to-market in instrument or
///   reporting currency units, not basis points.
/// - [`Self::regulatory_notional`] returns the effective notional schedule IM
///   scales; [`Self::im_exposure_base`] returns an explicit CCP scan-risk
///   proxy, collateral value or other methodology-specific exposure base for
///   the CCP-proxy and haircut IM calculators. It must not fall back to current
///   MtM unless that is explicitly the regulatory exposure input for the
///   instrument.
/// - [`Self::simm_sensitivities`] must return sensitivities in the units
///   documented by [`crate::types::SimmSensitivities`], especially for DV01/CS01-style
///   inputs where decimal-vs-basis-point mistakes materially change IM.
pub trait Marginable: Send + Sync {
    /// Get the instrument's unique identifier.
    fn id(&self) -> &str;

    /// Get the OTC margin specification for this instrument.
    fn margin_spec(&self) -> Option<&OtcMarginSpec>;

    /// Get the netting set identifier for margin aggregation.
    fn netting_set_id(&self) -> Option<NettingSetId>;

    /// Calculate SIMM sensitivities for this instrument.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data used to produce the sensitivities
    /// * `as_of` - Valuation date for the sensitivity snapshot
    ///
    /// # Returns
    ///
    /// A [`SimmSensitivities`] value whose buckets use the conventions in
    /// [`crate::types::SimmSensitivities`]. In particular, delta and vega values should
    /// already be expressed in currency amounts per the SIMM risk measure being
    /// populated rather than raw quote moves.
    ///
    /// This method always performs a full recompute from the supplied
    /// market state.
    ///
    /// # Errors
    ///
    /// Returns an error when the instrument cannot produce a consistent SIMM
    /// sensitivity set for the requested market state.
    ///
    /// # References
    ///
    /// - ISDA SIMM: `docs/REFERENCES.md#isda-simm`
    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities>;

    /// Get the current mark-to-market value used for margin calculations.
    ///
    /// This value is the exposure base for variation margin only. Schedule IM
    /// reads [`Self::regulatory_notional`], while CCP-proxy and haircut IM
    /// read [`Self::im_exposure_base`].
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context supplying discount curves, surfaces,
    ///   and quotes required to value the instrument.
    /// * `as_of` - Valuation date for the mark-to-market snapshot.
    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money>;

    /// Get the explicit exposure base for CCP-proxy and haircut IM methods.
    ///
    /// CCP conservative-rate proxies and haircut IM scale an explicit CCP
    /// scan-risk base or collateral exposure amount rather than current MtM,
    /// whereas schedule IM reads [`Self::regulatory_notional`]. Returning
    /// `None` makes those proxy paths fail closed rather than silently using
    /// current MtM as a pseudo-notional.
    ///
    /// # Arguments
    ///
    /// * `market` - Market data context used if the instrument derives its
    ///   exposure base from live market data.
    /// * `as_of` - Valuation date for the exposure-base snapshot.
    ///
    /// # Default behavior
    ///
    /// Returns `Ok(None)` so existing instruments keep compiling but cannot
    /// accidentally receive CCP-proxy or haircut IM without supplying an
    /// explicit exposure base or an external IM source.
    fn im_exposure_base(&self, market: &MarketContext, as_of: Date) -> Result<Option<Money>> {
        let _ = (market, as_of);
        Ok(None)
    }

    /// Get the regulatory notional the BCBS-IOSCO schedule IM scales.
    ///
    /// The trade's effective notional in its own currency, independent of the
    /// market: for a bullet swap, CDS or total return swap its contract
    /// notional, for a CDS index its outstanding notional. Unlike
    /// [`Self::im_exposure_base`] it is not a CCP scan-risk or collateral
    /// base, so CCP-proxy and haircut IM never read it.
    ///
    /// # Default behavior
    ///
    /// Returns `Ok(None)`, so schedule IM fails closed for a trade that does
    /// not state its regulatory notional.
    ///
    /// # Errors
    ///
    /// Returns an error when the notional cannot be formed (for example a
    /// non-finite outstanding amount).
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(None)
    }
}
