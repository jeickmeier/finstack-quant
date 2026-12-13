//! Hold-versus-tender economics for distressed exchanges and liability
//! management exercises (LMEs).
//!
//! Holder comparisons use exact `Money` on one valuation date and position.
//! Issuer scenarios use cash amounts in a caller-selected currency and
//! decimal fractions, so `0.40` means 40% participation. A `pre_leverage`
//! multiple of `8.0` means 8.0x.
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
//! use finstack_quant_core::{currency::Currency, money::Money};
//! use finstack_quant_models::credit::liability_management::{
//!     analyze_exchange_offer, ExchangeOffer, ExchangeType,
//! };
//! # fn main() -> finstack_quant_core::Result<()> {
//! let usd = |amount: i64| Money::from((amount, Currency::USD));
//! let result = analyze_exchange_offer(&ExchangeOffer {
//!     position_id: "loan-42".into(),
//!     valuation_date: time::macros::date!(2026-03-31),
//!     exchange_type: ExchangeType::Discount,
//!     holdout_pv: usd(45),
//!     replacement_claims_pv: usd(80),
//!     tender_cash_pv: usd(2),
//!     equity_pv: usd(0),
//!     minimum_gain: usd(1),
//!     old_par: Some(usd(100)),
//! })?;
//! assert!(result.clears_hurdle);
//! assert_eq!(result.pv_gain, usd(37));
//! # Ok(())
//! # }
//! ```

use crate::invalid_input;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::validation::{
    require_finite_f64, validate_f64_non_negative, validate_f64_positive,
    validate_f64_unit_interval,
};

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

/// Resolved holder values for the same claim quantity, date and currency.
///
/// The caller prices both alternatives, resolves eligibility and proration,
/// and includes each entitlement once. Use explicit zero for absent components.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ExchangeOffer {
    /// Nonblank identifier for the old holder position.
    #[schemars(length(min = 1))]
    pub position_id: String,
    /// Common present-value date for both choices.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub valuation_date: Date,
    /// Structure of the exchange, retained for provenance.
    pub exchange_type: ExchangeType,
    /// Nonnegative holdout PV including proceeds retained by the holder.
    pub holdout_pv: Money,
    /// Nonnegative PV of replacement claims, including note-form premiums.
    pub replacement_claims_pv: Money,
    /// Nonnegative PV of separate tender cash including eligible fees or accrued interest.
    pub tender_cash_pv: Money,
    /// Nonnegative PV of equity or warrants delivered on tender.
    pub equity_pv: Money,
    /// Nonnegative minimum gain in the same currency. Equality does not clear it.
    pub minimum_gain: Money,
    /// Positive old face for the same position, when a per-par ratio is requested.
    pub old_par: Option<Money>,
}

// Remote derives create inherent methods. Keep them private so direct
// calls to the public types always resolve to the checked serde traits.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(
    remote = "ExchangeOffer",
    rename = "ExchangeOffer",
    deny_unknown_fields
)]
struct ExchangeOfferWire {
    position_id: String,
    valuation_date: Date,
    exchange_type: ExchangeType,
    holdout_pv: Money,
    replacement_claims_pv: Money,
    tender_cash_pv: Money,
    equity_pv: Money,
    minimum_gain: Money,
    old_par: Option<Money>,
}

impl serde::Serialize for ExchangeOffer {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        analyze_exchange_offer(self).map_err(serde::ser::Error::custom)?;
        ExchangeOfferWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ExchangeOffer {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let offer = ExchangeOfferWire::deserialize(deserializer)?;
        analyze_exchange_offer(&offer).map_err(serde::de::Error::custom)?;
        Ok(offer)
    }
}

/// Comparison of tender and holdout PVs for one identified holder position.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ExchangeOfferAnalysis {
    /// Resolved inputs and common valuation basis.
    pub offer: ExchangeOffer,
    /// Total PV of the replacement claims, separate cash and equity.
    pub tender_pv: Money,
    /// Signed tender PV less holdout PV.
    pub pv_gain: Money,
    /// Holdout PV that would equal the tender PV before applying the hurdle.
    pub breakeven_holdout_pv: Money,
    /// Uncapped tender PV per unit of old par, absent without old par.
    pub tender_pv_per_old_par: Option<f64>,
    /// True exactly when the signed gain exceeds the caller's minimum gain.
    pub clears_hurdle: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(
    remote = "ExchangeOfferAnalysis",
    rename = "ExchangeOfferAnalysis",
    deny_unknown_fields
)]
struct ExchangeOfferAnalysisWire {
    offer: ExchangeOffer,
    tender_pv: Money,
    pv_gain: Money,
    breakeven_holdout_pv: Money,
    tender_pv_per_old_par: Option<f64>,
    clears_hurdle: bool,
}

