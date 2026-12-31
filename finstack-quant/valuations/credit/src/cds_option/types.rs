//! `CdsOption` instrument: European option to enter a forward CDS at a
//! typed strike — a forward spread, or a clean index price (CDX HY
//! convention).
//!
//! The spread quadrature model fits the expiry distribution to the
//! delivered CDS cash flows. Exercise cash is resolved on the base market
//! and remains fixed when market curves or model parameters move.
//!
//! # Validation
//!
//! `CdsOption::validate` (run automatically on deserialization and pricing) checks:
//! - Spread strikes must be positive. Clean-price strikes are positive
//!   percentage points and require an index with no knockout.
//! - Index options require an explicit positive coupon, both index factors
//!   with `0 <= f <= f0 <= 1`, positive inception factor and loss bounded by removed notional.
//! - Option expiry must precede underlying CDS maturity
//! - Recovery rate must be in [0, 1)
//! - Implied volatility override must be in [0, 5] when specified
//! - Only European exercise is supported; settlement may be cash or physical
//!
//! # Volatility convention
//!
//! Volatilities are lognormal (Black) forward-spread model volatilities in
//! decimal form (e.g. 0.30 for 30%) for both strike conventions.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::SettlementType;
use rust_decimal::Decimal;

use finstack_quant_valuations_core::impl_instrument_base;

/// Serde default for `index_factor`: a full index (no defaults settled).
fn default_index_factor() -> f64 {
    1.0
}

/// Maximum valid implied volatility (inclusive upper bound).
/// 500% lognormal vol is extremely high but theoretically valid.
pub(crate) const MAX_IMPLIED_VOL: f64 = 5.0;

/// Mapping from lognormal exercise spreads to clean index or CDS values.
/// Both models resolve the legal strike and forward from dated CDS legs.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CdsOptionSpreadModel {
    /// Refit the dated CDS at every exercise spread with ACT/365F variance.
    Dated,
    /// Non-knockout index quotes with ACT/360 variance, protection paid at
    /// default and a continuously paid risky annuity for the spread states.
    CdxMarket,
}

/// Accrual-start convention for the synthetic underlying CDS used by CDSO.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionStartConvention {
    /// Spot-protection CDS: standard prior CDS roll relative to valuation date.
    #[default]
    Spot,
    /// Forward-protection CDS: accrual starts at option expiry.
    Forward,
}

