//! Hold-versus-tender economics for distressed exchanges and liability
//! management exercises (LMEs).
//!
//! All amounts use one caller-defined unit. The kernel performs no currency
//! conversion, so present values, fees, notionals and EBITDA must already be
//! expressed in the same unit. Percentages are **fractions**, not points:
//! `0.60` means 60 cents on the dollar and `0.40` means 40% participation.
//! Multiples are plain ratios, so a `pre_leverage` of `8.0` means 8.0x.
//!
//! Two complementary views are provided:
//!
//! * [`analyze_exchange_offer`] takes the **creditor** side of a distressed
//!   exchange and compares the present value of holding out against the total
//!   consideration offered for tendering.
//! * [`analyze_lme`] takes the **issuer** side of a liability management
//!   exercise and reports cash cost, par retired, discount captured, and the
//!   resulting change in gross leverage.
//!
//! Sums are evaluated left to right with ordinary `f64` addition rather than a
//! compensated accumulator, so results are bit-for-bit reproducible and match
//! the equivalent scalar expression written in any IEEE-754 environment.
//!
//! # References
//!
//! - Moody's Investors Service (2024). *Rating Symbols and Definitions* —
//!   definition of a distressed exchange as a default event where creditors
//!   receive less value than originally promised and the offer has the effect
//!   of allowing the issuer to avoid a bankruptcy or payment default. `docs/REFERENCES.md#moodys-rating-symbols`
//! - S&P Global Ratings (2022). "Methodology: Timeliness Of Payments: Grace
//!   Periods, Guarantees, And Use Of 'D' And 'SD' Ratings", which classifies
//!   below-par repurchases, amend-and-extend transactions and collateral
//!   transfers ("dropdowns") as selective defaults when investors are offered
//!   less than the original promise. `docs/REFERENCES.md#moodys-rating-symbols`
//! - Moyer, S. G. (2005). *Distressed Debt Analysis: Strategies for
//!   Speculative Investors*. J. Ross Publishing. Chapters 6 and 9 cover
//!   exchange-offer participation economics and discount capture. `docs/REFERENCES.md#moodys-rating-symbols`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::credit::liability_management::{
//!     analyze_exchange_offer, ExchangeOffer, ExchangeType,
//! };
//! # fn main() -> finstack_quant_core::Result<()> {
//! let offer = analyze_exchange_offer(&ExchangeOffer {
//!     old_pv: 45.0,
//!     new_pv: 80.0,
//!     consent_fee: 2.0,
//!     equity_sweetener_value: 0.0,
//!     exchange_type: ExchangeType::Discount,
//! })?;
//! assert!(offer.tender_recommended);
//! assert_eq!(offer.tender_total, 82.0);
//! # Ok(())
//! # }
//! ```

use crate::invalid_input;
use finstack_quant_core::Result;
use finstack_quant_core::validation::{
    require_finite_f64, validate_f64_non_negative, validate_f64_positive,
    validate_f64_unit_interval,
};

/// Multiple of the hold-out present value that the tender consideration must
/// exceed before tendering is recommended.
///
/// The 2% cushion absorbs the execution risk, consent-solicitation risk and
/// valuation error embedded in the new instrument's present value: a tender
/// that is only marginally accretive does not compensate a creditor for giving
/// up its existing covenant and collateral position.
pub const TENDER_RECOMMENDATION_HURDLE: f64 = 1.02;

/// Structure of a distressed exchange offer.
///
/// The variant records how the new instrument ranks against the existing claim
/// and is reported back on [`ExchangeOfferAnalysis`] for audit purposes; it
/// does not change the arithmetic.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ExchangeType {
    /// New instrument issued at the same face amount as the old claim.
    ParForPar,
    /// New instrument issued at a face amount below the old claim.
    Discount,
    /// Participating creditors are lifted above the existing capital structure.
    Uptier,
    /// Participating creditors are subordinated relative to their old claim.
    Downtier,
}

/// Hold-versus-tender economics of a distressed exchange offer.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ExchangeOfferAnalysis {
    /// Structure of the offer, echoed back in canonical form.
    pub exchange_type: ExchangeType,
    /// Present value of the existing claim if the holder does not tender.
    pub old_npv: f64,
    /// Present value of the new instrument received on tendering.
    pub new_npv: f64,
    /// Cash consent or early-tender fee.
    pub consent_fee: f64,
    /// Estimated value of attached equity or warrants.
    pub equity_sweetener_value: f64,
    /// Total tender consideration: new instrument plus fee plus sweetener.
    pub tender_total: f64,
    /// Tender consideration less the hold-out present value.
    pub delta_npv: f64,
    /// Hold-out recovery, as a fraction of the existing claim's present value,
    /// at which tendering and holding out break even. Capped at `1.0`.
    pub breakeven_recovery: f64,
    /// Whether the tender consideration clears the
    /// [`TENDER_RECOMMENDATION_HURDLE`] cushion over the hold-out value.
    pub tender_recommended: bool,
}