impl ExchangeOfferAnalysis {
    fn validate(&self) -> Result<()> {
        if *self != analyze_exchange_offer(&self.offer)? {
            return Err(invalid_input(
                "exchange results disagree with the supplied offer",
            ));
        }
        Ok(())
    }
}

impl serde::Serialize for ExchangeOfferAnalysis {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        ExchangeOfferAnalysisWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ExchangeOfferAnalysis {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let analysis = ExchangeOfferAnalysisWire::deserialize(deserializer)?;
        analysis.validate().map_err(serde::de::Error::custom)?;
        Ok(analysis)
    }
}

/// Compare the resolved tender and holdout PVs using exact monetary arithmetic.
///
/// # Arguments
///
/// * `offer` - Nonnegative values for a single holder position in a common
///   currency on one valuation date. Supply the minimum acceptable gain,
///   including an explicit zero for a strictly positive gain test.
///   Supply positive old par to obtain an uncapped tender PV per unit of face.
///
/// # Errors
///
/// Rejects a blank position ID, negative values, nonpositive supplied par,
/// mixed currencies or an exact sum or difference outside Decimal precision.
pub fn analyze_exchange_offer(offer: &ExchangeOffer) -> Result<ExchangeOfferAnalysis> {
    if offer.position_id.trim().is_empty() {
        return Err(invalid_input("position_id must identify the old position"));
    }
    let zero = Money::zero(offer.holdout_pv.currency());
    for (name, value) in [
        ("holdout_pv", offer.holdout_pv),
        ("replacement_claims_pv", offer.replacement_claims_pv),
        ("tender_cash_pv", offer.tender_cash_pv),
        ("equity_pv", offer.equity_pv),
        ("minimum_gain", offer.minimum_gain),
    ] {
        if value.checked_cmp(zero)?.is_lt() {
            return Err(invalid_input(format!("{name} must be nonnegative")));
        }
    }
    if let Some(par) = offer.old_par
        && !par.checked_cmp(zero)?.is_gt()
    {
        return Err(invalid_input("old_par must be positive when supplied"));
    }
    let tender_pv = offer
        .replacement_claims_pv
        .checked_sum_exact([offer.tender_cash_pv, offer.equity_pv])?;
    let pv_gain = tender_pv.checked_sum_exact([offer.holdout_pv.checked_neg()])?;
    Ok(ExchangeOfferAnalysis {
        offer: offer.clone(),
        tender_pv,
        pv_gain,
        breakeven_holdout_pv: tender_pv,
        tender_pv_per_old_par: offer.old_par.map(|par| tender_pv.ratio(par)).transpose()?,
        clears_hurdle: pv_gain.checked_cmp(offer.minimum_gain)?.is_gt(),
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
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(tag = "lme_type", rename_all = "snake_case", deny_unknown_fields)]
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

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(
    remote = "LmeTerms",
    rename = "LmeTerms",
    tag = "lme_type",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum LmeTermsWire {
    OpenMarketRepurchase {
        notional: f64,
        participation_fraction: f64,
        ebitda: Option<f64>,
        purchase_price_fraction: f64,
    },
    TenderOffer {
        notional: f64,
        participation_fraction: f64,
        ebitda: Option<f64>,
        purchase_price_fraction: f64,
    },
    AmendAndExtend {
        notional: f64,
        participation_fraction: f64,
        ebitda: Option<f64>,
        fee_fraction: f64,
    },
    Dropdown {
        asset_basis: String,
        transfer_fraction: f64,
    },
}

impl serde::Serialize for LmeTerms {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        analyze_lme(self).map_err(serde::ser::Error::custom)?;
        LmeTermsWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for LmeTerms {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let terms = LmeTermsWire::deserialize(deserializer)?;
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
        let leverage = |amount: f64, name: &str| -> Result<f64> {
            let value = require_finite_f64(amount / ebitda, name)?;
            if value == 0.0 && amount != 0.0 {
                return Err(invalid_input(format!("positive {name} underflowed")));
            }
            Ok(value)
        };
        Some(LeverageImpact {
            pre_total_debt: notional,
            post_total_debt,
            pre_leverage: leverage(notional, "pre_leverage")?,
            post_leverage: leverage(post_total_debt, "post_leverage")?,
            leverage_reduction: leverage(par_retired, "leverage_reduction")?,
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
