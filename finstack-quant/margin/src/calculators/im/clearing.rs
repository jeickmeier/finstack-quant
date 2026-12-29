//! Clearing house IM calculator — **conservative proxy, not a CCP replication**.
//!
//! This calculator does NOT replicate any CCP's SPAN or VaR methodology. It
//! scales an explicit exposure base (`Marginable::im_exposure_base`) by a
//! conservative rate sourced from the margin registry. Results carry
//! `ImResult::approximation == true` and emit a `tracing::warn!`.

use crate::Marginable;
use crate::calculators::traits::{ImCalculator, ImResult};
use crate::registry::{CcpParams, default_ccp_params};
use crate::types::ImMethodology;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// CCP methodology type.
///
/// Represents the clearing-house rulebook used to source conservative fallback
/// parameters such as MPOR and the decimal conservative-rate proxy.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum CcpMethodology {
    /// LCH SwapClear (VaR-based for IRS)
    LchSwapClear,
    /// LCH CDSClear
    LchCdsClear,
    /// CME Clearing (SPAN-based)
    Cme,
    /// ICE Clear Credit (for CDS/CDX)
    IceClearCredit,
    /// ICE Clear US
    IceClearUs,
    /// JSCC (Japan)
    Jscc,
    /// Eurex
    Eurex,
    /// Conservative exposure-times-rate fallback for an unknown CCP.
    GenericProxy,
}

impl std::fmt::Display for CcpMethodology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CcpMethodology::LchSwapClear => write!(f, "LCH SwapClear"),
            CcpMethodology::LchCdsClear => write!(f, "LCH CDSClear"),
            CcpMethodology::Cme => write!(f, "CME"),
            CcpMethodology::IceClearCredit => write!(f, "ICE Clear Credit"),
            CcpMethodology::IceClearUs => write!(f, "ICE Clear US"),
            CcpMethodology::Jscc => write!(f, "JSCC"),
            CcpMethodology::Eurex => write!(f, "Eurex"),
            CcpMethodology::GenericProxy => write!(f, "Generic proxy"),
        }
    }
}

impl CcpMethodology {
    /// Choose a CCP methodology from a CCP display name.
    ///
    /// The mapping is heuristic and string-based:
    /// - Bare `"ICE"` and credit-qualified ICE names (`"ICE Clear Credit"`,
    ///   `"ice_credit"`, `"ICE CDS"`) map to [`CcpMethodology::IceClearCredit`],
    ///   matching `data/margin/ccp_methodologies.v1.json`.
    /// - Explicitly US-qualified ICE names without `"credit"`/`"cds"`
    ///   (`"ICE Clear US"`, `"ice_clear_us"`, `"ice_us"`, `"ICE US"`) map to
    ///   [`CcpMethodology::IceClearUs`].
    /// - Unknown names fall back to [`CcpMethodology::GenericProxy`].
    ///
    /// # Arguments
    ///
    /// * `ccp` - Human-readable CCP name such as `"LCH"`, `"ICE"`, or `"ICE Clear US"`
    ///
    /// # Returns
    ///
    /// The closest built-in CCP methodology.
    #[must_use]
    pub fn from_ccp_name(ccp: &str) -> Self {
        let normalized = ccp.trim().to_ascii_lowercase();
        let is_credit = normalized.contains("credit") || normalized.contains("cds");

        if normalized.contains("lch") {
            if is_credit {
                CcpMethodology::LchCdsClear
            } else {
                CcpMethodology::LchSwapClear
            }
        } else if normalized.contains("ice") {
            let is_us = normalized
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|token| token == "us");
            if is_us && !is_credit {
                CcpMethodology::IceClearUs
            } else {
                CcpMethodology::IceClearCredit
            }
        } else if normalized.contains("cme") {
            CcpMethodology::Cme
        } else if normalized.contains("jscc") {
            CcpMethodology::Jscc
        } else if normalized.contains("eurex") {
            CcpMethodology::Eurex
        } else {
            CcpMethodology::GenericProxy
        }
    }
}

