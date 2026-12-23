//! NDF types and implementations.
//!
//! Defines the `Ndf` instrument for non-deliverable forward contracts on
//! restricted currencies. Supports both pre-fixing (forward rate estimation)
//! and post-fixing (observed rate) valuation modes.

use crate::NdfQuoteConvention;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;

/// Official NDF fixing source/benchmark.
///
/// NDF settlements reference official fixing rates published by central banks
/// or designated fixing bodies. Using the correct fixing source is critical
/// for proper settlement calculations.
///
/// # Market Standards
///
/// | Currency | Fixing Source | Publisher | Settlement |
/// |----------|---------------|-----------|------------|
/// | CNY | PBOC | People's Bank of China | USD T+2 |
/// | CNH | CNHFIX | Treasury Markets Association (HK) | USD T+2 |
/// | INR | RBI | Reserve Bank of India | USD T+2 |
/// | KRW | KFTC | Korea Financial Telecommunications | USD T+1 |
/// | BRL | PTAX | Banco Central do Brasil | USD T+2 |
/// | TWD | TAIFX | Taipei Forex Inc. | USD T+2 |
/// | PHP | PHP BVAL | Bankers Association of the Philippines | USD T+1 |
/// | IDR | JISDOR | Bank Indonesia | USD T+2 |
/// | MYR | BNM | Bank Negara Malaysia | USD T+2 |
///
/// # Example
///
/// ```rust
/// use finstack_quant_valuations_fx::ndf::{Ndf, NdfFixingSource};
/// use finstack_quant_valuations_fx::NdfQuoteConvention;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let ndf = Ndf::builder()
///     .id(InstrumentId::new("USDCNY-NDF"))
///     .base_currency(Currency::CNY)
///     .settlement_currency(Currency::USD)
///     .fixing_date(Date::from_calendar_date(2025, Month::March, 13).unwrap())
///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
///     .notional(Money::from((10_000_000_i64, Currency::CNY)))
///     .contract_rate(7.25)
///     .domestic_discount_curve_id(CurveId::new("USD-OIS"))
///     .quote_convention(NdfQuoteConvention::BasePerSettlement)
///     .fixing_source_opt(Some(NdfFixingSource::Pboc))
///     .build()
///     .expect("Valid NDF");
/// ```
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
#[non_exhaustive]
pub enum NdfFixingSource {
    /// PBOC - People's Bank of China CNY/USD fixing.
    /// Published daily at 9:15 AM Beijing time.
    Pboc,
    /// CNHFIX - Treasury Markets Association CNH/USD fixing (offshore CNY).
    /// Published daily at 11:15 AM Hong Kong time.
    Cnhfix,
    /// RBI - Reserve Bank of India INR/USD reference rate.
    /// Published daily around 1:30 PM Mumbai time.
    Rbi,
    /// KFTC - Korea Financial Telecommunications and Clearings Institute.
    /// KRW/USD fixing published at 3:30 PM Seoul time.
    Kftc,
    /// PTAX - Banco Central do Brasil BRL/USD reference rate.
    /// Published daily, settlement uses PTAX 800 (closing rate).
    Ptax,
    /// TAIFX - Taipei Forex Inc. TWD/USD fixing.
    /// Published daily at 11:00 AM Taipei time.
    Taifx,
    /// BVAL - Bankers Association of the Philippines PHP/USD reference rate.
    /// Also known as PHP BVAL or PDEx.
    PhpBval,
    /// JISDOR - Jakarta Interbank Spot Dollar Rate (Bank Indonesia).
    /// IDR/USD fixing published daily at 10:00 AM Jakarta time.
    Jisdor,
    /// BNM - Bank Negara Malaysia MYR/USD fixing.
    /// Published daily at 3:30 PM Kuala Lumpur time.
    Bnm,
    /// Custom or other fixing source not covered by the enum.
    Other,
}

impl NdfFixingSource {
    /// Get the typical currency for this fixing source.
    ///
    /// Note: CNHFIX returns CNY since offshore CNY (CNH) is typically
    /// represented as CNY in most currency enums.
    pub fn typical_currency(&self) -> Option<Currency> {
        match self {
            // CNHFIX is for offshore CNY, typically mapped to CNY
            NdfFixingSource::Pboc | NdfFixingSource::Cnhfix => Some(Currency::CNY),
            NdfFixingSource::Rbi => Some(Currency::INR),
            NdfFixingSource::Kftc => Some(Currency::KRW),
            NdfFixingSource::Ptax => Some(Currency::BRL),
            NdfFixingSource::Taifx => Some(Currency::TWD),
            NdfFixingSource::PhpBval => Some(Currency::PHP),
            NdfFixingSource::Jisdor => Some(Currency::IDR),
            NdfFixingSource::Bnm => Some(Currency::MYR),
            NdfFixingSource::Other => None,
        }
    }
}

