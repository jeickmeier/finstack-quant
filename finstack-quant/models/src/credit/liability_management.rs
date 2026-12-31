//! Hold-versus-tender economics for distressed exchanges and liability
//! management exercises (LMEs).
//!
//! Holder comparisons use exact `Money` on one valuation date and position.
//! Issuer scenarios use cash amounts in a caller-selected currency and
//! exact decimal fractions, so `0.40` means 40% participation. A `pre_leverage`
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
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use rust_decimal::Decimal;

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

finstack_quant_core::checked_wire!(ExchangeOffer, ExchangeOfferWire, analyze_exchange_offer);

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

finstack_quant_core::checked_wire!(
    ExchangeOfferAnalysis,
    ExchangeOfferAnalysisWire,
    ExchangeOfferAnalysis::validate
);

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
/// Money amounts share one currency. Decimal fractions are exact strings on the wire.
/// Supply gross debt and EBITDA together on a common date and issuer perimeter.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(tag = "lme_type", rename_all = "snake_case", deny_unknown_fields)]
pub enum LmeTerms {
    /// Repurchase of accepted principal in the open market.
    OpenMarketRepurchase {
        /// Positive face amount in the caller’s currency.
        notional: Money,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(with = "DecimalWire")]
        participation_fraction: Decimal,
        /// Gross issuer debt including this target once, required with EBITDA.
        gross_debt: Option<Money>,
        /// Positive issuer EBITDA, required with gross debt.
        ebitda: Option<Money>,
        /// Positive cash price per unit of participating par, including premiums.
        #[schemars(with = "DecimalWire")]
        purchase_price_fraction: Decimal,
    },
    /// Cash tender extinguishing the accepted principal.
    TenderOffer {
        /// Positive face amount in the caller’s currency.
        notional: Money,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(with = "DecimalWire")]
        participation_fraction: Decimal,
        /// Gross issuer debt including this target once, required with EBITDA.
        gross_debt: Option<Money>,
        /// Positive issuer EBITDA, required with gross debt.
        ebitda: Option<Money>,
        /// Positive cash price per unit of participating par, including premiums.
        #[schemars(with = "DecimalWire")]
        purchase_price_fraction: Decimal,
    },
    /// Extension fee on participating debt which remains outstanding.
    AmendAndExtend {
        /// Positive face amount in the caller’s currency.
        notional: Money,
        /// Fraction of target principal participating after proration, in [0, 1].
        #[schemars(with = "DecimalWire")]
        participation_fraction: Decimal,
        /// Gross issuer debt including this target once, required with EBITDA.
        gross_debt: Option<Money>,
        /// Positive issuer EBITDA, required with gross debt.
        ebitda: Option<Money>,
        /// Nonnegative fee per unit of participating par.
        #[schemars(with = "DecimalWire")]
        fee_fraction: Decimal,
    },
    /// Transfer of assets without debt participation or cash consideration.
    Dropdown {
        /// Currency of the explicit zero cash and debt amounts.
        currency: Currency,
        /// Description of the assets forming the denominator of the transfer.
        #[schemars(length(min = 1))]
        asset_basis: String,
        /// Share of the named asset basis transferred, in [0, 1].
        #[schemars(with = "DecimalWire")]
        transfer_fraction: Decimal,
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
        notional: Money,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        participation_fraction: Decimal,
        gross_debt: Option<Money>,
        ebitda: Option<Money>,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        purchase_price_fraction: Decimal,
    },
    TenderOffer {
        notional: Money,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        participation_fraction: Decimal,
        gross_debt: Option<Money>,
        ebitda: Option<Money>,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        purchase_price_fraction: Decimal,
    },
    AmendAndExtend {
        notional: Money,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        participation_fraction: Decimal,
        gross_debt: Option<Money>,
        ebitda: Option<Money>,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        fee_fraction: Decimal,
    },
    Dropdown {
        currency: Currency,
        asset_basis: String,
        #[serde(with = "finstack_quant_core::wire::decimal")]
        transfer_fraction: Decimal,
    },
}

