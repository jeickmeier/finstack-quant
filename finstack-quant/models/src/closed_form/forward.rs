//! Checked forward-measure option entry points for host bindings.
//!
//! All three premiums and forward Greeks use the same unit numeraire.
//! The product owner applies its discount factor or annuity exactly once.
//! Singular prices remain available with an absent Greek bundle.
//!
//! # References
//!
//! - Black, F. (1976), "The pricing of commodity contracts". `docs/REFERENCES.md#black-1976`
//! - Bachelier, L. (1900), "Theorie de la speculation". `docs/REFERENCES.md#bachelier-1900`
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_models::types::OptionType;
//! use finstack_quant_models::closed_form::{black76_greeks, black76_price};
//!
//! let price = black76_price(100.0, 100.0, 0.2, 1.0, OptionType::Call)?;
//! assert!((price - 7.9656).abs() < 1e-4);
//! let greeks = black76_greeks(100.0, 100.0, 0.2, 1.0, OptionType::Call)?.expect("regular domain");
//! assert!((greeks.get_delta() - 0.5398).abs() < 1e-4);
//! assert!(black76_price(100.0, 100.0, -0.2, 1.0, OptionType::Call).is_err());
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use finstack_quant_core::Result;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};

use super::vanilla::checked_closed_form_value;
use super::{
    bachelier_call, bachelier_delta_call, bachelier_delta_put, bachelier_gamma, bachelier_put,
    bachelier_vega, black_call, black_delta_call, black_delta_put, black_gamma, black_put,
    black_vega,
};
use crate::types::OptionType;

/// Undiscounted forward Greeks of a European option on a forward.
///
/// Returned by [`black76_greeks`] and [`bachelier_greeks`]. `delta` and
/// `gamma` are with respect to the forward; `vega` is per unit (1.0) change in
/// the model volatility (lognormal decimal for Black-76, absolute normal vol
/// for Bachelier). Multiply by the discount factor or annuity for present-value
/// sensitivities. Every field is finite when produced by those functions.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::types::OptionType;
/// use finstack_quant_models::closed_form::bachelier_greeks;
///
/// let g = bachelier_greeks(0.03, 0.03, 0.0075, 1.0, OptionType::Call)?.expect("regular domain");
/// assert!((g.get_delta() - 0.5).abs() < 1e-12);
/// assert!(g.get_gamma() > 0.0 && g.get_vega() > 0.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawForwardGreeks")]
pub struct ForwardGreeks {
    /// Sensitivity of the undiscounted premium to the forward (`dV/dF`).
    delta: f64,
    /// Second derivative of the undiscounted premium to the forward (`d2V/dF2`).
    gamma: f64,
    /// Sensitivity of the undiscounted premium to a unit (1.0) change in vol.
    vega: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawForwardGreeks {
    /// Sensitivity of the undiscounted premium to the forward (`dV/dF`).
    #[schemars(range(min = -1.0, max = 1.0))]
    delta: f64,
    /// Second derivative of the undiscounted premium to the forward (`d2V/dF2`).
    #[schemars(extend("exclusiveMinimum" = 0))]
    gamma: f64,
    /// Sensitivity of the undiscounted premium to a unit (1.0) change in vol.
    #[schemars(extend("exclusiveMinimum" = 0))]
    vega: f64,
}

impl TryFrom<RawForwardGreeks> for ForwardGreeks {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawForwardGreeks) -> Result<Self> {
        Self::checked(raw.delta, raw.gamma, raw.vega, "forward option")
    }
}

impl ForwardGreeks {
    /// Read the computed delta in the bundle's stated units.
    #[must_use]
    pub fn get_delta(&self) -> f64 {
        self.delta
    }

    /// Read the computed gamma in the bundle's stated units.
    #[must_use]
    pub fn get_gamma(&self) -> f64 {
        self.gamma
    }

    /// Read the computed vega in the bundle's stated units.
    #[must_use]
    pub fn get_vega(&self) -> f64 {
        self.vega
    }