impl std::fmt::Display for NdfFixingSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NdfFixingSource::Pboc => write!(f, "pboc"),
            NdfFixingSource::Cnhfix => write!(f, "cnhfix"),
            NdfFixingSource::Rbi => write!(f, "rbi"),
            NdfFixingSource::Kftc => write!(f, "kftc"),
            NdfFixingSource::Ptax => write!(f, "ptax"),
            NdfFixingSource::Taifx => write!(f, "taifx"),
            NdfFixingSource::PhpBval => write!(f, "php_bval"),
            NdfFixingSource::Jisdor => write!(f, "jisdor"),
            NdfFixingSource::Bnm => write!(f, "bnm"),
            NdfFixingSource::Other => write!(f, "other"),
        }
    }
}

impl std::str::FromStr for NdfFixingSource {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "pboc" => Ok(NdfFixingSource::Pboc),
            "cnhfix" => Ok(NdfFixingSource::Cnhfix),
            "rbi" => Ok(NdfFixingSource::Rbi),
            "kftc" => Ok(NdfFixingSource::Kftc),
            "ptax" => Ok(NdfFixingSource::Ptax),
            "taifx" => Ok(NdfFixingSource::Taifx),
            "php_bval" => Ok(NdfFixingSource::PhpBval),
            "jisdor" => Ok(NdfFixingSource::Jisdor),
            "bnm" => Ok(NdfFixingSource::Bnm),
            "other" => Ok(NdfFixingSource::Other),
            _ => Err(format!("Unknown NDF fixing source: {s}")),
        }
    }
}

/// Non-Deliverable Forward (NDF) instrument.
///
/// Represents a cash-settled forward contract on a restricted currency pair.
/// The position is long base currency (restricted) and short settlement currency.
///
/// # Quote Convention
///
/// NDFs support two quote conventions via the `quote_convention` field:
///
/// - **BasePerSettlement** (default): Rate quoted as base per settlement (e.g., 7.25 CNY/USD)
/// - **SettlementPerBase**: Rate quoted as settlement per base (e.g., 0.138 USD/CNY)
///
/// See [`NdfQuoteConvention`] for details on the settlement formulas.
///
/// # Pricing
///
/// ## Pre-Fixing (observed_fixing = None)
/// Forward rate uses the explicit override or covered interest rate parity
/// with both currency curves.
///
/// ## Post-Fixing (observed_fixing = Some, valued on or after `fixing_date`)
/// Uses the observed fixing rate for settlement calculation.
///
/// The settlement formula depends on `quote_convention`:
///
/// **BasePerSettlement:**
/// ```text
/// Settlement = Notional_base × (1/F_fixing - 1/F_contract)
/// PV = Settlement × DF_settlement(T)
/// ```
///
/// **SettlementPerBase:**
/// ```text
/// Settlement = Notional_base × (F_fixing - F_contract)
/// PV = Settlement × DF_settlement(T)
/// ```
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fx::ndf::Ndf;
/// use finstack_quant_valuations_fx::NdfQuoteConvention;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let ndf = Ndf::builder()
///     .id(InstrumentId::new("USDCNY-NDF-3M"))
///     .base_currency(Currency::CNY)
///     .settlement_currency(Currency::USD)
///     .fixing_date(Date::from_calendar_date(2025, Month::March, 13).unwrap())
///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
///     .notional(Money::from((10_000_000_i64, Currency::CNY)))
///     .contract_rate(7.25)
///     .domestic_discount_curve_id(CurveId::new("USD-OIS"))
///     .quote_convention(NdfQuoteConvention::BasePerSettlement)
///     .build()
///     .expect("Valid NDF");
/// ```
#[derive(
    Clone,
    Debug,
    PartialEq,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
