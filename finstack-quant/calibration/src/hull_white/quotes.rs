use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;

use super::cap_floor::validate_cap_floor_quote;

/// Market quote for a European swaption used in HW1F calibration.
///
/// Represents an **ATM** European swaption with its market volatility. The
/// quote carries no strike: the calibrator always prices the swaption at the
/// forward swap rate implied by the supplied curve, so off-ATM quotes cannot
/// be represented by this type.
///
/// Deserialization rejects unknown fields and applies the same validation as
/// [`SwaptionQuote::new`].
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "SwaptionQuoteRaw")]
pub struct SwaptionQuote {
    /// Swaption expiry in years (T₀).
    pub expiry: f64,
    /// Underlying swap tenor in years (e.g. 5.0 for a 5Y swap).
    pub tenor: f64,
    /// Market-quoted volatility.
    pub volatility: f64,
    /// `true` for normal (Bachelier) vol, `false` for lognormal (Black-76) vol.
    pub is_normal_vol: bool,
}

/// Contractual fixed and floating schedules for one swaption calibration quote.
///
/// Payment times are year fractions from the discount curve's base date.
/// Accrual factors use the underlying swap's fixed-leg day count, and
/// `swap_start_time` and `maturity_time` are the adjusted swap start and
/// unlagged accrual-end times. Both legs' payment dates determine the par rate.
/// This separates
/// settlement, payment lags, and business-day adjustments from accrual
/// fractions instead of approximating dates by cumulative accruals.
#[derive(Debug, Clone)]
pub(crate) struct SwaptionSchedule {
    /// Convention-adjusted underlying swap start time.
    pub(crate) swap_start_time: f64,
    /// Strictly increasing fixed-leg payment times.
    pub(crate) payment_times: Vec<f64>,
    /// Positive fixed-leg accrual factors aligned with `payment_times`.
    pub(crate) accruals: Vec<f64>,
    /// Underlying swap accrual-end time in ACT/365F model years from valuation date.
    pub(crate) maturity_time: f64,
    /// Contiguous floating periods covering the contractual underlying swap.
    /// Floating payments and fixings retain their own lags and calendars.
    pub(crate) floating_periods: Vec<SwaptionFloatingPeriod>,
    /// Whether the floating coupons compound unshifted overnight rates.
    /// `false` means simple term rates; lookbacks, observation shifts and rate
    /// cutoffs are outside this schedule's contract.
    pub(crate) floating_is_compounded: bool,
}

/// Contractual timing of one simple or unshifted overnight swap coupon.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SwaptionFloatingPeriod {
    /// Simple term-rate fixing in ACT/365F model years, at or after expiry.
    /// For compounded overnight coupons this is the accrual start.
    pub(crate) fixing_time: f64,
    /// Coupon accrual-start time in ACT/365F years from valuation date.
    pub(crate) start_time: f64,
    /// Coupon accrual-end time in ACT/365F years from valuation date.
    pub(crate) end_time: f64,
    /// Payment time in ACT/365F years, at or after accrual start for simple
    /// coupons and at or after accrual end for compounded coupons. Simple
    /// payments can precede the unadjusted end after business-day adjustment.
    pub(crate) payment_time: f64,
    /// Positive contractual index day-count fraction, independent of model time.
    pub(crate) accrual: f64,
}

/// Wire shape for [`SwaptionQuote`]: rejects unknown fields, then routes
/// through [`SwaptionQuote::new`] for value validation.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct SwaptionQuoteRaw {
    /// Swaption expiry in years (T₀); finite and positive.
    expiry: f64,
    /// Underlying swap tenor in years (e.g. 5.0 for a 5Y swap); finite and positive.
    tenor: f64,
    /// Market-quoted volatility as a decimal: absolute rate volatility for
    /// normal quotes, Black volatility for lognormal quotes; finite and positive.
    volatility: f64,
    /// `true` for normal (Bachelier) vol, `false` for lognormal (Black-76) vol.
    is_normal_vol: bool,
}

