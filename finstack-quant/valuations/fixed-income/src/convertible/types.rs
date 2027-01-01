//! Convertible bond instrument types and implementation.
//!
//! Data model for `ConvertibleBond` and related enums used by pricing and
//! metrics modules. Pricing logic is intentionally kept out of this file.

use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};

use crate::bond::{CallPutSchedule, CashflowSpec};
use crate::{
    AntiDilutionPolicy, ConversionEvent, ConversionPolicy, ConversionSpec, DividendAdjustment,
    PriceTrigger,
};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::types::Attributes;

use super::pricing;
use finstack_quant_valuations_core::impl_instrument_base;

/// Resolved exercise claim after debt has been converted, called, put, or redeemed.
///
/// These contractual amounts replace the debt and its future coupons. Any
/// earned but unpaid coupon must be included in `cash`. Shares are delivered
/// ex-dividend on `delivery_date`. Same-day completed exercise needs no record;
/// use this state to retain a delayed delivery without replaying the option.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct ConvertibleSettlement {
    /// Date the holder's exercise decision extinguished the debt.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub exercise_date: Date,
    /// Contractual delivery/payment date; not earlier than exercise.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub delivery_date: Date,
    /// Fixed number of shares to deliver, finite and nonnegative.
    pub shares: f64,
    /// Fixed cash consideration including any retained coupon, in bond currency.
    pub cash: Money,
    /// Part of `cash` eligible for principal recovery on default; excludes
    /// uncapitalized coupon accrual. Must be between zero and `cash`.
    pub recovery_basis: Money,
}

impl ConvertibleSettlement {
    /// Validate invariants of a resolved convertible settlement record.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;

        validation::validate_date_range_non_strict(
            self.exercise_date,
            self.delivery_date,
            "convertible delivery",
        )?;
        if !self.shares.is_finite()
            || self.shares < 0.0
            || !self.cash.amount().is_finite()
            || self.cash.amount() < 0.0
        {
            return Err(Error::Validation(
                "convertible delivery amounts must be finite and nonnegative".into(),
            ));
        }
        if !self.recovery_basis.amount().is_finite()
            || self.recovery_basis.amount() < 0.0
            || self.recovery_basis.amount() > self.cash.amount()
        {
            return Err(Error::Validation(
                "convertible settlement recovery basis must be between zero and cash consideration"
                    .into(),
            ));
        }
        if self.recovery_basis.currency() != self.cash.currency() {
            return Err(Error::CurrencyMismatch {
                expected: self.cash.currency(),
                actual: self.recovery_basis.currency(),
            });
        }
        Ok(())
    }
}