    /// Export forward-option Greeks (`delta`, `gamma`, `vega`) as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new("delta", TableColumnData::Float64(vec![self.delta])),
                TableColumn::new("gamma", TableColumnData::Float64(vec![self.gamma])),
                TableColumn::new("vega", TableColumnData::Float64(vec![self.vega])),
            ],
            Default::default(),
        )
    }

    /// Check each Greek is finite, labelling failures with `model`.
    fn checked(delta: f64, gamma: f64, vega: f64, model: &str) -> Result<Self> {
        if delta == 0.0 || delta.abs() > 1.0 || gamma <= 0.0 || vega <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{model} requires nonzero |delta| <= 1 and positive gamma and vega"
            )));
        }
        Ok(Self {
            delta: checked_closed_form_value(delta, &format!("{model} delta"))?,
            gamma: checked_closed_form_value(gamma, &format!("{model} gamma"))?,
            vega: checked_closed_form_value(vega, &format!("{model} vega"))?,
        })
    }
}

pub(super) fn validate_black76(forward: f64, strike: f64, vol: f64, expiry: f64) -> Result<()> {
    validate_f64_positive(forward, "Black-76 forward")?;
    validate_f64_positive(strike, "Black-76 strike")?;
    validate_f64_non_negative(vol, "Black-76 vol")?;
    validate_f64_non_negative(expiry, "Black-76 expiry")
}

pub(super) fn validate_bachelier(
    forward: f64,
    strike: f64,
    normal_vol: f64,
    expiry: f64,
) -> Result<()> {
    validate_f64_finite(forward, "Bachelier forward")?;
    validate_f64_finite(strike, "Bachelier strike")?;
    validate_f64_non_negative(normal_vol, "Bachelier normal_vol")?;
    validate_f64_non_negative(expiry, "Bachelier expiry")
}

pub(super) fn validate_black_shifted(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    shift: f64,
) -> Result<()> {
    validate_f64_finite(forward, "shifted Black forward")?;
    validate_f64_finite(strike, "shifted Black strike")?;
    validate_f64_finite(shift, "shifted Black shift")?;
    validate_f64_positive(forward + shift, "shifted Black forward + shift")?;
    validate_f64_positive(strike + shift, "shifted Black strike + shift")?;
    // MAX plus a small positive shift can round back down to MAX.
    for level in [forward, strike] {
        let sum = level + shift;
        if sum >= f64::MAX && shift.min(level) > f64::MAX - shift.max(level) {
            return Err(finstack_quant_core::Error::Validation(
                "shifted Black level exceeds the finite price range".into(),
            ));
        }
    }
    validate_f64_non_negative(vol, "shifted Black vol")?;
    validate_f64_non_negative(expiry, "shifted Black expiry")
}

/// Unit Black-76 premium. At zero volatility or expiry return intrinsic value.
///
/// # Arguments
///
/// * `forward` - Forward price or rate at expiry; finite and strictly positive.
/// * `strike` - Strike in the same units as `forward`; finite and strictly positive.
/// * `vol` - Annualized lognormal (Black) volatility as a decimal; finite and
///   non-negative.
/// * `expiry` - Time to expiry in years; finite and non-negative.
/// * `option_type` - Call or put payoff.
///
/// # Returns
///
/// Undiscounted per-unit premium in the units of `forward`.
///
/// # Errors
///
/// Returns `Error::Validation` when an input is non-finite, `forward`,
/// `strike` is not positive, `vol` or `expiry` is negative, or the
/// premium is non-finite.
pub fn black76_price(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    option_type: OptionType,
) -> Result<f64> {
    validate_black76(forward, strike, vol, expiry)?;
    let undiscounted = match option_type {
        OptionType::Call => black_call(forward, strike, vol, expiry),
        OptionType::Put => black_put(forward, strike, vol, expiry),
    };
    checked_closed_form_value(undiscounted, "Black-76 price")
}