#[builder(validate = Ndf::validate)]
pub struct Ndf {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Base currency (restricted/non-deliverable currency, numerator).
    pub base_currency: Currency,
    /// Settlement currency (freely convertible, typically USD, denominator and PV currency).
    pub settlement_currency: Currency,
    /// Fixing date (rate observation date, typically T-2 before maturity).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub fixing_date: Date,
    /// Maturity/settlement date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Notional amount in base currency.
    pub notional: Money,
    /// Contract forward rate. Interpretation depends on `quote_convention`:
    /// - BasePerSettlement: base per settlement (e.g., 7.25 CNY per USD)
    /// - SettlementPerBase: settlement per base (e.g., 0.138 USD per CNY)
    ///
    /// `None` values the NDF at-market: the contract rate equals the market
    /// forward, so the settlement amount and PV are zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_rate: Option<f64>,
    /// Settlement currency discount curve ID.
    pub domestic_discount_curve_id: CurveId,
    /// Quote convention for contract_rate and observed_fixing.
    pub quote_convention: NdfQuoteConvention,
    /// Optional foreign (base) currency discount curve ID.
    /// Required for pre-fixing forward estimation unless `quoted_forward`
    /// is supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_discount_curve_id: Option<CurveId>,
    /// Observed fixing rate. Interpretation depends on `quote_convention`.
    /// If Some, NDF is post-fixing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<f64>,
    /// Official fixing source/benchmark enum for type-safe specification.
    ///
    /// Use this field for validated fixing sources.
    /// See [`NdfFixingSource`] for supported benchmarks and their typical currencies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_source: Option<NdfFixingSource>,
    /// Optional spot rate override for forward rate calculation.
    /// Interpretation depends on `quote_convention`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_spot: Option<f64>,
    /// Explicit pre-fixing forward rate in `quote_convention` units.
    ///
    /// Use this for NDF market quotes or basis-adjusted forwards when a base
    /// currency discount curve is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_forward: Option<f64>,
    /// Optional base currency calendar.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Optional settlement currency calendar.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_calendar_id: Option<finstack_quant_core::types::CalendarId>,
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(Ndf);

/// Inputs of [`Ndf::from_trade_date`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NdfTradeDateParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Restricted (non-deliverable) currency: the numerator and notional currency.
    pub base_currency: Currency,
    /// Convertible settlement currency (typically USD): the denominator.
    pub settlement_currency: Currency,
    /// Trade date from which the spot date is rolled.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub trade_date: Date,
    /// Calendar tenor from spot to maturity, e.g. `3M`.
    pub tenor: Tenor,
    /// Notional in `base_currency`.
    pub notional: Money,
    /// Contract forward rate, base currency per unit of settlement currency.
    pub contract_rate: f64,
    /// Settlement-currency discount curve identifier.
    pub domestic_discount_curve_id: CurveId,
    /// Base-currency holiday calendar id (may itself be a composite).
    pub base_calendar_id: String,
    /// Settlement-currency holiday calendar id.
    pub settlement_calendar_id: String,
    /// Spot lag: business days from trade date to spot on the joint
    /// base/settlement calendar, stated by the trade's convention.
    pub settlement_days: u32,
    /// Joint business days from fixing to maturity (typically 2); a negative
    /// value places the fixing after maturity's unadjusted date.
    pub fixing_offset_days: i64,
    /// Business-day convention rolling the maturity once on the joint
    /// calendar.
    pub business_day_convention: finstack_quant_core::dates::BusinessDayConvention,
    /// Keep a business month-end spot on the business month-end of the
    /// maturity month; month and year tenors only.
    pub preserve_business_eom: bool,
}

impl Ndf {
    const MIN_POSITIVE_RATE: f64 = 1.0e-12;