/// Clearing house IM calculator — a conservative proxy, not a CCP replication.
///
/// Provides CCP-specific initial-margin approximations for cleared derivatives.
/// It requires [`Marginable::im_exposure_base`] and scales that explicit CCP
/// exposure base by a conservative rate. It refuses to use current MtM as a
/// pseudo-notional.
///
/// # Conventions
///
/// - `conservative_rate` values are decimal fractions, so `0.02` means 2%.
/// - MPOR is expressed in business days.
/// - Calculations use [`Marginable::im_exposure_base`], not current MtM.
///
/// # Example
///
/// ```
/// use finstack_quant_core::{currency::Currency, money::Money};
/// # fn main() -> finstack_quant_core::Result<()> {
/// use finstack_quant_margin::calculators::im::{ClearingHouseImCalculator, CcpMethodology};
/// let calc = ClearingHouseImCalculator::new(CcpMethodology::LchSwapClear);
/// // Conservative proxy at 2% of the USD exposure base.
/// let im = calc.calculate_conservative(Money::from((100_000_000_i64, Currency::USD)))?;
/// assert_eq!(im, Money::from((2_000_000_i64, Currency::USD)));
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
/// - Quantitative Risk Management: `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
#[derive(Debug, Clone)]
pub struct ClearingHouseImCalculator {
    /// CCP methodology
    pub methodology: CcpMethodology,
}

impl ClearingHouseImCalculator {
    /// Create a new calculator for a specific CCP methodology.
    ///
    /// # Arguments
    ///
    /// * `methodology` - CCP rule set used to resolve conservative fallback parameters
    ///
    /// # Returns
    ///
    /// A calculator using registry-backed conservative proxy parameters.
    #[must_use]
    pub fn new(methodology: CcpMethodology) -> Self {
        Self { methodology }
    }

    /// Create a calculator from a CCP display name.
    ///
    /// # Arguments
    ///
    /// * `ccp` - Human-readable CCP name passed to [`CcpMethodology::from_ccp_name`]
    ///
    /// # Returns
    ///
    /// A calculator using the inferred built-in methodology.
    #[must_use]
    pub fn for_ccp(ccp: &str) -> Self {
        Self::new(CcpMethodology::from_ccp_name(ccp))
    }

    /// Calculate a conservative fallback IM amount from an exposure proxy.
    ///
    /// # Arguments
    ///
    /// * `exposure_base` - CCP-approved exposure base to scale, such as scan-risk
    ///   base, regulatory notional, or another house-defined proxy
    ///
    /// # Returns
    ///
    /// `|exposure_base| × conservative_rate`, where the rate is a decimal fraction.
    ///
    /// # Errors
    ///
    /// Returns an error when the conservative rate is non-finite or the
    /// scaled amount overflows the Decimal amount range.
    pub fn calculate_conservative(&self, exposure_base: Money) -> Result<Money> {
        super::conservative_im(exposure_base, self.params().conservative_rate)
    }

    fn params(&self) -> CcpParams {
        default_ccp_params(&self.methodology)
    }
}

impl ImCalculator for ClearingHouseImCalculator {
    fn calculate(
        &self,
        instrument: &dyn Marginable,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<ImResult> {
        let mpor_days = self.params().mpor_days;
        let exposure_base = super::require_im_exposure_base(
            "ClearingHouse",
            instrument,
            context,
            as_of,
            "an explicit CCP exposure base",
        )?;
        let im_amount = self.calculate_conservative(exposure_base)?;

        tracing::warn!(
            methodology = %self.methodology,
            instrument = instrument.id(),
            "CCP IM computed via conservative proxy (|exposure_base| x rate); \
             this is NOT a SPAN/VaR replication of the CCP's methodology"
        );

        let mut result = ImResult::with_single_breakdown(
            im_amount,
            ImMethodology::ClearingHouse,
            as_of,
            mpor_days,
            self.methodology.to_string(),
        );
        result.approximation = true;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculators::im::inputs::TradeInputs;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;

    #[test]
    fn ccp_methodology_display() {
        assert_eq!(CcpMethodology::LchSwapClear.to_string(), "LCH SwapClear");
        assert_eq!(
            CcpMethodology::IceClearCredit.to_string(),
            "ICE Clear Credit"
        );
    }

    #[test]
    fn conservative_rates() {
        let lch =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::LchSwapClear);
        let ice =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::IceClearCredit);
        assert_eq!(lch.params().conservative_rate, 0.02);
        assert_eq!(ice.params().conservative_rate, 0.10);
    }