/// Credit option instrument (option on CDS spread or clean index price)
///
/// The public pricing surface supports European options with cash or
/// physical settlement. Both use the same live cash-equivalent quadrature.
/// At expiry and later the holder must provide a confirmed outcome. The
/// physical exercise cash includes accrued and the delivered trade remains
/// in the option value until transfer. The pricer never infers a fixing.
#[derive(
    PartialEq,
    Debug,
    Clone,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CdsOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Typed option strike: a decimal forward spread (`{"spread": "0.0325"}`)
    /// or a clean price in percentage points (`{"clean_price_pct": "107.0"}`).
    pub strike: super::strike::CdsOptionStrike,
    /// Option type (Call = right to buy protection, Put = right to sell protection)
    pub option_type: OptionType,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Underlying CDS maturity date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub underlying_maturity: Date,
    /// Notional amount
    pub notional: Money,
    /// Settlement type
    pub settlement: SettlementType,
    /// Confirmed exercise, delivery or earlier default replacing live pricing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub outcome: Option<super::CdsOptionOutcome>,
    /// Payment date of the exercise proceeds, defaulting to legal expiry.
    /// Must be on or after expiry and before CDS maturity. Discounting uses
    /// this date; spread variance ends at legal expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    #[builder(default)]
    pub exercise_settlement_date: Option<Date>,
    /// Underlying CDS accrual-effective date used for forward spread and risky
    /// annuity. Bloomberg CDSO can quote a standard CDS effective date before
    /// option expiry; in that case premium accrues from this date while
    /// protection starts at expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    #[builder(default)]
    pub underlying_start_date: Option<Date>,
    /// Convention used to select the synthetic underlying CDS accrual start
    /// when `underlying_start_date` is not explicitly supplied.
    #[serde(default)]
    #[builder(default)]
    pub protection_start_convention: ProtectionStartConvention,
    /// Whether the option knocks out if the underlying defaults before
    /// exercise. This is contract-specific; new instruments default to
    /// no-knockout and legacy single-name books can opt in explicitly.
    #[serde(default)]
    #[builder(default)]
    pub knockout: bool,
    /// Spread-to-cash mapping, variance clock and risk quotation convention.
    /// Non-knockout indices default to CDX market quotes. Single names
    /// and knockout contracts default to full dated CDS valuation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub spread_model: Option<CdsOptionSpreadModel>,
    /// Recovery rate assumption
    pub recovery_rate: f64,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Credit curve identifier
    pub credit_curve_id: CurveId,
    /// Volatility surface identifier
    pub vol_surface_id: CurveId,
    /// Convention used by the underlying CDS contract.
    ///
    /// This controls the CDS schedule, settlement lag, business day convention,
    /// and other market-standard mechanics used when deriving forward spread and
    /// risky annuity for the option's underlying.
    #[serde(default)]
    #[builder(default)]
    pub underlying_convention: finstack_quant_valuations_core::market::conventions::CdsConvention,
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
    /// Additional attributes
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
    /// If true, the underlying is a CDS index; else single-name CDS.
    ///
    /// A non-knockout index includes expected front-end loss in the
    /// calibration target. For a single name, any protection on a default
    /// before expiry is a separate contingent payment to the payer.
    #[serde(default)]
    #[builder(default)]
    pub underlying_is_index: bool,
    /// Current index factor `f` at valuation: the surviving fraction of the
    /// original index notional, in `[0, 1]`. Zero requires a non-knockout index. Defaults to `1.0` (no settled
    /// defaults) and scales the notional only when `underlying_is_index`.
    /// See [`Self::strike_index_factor`] for the original factor at inception.
    #[serde(default = "default_index_factor")]
    #[builder(default = 1.0)]
    pub index_factor: f64,
    /// Original surviving fraction `f0` at strike inception, in
    /// `[index_factor, 1]`. Required for both strike types on indices.
    /// It scales contractual exercise cash and stays fixed after defaults.
    /// Omit for a single name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub strike_index_factor: Option<f64>,
    /// Realized (settled) cumulative index loss from option inception to
    /// valuation date, as a decimal fraction of the original index notional
    /// in `[0, 1]`. Defaults to `0.0`.
    ///
    /// Exercise-entitled loss cannot exceed the decrease in the index
    /// factor since inception. Single-name options must leave this at zero.
    #[serde(default)]
    #[builder(default)]
    pub realized_loss: f64,
    /// Contractual running coupon `c` of the underlying CDS, in basis points
    /// (e.g., `100` for the standard CDX.NA.IG coupon, `500` for the
    /// standard CDX.NA.HY coupon). When `None`, the synthetic underlying
    /// CDS uses `strike` as its running coupon — the appropriate single-name
    /// default when the trade is struck at the underlying spread. For
    /// index options supply the coupon explicitly.
    #[serde(default)]
    #[builder(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub coupon_bp: Option<Decimal>,
    /// Number of names in the original index pool, for an index option only.
    /// Each name is `1 / num_constituents` of the original notional.
    /// `jump_to_default` needs it to default one name; pricing does not read
    /// it. Omit for a single name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[builder(default)]
    pub num_constituents: Option<u32>,
}

finstack_quant_valuations_core::validate_on_deserialize!(CdsOption);

impl CdsOption {
    /// Validate the CdsOption parameters.
    fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;