/// Terms of a distressed exchange offer, from the creditor's side.
///
/// Every amount is in one caller-defined monetary unit.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ExchangeOffer {
    /// Present value of the existing claim if it is not tendered;
    /// non-negative.
    pub old_pv: f64,
    /// Present value of the new instrument received on tendering;
    /// non-negative.
    pub new_pv: f64,
    /// Cash consent or early-tender fee paid to participating holders;
    /// non-negative.
    pub consent_fee: f64,
    /// Estimated value of equity or warrants attached to the new instrument;
    /// non-negative.
    pub equity_sweetener_value: f64,
    /// Structure of the offer, echoed onto the result.
    pub exchange_type: ExchangeType,
}

/// Compare hold-versus-tender economics for a distressed exchange offer.
///
/// The tender consideration is the sum of the new instrument's present value,
/// any cash consent or early-tender fee, and the value of attached equity or
/// warrants. Tendering is recommended only when that total exceeds the
/// hold-out present value by more than [`TENDER_RECOMMENDATION_HURDLE`].
///
/// `breakeven_recovery` answers "how much would I have to recover by holding
/// out to match the tender?" and is reported as a fraction of the hold-out
/// present value, capped at `1.0` because a hold-out cannot recover more than
/// its own claim in this comparison. When `old_pv` is zero the ratio is
/// undefined and `1.0` is returned.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when any amount is negative or non-finite.
///
/// # Arguments
///
/// * `offer` - The hold-out and new-instrument present values, consent fee
///   and equity sweetener (one monetary unit, non-negative) and the offer
///   structure (see [`ExchangeOffer`]).
///
/// # Returns
///
/// An [`ExchangeOfferAnalysis`] carrying the inputs alongside the tender
/// total, NPV pickup, breakeven recovery, and the tender recommendation.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::liability_management::{
///     analyze_exchange_offer, ExchangeOffer, ExchangeType,
/// };
/// # fn main() -> finstack_quant_core::Result<()> {
/// let offer = analyze_exchange_offer(&ExchangeOffer {
///     old_pv: 45.0,
///     new_pv: 80.0,
///     consent_fee: 2.0,
///     equity_sweetener_value: 0.0,
///     exchange_type: ExchangeType::Discount,
/// })?;
/// assert_eq!(offer.delta_npv, 37.0);
/// assert_eq!(offer.breakeven_recovery, 1.0);
/// # Ok(())
/// # }
/// ```
pub fn analyze_exchange_offer(offer: &ExchangeOffer) -> Result<ExchangeOfferAnalysis> {
    let ExchangeOffer {
        old_pv,
        new_pv,
        consent_fee,
        equity_sweetener_value,
        exchange_type,
    } = *offer;
    validate_f64_non_negative(old_pv, "old_pv")?;
    validate_f64_non_negative(new_pv, "new_pv")?;
    validate_f64_non_negative(consent_fee, "consent_fee")?;
    validate_f64_non_negative(equity_sweetener_value, "equity_sweetener_value")?;

    let tender_total = new_pv + consent_fee + equity_sweetener_value;
    let delta_npv = tender_total - old_pv;
    let breakeven_recovery = if old_pv > 0.0 {
        (tender_total / old_pv).min(1.0)
    } else {
        1.0
    };
    let tender_recommended = tender_total > old_pv * TENDER_RECOMMENDATION_HURDLE;

    Ok(ExchangeOfferAnalysis {
        exchange_type,
        old_npv: old_pv,
        new_npv: new_pv,
        consent_fee,
        equity_sweetener_value,
        tender_total,
        delta_npv,
        breakeven_recovery,
        tender_recommended,
    })
}

/// Structure of a liability management exercise, retained in the issuer result.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LmeType {
    /// Open-market repurchase of debt at the stated price.
    OpenMarketRepurchase,
    /// Public tender offer for debt at a stated price.
    TenderOffer,
    /// Maturity extension in exchange for a consent fee; no par is retired.
    AmendAndExtend,
    /// Transfer of an identified asset fraction without extinguishing debt.
    Dropdown,
}