impl TryFrom<SwaptionQuoteRaw> for SwaptionQuote {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: SwaptionQuoteRaw) -> Result<Self, Self::Error> {
        Self::new(raw.expiry, raw.tenor, raw.volatility, raw.is_normal_vol)
    }
}

/// Market quote for an interest-rate cap/floor used in HW1F calibration.
///
/// The quote represents a flat volatility for a full cap/floor from today to
/// `maturity`. Engine steps resolve contractual periods from the term index;
/// low-level calls can supply a schedule or use a synthetic frequency-based
/// schedule. Normal vols are represented in decimal rate units: `0.0088`
/// means 88bp normal volatility.
///
/// The `include_first_coupon` field selects whether the first contractual
/// coupon is included in both market and model legs. An included coupon must
/// have a qualified positive live fixing horizon. Each caplet's option expiry
/// is its contractual fixing date, not its payment date. Synthetic schedules
/// fix at period start and pay at period end.
///
/// Deserialization rejects unknown fields and applies the same validation as
/// [`CapFloorQuote::new`].
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "CapFloorQuoteRaw")]
pub struct CapFloorQuote {
    /// Cap/floor maturity in years.
    pub maturity: f64,
    /// Strike rate as a decimal.
    pub strike: f64,
    /// Market-quoted volatility.
    pub volatility: f64,
    /// `true` for cap, `false` for floor.
    pub is_cap: bool,
    /// Whether the quote convention includes the first contractual coupon.
    pub include_first_coupon: bool,
    /// `true` for normal (Bachelier) vol. Lognormal cap/floor HW1F
    /// calibration is intentionally not accepted yet.
    pub is_normal_vol: bool,
}

/// Wire shape for [`CapFloorQuote`]: rejects unknown fields, then routes
/// through [`CapFloorQuote::new`] for value validation.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CapFloorQuoteRaw {
    /// Cap/floor maturity in years from the curve base date; finite and positive.
    maturity: f64,
    /// Strike rate as a decimal (for example `0.03` for 3%).
    strike: f64,
    /// Market-quoted flat volatility; normal vols use decimal rate units
    /// (`0.0088` is 88 bp). Finite and positive.
    volatility: f64,
    /// `true` for a cap, `false` for a floor.
    is_cap: bool,
    /// Whether the quote convention includes the first contractual coupon.
    include_first_coupon: bool,
    /// `true` for normal (Bachelier) vol. Lognormal cap/floor quotes are rejected.
    is_normal_vol: bool,
}

impl TryFrom<CapFloorQuoteRaw> for CapFloorQuote {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: CapFloorQuoteRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.maturity,
            raw.strike,
            raw.volatility,
            raw.is_cap,
            raw.include_first_coupon,
            raw.is_normal_vol,
        )
    }
}

impl CapFloorQuote {
    /// Construct a validated cap/floor market quote.
    ///
    /// # Arguments
    ///
    /// * `maturity` - Cap/floor maturity in years from the curve base date.
    ///   Must be finite and positive.
    /// * `strike` - Strike as a decimal rate (for example `0.03` for 3%).
    /// * `volatility` - Quoted volatility. Normal vols use decimal rate units
    ///   (`0.0088` is 88 bp).
    /// * `is_cap` - `true` for a cap, `false` for a floor.
    /// * `include_first_coupon` - Whether the quote convention includes the first contractual
    ///   coupon; an included coupon must have a positive live fixing horizon.
    /// * `is_normal_vol` - `true` for Bachelier vol. Lognormal quotes are rejected.
    pub fn new(
        maturity: f64,
        strike: f64,
        volatility: f64,
        is_cap: bool,
        include_first_coupon: bool,
        is_normal_vol: bool,
    ) -> finstack_quant_core::Result<Self> {
        validate_cap_floor_quote(maturity, strike, volatility, is_normal_vol)?;
        Ok(Self {
            maturity,
            strike,
            volatility,
            is_cap,
            include_first_coupon,
            is_normal_vol,
        })
    }
}