/// Undiscounted Black-76 forward Greeks.
///
/// # Arguments
///
/// * `forward` - Forward price or rate at expiry; finite and strictly positive.
/// * `strike` - Strike in the same units as `forward`; finite and strictly positive.
/// * `vol` - Annualized lognormal (Black) volatility as a decimal; finite and
///   non-negative. `vega` is per unit (1.0) change in this vol.
/// * `expiry` - Time to expiry in years; finite and non-negative.
/// * `option_type` - Call or put; only `delta` differs between the two.
///
/// # Returns
///
/// [`ForwardGreeks`] with delta and gamma to the forward and vega per unit vol,
/// all undiscounted. A zero volatility or expiry returns `None`.
///
/// # Errors
///
/// Returns `Error::Validation` when an input is non-finite, `forward` or
/// `strike` is not positive, `vol` or `expiry` is negative, or a Greek is
/// non-finite.
pub fn black76_greeks(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    option_type: OptionType,
) -> Result<Option<ForwardGreeks>> {
    validate_black76(forward, strike, vol, expiry)?;
    if vol == 0.0 || expiry == 0.0 {
        return Ok(None);
    }
    let delta = match option_type {
        OptionType::Call => black_delta_call(forward, strike, vol, expiry),
        OptionType::Put => black_delta_put(forward, strike, vol, expiry),
    };
    ForwardGreeks::checked(
        delta,
        black_gamma(forward, strike, vol, expiry),
        black_vega(forward, strike, vol, expiry),
        "Black-76",
    )
    .map(Some)
}

/// Undiscounted Bachelier (normal-model) price on a unit annuity.
///
/// The product owner multiplies by its discount factor or annuity for present value.
///
/// # Arguments
///
/// * `forward` - Forward price or rate at expiry; finite, may be negative.
/// * `strike` - Strike in the same units as `forward`; finite, may be negative.
/// * `normal_vol` - Annualized **absolute** (normal) volatility in the units of
///   `forward` (e.g. `0.0075` for 75 bp on a decimal rate); finite and
///   non-negative.
/// * `expiry` - Time to expiry in years; finite and non-negative.
/// * `option_type` - Call (payer) or put (receiver).
///
/// # Returns
///
/// Undiscounted per-unit premium in the units of `forward`.
///
/// # Errors
///
/// Returns `Error::Validation` when an input is non-finite, `normal_vol` or
/// `expiry` is negative, or the premium is non-finite.
pub fn bachelier_price(
    forward: f64,
    strike: f64,
    normal_vol: f64,
    expiry: f64,
    option_type: OptionType,
) -> Result<f64> {
    validate_bachelier(forward, strike, normal_vol, expiry)?;
    let value = match option_type {
        OptionType::Call => bachelier_call(forward, strike, normal_vol, expiry),
        OptionType::Put => bachelier_put(forward, strike, normal_vol, expiry),
    };
    checked_closed_form_value(value, "Bachelier price")
}

/// Undiscounted Bachelier (normal-model) forward Greeks.
///
/// # Arguments
///
/// * `forward` - Forward price or rate at expiry; finite, may be negative.
/// * `strike` - Strike in the same units as `forward`; finite, may be negative.
/// * `normal_vol` - Annualized absolute (normal) volatility in the units of
///   `forward`; finite and non-negative. `vega` is per unit (1.0) change in it.
/// * `expiry` - Time to expiry in years; finite and non-negative.
/// * `option_type` - Call or put; only `delta` differs between the two.
///
/// # Returns
///
/// [`ForwardGreeks`] with delta and gamma to the forward and vega per unit
/// normal vol, all undiscounted. A zero volatility or expiry returns `None`.
///
/// # Errors
///
/// Returns `Error::Validation` when an input is non-finite, `normal_vol` or
/// `expiry` is negative, or a Greek is non-finite.
pub fn bachelier_greeks(
    forward: f64,
    strike: f64,
    normal_vol: f64,
    expiry: f64,
    option_type: OptionType,
) -> Result<Option<ForwardGreeks>> {
    validate_bachelier(forward, strike, normal_vol, expiry)?;
    if normal_vol == 0.0 || expiry == 0.0 {
        return Ok(None);
    }
    let delta = match option_type {
        OptionType::Call => bachelier_delta_call(forward, strike, normal_vol, expiry),
        OptionType::Put => bachelier_delta_put(forward, strike, normal_vol, expiry),
    };
    ForwardGreeks::checked(
        delta,
        bachelier_gamma(forward, strike, normal_vol, expiry),
        bachelier_vega(forward, strike, normal_vol, expiry),
        "Bachelier",
    )
    .map(Some)
}