finstack_quant_core::checked_wire!(LmeTerms, LmeTermsWire, analyze_lme);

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

/// Gross issuer leverage, holding EBITDA and other debt fixed.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeverageImpact {
    /// Issuer gross debt before retirement.
    pub pre_total_debt: Money,
    /// Issuer gross debt after retirement.
    pub post_total_debt: Money,
    /// Gross debt over EBITDA before the exercise, as a multiple.
    pub pre_leverage: f64,
    /// Gross debt over EBITDA after the exercise, as a multiple.
    pub post_leverage: f64,
    /// Retired par divided directly by EBITDA.
    pub leverage_reduction: f64,
}

/// Checked issuer amounts. Restoring this result requires replaying its terms.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LmeAnalysis {
    /// Full transaction terms, including the leverage basis or named assets.
    pub terms: LmeTerms,
    /// Structure of the exercise.
    pub lme_type: LmeType,
    /// Purchase consideration, extension fee or zero on an asset transfer.
    pub cost: Money,
    /// Accepted principal, zero for transfers.
    pub participating_par: Money,
    /// Target principal still outstanding. Transfers have no debt target.
    pub remaining_target_par: Option<Money>,
    /// Retired principal, zero for extensions or transfers.
    pub notional_reduction: Money,
    /// Signed par less purchase consideration, only for purchases.
    pub discount_capture: Option<Money>,
    /// Signed discount per unit of retired par. Unavailable without retirement.
    #[schemars(with = "Option<DecimalWire>")]
    pub discount_capture_fraction: Option<Decimal>,
    /// Transfer share of the named asset basis, only on dropdowns.
    #[schemars(with = "Option<DecimalWire>")]
    pub transfer_fraction: Option<Decimal>,
    /// Gross leverage when the issuer debt and EBITDA are supplied together.
    pub leverage_impact: Option<LeverageImpact>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "LmeAnalysis", rename = "LmeAnalysis", deny_unknown_fields)]
struct LmeAnalysisWire {
    terms: LmeTerms,
    lme_type: LmeType,
    cost: Money,
    participating_par: Money,
    remaining_target_par: Option<Money>,
    notional_reduction: Money,
    discount_capture: Option<Money>,
    #[serde(default, with = "finstack_quant_core::wire::optional_decimal")]
    discount_capture_fraction: Option<Decimal>,
    #[serde(default, with = "finstack_quant_core::wire::optional_decimal")]
    transfer_fraction: Option<Decimal>,
    leverage_impact: Option<LeverageImpact>,
}

impl LmeAnalysis {
    pub(super) fn validate(&self) -> Result<()> {
        if *self != analyze_lme(&self.terms)? {
            return Err(invalid_input(
                "issuer amounts disagree with the transaction terms",
            ));
        }
        Ok(())
    }
}

finstack_quant_core::checked_wire!(LmeAnalysis, LmeAnalysisWire, LmeAnalysis::validate);