/// Issuer terms tagged by `lme_type`. Each branch admits only its own fields.
///
/// Amounts use one caller-defined currency. A fraction of `0.05` represents 5%.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    remote = "Self",
    tag = "lme_type",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum LmeTerms {
    /// Repurchase of accepted principal in the open market.
    OpenMarketRepurchase {
        /// Positive face amount in the caller’s currency.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        notional: f64,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        participation_fraction: f64,
        /// Positive EBITDA in the same currency for optional target leverage.
        ebitda: Option<f64>,
        /// Positive cash price per unit of participating par, including premiums.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        purchase_price_fraction: f64,
    },
    /// Cash tender extinguishing the accepted principal.
    TenderOffer {
        /// Positive face amount in the caller’s currency.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        notional: f64,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        participation_fraction: f64,
        /// Positive EBITDA in the same currency for optional target leverage.
        ebitda: Option<f64>,
        /// Positive cash price per unit of participating par, including premiums.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        purchase_price_fraction: f64,
    },
    /// Extension fee on participating debt which remains outstanding.
    AmendAndExtend {
        /// Positive face amount in the caller’s currency.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        notional: f64,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        participation_fraction: f64,
        /// Positive EBITDA in the same currency for optional target leverage.
        ebitda: Option<f64>,
        /// Nonnegative fee per unit of participating par.
        #[schemars(range(min = 0.0))]
        fee_fraction: f64,
    },
    /// Transfer of assets without debt participation or cash consideration.
    Dropdown {
        /// Description of the assets forming the denominator of the transfer.
        #[schemars(length(min = 1))]
        asset_basis: String,
        /// Share of the named asset basis transferred, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        transfer_fraction: f64,
    },
}

impl serde::Serialize for LmeTerms {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for LmeTerms {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let terms = Self::deserialize(deserializer)?;
        analyze_lme(&terms).map_err(serde::de::Error::custom)?;
        Ok(terms)
    }
}

impl LmeTerms {
    /// Identify the transaction structure of these terms.
    pub fn lme_type(&self) -> LmeType {
        match self {
            Self::OpenMarketRepurchase { .. } => LmeType::OpenMarketRepurchase,
            Self::TenderOffer { .. } => LmeType::TenderOffer,
            Self::AmendAndExtend { .. } => LmeType::AmendAndExtend,
            Self::Dropdown { .. } => LmeType::Dropdown,
        }
    }
}

/// Gross-leverage impact of a liability management exercise.
///
/// Leverage is gross debt over EBITDA, so a value of `8.0` reads as 8.0x.
/// Only debt retired at par reduces leverage; consent fees and collateral
/// transfers leave gross debt unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct LeverageImpact {
    /// Gross debt of the target instrument before the exercise.
    pub pre_total_debt: f64,
    /// Gross debt of the target instrument after the exercise.
    pub post_total_debt: f64,
    /// Gross debt over EBITDA before the exercise, as a multiple.
    pub pre_leverage: f64,
    /// Gross debt over EBITDA after the exercise, as a multiple.
    pub post_leverage: f64,
    /// Turns of leverage removed: `pre_leverage - post_leverage`.
    pub leverage_reduction: f64,
}

/// Issuer-side economics of a liability management exercise.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LmeAnalysis {
    /// Structure of the exercise, echoed back in canonical form.
    pub lme_type: LmeType,
    /// Cash paid by the issuer, in the caller's monetary unit.
    pub cost: f64,
    /// Face amount retired; zero for structures that do not extinguish debt.
    pub notional_reduction: f64,
    /// Par retired less cash paid — the discount captured by the issuer.
    pub discount_capture: f64,
    /// Signed price discount per unit of retired par. Unavailable without retirement.
    pub discount_capture_fraction: Option<f64>,
    /// Share of the named assets transferred on a dropdown, zero otherwise.
    /// This is the exposure transferred, with no separate valuation of impairment.
    pub remaining_holder_impact_fraction: f64,
    /// Target debt over EBITDA, present only when positive EBITDA is supplied.
    pub leverage_impact: Option<LeverageImpact>,
}