        if self.expiry >= self.underlying_maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "option expiry ({}) must be before CDS maturity ({})",
                self.expiry, self.underlying_maturity
            )));
        }
        if !(0.0..=1.0).contains(&self.index_factor)
            || (self.index_factor == 0.0 && (!self.underlying_is_index || self.knockout))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "index_factor must be in [0, 1], with zero only for a non-knockout index, got {}",
                self.index_factor
            )));
        }
        validation::validate_money_gt(self.notional, 0.into(), "CDS option notional")?;

        if let Some(exercise_settlement) = self.exercise_settlement_date {
            if exercise_settlement < self.expiry {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "exercise_settlement_date ({exercise_settlement}) must be on or after legal expiry ({})",
                    self.expiry,
                )));
            }
            if exercise_settlement >= self.underlying_maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "exercise_settlement_date ({}) must be before CDS maturity ({})",
                    exercise_settlement, self.underlying_maturity
                )));
            }
        }
        if let Some(underlying_start_date) = self.underlying_start_date
            && underlying_start_date >= self.underlying_maturity
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "underlying_start_date ({}) must be before CDS maturity ({})",
                underlying_start_date, self.underlying_maturity
            )));
        }

        // Recovery rate: the shared credit-instrument invariant, `[0, 1)`.
        crate::legs::validate_positive_lgd_recovery(self.recovery_rate)?;

        // Realized index loss validation
        if !(0.0..=1.0).contains(&self.realized_loss) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "realized_loss must be in [0, 1], got {}",
                self.realized_loss
            )));
        }
        if self.realized_loss > 0.0 && !self.underlying_is_index {
            return Err(finstack_quant_core::Error::Validation(
                "realized_loss is only supported for CDS index options".to_string(),
            ));
        }

        if self.underlying_is_index && self.coupon_bp.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "coupon_bp is required for CDS index options".to_string(),
            ));
        }
        if let Some(coupon_bp) = self.coupon_bp
            && coupon_bp <= Decimal::ZERO
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "coupon_bp must be positive when set, got {coupon_bp}"
            )));
        }

        if let Some(outcome) = &self.outcome {
            outcome.validate(self)?;
        }
        self.validate_spread_model()?;
        self.validate_strike_state()?;

        // Implied volatility override validation
        if let Some(vol) = self
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
        {
            if !vol.is_finite() || vol < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "implied_volatility must be finite and nonnegative, got {}",
                    vol
                )));
            }
            if vol > MAX_IMPLIED_VOL {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "implied_volatility {} exceeds maximum {}",
                    vol, MAX_IMPLIED_VOL
                )));
            }
        }

        Ok(())
    }

    /// Check strike representation and original and surviving notionals.
    fn validate_strike_state(&self) -> finstack_quant_core::Result<()> {
        use super::strike::CdsOptionStrike;
        use finstack_quant_core::Error::Validation;

        match self.strike {
            CdsOptionStrike::Spread(strike) => {
                if strike <= Decimal::ZERO {
                    return Err(Validation(format!("strike must be positive, got {strike}")));
                }
            }
            CdsOptionStrike::CleanPricePct(price) => {
                if price <= Decimal::ZERO {
                    return Err(Validation(format!(
                        "clean-price strike must be positive percentage points, got {price}"
                    )));
                }
                if !self.underlying_is_index {
                    return Err(Validation(
                        "clean-price strikes require an index underlying".to_string(),
                    ));
                }
                if self.knockout {
                    return Err(Validation(
                        "clean-price-struck index options must be no-knockout".to_string(),
                    ));
                }
            }
        }

        if self.num_constituents == Some(0) {
            return Err(Validation(
                "num_constituents must be positive when set".to_string(),
            ));
        }
        if !self.underlying_is_index {
            if self.strike_index_factor.is_some() {
                return Err(Validation(
                    "strike_index_factor is only meaningful for index options".to_string(),
                ));
            }
            if self.num_constituents.is_some() {
                return Err(Validation(
                    "num_constituents is only meaningful for index options".to_string(),
                ));
            }
            return Ok(());
        }
        let f0 = self.strike_index_factor.ok_or_else(|| {
            Validation("strike_index_factor is required for index options".to_string())
        })?;
        if !f0.is_finite() || f0 <= 0.0 || f0 > 1.0 {
            return Err(Validation(format!(
                "strike_index_factor must be finite and in (0, 1], got {f0}"
            )));
        }
        let f = self.index_factor;
        if f > f0 {
            return Err(Validation(format!(
                "current index_factor {f} exceeds strike_index_factor {f0}"
            )));
        }
        let loss = self.realized_loss;
        if f + loss > f0 {
            return Err(Validation(format!(
                "realized_loss {loss} exceeds removed original notional (f0 − f = {f0} − {f})"
            )));
        }
        Ok(())
    }

    /// Create a canonical example CDS option (call on CDS spread).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use time::macros::date;

        let option = Self::builder()
            .id(InstrumentId::new("CDSOPT-CALL-CORP-5Y"))
            .strike(super::strike::CdsOptionStrike::Spread(Decimal::new(1, 2))) // 0.01 = 100bp
            .option_type(OptionType::Call)
            .expiry(date!(2025 - 06 - 20))
            .underlying_maturity(date!(2030 - 06 - 20))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .settlement(SettlementType::Cash)
            .recovery_rate(0.40)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id(CurveId::new("CORP-HAZARD"))
            .vol_surface_id(CurveId::new("CDSOPT-VOL"))
            .build()?;
        option.validate()?;
        Ok(option)
    }

    /// Resolve a missing spread convention from the payoff. Only a
    /// non-knockout index integrates pre-exercise losses into the forward.
    pub fn effective_spread_model(&self) -> CdsOptionSpreadModel {
        self.spread_model
            .unwrap_or(if self.underlying_is_index && !self.knockout {
                CdsOptionSpreadModel::CdxMarket
            } else {
                CdsOptionSpreadModel::Dated
            })
    }

    pub(crate) fn depleted(&self) -> bool {
        self.underlying_is_index && self.index_factor == 0.0
    }

    pub(crate) fn is_cdx_market(&self) -> bool {
        self.effective_spread_model() == CdsOptionSpreadModel::CdxMarket
    }

    pub(crate) fn validate_spread_model(&self) -> finstack_quant_core::Result<()> {
        if self.is_cdx_market() && (!self.underlying_is_index || self.knockout) {
            return Err(finstack_quant_core::Error::Validation(
                "cdx_market requires a non-knockout index option".into(),
            ));
        }
        Ok(())
    }

    /// Model years from the current valuation date to legal option expiry.
    /// Premium and exercise settlement dates govern cash payments, not the
    /// interval over which spread variance accumulates.
    pub(crate) fn time_to_expiry(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        let basis = if self.is_cdx_market() { 360.0 } else { 365.0 };
        Ok(((self.expiry - as_of).whole_days() as f64 / basis).max(0.0))
    }

    /// Effective contractual running coupon `c` of the synthetic underlying
    /// CDS, in basis points. Returns the explicitly-set `coupon_bp` when
    /// present (e.g., the 100 bp standard CDX coupon), otherwise falls back
    /// to the strike spread (converted from decimal to bp) for single-name
    /// SNAC trades where the option is struck at the underlying CDS coupon.
    ///
    /// # Errors
    ///
    /// A clean-price strike has no spread representation, so it can never
    /// serve as the running coupon: the coupon must be explicit for
    /// price-struck options (validation enforces this for index options,
    /// which price strikes always are).
    pub(crate) fn effective_coupon_bp(&self) -> finstack_quant_core::Result<Decimal> {
        if let Some(coupon_bp) = self.coupon_bp {
            return Ok(coupon_bp);
        }
        match &self.strike {
            super::strike::CdsOptionStrike::Spread(s) => {
                s.checked_mul(Decimal::new(10_000, 0)).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "spread strike cannot be expressed in coupon basis points".to_string(),
                    )
                })
            }
            super::strike::CdsOptionStrike::CleanPricePct(p) => {
                Err(finstack_quant_core::Error::Validation(format!(
                    "CDS option '{}' has clean-price strike {p} and no explicit \
                     coupon_bp; a price strike cannot serve as the running coupon",
                    self.id
                )))
            }
        }
    }

    /// Effective accrual-start date for the synthetic underlying CDS. When
    /// the user specifies `underlying_start_date` explicitly we honour
    /// it (e.g. Bloomberg CDSW screen value). Otherwise the typed protection
    /// convention selects either the standard spot accrual start that
    /// [`crate::CdsDateRegime::resolve`] gives a clean CDS traded on `as_of`
    /// (the adjusted quarterly roll on or before step-in), or forward accrual
    /// from legal option expiry.
    ///
    /// # Errors
    ///
    /// Returns an error when the underlying convention or its calendar is
    /// unknown, or a resolved date is outside the supported range.
    pub(crate) fn effective_underlying_effective_date(
        &self,
        as_of: Date,
    ) -> finstack_quant_core::Result<Date> {
        if let Some(date) = self.underlying_start_date {
            return Ok(date);
        }
        match self.protection_start_convention {
            ProtectionStartConvention::Spot => {
                let spec = crate::cds::CreditDefaultSwap::market_conventions(
                    self.underlying_convention,
                    self.notional.currency(),
                )?;
                let dates = crate::CdsDateRegime::Standard.resolve(&crate::cds::CdsDateTerms {
                    trade_date: as_of,
                    maturity: crate::cds::CdsMaturity::Date(self.underlying_maturity),
                    accrual_start: None,
                    calendar_id: &spec.calendar_id,
                    business_day_convention: spec.business_day_convention,
                    settlement_days: spec.settlement_days,
                    valuation_convention:
                        finstack_quant_valuations_core::market::conventions::CdsValuationConvention::BloombergCdswClean,
                })?;
                Ok(dates.accrual_start)
            }
            ProtectionStartConvention::Forward => Ok(self.expiry),
        }
    }

    /// Invert a total holder premium to annual decimal spread volatility on [0, 5].
    ///
    /// # Arguments
    ///
    /// - `market` - Discount and hazard curves for the underlying. No volatility surface is needed.
    /// - `as_of` - Valuation close, strictly before exercise.
    /// - `target_price` - Nonnegative long-option premium in the notional currency,
    ///   including the selected front-end protection and exercise settlement.
    /// - `premium_tolerance` - Positive maximum absolute repricing discrepancy,
    ///   including numerical allowances, in the same currency.
    /// - `initial_guess` - Optional annual decimal volatility in [0, 5] to shorten
    ///   the first bracket step. By default search in units of total deviation.
    ///
    /// # Errors
    ///
    /// Fails for incompatible currency, unidentified volatility, ambiguous or
    /// unsupported premiums, missing curves or failed numerical qualification.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        target_price: Money,
        premium_tolerance: Money,
        initial_guess: Option<f64>,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(self)?;
        if target_price.currency() != self.notional.currency()
            || premium_tolerance.currency() != self.notional.currency()
        {
            return Err(finstack_quant_core::Error::Validation(
                "CDS option premium and tolerance must be in the notional currency".into(),
            ));
        }
        super::pricer::implied_vol(
            self,
            market,
            as_of,
            target_price.amount(),
            premium_tolerance.amount(),
            initial_guess,
        )
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CdsOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CdsOption,
        crate::CREDIT
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        use finstack_quant_valuations_core::instruments::VolatilityDependency;

        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if let Some(outcome) = &self.outcome {
            if let Some(delivery) = outcome.delivered() {
                deps = delivery.market_dependencies()?;
            }
            if outcome.cash().is_some() {
                deps.add_discount_curve(self.discount_curve_id.clone());
            }
            return Ok(deps);
        }
        deps.add_discount_curve(self.discount_curve_id.clone());
        if self.depleted() {
            return Ok(deps);
        }
        deps.add_credit_curve(self.credit_curve_id.clone());
        deps.add_volatility_dependency(VolatilityDependency::new(
            self.vol_surface_id.clone(),
            None,
            Some(self.strike.native_surface_coordinate()),
        ));
        Ok(deps)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::CdsSpreadQuadrature
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        super::pricer::npv(self, curves, as_of)
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        super::pricer::npv_raw(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            super::pricer::npv_raw(self, curves, as_of)?,
            self.notional.currency(),
        ))
    }

    fn valuation_details(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        crate::family::credit_derivative_details(
            finstack_quant_valuations_core::pricer::ModelKey::CdsSpreadQuadrature,
            None,
        )
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CdsOption {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds_option::CdsOptionStrike;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    #[test]
    fn cash_settlement_date_defaults_to_t_plus_settle_lag() {
        let option = CdsOption::builder()
            .id(InstrumentId::new("IBM-USD-CDSO-PAYER-ATM-3M-20260502"))
            .strike(CdsOptionStrike::Spread(
                Decimal::from_str_exact("0.0058395400").expect("valid strike"),
            ))
            .option_type(OptionType::Call)
            .expiry(date!(2026 - 06 - 26))
            .underlying_maturity(date!(2031 - 06 - 20))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .settlement(SettlementType::Cash)
            .recovery_rate(0.40)
            .discount_curve_id(CurveId::new("USD-S531-SWAP"))
            .credit_curve_id(CurveId::new("IBM-USD-SENIOR"))
            .vol_surface_id(CurveId::new("IBM-CDSO-VOL"))
            .build()
            .expect("valid option");
        option.validate().expect("valid option invariants");

        let as_of = date!(2026 - 05 - 02);
        // No explicit underlying_start_date → the default Spot convention
        // accrues from the quarterly roll on or before step-in: Friday
        // 2026-03-20, a business day, so no adjustment applies.
        assert_eq!(
            option
                .effective_underlying_effective_date(as_of)
                .expect("prior roll"),
            date!(2026 - 03 - 20)
        );
    }

    #[test]
    fn index_option_requires_coupon_bp() {
        let err = CdsOption::builder()
            .id(InstrumentId::new("CDX-CDSO-MISSING-COUPON"))
            .strike(CdsOptionStrike::Spread(
                Decimal::from_str_exact("0.005").expect("valid strike"),
            ))
            .option_type(OptionType::Call)
            .expiry(date!(2026 - 06 - 26))
            .underlying_maturity(date!(2031 - 06 - 20))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .settlement(SettlementType::Cash)
            .recovery_rate(0.40)
            .discount_curve_id(CurveId::new("USD-S531-SWAP"))
            .credit_curve_id(CurveId::new("CDX-IG"))
            .vol_surface_id(CurveId::new("CDX-CDSO-VOL"))
            .underlying_is_index(true)
            .index_factor(1.0)
            .build()
            .expect_err("index option without contractual coupon should fail");

        assert!(
            err.to_string().contains("coupon_bp"),
            "error should point to missing coupon_bp: {err}"
        );
    }

    #[test]
    fn pricing_boundary_rejects_non_finite_terms() {
        let mut option = CdsOption::example().expect("example");
        option.recovery_rate = f64::NAN;
        assert!(
            option
                .validate_for_pricing()
                .expect_err("NaN recovery must fail")
                .to_string()
                .contains("finite")
        );
    }

    #[test]
    fn production_cds_option_audit_exercise_payment_not_before_expiry() {
        let mut option = CdsOption::example().expect("example");
        option.exercise_settlement_date = Some(option.expiry - time::Duration::days(1));
        let error = option.validate().expect_err("cannot pay before exercise");
        assert!(error.to_string().contains("on or after legal expiry"));
    }

    #[test]
    fn dated_delta_and_gamma_require_quote_replay_for_both_strike_types() {
        use super::super::metrics::{
            delta::delta_with_provider, gamma::spread_gamma_with_provider,
        };
        use finstack_quant_core::market_data::context::MarketContext;

        let as_of = date!(2025 - 01 - 02);
        let market = MarketContext::new();
        let mut option = CdsOption::example().expect("example");
        option.spread_model = Some(super::CdsOptionSpreadModel::Dated);
        option.underlying_is_index = true;
        option.strike_index_factor = Some(1.0);
        option.coupon_bp = Some(Decimal::new(100, 0));
        for strike in [
            CdsOptionStrike::Spread(Decimal::new(1, 2)),
            CdsOptionStrike::CleanPricePct(Decimal::new(107, 0)),
        ] {
            option.strike = strike;
            option.validate().expect("valid option");
            for result in [
                delta_with_provider(&option, &market, as_of, None, 1.0),
                spread_gamma_with_provider(&option, &market, as_of, None, 1.0),
            ] {
                assert!(matches!(
                    result,
                    Err(finstack_quant_core::Error::Calibration { category, .. })
                        if category == "recalibration_provider_missing"
                ));
            }
        }
    }
}