/// Undiscounted shifted (displaced) Black price for negative-rate markets.
///
/// Prices `Black(forward + shift, strike + shift, vol, expiry)` on a unit
/// annuity.
///
/// # Arguments
///
/// * `forward` - Forward rate at expiry (decimal; may be negative); finite.
/// * `strike` - Strike in the same units as `forward` (may be negative); finite.
/// * `vol` - Annualized shifted-lognormal volatility as a decimal; finite and
///   non-negative.
/// * `expiry` - Time to expiry in years; finite and non-negative.
/// * `shift` - Displacement added to both forward and strike, in the units of
///   `forward` (e.g. `0.03` for 3%); `forward + shift` and `strike + shift` must
///   be strictly positive.
/// * `option_type` - Call or put payoff.
///
/// # Returns
///
/// Undiscounted per-unit premium in the units of `forward`.
///
/// # Errors
///
/// Returns `Error::Validation` when an input is non-finite, a shifted forward
/// or strike is not positive, `vol` or `expiry` is negative, or the premium is
/// non-finite.
pub fn black_shifted_price(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    shift: f64,
    option_type: OptionType,
) -> Result<f64> {
    validate_black_shifted(forward, strike, vol, expiry, shift)?;
    let intrinsic = option_type.intrinsic(forward, strike);
    if vol == 0.0 || expiry == 0.0 {
        return checked_closed_form_value(intrinsic, "shifted Black price");
    }
    let (shifted_forward, shifted_strike) = (forward + shift, strike + shift);
    let sd = vol * expiry.sqrt();
    let lost_order = forward.partial_cmp(&strike) != shifted_forward.partial_cmp(&shifted_strike);
    if sd < super::black::SMALL_SD || lost_order {
        let m = super::black::shifted_log_moneyness(forward, strike, shift);
        let tv = super::black::time_value(m, sd, shifted_forward.max(shifted_strike));
        return checked_closed_form_value(intrinsic + tv, "shifted Black price");
    }
    let value = match option_type {
        OptionType::Call => black_call(shifted_forward, shifted_strike, vol, expiry),
        OptionType::Put => black_put(shifted_forward, shifted_strike, vol, expiry),
    };
    checked_closed_form_value(value, "shifted Black price")
}