    #[test]
    fn mpor_days() {
        let lch =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::LchSwapClear);
        let cme = ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::Cme);
        assert_eq!(lch.params().mpor_days, 5);
        assert_eq!(cme.params().mpor_days, 5);
    }

    #[test]
    fn conservative_calculation() {
        let calc =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::LchSwapClear);
        let notional = Money::from((100_000_000_i64, Currency::USD));
        let im = calc
            .calculate_conservative(notional)
            .expect("conservative im");

        // LCH SwapClear ~2%
        assert_eq!(im.amount(), 2_000_000.0);
    }

    #[test]
    fn ice_clear_credit_calculation() {
        let calc =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::IceClearCredit);
        let notional = Money::from((50_000_000_i64, Currency::USD));
        let im = calc
            .calculate_conservative(notional)
            .expect("conservative im");

        // ICE Clear Credit ~10%
        assert_eq!(im.amount(), 5_000_000.0);
    }

    #[test]
    fn ccp_name_mapping() {
        assert_eq!(
            CcpMethodology::from_ccp_name("LCH"),
            CcpMethodology::LchSwapClear
        );
        assert_eq!(
            CcpMethodology::from_ccp_name("LCH CDSClear"),
            CcpMethodology::LchCdsClear
        );
        for name in [
            "ICE",
            "ice",
            "ICE Clear Credit",
            "ice_clear_credit",
            "ice_credit",
            "ICE CDS",
        ] {
            assert_eq!(
                CcpMethodology::from_ccp_name(name),
                CcpMethodology::IceClearCredit,
                "expected IceClearCredit for {name:?}"
            );
        }
        for name in ["ICE Clear US", "ice_clear_us", "ice_us", "ICE US"] {
            assert_eq!(
                CcpMethodology::from_ccp_name(name),
                CcpMethodology::IceClearUs,
                "expected IceClearUs for {name:?}"
            );
        }
        assert_eq!(
            CcpMethodology::from_ccp_name("UnknownCCP"),
            CcpMethodology::GenericProxy
        );
    }

    #[test]
    fn fails_closed_without_exposure_base() {
        let calc =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::LchSwapClear);
        let instrument = TradeInputs {
            id: "CCP-MISSING",
            mtm: Money::zero(Currency::USD),
            exposure: None,
            sensitivities: crate::types::SimmSensitivities::new(Currency::USD),
        };
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date");

        let err = calc
            .calculate(&instrument, &market, as_of)
            .expect_err("CCP IM must not use zero MtM as a notional proxy");

        assert!(
            err.to_string().contains("exposure base"),
            "expected missing exposure-base error, got {err}"
        );
    }

    #[test]
    fn conservative_fallback_is_marked_as_approximation() {
        // The calculator scales the exposure base by the conservative rate.
        // That number is a proxy, not SPAN/VaR — the result must say so.
        let calc =
            ClearingHouseImCalculator::new(crate::calculators::im::CcpMethodology::LchSwapClear);
        let inst = TradeInputs {
            id: "CCP",
            mtm: Money::from((250_000_i64, Currency::USD)),
            exposure: Some(Money::from((100_000_000_i64, Currency::USD))),
            sensitivities: crate::types::SimmSensitivities::new(Currency::USD),
        };
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date");

        let im = calc.calculate(&inst, &market, as_of).expect("im");
        assert!(
            im.approximation,
            "conservative proxy must set approximation = true"
        );
        assert_eq!(im.amount.amount(), 2_000_000.0); // 2% of 100mm
    }
}