/// Compute cash cost, par retired and discount capture for an issuer transaction.
///
/// Purchases retire the participating par and pay its stated price. An extension
/// pays only a fee on the participating par. A dropdown reports the transferred
/// share of the named asset basis without inferring monetary losses.
///
/// # Arguments
///
/// * `terms` - Transaction-specific cash price, fee or transfer fraction.
///   Debt transactions use the accepted principal fraction after proration.
///   Optional EBITDA measures leverage of the target debt in isolation.
///
/// # Errors
///
/// Returns a validation error for non-finite inputs, invalid denominators,
/// out-of-range fractions, unnamed asset bases or unrepresentable amounts.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::liability_management::{analyze_lme, LmeTerms};
/// # fn main() -> finstack_quant_core::Result<()> {
/// let lme = analyze_lme(&LmeTerms::OpenMarketRepurchase {
///     notional: 200_000_000.0,
///     purchase_price_fraction: 0.60,
///     participation_fraction: 0.40,
///     ebitda: Some(25_000_000.0),
/// })?;
/// assert_eq!(lme.cost, 48_000_000.0);
/// assert_eq!(lme.notional_reduction, 80_000_000.0);
/// assert_eq!(lme.discount_capture, 32_000_000.0);
/// # Ok(())
/// # }
/// ```
pub fn analyze_lme(terms: &LmeTerms) -> Result<LmeAnalysis> {
    let lme_type = terms.lme_type();
    let (notional, participation, price_or_fee, ebitda, retires_debt) = match *terms {
        LmeTerms::OpenMarketRepurchase {
            notional,
            participation_fraction,
            purchase_price_fraction,
            ebitda,
        }
        | LmeTerms::TenderOffer {
            notional,
            participation_fraction,
            purchase_price_fraction,
            ebitda,
        } => {
            validate_f64_positive(purchase_price_fraction, "purchase_price_fraction")?;
            (
                notional,
                participation_fraction,
                purchase_price_fraction,
                ebitda,
                true,
            )
        }
        LmeTerms::AmendAndExtend {
            notional,
            participation_fraction,
            fee_fraction,
            ebitda,
        } => {
            validate_f64_non_negative(fee_fraction, "fee_fraction")?;
            (
                notional,
                participation_fraction,
                fee_fraction,
                ebitda,
                false,
            )
        }
        LmeTerms::Dropdown {
            ref asset_basis,
            transfer_fraction,
        } => {
            if asset_basis.trim().is_empty() {
                return Err(invalid_input(
                    "asset_basis must name the transferred assets",
                ));
            }
            validate_f64_unit_interval(transfer_fraction, "transfer_fraction")?;
            return Ok(LmeAnalysis {
                lme_type,
                cost: 0.0,
                notional_reduction: 0.0,
                discount_capture: 0.0,
                discount_capture_fraction: None,
                remaining_holder_impact_fraction: transfer_fraction,
                leverage_impact: None,
            });
        }
    };
    validate_f64_positive(notional, "notional")?;
    validate_f64_unit_interval(participation, "participation_fraction")?;
    let participating = notional * participation;
    if (participation > 0.0 && participating == 0.0)
        || (participation < 1.0 && participating >= notional)
    {
        return Err(invalid_input(
            "participating par loses a positive principal balance",
        ));
    }
    let cost = require_finite_f64(participating * price_or_fee, "cost")?;
    if participating > 0.0 && price_or_fee > 0.0 && cost == 0.0 {
        return Err(invalid_input("positive cash cost underflowed"));
    }
    let par_retired = if retires_debt { participating } else { 0.0 };
    // Cash and price must retain the same ordering relative to par.
    if par_retired > 0.0 && price_or_fee.total_cmp(&1.0) != cost.total_cmp(&par_retired) {
        return Err(invalid_input(
            "cash cost loses the purchase discount or premium",
        ));
    }

    let leverage_impact = if let Some(ebitda) = ebitda {
        validate_f64_positive(ebitda, "ebitda")?;
        let post_total_debt = notional - par_retired;
        Some(LeverageImpact {
            pre_total_debt: notional,
            post_total_debt,
            pre_leverage: require_finite_f64(notional / ebitda, "pre_leverage")?,
            post_leverage: require_finite_f64(post_total_debt / ebitda, "post_leverage")?,
            leverage_reduction: require_finite_f64(par_retired / ebitda, "leverage_reduction")?,
        })
    } else {
        None
    };
    Ok(LmeAnalysis {
        lme_type,
        cost,
        notional_reduction: par_retired,
        discount_capture: par_retired - cost,
        discount_capture_fraction: (par_retired > 0.0).then_some(1.0 - price_or_fee),
        remaining_holder_impact_fraction: 0.0,
        leverage_impact,
    })
}