/// Configuration for cap/floor HW1F calibration.
///
/// On the wire only `fit_tolerance` is required: an omitted `frequency` is
/// [`SwapFrequency::default`] (semi-annual) and the two optional parameters
/// default to `null`. Unknown fields are rejected.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapFloorCalibrationConfig {
    /// Required positive maximum implied-normal-volatility error in decimal rate units.
    /// Cap/floor quotes use the normal (Bachelier) convention only.
    /// This acceptance budget is independent of the numerical solver tolerance.
    pub fit_tolerance: f64,
    /// Synthetic caplet frequency used only when contractual schedules are absent.
    #[serde(default)]
    pub frequency: SwapFrequency,
    /// Optional source mean reversion. Required when calibrating from a
    /// single cap/floor quote because one quote cannot identify both κ and σ.
    #[serde(default)]
    pub fixed_kappa: Option<f64>,
    /// Optional initial guess when solving both κ and σ.
    #[serde(default)]
    pub initial_guess: Option<HullWhiteCalibrationParams>,
}

pub(super) fn validate_swaption_quote(
    expiry: f64,
    tenor: f64,
    volatility: f64,
) -> finstack_quant_core::Result<()> {
    if !expiry.is_finite() || expiry <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Swaption expiry must be positive, got {expiry}"
        )));
    }
    if !tenor.is_finite() || tenor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Swaption tenor must be positive, got {tenor}"
        )));
    }
    if !volatility.is_finite() || volatility <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Swaption volatility must be positive, got {volatility}"
        )));
    }
    Ok(())
}

impl SwaptionQuote {
    /// Construct a validated swaption market quote.
    ///
    /// # Arguments
    ///
    /// * `expiry` - Swaption expiry in years. Must be finite and positive.
    /// * `tenor` - Underlying swap tenor in years (for example `5.0` for 5Y).
    /// * `volatility` - Market-quoted volatility. Must be finite and positive.
    /// * `is_normal_vol` - `true` for Bachelier vol, `false` for Black-76.
    pub fn new(
        expiry: f64,
        tenor: f64,
        volatility: f64,
        is_normal_vol: bool,
    ) -> finstack_quant_core::Result<Self> {
        validate_swaption_quote(expiry, tenor, volatility)?;
        Ok(Self {
            expiry,
            tenor,
            volatility,
            is_normal_vol,
        })
    }
}

/// Number of coupon payments per year for the underlying swap in HW1F calibration.
///
/// USD swaps are semi-annual (2), EUR swaps are annual (1).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    Default,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SwapFrequency {
    /// 1 payment per year (EUR, GBP standard).
    Annual,
    /// 2 payments per year (USD standard).
    #[default]
    SemiAnnual,
    /// 4 payments per year.
    Quarterly,
}

impl SwapFrequency {
    pub(crate) fn periods_per_year(self) -> usize {
        match self {
            Self::Annual => 1,
            Self::SemiAnnual => 2,
            Self::Quarterly => 4,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Annual => "annual",
            Self::SemiAnnual => "semi_annual",
            Self::Quarterly => "quarterly",
        }
    }
}

impl std::str::FromStr for SwapFrequency {
    type Err = finstack_quant_core::Error;

    /// Parse the snake_case wire label: `annual`, `semi_annual` or `quarterly`.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "annual" => Ok(Self::Annual),
            "semi_annual" => Ok(Self::SemiAnnual),
            "quarterly" => Ok(Self::Quarterly),
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "invalid swap frequency '{value}': expected 'annual', 'semi_annual' or 'quarterly'"
            ))),
        }
    }
}

impl std::fmt::Display for SwapFrequency {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