impl serde::Serialize for ConvertibleSettlement {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ConvertibleSettlement {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Convertible bond instrument with embedded equity conversion option.
///
/// The default `tree` and optional `tsiveriotis_fernandes` lattices retain
/// completed coupon periods on conversion. A delayed coupon remains a cash
/// claim discounted to its contractual payment date.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct ConvertibleBond {
    /// Unique identifier for the instrument.
    pub id: InstrumentId,
    /// Principal amount.
    pub notional: Money,
    /// Issue date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Maturity date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Quote compounding of the OAS, stated independently of the coupon
    /// frequency. Required: there is no default. US issues are usually
    /// semiannual (`{"periodic": 2}`) and European ones annual
    /// (`{"periodic": 1}`).
    pub quote_compounding: finstack_quant_core::math::Compounding,
    /// Curve identifier for risk-free discounting and equity financing.
    pub discount_curve_id: CurveId,
    /// Issuer hazard curve identifier. On `tree` (default), survival weights
    /// continuation and default extinguishes equity. On `tsiveriotis_fernandes`
    /// hazard supplies only the cash spread. Absence disables issuer credit.
    pub credit_curve_id: Option<CurveId>,
    /// Conversion terms for equity conversion.
    pub conversion: ConversionSpec,
    /// Market-scalar id (`MarketContext::get_price`) of the underlying share
    /// price, as a price in the bond's currency or a unitless level.
    pub spot_id: PriceId,
    /// Equity volatility id: a volatility surface read at the conversion strike
    /// and maturity, or a unitless scalar holding a flat volatility.
    pub vol_surface_id: CurveId,
    /// Optional unitless continuous dividend-yield scalar id (decimal,
    /// 0.02 = 2%). `None` means a zero dividend yield; a configured id must
    /// resolve.
    pub div_yield_id: Option<PriceId>,
    /// Optional call/put schedule (issuer/holder redemption before maturity).
    pub call_put: Option<CallPutSchedule>,
    /// Optional soft-call trigger condition.
    ///
    /// When set, the issuer can only exercise call provisions if the underlying
    /// stock price satisfies the trigger condition (e.g., above 130% of conversion
    /// price for 20 of 30 trading days).
    ///
    /// **Modeling scope**: a single trigger gates the ENTIRE callable life —
    /// every window in [`Self::call_put`] is subject to it. A soft-call period
    /// followed by an unconditional hard-call period is not representable
    /// (omit the trigger to model an unconditional call). On the one-factor
    /// binomial lattice only single-observation triggers (`observation_days == 1`
    /// and `required_days_above == 1`) are admitted; unresolved rolling-count
    /// triggers fail model admission (Rec 02 §5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft_call_trigger: Option<PriceTrigger>,
    /// Recorded exercise awaiting delivery, including retained coupons in
    /// `cash`. This replaces the schedule and has zero value once delivered.
    /// Without a record, mandatory shares settle on the conversion date and
    /// earned, unpaid coupons retain their own payment dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_settlement: Option<ConvertibleSettlement>,
    /// Number of business days from trade date to settlement date.
    ///
    /// When set, accrued interest and clean price are computed relative to the
    /// settlement date (trade date + settlement_days business days) rather than
    /// the valuation date. Standard values:
    /// - **US corporate convertibles**: 2 (T+2)
    /// - **US Treasury**: 1 (T+1)
    ///
    /// If `None`, settlement is assumed same-day (as_of = settlement date).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_days: Option<u32>,
    /// Recovery fraction in `[0, 1]`, required with a credit curve. `tree`
    /// pays this fraction of outstanding principal at default, including
    /// capitalized PIK and net of amortization. `tsiveriotis_fernandes` uses
    /// it only in the cash spread `hazard * (1 - recovery_rate)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_rate: Option<f64>,
    /// Coupon leg (fixed, floating, step-up or amortizing), the same type as
    /// `Bond.cashflow_spec`. A zero-coupon convertible is a fixed spec with
    /// rate `0`.
    pub cashflow_spec: CashflowSpec,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(ConvertibleBond);

/// Greeks for convertible bonds priced with tree models.
///
/// # Units and Conventions
///
/// - **Delta**: Per unit of spot (dPV/dS)
/// - **Gamma**: Per unit of spot squared (d²PV/dS²)
/// - **Vega**: Per 1% absolute volatility move (dPV for +1 vol point)
/// - **Theta**: Per calendar day (P(t+1d) - P(t), typically negative for long positions)
/// - **Rho**: Per 1 basis point parallel shift of the **risk-free discount
///   curve only** (dPV for +1bp). A configured credit curve is held fixed, so
///   for credit-curve convertibles rho isolates the equity-leg discounting and
///   drift sensitivity while the implied credit spread narrows by the bump;
///   the DV01 metric (parallel, all curves) is the full parallel-rate number.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertibleGreeks {
    /// Instrument price
    pub price: f64,
    /// Delta (spot sensitivity per unit spot move)
    pub delta: f64,
    /// Gamma (curvature, second derivative w.r.t. spot)
    pub gamma: f64,
    /// Vega (volatility sensitivity per 1% vol move)
    pub vega: f64,
    /// Theta (time decay per day)
    pub theta: f64,
    /// Rho (interest rate sensitivity per 1bp rate move)
    pub rho: f64,
}

impl ConvertibleBond {
    fn market_dependencies_inner(
        &self,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        use finstack_quant_valuations_core::instruments::VolatilityDependency;

        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(credit_curve_id) = &self.credit_curve_id {
            deps.add_credit_curve(credit_curve_id.clone());
        }
        if let Some(rate_spec) = self.cashflow_spec.floating_rate_spec() {
            if let Some(id) = &rate_spec.forward_curve_id {
                deps.add_forward_curve(id.clone());
            }
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                rate_spec.index_id.as_str(),
            ));
        }
        if let Some(call_put) = &self.call_put {
            for option in call_put.calls.iter().chain(&call_put.puts) {
                if let Some(make_whole) = &option.make_whole {
                    deps.add_discount_curve(make_whole.reference_curve_id.clone());
                }
            }
        }
        deps.add_market_scalar_id(&self.spot_id);
        if let Some(div_yield_id) = &self.div_yield_id {
            deps.add_market_scalar_id(div_yield_id);
        }
        let reference_strike = self
            .effective_conversion_ratio_as_of(as_of)
            .filter(|ratio| *ratio > 0.0)
            .map(|ratio| self.notional.amount() / ratio);
        // Convertible volatility may be supplied either as a unitless
        // MarketScalar or as a full surface under `vol_surface_id`.
        deps.add_market_scalar_id(&self.vol_surface_id);
        deps.add_volatility_dependency(VolatilityDependency::new(
            self.vol_surface_id.clone(),
            Some(self.spot_id.clone()),
            reference_strike,
        ));
        Ok(deps)
    }

    /// A recorded settlement replaces live debt only from the exercise cut.
    pub(super) fn settlement_claim(
        &self,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<&ConvertibleSettlement>> {
        if let Some(claim) = &self.resolved_settlement
            && as_of < claim.exercise_date
        {
            return Err(Error::Validation(
                "resolved convertible settlement cannot be valued before its exercise date".into(),
            ));
        }
        Ok(self.resolved_settlement.as_ref())
    }

    /// Compounding of the convertible's OAS: `oas_quote_compounding` when set, else the
    /// convertible's own `quote_compounding`.
    pub(crate) fn oas_compounding(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::math::Compounding> {
        self.instrument_pricing_overrides
            .model_config
            .oas_compounding(self.quote_compounding)
    }

    fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;

        validation::validate_date_range_strict(self.issue_date, self.maturity, "convertible bond")?;
        validation::validate_money_gt(self.notional, 0.into(), "convertible bond notional")?;

        if let Some(settlement) = &self.resolved_settlement {
            validate_conversion_date(
                settlement.exercise_date,
                self.issue_date,
                self.maturity,
                "resolved exercise",
            )?;
            validation::validate_date_range_non_strict(
                settlement.exercise_date,
                settlement.delivery_date,
                "convertible delivery",
            )?;
            if !settlement.shares.is_finite()
                || settlement.shares < 0.0
                || !settlement.cash.amount().is_finite()
                || settlement.cash.amount() < 0.0
            {
                return Err(finstack_quant_core::Error::Validation(
                    "convertible delivery amounts must be finite and nonnegative".into(),
                ));
            }
            if settlement.recovery_basis.amount() < 0.0
                || settlement.recovery_basis.amount() > settlement.cash.amount()
            {
                return Err(finstack_quant_core::Error::Validation("convertible settlement recovery basis must be between zero and cash consideration".into()));
            }
            if settlement.recovery_basis.currency() != self.notional.currency() {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.notional.currency(),
                    actual: settlement.recovery_basis.currency(),
                });
            }
            if settlement.cash.currency() != self.notional.currency() {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.notional.currency(),
                    actual: settlement.cash.currency(),
                });
            }
        }

        match (self.conversion.ratio, self.conversion.price) {
            (None, None) => {
                return Err(finstack_quant_core::Error::Validation(
                    "convertible bond requires conversion.ratio or conversion.price".to_string(),
                ));
            }
            (Some(ratio), price) => {
                validation::validate_f64_positive(ratio, "convertible bond conversion ratio")?;
                if let Some(price) = price {
                    validation::validate_f64_positive(price, "convertible bond conversion price")?;
                    let implied_ratio = self.notional.amount() / price;
                    let tolerance = 1e-10 * ratio.abs().max(implied_ratio.abs()).max(1.0);
                    if (ratio - implied_ratio).abs() > tolerance {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "convertible bond conversion ratio ({ratio}) is inconsistent with \
                             notional / conversion price ({implied_ratio})"
                        )));
                    }
                }
            }
            (None, Some(price)) => {
                validation::validate_f64_positive(price, "convertible bond conversion price")?
            }
        }

        match &self.conversion.policy {
            ConversionPolicy::Voluntary
            | ConversionPolicy::UponEvent(
                ConversionEvent::QualifiedIpo | ConversionEvent::ChangeOfControl,
            ) => {}
            ConversionPolicy::MandatoryOn(date) => {
                validate_conversion_date(*date, self.issue_date, self.maturity, "mandatory")?;
            }
            ConversionPolicy::Window { start, end } => {
                validation::validate_date_range_non_strict(
                    *start,
                    *end,
                    "convertible conversion window",
                )?;
                validate_conversion_date(*start, self.issue_date, self.maturity, "window start")?;
                validate_conversion_date(*end, self.issue_date, self.maturity, "window end")?;
            }
            ConversionPolicy::UponEvent(ConversionEvent::PriceTrigger(trigger)) => {
                trigger.validate("conversion.policy.upon_event.price_trigger")?;
            }
            ConversionPolicy::MandatoryVariable {
                conversion_date,
                upper_conversion_price,
                lower_conversion_price,
            } => {
                validate_conversion_date(
                    *conversion_date,
                    self.issue_date,
                    self.maturity,
                    "mandatory-variable",
                )?;
                validation::validate_f64_positive(
                    *lower_conversion_price,
                    "mandatory-variable lower conversion price",
                )?;
                validation::validate_f64_positive(
                    *upper_conversion_price,
                    "mandatory-variable upper conversion price",
                )?;
                if lower_conversion_price > upper_conversion_price {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "convertible bond '{}' has inverted mandatory-variable bounds: \
                         lower conversion price ({lower_conversion_price}) must not exceed \
                         upper conversion price ({upper_conversion_price})",
                        self.id.as_str()
                    )));
                }
            }
        }

        if let Some(pair) = self
            .conversion
            .dilution_events
            .windows(2)
            .find(|pair| pair[1].date < pair[0].date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "convertible bond '{}' dilution events must be in chronological order; \
                 {} is recorded after {}",
                self.id.as_str(),
                pair[1].date,
                pair[0].date
            )));
        }
        for event in &self.conversion.dilution_events {
            validate_conversion_date(event.date, self.issue_date, self.maturity, "dilution event")?;
            validation::validate_f64_positive(
                event.new_issue_price,
                "convertible dilution-event issue price",
            )?;
            validation::validate_f64_positive(
                event.new_shares_issued,
                "convertible dilution-event new shares",
            )?;
            validation::validate_f64_positive(
                event.shares_outstanding_before,
                "convertible dilution-event prior shares outstanding",
            )?;
        }

        if self.conversion_ratio().is_some() && self.effective_conversion_ratio().is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "convertible bond '{}' anti-dilution adjustments collapse the conversion \
                 price to numerical zero; check the recorded dilution events",
                self.id.as_str()
            )));
        }

        if self.spot_id.as_str().trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "convertible bond requires a non-empty spot_id".to_string(),
            ));
        }

        if let Some(rate) = self.cashflow_spec.fixed_coupon_rate()
            && rate < 0.0
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "convertible bond cashflow_spec fixed coupon rate must be non-negative, got {rate}"
            )));
        }
        if let Some(recovery_rate) = self.recovery_rate
            && (!recovery_rate.is_finite() || !(0.0..=1.0).contains(&recovery_rate))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "convertible bond '{}' recovery_rate must be finite and in [0, 1], got {recovery_rate}",
                self.id.as_str()
            )));
        }
        if self.credit_curve_id.is_some() && self.recovery_rate.is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "convertible bond '{}' requires an explicit recovery_rate when credit_curve_id is set",
                self.id.as_str()
            )));
        }
        if let Some(trigger) = &self.soft_call_trigger {
            trigger.validate("soft_call_trigger")?;
        }
        if let Some(call_put) = &self.call_put {
            call_put.validate_for_life(self.issue_date, self.maturity, "Convertible bond")?;
        }

        Ok(())
    }

    /// Base conversion ratio (shares per bond) derived from explicit ratio or price.
    ///
    /// Returns `None` if neither `ratio` nor `price` is set on the conversion spec.
    pub fn conversion_ratio(&self) -> Option<f64> {
        if let Some(ratio) = self.conversion.ratio {
            Some(ratio)
        } else {
            self.conversion.price.map(|p| self.notional.amount() / p)
        }
    }

    /// Effective conversion ratio after anti-dilution adjustments.
    ///
    /// Applies all recorded [`DilutionEvent`](crate::DilutionEvent)s in chronological order using
    /// the bond's [`AntiDilutionPolicy`]:
    ///
    /// - **None**: Returns the base conversion ratio unchanged.
    /// - **FullRatchet**: Conversion price is reduced to the lowest new issue
    ///   price below the current conversion price across dilution events. The
    ///   ratio is then `notional / adjusted_price`.
    /// - **WeightedAverage**: For each down-round (`new_issue_price < current_cp`),
    ///   conversion price is updated by the broad-based weighted average formula
    ///   `(O * K + M * P) / (O + M)` using scaled arithmetic; up-rounds and par
    ///   issuances (`P >= K`) leave the conversion price unchanged.
    ///
    /// # Returns
    ///
    /// The adjusted conversion ratio. Returns `None` when neither ratio nor
    /// price is set, or when the recorded dilution events yield a non-positive
    /// or non-finite adjusted conversion price; `validate` reports this case
    /// explicitly.
    pub fn effective_conversion_ratio(&self) -> Option<f64> {
        self.effective_conversion_ratio_inner(None)
    }

    /// Effective conversion ratio after anti-dilution adjustments dated on or
    /// before `as_of`.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Cutoff date; only dilution events with `event.date <= as_of`
    ///   are applied.
    pub fn effective_conversion_ratio_as_of(&self, as_of: Date) -> Option<f64> {
        self.effective_conversion_ratio_inner(Some(as_of))
    }

    fn effective_conversion_ratio_inner(&self, as_of: Option<Date>) -> Option<f64> {
        use finstack_quant_core::math::scaled::ScaledFloat;

        let base_ratio = self.conversion_ratio()?;

        if self.conversion.dilution_events.is_empty() {
            return Some(base_ratio);
        }

        // Start with the original conversion price and apply recorded events
        // sequentially (chronological order is enforced by validation).
        let notional = self.notional.amount();
        let events = self
            .conversion
            .dilution_events
            .iter()
            .filter(|event| as_of.is_none_or(|cutoff| event.date <= cutoff));
        let current_cp = match &self.conversion.anti_dilution {
            AntiDilutionPolicy::None => return Some(base_ratio),
            AntiDilutionPolicy::FullRatchet => {
                // Full ratchet: conversion price drops to the new issue price
                // if it is below the current conversion price.
                let mut cp = notional / base_ratio;
                for event in events {
                    if event.new_issue_price < cp {
                        cp = event.new_issue_price;
                    }
                }
                cp
            }
            AntiDilutionPolicy::WeightedAverage => {
                // Broad-based weighted average down-round formula (Rec 02 §6):
                //   new_cp = (O * K + M * P) / (O + M)   only for P < K
                //   unchanged                             for P >= K
                // where:
                //   O = shares outstanding before the event
                //   M = new shares issued
                //   P = new issue price
                let mut cp = notional / base_ratio;
                for event in events {
                    let o = event.shares_outstanding_before;
                    let m = event.new_shares_issued;
                    let p = event.new_issue_price;
                    if p < cp && (o + m) > 0.0 {
                        let numerator = ScaledFloat::new(o)
                            .mul_scaled(ScaledFloat::new(cp))
                            .add_scaled(ScaledFloat::new(m).mul_scaled(ScaledFloat::new(p)));
                        let denominator = ScaledFloat::new(o).add_scaled(ScaledFloat::new(m));
                        let Ok(next_cp) = numerator.div_scaled(denominator).checked_value() else {
                            return None;
                        };
                        cp = next_cp;
                    }
                }
                cp
            }
        };

        if !current_cp.is_finite() || current_cp <= 0.0 {
            return None;
        }

        let ratio = notional / current_cp;
        ratio.is_finite().then_some(ratio)
    }

    /// Create a canonical example convertible bond for testing and documentation.
    ///
    /// Returns a 5-year convertible with fixed coupon and voluntary conversion.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_cashflows::builder::CouponType;
        use finstack_quant_cashflows::builder::FixedCouponSpec;
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
        use time::macros::date;

        let coupon_rate = finstack_quant_core::decimal::f64_to_decimal(0.02)?;

        ConvertibleBond::builder()
            .id(InstrumentId::new("CB-TECH-5Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2029 - 01 - 15))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-IG"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT-BBB")))
            .recovery_rate_opt(Some(0.0))
            .conversion(ConversionSpec {
                ratio: Some(25.0),
                price: None,
                policy: ConversionPolicy::Voluntary,
                anti_dilution: AntiDilutionPolicy::None,
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            })
            .spot_id(PriceId::new("TECH"))
            .vol_surface_id(CurveId::new("TECH-VOL"))
            .call_put_opt(None)
            .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: coupon_rate,
                schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::semi_annual(),

                        day_count: DayCount::Thirty360,

                        business_day_convention: BusinessDayConvention::Following,

                        calendar_id: Some("weekends_only".into()),

                        stub: StubKind::None,

                        grid: finstack_quant_core::dates::GridMode::Natural,

                        payment_lag_days: 0,

                        adjust_accrual_dates: false,
                    },
                )?,
            }))
            .attributes(Attributes::new())
            .build()
    }

    /// Create a mandatory convertible bond example (PERCS/DECS style).
    ///
    /// Returns a 3-year mandatory convertible with variable delivery ratio,
    /// soft-call trigger, and a call/put schedule:
    /// - **Notional:** $1M USD
    /// - **Coupon:** 5.0% semi-annual (higher coupon compensates for capped upside)
    /// - **Conversion:** Mandatory variable at maturity (DECS-style)
    ///   - Upper conversion price: $60 (above this, min shares delivered)
    ///   - Lower conversion price: $40 (below this, max shares delivered)
    /// - **Soft call:** 130% trigger, 20 of 30 trading days
    /// - **Call schedule:** Issuer can call at 101% after year 2
    /// - **Put schedule:** Holder can put at 100% after year 1
    pub fn example_mandatory() -> finstack_quant_core::Result<Self> {
        use crate::bond::CallPut;
        use finstack_quant_cashflows::builder::CouponType;
        use finstack_quant_cashflows::builder::FixedCouponSpec;
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
        use time::macros::date;

        let issue = date!(2024 - 03 - 15);
        let maturity = date!(2027 - 03 - 15);
        let coupon_rate = finstack_quant_core::decimal::f64_to_decimal(0.05)?;

        ConvertibleBond::builder()
            .id(InstrumentId::new("CB-MAND-DECS-3Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-IG"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT-BBB")))
            .recovery_rate_opt(Some(0.0))
            .conversion(ConversionSpec {
                ratio: None,
                price: Some(50.0), // reference price for base conversion ratio
                policy: ConversionPolicy::MandatoryVariable {
                    conversion_date: maturity,
                    upper_conversion_price: 60.0,
                    lower_conversion_price: 40.0,
                },
                anti_dilution: AntiDilutionPolicy::WeightedAverage,
                // Mandatory convertibles (PERCS/DECS) typically compensate the
                // holder through the enhanced coupon rather than dividend
                // protection, so `None` is the economically representative
                // choice here. See the `DividendAdjustment` docs for a
                // protected (AdjustRatio) example.
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            })
            .spot_id(PriceId::new("INDU"))
            .vol_surface_id(CurveId::new("INDU-VOL"))
            .instrument_pricing_overrides(
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides {
                    market_quotes:
                        finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides {
                            implied_volatility: Some(0.01),
                            ..Default::default()
                        },
                    ..Default::default()
                },
            )
            .call_put_opt(Some(CallPutSchedule {
                calls: vec![CallPut {
                    start: date!(2026 - 03 - 15),
                    end: maturity,
                    price_pct_of_par: 101.0,
                    make_whole: None,
                }],
                puts: vec![CallPut {
                    start: date!(2025 - 03 - 15),
                    end: date!(2025 - 03 - 15),
                    price_pct_of_par: 100.0,
                    make_whole: None,
                }],
            }))
            .soft_call_trigger_opt(Some(PriceTrigger {
                threshold_pct: 130.0,
                observation_days: 30,
                required_days_above: 20,
            }))
            .recovery_rate_opt(Some(0.35))
            .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: coupon_rate,
                schedule: finstack_quant_cashflows::builder::ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),

                    day_count: DayCount::Thirty360,

                    business_day_convention: BusinessDayConvention::Following,

                    calendar_id: Some("weekends_only".into()),

                    stub: StubKind::None,

                    grid: finstack_quant_core::dates::GridMode::Natural,

                    payment_lag_days: 0,

                    adjust_accrual_dates: false,
                })?,
            }))
            .attributes(Attributes::new())
            .build()
    }

    /// Underlying share price from the scalar stored under `spot_id`.
    ///
    /// A unitless scalar is read as a price in the bond's currency; a
    /// currency-tagged price must be in the bond's notional currency.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when the price is quoted in a
    /// currency other than the notional currency and `Error::Validation` when
    /// it is negative or not finite.
    pub(crate) fn spot_value(
        &self,
        scalar: &finstack_quant_core::market_data::scalars::MarketScalar,
    ) -> finstack_quant_core::Result<f64> {
        let spot = if let Some(value) = scalar.get_unitless() {
            value
        } else if let Some(money) = scalar.get_price() {
            if money.currency() != self.notional.currency() {
                return Err(Error::CurrencyMismatch {
                    expected: self.notional.currency(),
                    actual: money.currency(),
                });
            }
            money.amount()
        } else {
            return Err(Error::Validation(
                "Unsupported market scalar variant".into(),
            ));
        };
        if !spot.is_finite() || spot < 0.0 {
            return Err(Error::Validation(format!(
                "convertible share price '{}' must be finite and nonnegative, got {spot}",
                self.spot_id.as_str()
            )));
        }
        Ok(spot)
    }

    /// Calculate policy-specific equity conversion value divided by notional,
    /// using dilution adjustments effective on or before `self.issue_date`.
    ///
    /// Prefer [`Self::parity_as_of`] whenever a valuation date `as_of` is
    /// available so realized anti-dilution events are cut at `as_of`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing `spot_id` as the
    ///   current share price in the bond's currency. Mandatory-variable terms
    ///   determine share delivery from the lower and upper conversion prices.
    pub fn parity(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> finstack_quant_core::Result<f64> {
        self.parity_as_of(market, self.issue_date)
    }

    /// Calculate policy-specific equity conversion value divided by notional
    /// using anti-dilution adjustments effective on or before `as_of`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing `spot_id` as the current share
    ///   price in the bond's currency.
    /// * `as_of` - Cutoff date filtering recorded dilution events to
    ///   `event.date <= as_of`.
    pub fn parity_as_of(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(self)?;
        let spot = self.spot_value(market.get_price(&self.spot_id)?)?;

        pricing::calculate_parity(self, spot, as_of)
    }

    /// Calculate the decimal premium over policy-specific equity conversion
    /// value, using dilution adjustments effective on or before
    /// `self.issue_date`.
    ///
    /// Prefer [`Self::conversion_premium_as_of`] whenever a valuation date
    /// `as_of` is available so realized anti-dilution events are cut at `as_of`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the current underlying share price
    ///   in the bond's currency; missing data and invalid conversion terms fail.
    /// * `bond_price` - Finite nonnegative total bond value in notional-currency
    ///   units, not percent of par. Returns `bond_price / conversion_value - 1`;
    ///   a nonpositive or non-finite conversion value fails.
    pub fn conversion_premium(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        bond_price: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.conversion_premium_as_of(market, bond_price, self.issue_date)
    }

    /// Calculate the decimal premium over policy-specific equity conversion
    /// value using anti-dilution adjustments effective on or before `as_of`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the current underlying share price
    ///   in the bond's currency; missing data and invalid conversion terms fail.
    /// * `bond_price` - Finite nonnegative total bond value in notional-currency
    ///   units, not percent of par. Returns `bond_price / conversion_value - 1`;
    ///   a nonpositive or non-finite conversion value fails.
    /// * `as_of` - Cutoff date filtering recorded dilution events to
    ///   `event.date <= as_of`.
    pub fn conversion_premium_as_of(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        bond_price: f64,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(self)?;
        let spot = self.spot_value(market.get_price(&self.spot_id)?)?;

        let conversion_value = pricing::compute_conversion_value_as_of(self, spot, as_of)?;
        if !bond_price.is_finite()
            || bond_price < 0.0
            || !conversion_value.is_finite()
            || conversion_value <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(
                "conversion premium requires a finite nonnegative bond price and positive conversion value".into(),
            ));
        }
        Ok(bond_price / conversion_value - 1.0)
    }

    /// Calculate Greeks by repricing the convertible binomial lattice.
    ///
    /// # Arguments
    ///
    /// * `market` - Discount and risky discount curves, equity price and
    ///   volatility, plus forward curves and realized fixings for floating
    ///   coupons. An instrument volatility override takes precedence; surface
    ///   lookup otherwise uses the contractual conversion strike.
    /// * `as_of` - Valuation date and origin of the ACT/365F equity model clock.
    ///
    /// The minimum binomial step count is
    /// `instrument_pricing_overrides.model_config.tree_steps` (default 200).
    /// Each valuation aligns live contractual dates exactly or rejects the
    /// required grid if it exceeds `tree_node_budget` (default 10 million).
    ///
    /// Bump sizes come from `metric_pricing_overrides.bump_config`
    /// (`spot_bump_decimal`, `vol_bump_decimal`, `rate_bump_bp`), defaulting to 1%,
    /// 1 vol point and 1bp. Vega is per volatility point and rho per bp.
    pub fn greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<ConvertibleGreeks> {
        let bumps = finstack_quant_valuations_core::metrics::sensitivities::bump_config::from_context_or_default(
            &finstack_quant_core::config::FinstackConfig::default(),
            Some(&self.metric_pricing_overrides),
        )?;
        pricing::calculate_convertible_greeks(
            self,
            market,
            finstack_quant_valuations_core::instruments::GreekBumps::from(&bumps),
            as_of,
        )
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for ConvertibleBond {
    fn credit_spread_basis(
        &self,
        _id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_valuations_core::metrics::ShockBasis {
        use finstack_quant_valuations_core::metrics::ShockBasis;
        if self.credit_curve_id.is_some() {
            ShockBasis::ParSpread
        } else {
            ShockBasis::ZSpread
        }
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Convertible,
        crate::FIXED_INCOME
    );

    fn earned_cash_interest(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::earned_interest::EarnedCoupons::cash(schedule, date, self.notional.currency())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Tree
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        self.market_dependencies_inner(self.issue_date)
    }

    fn market_dependencies_at(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        self.market_dependencies_inner(as_of)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if let Some(ref trigger) = self.soft_call_trigger {
            trigger.validate("soft_call_trigger")?;
        }
        pricing::price_convertible_bond(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        if let Some(ref trigger) = self.soft_call_trigger {
            trigger.validate("soft_call_trigger")?;
        }
        let raw = pricing::price_convertible_bond_with_model_raw(
            self,
            curves,
            as_of,
            pricing::ConvertibleModel::DefaultableEquity,
        )?;
        Ok((raw, self.notional.currency()))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

fn validate_conversion_date(
    date: Date,
    issue_date: Date,
    maturity: Date,
    context: &str,
) -> finstack_quant_core::Result<()> {
    if date < issue_date || date > maturity {
        return Err(finstack_quant_core::Error::Validation(format!(
            "convertible {context} date {date} is outside instrument life \
             [{issue_date}, {maturity}]"
        )));
    }
    Ok(())
}

impl finstack_quant_cashflows::CashflowScheduleSource for ConvertibleBond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        if let Some(claim) = self.settlement_claim(as_of)? {
            self.validate()?;
            let flows = if claim.cash.amount() > 0.0 {
                // Settlement claims may include retained coupon cash alongside
                // redemption/conversion proceeds; emit DerivativeSettlement rather
                // than tagging as principal Notional (Rec 03).
                vec![
                    finstack_quant_core::cashflow::CashFlowParams::new(
                        claim.delivery_date,
                        None,
                        claim.cash,
                        finstack_quant_core::cashflow::CFKind::DerivativeSettlement,
                        0.0,
                        None,
                    )
                    .build()?,
                ]
            } else {
                Vec::new()
            };
            return CashFlowSchedule::from_flows(
                flows,
                None,
                finstack_quant_cashflows::builder::CashFlowMeta {
                    issue_date: Some(claim.exercise_date),
                    maturity: Some(claim.delivery_date),
                    ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    )
                },
            );
        }
        let schedule = pricing::build_convertible_schedule(self, curves, as_of)?;
        let mandatory = pricing::engine::mandatory_conversion_date(&self.conversion.policy);
        if let Some(date) = mandatory.filter(|date| *date <= as_of) {
            let earned = pricing::engine::entitlement_dates(&schedule)?;
            let (flows, notional, mut meta) = schedule.into_parts();
            let flows = flows
                .into_iter()
                .zip(earned)
                .filter_map(|(flow, entitlement)| {
                    let keep = !pricing::engine::is_final_redemption(&flow, self.maturity)
                        && (flow.get_date() <= date
                            || pricing::engine::survives_conversion(
                                &flow,
                                entitlement,
                                date,
                                self.maturity,
                            ));
                    keep.then_some(flow)
                })
                .collect();
            meta.coupon_calculations.retain(|coupon| {
                let period = coupon
                    .accrual
                    .get_coupon_period()
                    .unwrap_or(&coupon.accrual);
                period.get_end().min(coupon.payment_date) <= date
            });
            meta.overnight_coupons
                .retain(|coupon| coupon.accrual.get_end().min(coupon.payment_date) <= date);
            return CashFlowSchedule::from_flows(flows, notional, meta);
        }
        Ok(schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DilutionEvent;
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn parity_and_conversion_premium_reject_foreign_currency_spot() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let bond = ConvertibleBond::example().expect("example");
        assert_eq!(bond.notional.currency(), Currency::USD);
        let market = MarketContext::new().insert_price(
            bond.spot_id.as_str(),
            MarketScalar::price(Money::new(50.0, Currency::EUR).expect("money")),
        );

        let expected = Error::CurrencyMismatch {
            expected: Currency::USD,
            actual: Currency::EUR,
        };
        assert_eq!(bond.parity(&market), Err(expected.clone()));
        assert_eq!(bond.conversion_premium(&market, 1_000.0), Err(expected));

        let usd_market = MarketContext::new().insert_price(
            bond.spot_id.as_str(),
            MarketScalar::price(Money::new(50.0, Currency::USD).expect("money")),
        );
        assert!(bond.parity(&usd_market).is_ok());
    }

    #[test]
    fn market_dependencies_use_typed_equity_ids_only() {
        let mut bond = ConvertibleBond::example().expect("example");
        // Retired `attributes.meta` market keys are ordinary tags now.
        bond.attributes
            .meta
            .insert("vol_surface_id".to_string(), "TECH-CUSTOM-VOL".to_string());
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&bond)
                .expect("dependencies");

        assert_eq!(deps.market_scalar_ids, vec!["TECH", "TECH-VOL"]);
        assert_eq!(
            deps.volatility_dependencies
                .iter()
                .map(|dependency| dependency.vol_surface_id.as_str())
                .collect::<Vec<_>>(),
            vec!["TECH-VOL"]
        );
    }

    #[test]
    fn floating_convertible_uses_the_canonical_fixing_series_id() {
        let mut bond = ConvertibleBond::example().expect("example");
        let floating_bond = crate::bond::Bond::example_floating().expect("floating bond example");
        let crate::bond::CashflowSpec::Floating(floating_coupon) = &floating_bond.cashflow_spec
        else {
            unreachable!("floating example must have a floating coupon")
        };
        let expected = finstack_quant_core::market_data::fixings::fixing_series_id(
            floating_coupon.rate_spec.index_id.as_str(),
        );
        bond.cashflow_spec = floating_bond.cashflow_spec.clone();

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&bond)
                .expect("dependencies");
        assert!(deps.series_ids.contains(&expected));
    }

    #[test]
    fn test_cashflow_provider_matches_convertible_schedule_builder() {
        let bond = ConvertibleBond::example().expect("example should build");
        let market = finstack_quant_core::market_data::context::MarketContext::new();
        let expected = super::pricing::build_convertible_schedule(&bond, &market, bond.issue_date)
            .expect("schedule should build");
        let actual = bond
            .cashflow_schedule(&market, bond.issue_date)
            .expect("provider schedule should build");

        // The dated accrual clocks belong to the rows. Compare their full
        // metadata and the explicit principal coverage as supplied.
        assert_eq!(actual.get_flows(), expected.get_flows());
        assert_eq!(actual.get_opening(), expected.get_opening());
        assert_eq!(
            actual.get_meta().representation,
            expected.get_meta().representation
        );
    }

    #[test]
    fn validation_rejects_incomplete_conversion_terms_and_invalid_soft_call() {
        let mut bond = ConvertibleBond::example().expect("example");
        bond.conversion.ratio = None;
        bond.conversion.price = None;
        assert!(
            bond.validate_for_pricing()
                .expect_err("missing conversion terms must fail")
                .to_string()
                .contains("conversion.ratio")
        );

        bond.conversion.ratio = Some(25.0);
        bond.soft_call_trigger = Some(PriceTrigger {
            threshold_pct: f64::NAN,
            observation_days: 30,
            required_days_above: 20,
        });
        assert!(
            bond.validate_for_pricing()
                .expect_err("NaN soft-call trigger must fail")
                .to_string()
                .contains("finite")
        );
    }

    /// Dividend protection is modeled by the pricer (continuous-yield ratio
    /// accretion), so every `dividend_adjustment` variant must pass validation.
    #[test]
    fn validation_accepts_all_dividend_adjustment_variants() {
        let mut bond = ConvertibleBond::example().expect("example");

        for adjustment in [
            DividendAdjustment::None,
            DividendAdjustment::AdjustPrice,
            DividendAdjustment::AdjustRatio,
        ] {
            bond.conversion.dividend_adjustment = adjustment;
            bond.validate_for_pricing().unwrap_or_else(|err| {
                panic!(
                    "{:?} must pass pricing validation: {err}",
                    bond.conversion.dividend_adjustment
                )
            });
        }

        // The shipped mandatory example must also pass pricing validation.
        let mandatory = ConvertibleBond::example_mandatory().expect("mandatory example");
        mandatory
            .validate_for_pricing()
            .expect("example_mandatory must pass pricing validation");
    }

    /// `AdjustPrice`/`AdjustRatio` must survive a serde round-trip with the
    /// stable variant names used by the wire schema.
    #[test]
    fn dividend_adjustment_serde_round_trip() {
        for (adjustment, expected_json) in [
            (DividendAdjustment::None, "\"none\""),
            (DividendAdjustment::AdjustPrice, "\"adjust_price\""),
            (DividendAdjustment::AdjustRatio, "\"adjust_ratio\""),
        ] {
            let json = serde_json::to_string(&adjustment).expect("serialize");
            assert_eq!(json, expected_json);
            let parsed: DividendAdjustment = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(parsed.is_protected(), adjustment.is_protected());
            assert_eq!(format!("{parsed:?}"), format!("{adjustment:?}"));
        }
    }

    /// Rec 02 §6: remove the arbitrary `1e-10` conversion-price floor. Positive
    /// finite prices (even `1e-12`) are accepted, while zero/negative prices
    /// fail loudly instead of falling back to the unadjusted base ratio.
    #[test]
    fn validation_rejects_collapsed_anti_dilution_conversion_price() {
        let mut bond = ConvertibleBond::example().expect("example");
        bond.conversion.anti_dilution = AntiDilutionPolicy::FullRatchet;
        bond.conversion.dilution_events = vec![DilutionEvent {
            date: bond.issue_date,
            new_issue_price: 1e-12,
            new_shares_issued: 1.0,
            shares_outstanding_before: 100.0,
        }];
        let ratio = bond
            .effective_conversion_ratio()
            .expect("positive finite price has no arbitrary 1e-10 floor");
        assert!(
            (ratio - bond.notional.amount() / 1e-12).abs() / ratio < 1e-12,
            "got {ratio}"
        );

        bond.conversion.dilution_events[0].new_issue_price = 0.0;
        assert!(
            bond.effective_conversion_ratio().is_none(),
            "zero conversion price must not fall back to the base ratio"
        );
        let err = bond
            .validate_for_pricing()
            .expect_err("zero conversion price must fail validation");
        assert!(
            err.to_string().contains("positive") || err.to_string().contains("collapse"),
            "error must explain the invalid conversion price; got: {err}"
        );
    }

    #[test]
    fn effective_conversion_ratio_as_of_excludes_future_dilution_events() {
        let mut bond = ConvertibleBond::example().expect("example");
        let base_ratio = bond.conversion_ratio().expect("base ratio");
        let early = bond.issue_date + time::Duration::days(30);
        let late = bond.issue_date + time::Duration::days(365);
        bond.conversion.anti_dilution = AntiDilutionPolicy::FullRatchet;
        bond.conversion.dilution_events = vec![
            DilutionEvent {
                date: early,
                new_issue_price: 40.0,
                new_shares_issued: 100.0,
                shares_outstanding_before: 1_000.0,
            },
            DilutionEvent {
                date: late,
                new_issue_price: 20.0,
                new_shares_issued: 100.0,
                shares_outstanding_before: 1_100.0,
            },
        ];
        assert_eq!(
            bond.effective_conversion_ratio_as_of(bond.issue_date),
            Some(base_ratio)
        );
        let notional = bond.notional.amount();
        assert_eq!(
            bond.effective_conversion_ratio_as_of(early),
            Some(notional / 40.0)
        );
        assert_eq!(
            bond.effective_conversion_ratio_as_of(late),
            Some(notional / 20.0)
        );
    }

    /// Rec 02 §6 independent arithmetic:
    /// With K=50, O=100, M=20:
    /// - down-round P=40 gives K' = (100*50 + 20*40)/(100+20) = 5800/120 = 145/3
    /// - up-round P=80 leaves K unchanged at 50
    /// - at-par P=50 leaves K unchanged at 50
    #[test]
    fn weighted_average_anti_dilution_only_adjusts_on_down_rounds() {
        let mut bond = ConvertibleBond::example().expect("example");
        bond.notional = Money::from((1_000_i64, Currency::USD));
        bond.conversion.ratio = None;
        bond.conversion.price = Some(50.0);
        bond.conversion.anti_dilution = AntiDilutionPolicy::WeightedAverage;

        let d1 = bond.issue_date + time::Duration::days(30);
        let d2 = bond.issue_date + time::Duration::days(60);
        let d3 = bond.issue_date + time::Duration::days(90);

        // Up-round at P=80 must leave K=50 (ratio=20) unchanged.
        bond.conversion.dilution_events = vec![DilutionEvent {
            date: d1,
            new_issue_price: 80.0,
            new_shares_issued: 20.0,
            shares_outstanding_before: 100.0,
        }];
        let up_ratio = bond
            .effective_conversion_ratio_as_of(d1)
            .expect("up-round ratio");
        assert!((up_ratio - 20.0).abs() < 1e-12, "up_ratio={up_ratio}");

        // At-par issuance P=50 leaves K=50 unchanged.
        bond.conversion.dilution_events.push(DilutionEvent {
            date: d2,
            new_issue_price: 50.0,
            new_shares_issued: 20.0,
            shares_outstanding_before: 120.0,
        });
        let par_ratio = bond
            .effective_conversion_ratio_as_of(d2)
            .expect("par ratio");
        assert!((par_ratio - 20.0).abs() < 1e-12, "par_ratio={par_ratio}");

        // Down-round P=40 with O=100, M=20 gives K' = 145/3, ratio = 1000 / (145/3) = 3000/145.
        bond.conversion.dilution_events = vec![DilutionEvent {
            date: d3,
            new_issue_price: 40.0,
            new_shares_issued: 20.0,
            shares_outstanding_before: 100.0,
        }];
        let down_ratio = bond
            .effective_conversion_ratio_as_of(d3)
            .expect("down-round ratio");
        // Offline exact arithmetic (Rec 02 §6):
        // K' = (100*50 + 20*40)/(100+20) = 145/3 = 48.333333333333336
        // ratio' = 1000 / (145/3) = 3000/145 = 20.689655172413794
        const EXPECTED_CP: f64 = 48.333_333_333_333_336;
        const EXPECTED_RATIO: f64 = 20.689_655_172_413_794;
        assert!(
            (down_ratio - EXPECTED_RATIO).abs() < 1e-12,
            "down_ratio={down_ratio}, expected={EXPECTED_RATIO}"
        );

        // `market_dependencies` (at issue_date) excludes future dilution at d3,
        // while `market_dependencies_at(..., d3)` reflects the adjusted strike.
        let deps_issue = bond.market_dependencies().expect("issue deps");
        assert_eq!(
            deps_issue.volatility_dependencies[0].reference_strike,
            Some(50.0)
        );
        let deps_d3 = bond
            .market_dependencies_at(
                &finstack_quant_core::market_data::context::MarketContext::new(),
                d3,
            )
            .expect("d3 deps");
        let strike_d3 = deps_d3.volatility_dependencies[0]
            .reference_strike
            .expect("d3 strike");
        assert!(
            (strike_d3 - EXPECTED_CP).abs() < 1e-12,
            "strike_d3={strike_d3}, expected={EXPECTED_CP}"
        );
    }

    /// Weighted-average adjustments are order dependent, so dilution events
    /// must be recorded chronologically; out-of-order events fail validation.
    #[test]
    fn validation_rejects_out_of_order_dilution_events() {
        let mut bond = ConvertibleBond::example().expect("example");
        bond.conversion.anti_dilution = AntiDilutionPolicy::WeightedAverage;
        let event = |date| DilutionEvent {
            date,
            new_issue_price: 50.0,
            new_shares_issued: 10.0,
            shares_outstanding_before: 100.0,
        };
        let later = bond.issue_date + time::Duration::days(60);
        bond.conversion.dilution_events = vec![event(later), event(bond.issue_date)];
        let err = bond
            .validate_for_pricing()
            .expect_err("out-of-order dilution events must fail");
        assert!(err.to_string().contains("chronological"), "{err}");

        bond.conversion.dilution_events = vec![event(bond.issue_date), event(later)];
        bond.validate_for_pricing().expect("chronological events");
    }

    #[test]
    fn validation_rejects_inconsistent_conversion_quotes() {
        let mut bond = ConvertibleBond::example().expect("example");
        bond.conversion.price = Some(100.0);
        assert!(
            bond.validate_for_pricing()
                .expect_err("inconsistent ratio and price must fail")
                .to_string()
                .contains("inconsistent")
        );
    }

    #[test]
    fn convertible_greeks_round_trips_and_refuses_unknown_fields() {
        let greeks = ConvertibleGreeks {
            price: 105.25,
            delta: 0.62,
            gamma: 0.015,
            vega: 0.42,
            theta: -0.03,
            rho: -0.18,
        };
        let json = serde_json::to_string(&greeks).expect("serialize");
        let parsed: ConvertibleGreeks = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.price, greeks.price);
        assert_eq!(parsed.delta, greeks.delta);
        assert_eq!(parsed.gamma, greeks.gamma);
        assert_eq!(parsed.vega, greeks.vega);
        assert_eq!(parsed.theta, greeks.theta);
        assert_eq!(parsed.rho, greeks.rho);

        let extra = json.replacen('{', "{\"extra\":1,", 1);
        let err = serde_json::from_str::<ConvertibleGreeks>(&extra)
            .expect_err("unknown field must be rejected");
        assert!(err.to_string().contains("unknown field"), "{err}");
    }
}