    /// Create a canonical example NDF for testing and documentation.
    ///
    /// Returns a 3-month USD/CNY NDF with realistic parameters.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("USDCNY-NDF-3M"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(time::macros::date!(2025 - 03 - 13))
            .maturity(time::macros::date!(2025 - 03 - 15))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .quoted_forward_opt(Some(7.25))
            .fixing_source_opt(Some(NdfFixingSource::Pboc))
            .attributes(
                Attributes::new()
                    .with_tag("ndf")
                    .with_meta("pair", "USDCNY"),
            )
            .build()
    }

    /// Validate that the fixing source is appropriate for the base currency.
    ///
    /// Returns an error if the fixing source enum is set and doesn't match
    /// the expected currency for that benchmark.
    ///
    /// # Example
    ///
    /// ```rust
    /// use finstack_quant_valuations_fx::ndf::{Ndf, NdfFixingSource};
    /// use finstack_quant_valuations_fx::NdfQuoteConvention;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::Date;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::{CurveId, InstrumentId};
    /// use time::Month;
    ///
    /// // This is valid: CNY with PBOC fixing
    /// let ndf_cny = Ndf::builder()
    ///     .id(InstrumentId::new("USDCNY"))
    ///     .base_currency(Currency::CNY)
    ///     .settlement_currency(Currency::USD)
    ///     .fixing_date(Date::from_calendar_date(2025, Month::March, 13).unwrap())
    ///     .maturity(Date::from_calendar_date(2025, Month::March, 15).unwrap())
    ///     .notional(Money::from((10_000_000_i64, Currency::CNY)))
    ///     .contract_rate(7.25)
    ///     .domestic_discount_curve_id(CurveId::new("USD-OIS"))
    ///     .quote_convention(NdfQuoteConvention::BasePerSettlement)
    ///     .fixing_source_opt(Some(NdfFixingSource::Pboc))
    ///     .build()
    ///     .unwrap();
    /// assert!(ndf_cny.validate_fixing_source().is_ok());
    /// ```
    pub fn validate_fixing_source(&self) -> Result<()> {
        if let Some(fixing_source) = &self.fixing_source
            && let Some(expected_currency) = fixing_source.typical_currency()
            && expected_currency != self.base_currency
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Fixing source {} is typically used for {} but NDF base currency is {}. \
                         Consider using the appropriate fixing source for this currency.",
                fixing_source, expected_currency, self.base_currency
            )));
        }
        Ok(())
    }

    /// Validate NDF economics at construction boundaries.
    pub fn validate(&self) -> Result<()> {
        if self.base_currency == self.settlement_currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF base_currency ({}) must differ from settlement_currency ({})",
                self.base_currency, self.settlement_currency
            )));
        }
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF notional currency ({}) must match base_currency ({})",
                self.notional.currency(),
                self.base_currency
            )));
        }
        finstack_quant_core::validation::validate_money_gt(self.notional, 0.0, "NDF notional")?;
        if self.fixing_date > self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF fixing_date ({}) must be <= maturity ({})",
                self.fixing_date, self.maturity
            )));
        }

        if let Some(rate) = self.contract_rate {
            Self::validate_rate("contract_rate", rate)?;
        }
        if let Some(rate) = self.observed_fixing {
            Self::validate_rate("observed_fixing", rate)?;
        }
        if let Some(rate) = self.quoted_spot {
            Self::validate_rate("quoted_spot", rate)?;
        }
        if let Some(rate) = self.quoted_forward {
            Self::validate_rate("quoted_forward", rate)?;
        }
        self.validate_fixing_source()?;
        Ok(())
    }

    /// Construct an NDF from trade date and tenor using standard fixing offset.
    ///
    /// Spot is `trade_date` rolled by the T+N spot lag on the joint
    /// base/settlement calendar; maturity is spot plus `tenor`; the fixing
    /// date is `fixing_offset_days` joint business days before maturity,
    /// adjusted Preceding.
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, currencies, trade date, tenor, notional,
    ///   contract rate, curve and spot/fixing conventions; see
    ///   [`NdfTradeDateParams`].
    ///
    /// # Errors
    ///
    /// Returns an error if a calendar id is unknown, the dates cannot be
    /// rolled, or the NDF fails validation.
    pub fn from_trade_date(params: NdfTradeDateParams) -> finstack_quant_core::Result<Self> {
        let NdfTradeDateParams {
            id,
            base_currency,
            settlement_currency,
            trade_date,
            tenor,
            notional,
            contract_rate,
            domestic_discount_curve_id,
            base_calendar_id,
            settlement_calendar_id,
            settlement_days,
            fixing_offset_days,
            business_day_convention,
            preserve_business_eom,
        } = params;
        use finstack_quant_core::dates::{BusinessDayConvention, DateExt, adjust};

        if fixing_offset_days < 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF fixing_offset_days must be non-negative, got {fixing_offset_days}"
            )));
        }
        let offset = i32::try_from(fixing_offset_days).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "NDF fixing_offset_days magnitude too large: {fixing_offset_days}"
            ))
        })?;

        // Settlement and fixing are separate dates: the maturity is the
        // settlement date from spot; the fixing steps back from it.
        let joint_cal =
            crate::market_inputs::joint_calendar(&base_calendar_id, &settlement_calendar_id)?;
        let (_, maturity) = crate::market_inputs::roll_fx_spot_and_maturity(
            trade_date,
            settlement_days,
            tenor,
            joint_cal,
            business_day_convention,
            preserve_business_eom,
        )?;
        let fixing_unadjusted = maturity.add_business_days(-offset, joint_cal)?;
        let fixing_date = adjust(
            fixing_unadjusted,
            BusinessDayConvention::Preceding,
            joint_cal,
        )?;

        Self::builder()
            .id(id)
            .base_currency(base_currency)
            .settlement_currency(settlement_currency)
            .fixing_date(fixing_date)
            .maturity(maturity)
            .notional(notional)
            .contract_rate(contract_rate)
            .domestic_discount_curve_id(domestic_discount_curve_id)
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .base_calendar_id_opt(Some(base_calendar_id.into()))
            .settlement_calendar_id_opt(Some(settlement_calendar_id.into()))
            .attributes(Attributes::new())
            .build()
    }

    /// Set the observed fixing rate (transitions NDF to post-fixing mode).
    ///
    /// # Errors
    ///
    /// Returns a `Validation` error if the fixing rate is non-finite or
    /// non-positive. Direct field assignment to `observed_fixing` bypasses this
    /// guard; prefer this constructor.
    pub fn with_observed_fixing(mut self, observed_fixing: f64) -> Result<Self> {
        Self::validate_rate("observed_fixing", observed_fixing)?;
        self.observed_fixing = Some(observed_fixing);
        Ok(self)
    }

    /// Estimate the forward rate when in pre-fixing mode.
    ///
    /// The forward rate is estimated in the same convention as `quote_convention`:
    /// - **BasePerSettlement**: Returns base per settlement (e.g., CNY/USD)
    /// - **SettlementPerBase**: Returns settlement per base (e.g., USD/CNY)
    fn estimate_forward_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
        df_settlement_cached: Option<f64>,
    ) -> Result<f64> {
        if let Some(rate) = self.quoted_forward {
            Self::validate_rate("quoted_forward", rate)?;
            return Ok(rate);
        }

        let spot = self.spot_rate(market, as_of)?;

        let df_settlement = match df_settlement_cached {
            Some(df) => df,
            None => market
                .get_discount(self.domestic_discount_curve_id.as_str())?
                .df_between_dates(as_of, self.maturity)?,
        };

        if let Some(ref foreign_curve_id) = self.foreign_discount_curve_id {
            let foreign_disc = market.get_discount(foreign_curve_id.as_str())?;
            let df_foreign = foreign_disc.df_between_dates(as_of, self.maturity)?;
            let (df_num, df_den) = match self.quote_convention {
                NdfQuoteConvention::BasePerSettlement => (df_settlement, df_foreign),
                NdfQuoteConvention::SettlementPerBase => (df_foreign, df_settlement),
            };
            return crate::market_inputs::cip_forward_from_dfs(spot, df_num, df_den, "Ndf");
        }

        Err(finstack_quant_core::Error::Validation(format!(
            "NDF {} requires foreign_discount_curve_id or quoted_forward for pre-fixing forward estimation",
            self.id
        )))
    }

    /// Spot rate in `quote_convention` units: `quoted_spot` when set, else the
    /// `FxMatrix` rate at `as_of`.
    fn spot_rate(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        // The `FxProvider::rate` contract returns `to` per unit of `from`.
        let (from_currency, to_currency) = match self.quote_convention {
            NdfQuoteConvention::BasePerSettlement => (self.settlement_currency, self.base_currency),
            NdfQuoteConvention::SettlementPerBase => (self.base_currency, self.settlement_currency),
        };
        let missing_msg = format!(
            "NDF {} requires FxMatrix or quoted_spot to estimate a forward rate",
            self.id
        );
        crate::market_inputs::resolve_fx_matrix_spot(
            market,
            from_currency,
            to_currency,
            as_of,
            self.quoted_spot,
            Some(&missing_msg),
        )
    }

    #[inline]
    fn validate_rate(name: &str, rate: f64) -> Result<()> {
        if !rate.is_finite() || rate <= Self::MIN_POSITIVE_RATE {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF invalid {name}: {rate}. Must be finite and > {}",
                Self::MIN_POSITIVE_RATE
            )));
        }
        Ok(())
    }

    fn settlement_amount(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.settlement_amount_with_df(market, as_of, None)
    }

    fn settlement_amount_with_df(
        &self,
        market: &MarketContext,
        as_of: Date,
        df_settlement_cached: Option<f64>,
    ) -> Result<f64> {
        // Realized cash is built for an opening date on a market that knows
        // later fixings. A fixing recorded for a later date is not known yet.
        let known = market.get_information_date(as_of);
        let recorded = self.observed_fixing.filter(|_| self.fixing_date <= known);
        let observed_fixing = if let Some(fixed_rate) = recorded {
            fixed_rate
        } else if crate::market_inputs::event_has_occurred(self.fixing_date, known) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF {} is past fixing date ({}) but no observed_fixing is set. \
                 Use with_observed_fixing() to set the observed rate.",
                self.id, self.fixing_date
            )));
        } else {
            self.estimate_forward_rate(market, as_of, df_settlement_cached)?
        };
        Self::validate_rate("observed_fixing", observed_fixing)?;
        // At-market NDF: the contract rate equals the market forward, so the
        // settlement amount is zero.
        let Some(contract_rate) = self.contract_rate else {
            return Ok(0.0);
        };
        Self::validate_rate("contract_rate", contract_rate)?;

        // Express both rates in settlement currency per unit of base, then
        // value the same long-base position under either quotation convention.
        let settlement_per_base = |rate: f64| match self.quote_convention {
            NdfQuoteConvention::BasePerSettlement => rate.recip(),
            NdfQuoteConvention::SettlementPerBase => rate,
        };
        Ok(self.notional.amount()
            * (settlement_per_base(observed_fixing) - settlement_per_base(contract_rate)))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Ndf {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn with_bumped_fx_quote(
        &self,
        relative: f64,
        as_of: Date,
    ) -> Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>> {
        let mut bumped = self.clone();
        // From the fixing date an observed fixing settles the contract and the
        // quote no longer prices it.
        if bumped.observed_fixing.is_none() || as_of < bumped.fixing_date {
            let quote = if bumped.quoted_forward.is_some() {
                bumped.quoted_forward.as_mut()?
            } else {
                bumped.quoted_spot.as_mut()?
            };
            match bumped.quote_convention {
                NdfQuoteConvention::SettlementPerBase => *quote *= 1.0 + relative,
                NdfQuoteConvention::BasePerSettlement => *quote /= 1.0 + relative,
            }
        }
        Some(Box::new(bumped))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Ndf,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        use finstack_quant_cashflows::CashflowProvider;
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            self.cashflow_schedule(market, as_of)?);
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.settlement_currency);
        Ok(terms)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        if let Some(foreign_curve) = &self.foreign_discount_curve_id {
            deps.add_discount_curve(foreign_curve.clone());
        }
        deps.add_fx_pair(self.base_currency, self.settlement_currency);
        Ok(deps)
    }

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.settlement_currency))
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        let spot_overridden = self.observed_fixing.is_some()
            || self.quoted_forward.is_some()
            || self.quoted_spot.is_some();
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.settlement_currency,
            as_of,
            spot_overridden,
        ))
    }

    #[tracing::instrument(
        name = "ndf.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        // End-of-day policy: settlement remains live on maturity.
        if crate::market_inputs::event_has_occurred(self.maturity, as_of) {
            return Ok(Money::from((0_i64, self.settlement_currency)));
        }

        let settlement_disc = market.get_discount(self.domestic_discount_curve_id.as_str())?;
        let df_settlement = settlement_disc.df_between_dates(as_of, self.maturity)?;

        let settlement_amount =
            self.settlement_amount_with_df(market, as_of, Some(df_settlement))?;

        let pv = settlement_amount * df_settlement;
        Money::from_model_value(pv, self.settlement_currency)
    }

    /// Record the fixing a theta roll passes.
    ///
    /// Theta holds the market fixed, so a fixing date in `(as_of, rolled_date]`
    /// fixes at the held level, also when the trade records the later observed
    /// rate: `quoted_forward` when the
    /// trade carries one, else the `as_of` spot (`quoted_spot` or `FxMatrix`).
    /// Either is the level the pre-fixing forward converges to at maturity
    /// under the held market.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the spot held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if self.fixing_date <= as_of || self.fixing_date > rolled_date {
            return Ok(None);
        }
        let held = match self.quoted_forward {
            Some(rate) => rate,
            None => self.spot_rate(market, as_of)?,
        };
        Ok(Some(Box::new(self.clone().with_observed_fixing(held)?)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Ndf {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.validate()?;
        if crate::market_inputs::event_has_occurred(self.maturity, as_of) {
            return crate::market_inputs::settled_schedule(Some(Money::from((
                0_i64,
                self.settlement_currency,
            ))));
        }
        let settlement_amount = self.settlement_amount(market, as_of)?;
        let ccy = self.settlement_currency;
        let representation = if self.observed_fixing.is_some()
            && self.fixing_date <= market.get_information_date(as_of)
        {
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        } else {
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected
        };
        let schedule = finstack_quant_cashflows::schedule_from_classified_flows(
            vec![
                finstack_quant_core::cashflow::CashFlowParams::new(
                    self.maturity,
                    None,
                    Money::from_model_value(settlement_amount, ccy)?,
                    CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            ],
            finstack_quant_core::dates::DayCount::Act365F,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: Some(Money::from((0_i64, ccy))),
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    untracked_principal: true,
                    representation,
                    ..Default::default()
                },
            },
        )?;
        Ok(schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::CashflowProvider;
    use std::sync::Arc;
    use time::Month;

    #[test]
    fn test_ndf_with_fixing_rate_rejects_non_positive() {
        let err = Ndf::example()
            .expect("example")
            .with_observed_fixing(0.0)
            .expect_err("zero rate should fail");
        assert!(err.to_string().contains("observed_fixing"));

        let err = Ndf::example()
            .expect("example")
            .with_observed_fixing(f64::NAN)
            .expect_err("NaN rate should fail");
        assert!(err.to_string().contains("observed_fixing"));
    }

    #[test]
    fn test_ndf_serde_rejects_invalid_contract_rate() {
        let ndf = Ndf::example().expect("example");
        let mut json = serde_json::to_value(&ndf).expect("serialize");
        json["contract_rate"] = serde_json::json!(0.0);

        let err = serde_json::from_value::<Ndf>(json)
            .expect_err("invalid contract_rate should fail during deserialization");
        assert!(
            err.to_string().contains("contract_rate"),
            "error should mention contract_rate: {}",
            err
        );
    }

    #[test]
    fn test_ndf_quote_convention_with_builder() {
        let ndf = Ndf::builder()
            .id(InstrumentId::new("TEST-NDF"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(0.138) // USD per CNY
            .quote_convention(NdfQuoteConvention::SettlementPerBase)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        assert_eq!(ndf.quote_convention, NdfQuoteConvention::SettlementPerBase);
    }

    #[test]
    fn test_ndf_quote_convention_display_and_parse() {
        let bp = NdfQuoteConvention::BasePerSettlement;
        let spb = NdfQuoteConvention::SettlementPerBase;

        assert_eq!(bp.to_string(), "base_per_settlement");
        assert_eq!(spb.to_string(), "settlement_per_base");

        assert_eq!(
            "base_per_settlement"
                .parse::<NdfQuoteConvention>()
                .expect("valid convention"),
            NdfQuoteConvention::BasePerSettlement
        );
        assert_eq!(
            "settlement_per_base"
                .parse::<NdfQuoteConvention>()
                .expect("valid convention"),
            NdfQuoteConvention::SettlementPerBase
        );
        assert!("bp".parse::<NdfQuoteConvention>().is_err());
        assert!("spb".parse::<NdfQuoteConvention>().is_err());
    }

    #[test]
    fn test_ndf_base_per_settlement_settlement_formula() {
        let mut ndf = Ndf::example().expect("example");
        ndf.contract_rate = Some(7.25);
        ndf.observed_fixing = Some(7.30);
        // Long 10m CNY loses USD value on the five-cent depreciation.
        let expected = -9_447.331_128_956_07;
        let settlement = ndf
            .settlement_amount(&MarketContext::new(), ndf.fixing_date)
            .expect("settlement");
        assert!((settlement - expected).abs() < 1e-8);
    }

    #[test]
    fn test_ndf_without_contract_rate_settles_at_market() {
        // At-market: the contract rate equals the market forward, so the
        // settlement amount is exactly zero whatever the fixing.
        let mut ndf = Ndf::example().expect("example");
        ndf.contract_rate = None;
        ndf.observed_fixing = Some(7.30);
        let settlement = ndf
            .settlement_amount(&MarketContext::new(), ndf.fixing_date)
            .expect("settlement");
        assert_eq!(settlement, 0.0);
    }

    #[test]
    fn test_ndf_settlement_per_base_settlement_formula() {
        let mut ndf = Ndf::example().expect("example");
        ndf.quote_convention = NdfQuoteConvention::SettlementPerBase;
        ndf.contract_rate = Some(0.138);
        ndf.observed_fixing = Some(0.140);
        let settlement = ndf
            .settlement_amount(&MarketContext::new(), ndf.fixing_date)
            .expect("settlement");
        assert!((settlement - 20_000.0).abs() < 1e-8);
    }

    #[test]
    fn test_ndf_past_fixing_without_rate_errors() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::Instrument;

        // Create a simple market context
        let as_of = Date::from_calendar_date(2025, Month::March, 14).expect("valid date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        // Create an NDF that's past fixing date but without observed_fixing
        let ndf = Ndf::builder()
            .id(InstrumentId::new("TEST-NDF"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        // value() should error because we're past fixing date without a fixing rate
        let result = ndf.value(&market, as_of);
        assert!(
            result.is_err(),
            "Should error when past fixing without rate"
        );
        let err_msg = result.expect_err("expected an error").to_string();
        assert!(
            err_msg.contains("past fixing date"),
            "Error should mention past fixing date: {}",
            err_msg
        );
    }

    #[test]
    fn test_ndf_fixing_source_enum_display_and_parse() {
        // Test display
        assert_eq!(NdfFixingSource::Pboc.to_string(), "pboc");
        assert_eq!(NdfFixingSource::Cnhfix.to_string(), "cnhfix");
        assert_eq!(NdfFixingSource::Rbi.to_string(), "rbi");
        assert_eq!(NdfFixingSource::Kftc.to_string(), "kftc");
        assert_eq!(NdfFixingSource::Ptax.to_string(), "ptax");

        // Test parse
        assert_eq!(
            "pboc".parse::<NdfFixingSource>().expect("valid source"),
            NdfFixingSource::Pboc
        );
        assert_eq!(
            "cnhfix".parse::<NdfFixingSource>().expect("valid source"),
            NdfFixingSource::Cnhfix
        );
        // schema-rejection-test: retired upper-case values "PBOC", "CNHFIX", "PHP_BVAL", "OTHER".
        for retired in [
            "cnh_fix", "CNH_FIX", "PHPBVAL", "BVAL", "PDEX", "PBOC", "CNHFIX", "PHP_BVAL", "OTHER",
        ] {
            assert!(retired.parse::<NdfFixingSource>().is_err());
            assert!(serde_json::from_str::<NdfFixingSource>(&format!("\"{retired}\"")).is_err());
        }
        assert_eq!(
            "rbi".parse::<NdfFixingSource>().expect("valid source"),
            NdfFixingSource::Rbi
        );
    }

    #[test]
    fn test_ndf_fixing_source_typical_currency() {
        assert_eq!(
            NdfFixingSource::Pboc.typical_currency(),
            Some(Currency::CNY)
        );
        // CNHFIX maps to CNY (offshore CNY uses same currency code in most systems)
        assert_eq!(
            NdfFixingSource::Cnhfix.typical_currency(),
            Some(Currency::CNY)
        );
        assert_eq!(NdfFixingSource::Rbi.typical_currency(), Some(Currency::INR));
        assert_eq!(
            NdfFixingSource::Kftc.typical_currency(),
            Some(Currency::KRW)
        );
        assert_eq!(
            NdfFixingSource::Ptax.typical_currency(),
            Some(Currency::BRL)
        );
        assert_eq!(NdfFixingSource::Other.typical_currency(), None);
    }

    #[test]
    fn test_ndf_validate_fixing_source_valid() {
        let ndf = Ndf::builder()
            .id(InstrumentId::new("USDCNY"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .fixing_source_opt(Some(NdfFixingSource::Pboc))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        // CNY with PBOC is valid
        assert!(ndf.validate_fixing_source().is_ok());
    }

    #[test]
    fn test_ndf_validate_fixing_source_mismatch_warns() {
        let err = Ndf::builder()
            .id(InstrumentId::new("USDINR"))
            .base_currency(Currency::INR)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::INR)))
            .contract_rate(83.50)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .fixing_source_opt(Some(NdfFixingSource::Pboc)) // Wrong! PBOC is for CNY
            .attributes(Attributes::new())
            .build()
            .expect_err("builder should reject fixing source mismatch");

        let err_msg = err.to_string();
        assert!(
            err_msg.contains("CNY") && err_msg.contains("INR"),
            "Error should mention currency mismatch: {}",
            err_msg
        );
    }

    #[test]
    fn test_ndf_invalid_contract_rate_errors() {
        let err = Ndf::builder()
            .id(InstrumentId::new("USDCNY"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(0.0)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .attributes(Attributes::new())
            .build()
            .expect_err("builder should reject invalid contract rate");
        assert!(
            err.to_string().contains("contract_rate"),
            "error should mention contract_rate: {err}"
        );
    }

    #[test]
    fn test_ndf_invalid_fixing_rate_errors() {
        let err = Ndf::builder()
            .id(InstrumentId::new("USDCNY"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .observed_fixing_opt(Some(f64::INFINITY))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .attributes(Attributes::new())
            .build()
            .expect_err("builder should reject invalid fixing rate");
        assert!(
            err.to_string().contains("observed_fixing"),
            "error should mention observed_fixing: {err}"
        );
    }

    #[test]
    fn test_cashflow_provider_emits_post_fixing_settlement_flow() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        let as_of = Date::from_calendar_date(2025, Month::March, 14).expect("valid date");
        let maturity = Date::from_calendar_date(2025, Month::March, 15).expect("valid date");
        let fixing_date = Date::from_calendar_date(2025, Month::March, 13).expect("valid date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve should build");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let ndf = Ndf::builder()
            .id(InstrumentId::new("USDCNY-FIXED-CF"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(fixing_date)
            .maturity(maturity)
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .observed_fixing_opt(Some(7.30))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let flows = ndf
            .dated_cashflows(&market, as_of)
            .expect("post-fixing contractual settlement should build");

        assert_eq!(flows.len(), 1, "fixed NDF should emit one settlement flow");
        assert_eq!(flows[0].0, maturity);
        assert_eq!(flows[0].1.currency(), Currency::USD);
        let schedule = ndf.cashflow_schedule(&market, as_of).unwrap();
        let cash = &schedule.get_flows()[0];
        assert_eq!(cash.get_kind(), CFKind::DerivativeSettlement);
        assert!(cash.get_kind().is_cash_settlement());
        assert!(!cash.get_kind().is_principal_like());
        assert_eq!(cash.get_principal_delta(), None);
        assert_eq!(cash.get_balance_date(), None);
        assert_eq!(
            schedule.get_meta().representation,
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        );
        assert!(schedule.get_meta().untracked_principal);
        assert!(schedule.outstanding_at_dates(&[maturity]).is_err());
        // CNY weakens: the long-CNY settlement loses 10m * (1/7.30 - 1/7.25) USD.
        assert!((flows[0].1.amount() + 9_447.331_128_956_07).abs() < 1e-8);
    }

    fn create_test_market(as_of: Date) -> MarketContext {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};

        let usd_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.5, 0.9753), (1.0, 0.9512)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("should build");

        let fx_provider = {
            let p = Arc::new(SimpleFxProvider::new());
            p.set_quotes(&[(Currency::CNY, Currency::USD, 7.25)])
                .expect("valid rate");
            p
        };
        let fx_matrix = FxMatrix::new(fx_provider, None);

        MarketContext::new()
            .insert(usd_curve)
            .expect("insert market curve")
            .insert_fx(fx_matrix)
    }

    /// Audit F2: the `fixing_date > maturity` guard, previously stranded in the
    /// unregistered `NdfDiscountingPricer`, now lives in `base_value` so it runs
    /// on every valuation. `Ndf::validate` rejects this at construction, so we
    /// mutate the field directly to reach the value path.
    #[test]
    fn test_ndf_value_rejects_fixing_after_maturity() {
        use finstack_quant_valuations_core::instruments::Instrument;

        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid date");
        let market = create_test_market(as_of);

        let mut ndf = Ndf::builder()
            .id(InstrumentId::new("TEST"))
            .base_currency(Currency::CNY)
            .settlement_currency(Currency::USD)
            .fixing_date(Date::from_calendar_date(2024, Month::April, 13).expect("valid date"))
            .maturity(Date::from_calendar_date(2024, Month::April, 15).expect("valid date"))
            .notional(Money::from((10_000_000_i64, Currency::CNY)))
            .contract_rate(7.25)
            .quoted_forward_opt(Some(7.25))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .quote_convention(NdfQuoteConvention::BasePerSettlement)
            .build()
            .expect("valid");

        // Directly bypass the builder validation to create a malformed NDF.
        ndf.maturity = Date::from_calendar_date(2024, Month::April, 12).expect("valid date");

        let err = ndf
            .value(&market, as_of)
            .expect_err("fixing_date after maturity must error");
        let msg = err.to_string();
        assert!(
            msg.contains("fixing_date") && msg.contains("maturity"),
            "error should mention the fixing/maturity ordering: {msg}"
        );
    }

    #[test]
    fn test_cashflow_schedule_is_tagged_projected() {
        let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let curve =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.95)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve should build");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let schedule = Ndf::example()
            .expect("example")
            .cashflow_schedule(&market, as_of)
            .expect("ndf schedule");

        assert_eq!(
            schedule.get_meta().representation,
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected
        );
        use finstack_quant_valuations_core::instruments::Instrument;

        let ndf = Ndf::example().expect("example");
        assert_eq!(ndf.fx_exposure(), Some((Currency::CNY, Currency::USD)));
    }
}