/// Unit shifted Black forward delta, gamma and vega, holding displacement fixed.
/// At zero volatility or expiry the complete bundle is unavailable.
///
/// # Arguments
///
/// * `forward` - Finite underlying price or rate, possibly negative.
/// * `strike` - Finite strike in the same units as the forward.
/// * `vol` - Nonnegative annual relative volatility as a decimal.
/// * `expiry` - Nonnegative time in model years.
/// * `shift` - Finite displacement making the forward and strike positive.
/// * `option_type` - Call or put payoff, which sets the sign of delta.
///
/// # Errors
///
/// Rejects invalid shifted coordinates and unrepresentable regular Greeks.
pub fn black_shifted_greeks(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    shift: f64,
    option_type: OptionType,
) -> Result<Option<ForwardGreeks>> {
    validate_black_shifted(forward, strike, vol, expiry, shift)?;
    if vol == 0.0 || expiry == 0.0 {
        return Ok(None);
    }
    let sd = vol * expiry.sqrt();
    let d1 = super::black::shifted_log_moneyness(forward, strike, shift) / sd + 0.5 * sd;
    let sign = match option_type {
        OptionType::Call => 1.0,
        OptionType::Put => -1.0,
    };
    let delta = sign * finstack_quant_core::math::special_functions::norm_cdf(sign * d1)?;
    let (gamma, vega) = super::black::scaled_gamma_vega(forward + shift, d1, sd, expiry);
    ForwardGreeks::checked(delta, gamma, vega, "shifted Black").map(Some)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    // Offline 100-digit Decimal Gaussian integration, with unit discount.
    // Greeks use one full unit of forward or volatility. Absolute bounds
    // cover binary64 rounding in the Gaussian tails and finite products.
    #[test]
    fn black76_unit_premiums_match_independent_quotes() {
        let call = black76_price(100.0, 95.0, 0.25, 1.5, OptionType::Call).unwrap();
        let put = black76_price(100.0, 95.0, 0.25, 1.5, OptionType::Put).unwrap();
        assert!((call - 14.528_066_659_354_701).abs() < 1e-12);
        assert!((put - 9.528_066_659_354_701).abs() < 1e-12);
    }

    #[test]
    fn black76_rejects_negative_vol_and_expiry_and_non_positive_forward() {
        assert!(black76_price(100.0, 100.0, -0.2, 1.0, OptionType::Call).is_err());
        assert!(black76_price(100.0, 100.0, 0.2, -1.0, OptionType::Call).is_err());
        assert!(black76_price(0.0, 100.0, 0.2, 1.0, OptionType::Call).is_err());
        assert!(black76_greeks(100.0, -1.0, 0.2, 1.0, OptionType::Put).is_err());
        // Zero vol and zero expiry are the unit intrinsic value.
        let intrinsic = black76_price(110.0, 100.0, 0.2, 0.0, OptionType::Call).unwrap();
        assert!((intrinsic - 10.0).abs() < 1e-12);
    }

    #[test]
    fn zero_vol_atm_unit_premiums_and_unavailable_greeks() {
        let forward = 0.03;
        let bumped = bachelier_price(forward, forward, 0.0001, 1.0, OptionType::Call).unwrap();
        let base = bachelier_price(forward, forward, 0.0, 1.0, OptionType::Call).unwrap();
        assert_eq!(base, 0.0);
        assert!((bumped - 0.000_039_894_228_040_143_27).abs() < 1e-18);
        assert!(
            bachelier_greeks(forward, forward, 0.0, 1.0, OptionType::Call)
                .unwrap()
                .is_none()
        );
        assert!(
            black76_greeks(forward, forward, 0.0, 1.0, OptionType::Call)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn forward_greeks_match_gaussian_reference() {
        let g = black76_greeks(100.0, 100.0, 0.2, 1.0, OptionType::Put)
            .unwrap()
            .unwrap();
        for (actual, expected) in [
            (g.delta, -0.460_172_162_722_971),
            (g.gamma, 0.019_847_627_373_850_59),
            (g.vega, 39.695_254_747_701_18),
            (
                black_delta_put(100.0, 100.0, 0.2, 1.0),
                -0.460_172_162_722_971,
            ),
            (
                black_gamma(100.0, 100.0, 0.2, 1.0),
                0.019_847_627_373_850_59,
            ),
            (black_vega(100.0, 100.0, 0.2, 1.0), 39.695_254_747_701_18),
        ] {
            assert!((actual - expected).abs() < 1e-13, "{actual} vs {expected}");
        }
        // The bundle returns exactly what the leaf formulas return.
        assert_eq!(g.delta, black_delta_put(100.0, 100.0, 0.2, 1.0));
        assert_eq!(g.gamma, black_gamma(100.0, 100.0, 0.2, 1.0));
        assert_eq!(g.vega, black_vega(100.0, 100.0, 0.2, 1.0));
        let n = bachelier_greeks(-0.001, 0.002, 0.0075, 2.0, OptionType::Call)
            .unwrap()
            .unwrap();
        assert_eq!(n.delta, bachelier_delta_call(-0.001, 0.002, 0.0075, 2.0));
        assert!((n.delta - 0.388_648_705_394_760_76).abs() < 1e-14);
        assert!((n.gamma - 36.137_826_236_828_77).abs() < 1e-13);
        assert!((n.vega - 0.542_067_393_552_431_6).abs() < 1e-14);
        let delta = bachelier_delta_call(-0.001, 0.002, 0.0075, 2.0);
        assert!((delta - 0.388_648_705_394_760_76).abs() < 1e-14);
        let json = serde_json::to_string(&n).unwrap();
        assert_eq!(serde_json::from_str::<ForwardGreeks>(&json).unwrap(), n);
    }

    #[test]
    fn bachelier_price_checks_domain_and_atm_unit_premium() {
        let unit = bachelier_price(0.03, 0.03, 0.005, 2.0, OptionType::Put).unwrap();
        assert!((unit - 0.002_820_947_917_738_781_5).abs() < 1e-15);
        let negative = bachelier_price(-0.01, -0.02, 0.005, 1.0, OptionType::Call).unwrap();
        assert!((negative - 0.010_042_453_513_084_148).abs() < 1e-15);
        assert!(bachelier_price(0.03, 0.03, -0.005, 1.0, OptionType::Call).is_err());
        assert!(bachelier_greeks(0.03, 0.03, 0.005, f64::NAN, OptionType::Call).is_err());
    }

    #[test]
    fn shifted_black_requires_positive_shifted_coordinates() {
        let price = black_shifted_price(-0.005, -0.005, 0.25, 1.0, 0.03, OptionType::Call).unwrap();
        assert!((price - 0.002_486_911_241_505_645).abs() < 1e-15);
        assert!((black_call(0.025, 0.025, 0.25, 1.0) - 0.002_486_911_241_505_645).abs() < 1e-15);
        // The shifted price is exactly the leaf price at shifted coordinates.
        assert_eq!(price, black_call(0.025, 0.025, 0.25, 1.0));
        assert!(black_shifted_price(-0.005, 0.01, 0.25, 1.0, 0.004, OptionType::Put).is_err());
        assert!(black_shifted_greeks(0.01, -0.02, 0.25, 1.0, 0.01, OptionType::Call).is_err());
        let greeks = black_shifted_greeks(-0.005, -0.005, 0.25, 1.0, 0.03, OptionType::Call)
            .unwrap()
            .unwrap();
        assert!((greeks.get_vega() - 0.009_895_942_173_618_737).abs() < 1e-15);
    }

    #[test]
    fn checked_forward_models_reject_bad_data_before_intrinsic_branches() {
        for expiry in [0.0, 1.0] {
            for vol in [0.0, 0.2] {
                for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                    assert!(black76_price(invalid, 100.0, vol, expiry, OptionType::Call).is_err());
                    assert!(black76_price(100.0, invalid, vol, expiry, OptionType::Call).is_err());
                    assert!(black76_greeks(invalid, 100.0, vol, expiry, OptionType::Call).is_err());
                    assert!(
                        bachelier_price(invalid, 100.0, vol, expiry, OptionType::Call).is_err()
                    );
                    assert!(
                        bachelier_greeks(100.0, invalid, vol, expiry, OptionType::Call).is_err()
                    );
                    assert!(
                        black_shifted_price(0.02, 0.03, vol, expiry, invalid, OptionType::Call)
                            .is_err()
                    );
                    assert!(
                        black_shifted_greeks(0.02, 0.03, vol, expiry, invalid, OptionType::Call)
                            .is_err()
                    );
                }
            }
        }
        assert!(black76_price(-0.01, 0.01, 0.2, 1.0, OptionType::Put).is_err());
        assert!(black76_greeks(100.0, 100.0, -0.2, 1.0, OptionType::Call).is_err());
        assert!(bachelier_price(0.03, 0.03, -0.01, 1.0, OptionType::Call).is_err());
        assert!(bachelier_greeks(0.03, 0.03, 0.01, -1.0, OptionType::Call).is_err());
        assert!(black_shifted_price(-0.04, -0.02, 0.0, 0.0, 0.03, OptionType::Call).is_err());
        assert!(black_shifted_greeks(f64::MAX, 1.0, 0.0, 0.0, f64::MAX, OptionType::Call).is_err());
    }

    #[test]
    fn checked_forward_models_preserve_valid_boundaries_and_negative_normal_rates() {
        assert_eq!(
            black76_price(110.0, 100.0, 0.0, 1.0, OptionType::Call).unwrap(),
            10.0
        );
        assert_eq!(
            black76_price(110.0, 100.0, 0.2, 0.0, OptionType::Put).unwrap(),
            0.0
        );
        let call = bachelier_price(-0.02, -0.03, 0.01, 2.0, OptionType::Call).unwrap();
        let put = bachelier_price(-0.02, -0.03, 0.01, 2.0, OptionType::Put).unwrap();
        assert!((call - 0.011_996_412_283_742_456).abs() < 1e-14);
        assert!((put - 0.001_996_412_283_742_457).abs() < 1e-14);
        let greeks = black76_greeks(110.0, 100.0, 0.2, 0.0, OptionType::Call).unwrap();
        assert!(greeks.is_none());
        let shifted = black_shifted_price(-0.01, -0.005, 0.2, 1.0, 0.03, OptionType::Call).unwrap();
        assert!((shifted - 0.000_296_482_378_302_606_35).abs() < 1e-15);
    }
}