/// Analyze the isolated cash, principal and gross leverage effects of an issuer transaction.
///
/// # Arguments
///
/// * `terms` - Tagged transaction with exact decimal fractions. Debt scenarios
///   use one currency and an optional pair of issuer gross debt and positive
///   EBITDA for the same date and reporting perimeter.
///
/// # Errors
///
/// Rejects missing or inconsistent amounts, invalid fractions, currency mismatches,
/// an unnamed asset basis or loss of a monetary boundary to rounding.
pub fn analyze_lme(terms: &LmeTerms) -> Result<LmeAnalysis> {
    let lme_type = terms.lme_type();
    let (notional, participation, factor, gross_debt, ebitda, purchase) = match *terms {
        LmeTerms::OpenMarketRepurchase {
            notional,
            participation_fraction,
            purchase_price_fraction,
            gross_debt,
            ebitda,
        }
        | LmeTerms::TenderOffer {
            notional,
            participation_fraction,
            purchase_price_fraction,
            gross_debt,
            ebitda,
        } => {
            if purchase_price_fraction <= Decimal::ZERO {
                return Err(invalid_input("purchase_price_fraction must be positive"));
            }
            (
                notional,
                participation_fraction,
                purchase_price_fraction,
                gross_debt,
                ebitda,
                true,
            )
        }
        LmeTerms::AmendAndExtend {
            notional,
            participation_fraction,
            fee_fraction,
            gross_debt,
            ebitda,
        } => {
            if fee_fraction < Decimal::ZERO {
                return Err(invalid_input("fee_fraction must be nonnegative"));
            }
            (
                notional,
                participation_fraction,
                fee_fraction,
                gross_debt,
                ebitda,
                false,
            )
        }
        LmeTerms::Dropdown {
            currency,
            ref asset_basis,
            transfer_fraction,
        } => {
            if asset_basis.trim().is_empty()
                || !(Decimal::ZERO..=Decimal::ONE).contains(&transfer_fraction)
            {
                return Err(invalid_input(
                    "dropdown requires a named asset_basis and transfer_fraction in [0,1]",
                ));
            }
            let zero = Money::zero(currency);
            return Ok(LmeAnalysis {
                terms: terms.clone(),
                lme_type,
                cost: zero,
                participating_par: zero,
                remaining_target_par: None,
                notional_reduction: zero,
                discount_capture: None,
                discount_capture_fraction: None,
                transfer_fraction: Some(transfer_fraction),
                leverage_impact: None,
            });
        }
    };
    let zero = Money::zero(notional.currency());
    if !notional.checked_cmp(zero)?.is_gt()
        || !(Decimal::ZERO..=Decimal::ONE).contains(&participation)
    {
        return Err(invalid_input(
            "positive notional and participation_fraction in [0,1] required",
        ));
    }
    let participating_par = notional.checked_mul(participation)?;
    if participation < Decimal::ONE && !participating_par.checked_cmp(notional)?.is_lt() {
        return Err(invalid_input(
            "participating par loses a positive principal balance",
        ));
    }
    let cost = participating_par.checked_mul(factor)?;
    let retired = if purchase { participating_par } else { zero };
    let remaining = notional.checked_sum_exact([retired.checked_neg()])?;
    let discount_capture_fraction = if retired.checked_cmp(zero)?.is_gt() {
        if factor.cmp(&Decimal::ONE) != cost.checked_cmp(retired)? {
            return Err(invalid_input(
                "cash cost loses the purchase discount or premium",
            ));
        }
        let discount = Decimal::ONE
            .checked_sub(factor)
            .filter(|value| value.checked_add(factor) == Some(Decimal::ONE))
            .ok_or_else(|| invalid_input("price discount exceeds Decimal precision"))?;
        Some(discount)
    } else {
        None
    };
    let leverage_impact = match (gross_debt, ebitda) {
        (None, None) => None,
        (Some(debt), Some(earnings)) => {
            if debt.checked_cmp(notional)?.is_lt() || !earnings.checked_cmp(zero)?.is_gt() {
                return Err(invalid_input(
                    "gross_debt must include target par and ebitda must be positive",
                ));
            }
            let post = debt.checked_sum_exact([retired.checked_neg()])?;
            Some(LeverageImpact {
                pre_total_debt: debt,
                post_total_debt: post,
                pre_leverage: debt.ratio(earnings)?,
                post_leverage: post.ratio(earnings)?,
                leverage_reduction: retired.ratio(earnings)?,
            })
        }
        _ => return Err(invalid_input("supply gross_debt and ebitda together")),
    };
    Ok(LmeAnalysis {
        terms: terms.clone(),
        lme_type,
        cost,
        participating_par,
        remaining_target_par: Some(remaining),
        notional_reduction: retired,
        discount_capture: purchase
            .then(|| retired.checked_sum_exact([cost.checked_neg()]))
            .transpose()?,
        discount_capture_fraction,
        transfer_fraction: None,
        leverage_impact,
    })
}
