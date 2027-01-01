//! The `AssetBackedFacility` instrument: a committed warehouse / forward-flow
//! facility lending against a collateral pool under advance rates,
//! concentration limits and a borrowing-base test.

use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::structured_credit::{
    AssetPool, BorrowingBaseReport, BorrowingBaseRules, CreditModelConfig, DealFees,
};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_fixed_income::loan_terms::DrawEvent;

/// Event that ends the revolving period early and turns the facility out
/// (principal collections then repay the lender sequentially).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AmortizationEvent {
    /// A scheduled amortization date earlier than `revolving_end`.
    Date {
        /// Date revolving stops.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        date: Date,
    },
    /// Cumulative collateral losses above `max_cumulative_loss` of the
    /// original collateral end revolving.
    CumulativeLoss {
        /// Loss threshold as a decimal fraction of the original collateral
        /// (`0.04` = 4%), in `(0, 1]`.
        max_cumulative_loss: f64,
    },
    /// A three-period average excess spread below `min_excess_spread_3m`
    /// (annual decimal) ends revolving.
    ExcessSpread {
        /// Excess-spread floor as an annual decimal (`0.01` = 1%).
        min_excess_spread_3m: f64,
    },
}

impl AmortizationEvent {
    /// Validate the trigger threshold of one event.
    ///
    /// Only the context-free bounds are checked here; whether a dated event
    /// lies inside the facility's `(closing, maturity]` window is checked by
    /// the facility, which knows those dates.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when a cumulative-loss threshold is not a
    /// finite decimal fraction in `(0, 1]`, or an excess-spread floor is not
    /// finite.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        match self {
            Self::Date { .. } => Ok(()),
            Self::CumulativeLoss {
                max_cumulative_loss,
            } => {
                if max_cumulative_loss.is_finite()
                    && *max_cumulative_loss > 0.0
                    && *max_cumulative_loss <= 1.0
                {
                    Ok(())
                } else {
                    Err(finstack_quant_core::Error::Validation(format!(
                        "amortization_events.cumulative_loss.max_cumulative_loss \
                         ({max_cumulative_loss}) must be a decimal fraction in (0, 1]"
                    )))
                }
            }
            Self::ExcessSpread {
                min_excess_spread_3m,
            } => {
                if min_excess_spread_3m.is_finite() {
                    Ok(())
                } else {
                    Err(finstack_quant_core::Error::Validation(
                        "amortization_events.excess_spread.min_excess_spread_3m must be finite"
                            .to_string(),
                    ))
                }
            }
        }
    }
}

/// Term-out after revolving: collateral principal repays the facility
/// sequentially for `months` after the (possibly accelerated) revolving end,
/// and whatever collateral is left is then liquidated at the facility's
/// `liquidation_price_pct` to repay the balance (the residual takes the
/// rest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TermOutSpec {
    /// Months from the revolving end to the facility's final repayment date.
    pub months: u32,
}

impl<'de> Deserialize<'de> for TermOutSpec {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct TermOutVisitor;

        impl<'de> serde::de::Visitor<'de> for TermOutVisitor {
            type Value = TermOutSpec;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a term-out object with an unsigned months field")
            }

            fn visit_map<A>(self, map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Fields {
                    months: u32,
                }

                let fields =
                    Fields::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(TermOutSpec {
                    months: fields.months,
                })
            }
        }

        deserializer.deserialize_map(TermOutVisitor)
    }
}

/// Committed asset-backed facility (warehouse line) against a collateral pool.
///
/// The facility lends `drawn` of a `commitment` against `collateral`; the
/// borrowing base is the advance-rate-weighted eligible collateral after the
/// concentration limits. Each period the structured-credit engine runs a
/// synthetic two-class deal (the facility note and the residual): a
/// borrowing-base deficiency is a mandatory repayment ahead of the residual,
/// collateral principal recycles into new collateral while revolving and
/// repays the facility sequentially afterwards, the undrawn commitment
/// accrues `commitment_fee_bp`, and the residual keeps what is left. See
/// [`Self::synthesized_deal`] for the exact mapping.
///
/// Rates are decimals (`rate`) or basis points (`*_bp`); `*_pct` fields are
/// percent values (`20.0` = 20%) and loss thresholds are decimal fractions
/// (`max_cumulative_loss`).
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_structured_credit::asset_backed_facility::AssetBackedFacility;
///
/// let facility = AssetBackedFacility::example()?;
/// let report = facility.borrowing_base()?;
/// assert!(report.borrowing_base.amount() >= facility.drawn.amount());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct AssetBackedFacility {
    /// Stable facility identifier.
    pub id: InstrumentId,
    /// Collateral pool the facility lends against (asset rows, rep lines or
    /// instrument collateral).
    pub collateral: AssetPool,
    /// Advance rates, eligibility and concentration limits that define the
    /// borrowing base.
    pub borrowing_base_rules: BorrowingBaseRules,
    /// Total commitment in the collateral currency.
    pub commitment: Money,
    /// Amount drawn at closing, in the collateral currency; non-negative and
    /// at most the commitment. Zero drawn principal is admitted against a
    /// live positive commitment.
    pub drawn: Money,
    /// Facility coupon: a fixed all-in rate (decimal) or a floating index
    /// plus spread.
    pub rate: RateSpec,
    /// Commitment fee on the undrawn commitment, in basis points per annum
    /// (`50` = 0.50%). Defaults to zero.
    #[builder(default)]
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub commitment_fee_bp: Decimal,
    /// Closing date; the first payment date is one `frequency` later.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub closing_date: Date,
    /// Scheduled end of the revolving period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub revolving_end: Date,
    /// Legal final maturity of the facility.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Payment frequency of interest, fees and the borrowing-base test.
    pub frequency: Tenor,
    /// Quote compounding of the facility's spread (z-spread CS01), stated
    /// independently of `frequency` (record CORE-CONVENTIONS-007 #9, O6).
    pub quote_compounding: finstack_quant_core::math::Compounding,
    /// Accrual convention of the facility interest and commitment fee.
    #[builder(default = DayCount::Act360)]
    #[serde(default = "default_day_count")]
    pub day_count: DayCount,
    /// Holiday calendar for the payment schedule (e.g. `"nyse"`); required
    /// for pricing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Events that end revolving early.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub amortization_events: Vec<AmortizationEvent>,
    /// Term-out window after revolving; `None` lets the collateral run to
    /// `maturity`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_out: Option<TermOutSpec>,
    /// Transaction fees paid through the synthetic deal's waterfall ahead of
    /// the facility's interest (trustee, servicing, ...); `None` for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fees: Option<DealFees>,
    /// Scheduled draws after closing, ascending by date; each funds on the
    /// first payment date at or after its date. The advance buys collateral
    /// while the line revolves, so draws need asset or rep-line collateral
    /// (instrument collateral is rejected).
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<DrawEvent>,
    /// Re-advance the facility each revolving period up to the commitment
    /// and the borrowing base; needs asset or rep-line collateral.
    #[builder(default)]
    #[serde(default)]
    pub readvance_to_borrowing_base: bool,
    /// Optional explicit reinvestment window while the facility revolves.
    /// No reinvestment is synthesized implicitly from collateral type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinvestment: Option<crate::structured_credit::ReinvestmentPeriod>,
    /// Optional explicit retained residual capital basis for residual IRR
    /// reporting when distinct from `collateral − drawn`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residual_capital: Option<Money>,
    /// Price the collateral realizes when the term-out ends and the
    /// remaining collateral is liquidated to repay the facility, as a percent
    /// of par. Required whenever a term-out or early repayment liquidation
    /// applies; automatic par liquidation is not assumed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liquidation_price_pct: Option<f64>,
    /// Discount curve for the facility and residual cashflows.
    pub discount_curve_id: CurveId,
    /// Collateral behavior (prepayment, default, recovery, delinquency,
    /// card) applied by the engine; flattened on the wire like the deal's.
    /// For instrument collateral an instrument that names a hazard curve
    /// (`credit_curve_id`) defaults along that curve at its recovery rate, and
    /// the default and recovery specs here
    /// apply only to instruments without one; prepayment applies to all.
    #[builder(staged = crate::structured_credit::types::CreditModelDraft)]
    #[serde(flatten)]
    pub credit_model: CreditModelConfig,
    /// Free-form attributes (tags and metadata).
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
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
}

fn default_day_count() -> DayCount {
    DayCount::Act360
}

/// Setters for single fields of the staged [`CreditModelConfig`].
///
/// `credit_model(...)` replaces the whole configuration; these setters change
/// one field of the staged draft (starting with every field unset — no generic
/// defaults are supplied) and leave the rest.
impl AssetBackedFacilityBuilder {
    fn staged_credit_model(&mut self) -> &mut crate::structured_credit::types::CreditModelDraft {
        &mut self.credit_model
    }

    /// Set the deterministic prepayment model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Prepayment curve and speed (CPR / PSA / SMM) applied to the
    ///   collateral pool.
    pub fn prepayment_spec(
        mut self,
        value: finstack_quant_cashflows::builder::PrepaymentModelSpec,
    ) -> Self {
        self.staged_credit_model().prepayment_spec = Some(value);
        self
    }

    /// Set the deterministic default model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Default curve and rate (CDR / SDA / MDR) applied to the
    ///   collateral pool.
    pub fn default_spec(
        mut self,
        value: finstack_quant_cashflows::builder::DefaultModelSpec,
    ) -> Self {
        self.staged_credit_model().default_spec = Some(value);
        self
    }

    /// Set the deterministic recovery model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Recovery rate (decimal fraction of defaulted par) and the
    ///   recovery lag in months.
    pub fn recovery_spec(
        mut self,
        value: finstack_quant_cashflows::builder::RecoveryModelSpec,
    ) -> Self {
        self.staged_credit_model().recovery_spec = Some(value);
        self
    }
}

impl AssetBackedFacility {
    /// Canonical example: the USD 100M example CLO pool financed by a
    /// USD 80M commitment drawn USD 70M at a fixed 6% (600 bp),
    /// 80% advance rate on first-lien loans, 20% obligor limit, two-year
    /// revolving period and a 24-month term-out.
    ///
    /// # Errors
    ///
    /// Returns the builder's validation error; the example terms are fixed,
    /// so this does not occur in practice.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use crate::structured_credit::{
            AdvanceRate, ConcentrationLimit, ConcentrationScope, EligibilityRule, StructuredCredit,
        };
        use finstack_quant_core::currency::Currency;
        use time::macros::date;

        let deal = StructuredCredit::example()?;
        let closing = date!(2024 - 01 - 15);
        let mut facility = Self::builder()
            .id(InstrumentId::new("ABF-EXAMPLE".to_string()))
            .collateral(deal.pool)
            .borrowing_base_rules(BorrowingBaseRules {
                advance_rates: vec![AdvanceRate {
                    asset_class: "*".to_string(),
                    rate: 0.8,
                    eligibility: EligibilityRule::default(),
                }],
                concentration_limits: vec![ConcentrationLimit {
                    scope: ConcentrationScope::Obligor,
                    max_pct: 20.0,
                }],
            })
            .commitment(Money::from((80_000_000_i64, Currency::USD)))
            .drawn(Money::from((70_000_000_i64, Currency::USD)))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            })
            .commitment_fee_bp(Decimal::from(50))
            .closing_date(closing)
            .revolving_end(closing.add_months(24)?)
            .maturity(closing.add_months(72)?)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .calendar_id("nyse".into())
            .term_out(TermOutSpec { months: 24 })
            .liquidation_price_pct(100.0)
            .discount_curve_id(CurveId::new("USD-OIS".to_string()))
            .credit_model(deal.credit_model)
            .build()?;
        facility.collateral.reinvestment_period = None;
        Ok(facility)
    }

    /// Borrowing base on the closing collateral balances.
    ///
    /// Rep lines and instrument collateral count through the asset rows they
    /// normalize to (as in the engine's borrowing-base test), so a pool built
    /// with `with_instruments` has the borrowing base of its bonds, loans and
    /// revolvers.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the rules are malformed or the
    /// collateral does not normalize.
    pub fn borrowing_base(&self) -> finstack_quant_core::Result<BorrowingBaseReport> {
        self.borrowing_base_rules.validate()?;
        let collateral = self.collateral.normalized(self.closing_date)?;
        self.borrowing_base_rules.evaluate(&collateral, None)
    }

    /// Undrawn commitment at closing.
    pub fn undrawn(&self) -> finstack_quant_core::Result<Money> {
        self.commitment.checked_sub(self.drawn)
    }

    /// Effective end of revolving: the scheduled `revolving_end` or the
    /// earliest scheduled [`AmortizationEvent::Date`], whichever is first.
    pub fn effective_revolving_end(&self) -> Date {
        self.amortization_events
            .iter()
            .filter_map(|event| match event {
                AmortizationEvent::Date { date } => Some(*date),
                _ => None,
            })
            .fold(self.revolving_end, Date::min)
    }

    /// Final repayment date: `maturity`, or the effective revolving end plus
    /// the term-out window when that is earlier (the collateral is then
    /// liquidated on the first payment date at or after it).
    ///
    /// # Errors
    ///
    /// Returns a validation error if the term-out window exceeds the supported date range.
    pub fn repayment_date(&self) -> finstack_quant_core::Result<Date> {
        Ok(match self.term_out {
            Some(term_out) => self
                .effective_revolving_end()
                .add_months(i32::try_from(term_out.months).map_err(|_| {
                    finstack_quant_core::Error::Validation(
                        "term-out months exceed supported range".into(),
                    )
                })?)?
                .min(self.maturity),
            None => self.maturity,
        })
    }

    /// Borrowing-base cushion `(borrowing_base − drawn) / borrowing_base` in
    /// percent, or `None` when the borrowing base is zero.
    ///
    /// # Errors
    ///
    /// Returns the borrowing-base evaluation error when the rules or
    /// collateral fail validation.
    pub fn borrowing_base_cushion(&self) -> finstack_quant_core::Result<Option<f64>> {
        let base = self.borrowing_base()?.borrowing_base.amount();
        if base <= 0.0 {
            return Ok(None);
        }
        Ok(Some((base - self.drawn.amount()) / base * 100.0))
    }

    /// Advance-rate utilization `drawn / borrowing_base` as a decimal, or
    /// `None` when the borrowing base is zero.
    ///
    /// # Errors
    ///
    /// Returns the borrowing-base evaluation error when the rules or
    /// collateral fail validation.
    pub fn advance_rate_utilization(&self) -> finstack_quant_core::Result<Option<f64>> {
        let base = self.borrowing_base()?.borrowing_base.amount();
        if base <= 0.0 {
            return Ok(None);
        }
        Ok(Some(self.drawn.amount() / base))
    }

    /// Validate amounts, rates, dates and the borrowing-base rules.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` describing the first violated invariant:
    /// commitment/drawn ordering and currency, non-positive commitment,
    /// non-finite or negative rates, unordered dates, a zero frequency or
    /// term-out, duplicate trigger roles, missing term-out liquidation price,
    /// or malformed rules.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        let currency = self.collateral.get_currency();
        if self.commitment.currency() != currency || self.drawn.currency() != currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: currency,
                actual: if self.commitment.currency() == currency {
                    self.drawn.currency()
                } else {
                    self.commitment.currency()
                },
            });
        }
        if self.commitment.amount() <= 0.0 {
            return Err(invalid(format!(
                "commitment ({}) must be positive",
                self.commitment.amount()
            )));
        }
        if self.drawn.amount() < 0.0 || self.drawn.amount() > self.commitment.amount() {
            return Err(invalid(format!(
                "drawn ({}) must be non-negative and at most the commitment ({})",
                self.drawn.amount(),
                self.commitment.amount()
            )));
        }
        if let Some(capital) = self.residual_capital {
            if capital.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: capital.currency(),
                });
            }
            if capital.amount() <= 0.0 {
                return Err(invalid(format!(
                    "residual_capital ({}) must be positive when supplied",
                    capital.amount()
                )));
            }
        }
        match &self.rate {
            RateSpec::Fixed { rate } => {
                if *rate < Decimal::ZERO {
                    return Err(invalid(format!(
                        "rate.fixed.rate ({rate}) must be finite and non-negative"
                    )));
                }
            }
            RateSpec::Floating(spec) => spec.validate()?,
        }
        if self.commitment_fee_bp < Decimal::ZERO {
            return Err(invalid(format!(
                "commitment_fee_bp ({}) must be non-negative",
                self.commitment_fee_bp
            )));
        }
        if self.closing_date >= self.revolving_end || self.revolving_end > self.maturity {
            return Err(invalid(format!(
                "dates must satisfy closing {} < revolving_end {} <= maturity {}",
                self.closing_date, self.revolving_end, self.maturity
            )));
        }
        if self.frequency.months().unwrap_or(0) == 0 {
            return Err(invalid(
                "frequency must be a whole number of months".to_string(),
            ));
        }
        if self.term_out.is_some_and(|t| t.months == 0) {
            return Err(invalid("term_out.months must be positive".to_string()));
        }
        if let Some(price) = self.liquidation_price_pct
            && (!price.is_finite() || price <= 0.0)
        {
            return Err(invalid(format!(
                "liquidation_price_pct ({price}) must be a finite positive percent of par"
            )));
        }
        let repayment_date = self.repayment_date()?;
        if (repayment_date < self.maturity || self.term_out.is_some())
            && self.liquidation_price_pct.is_none()
        {
            return Err(invalid(
                "term-out or early-repayment liquidation requires an explicit \
                 liquidation_price_pct; automatic liquidation at par is not assumed"
                    .to_string(),
            ));
        }
        // Instrument collateral cannot take reinvestment (schedule-driven
        // instruments cannot absorb principal), so a draw's cash would join
        // principal proceeds and repay the note in the period it funds.
        if self.collateral.instruments.is_some()
            && (!self.draws.is_empty()
                || self.readvance_to_borrowing_base
                || self.reinvestment.is_some())
        {
            return Err(invalid(
                "draws, reinvestment and readvance_to_borrowing_base need asset or rep-line \
                 collateral: instrument collateral cannot buy new collateral with the advance"
                    .to_string(),
            ));
        }
        let mut previous_draw: Option<Date> = None;
        for draw in &self.draws {
            if draw.amount.currency() != currency || draw.amount.amount() <= 0.0 {
                return Err(invalid(format!(
                    "draws amounts must be positive {currency} amounts, got {}",
                    draw.amount
                )));
            }
            if draw.date <= self.closing_date || draw.date > self.maturity {
                return Err(invalid(format!(
                    "draws date {} must lie inside (closing, maturity]",
                    draw.date
                )));
            }
            if previous_draw.is_some_and(|prev| draw.date < prev) {
                return Err(invalid("draws must be ascending by date".to_string()));
            }
            previous_draw = Some(draw.date);
        }
        let mut seen_cumulative_loss = false;
        let mut seen_excess_spread = false;
        for event in &self.amortization_events {
            event.validate()?;
            match event {
                AmortizationEvent::Date { date } => {
                    if *date <= self.closing_date || *date > self.maturity {
                        return Err(invalid(format!(
                            "amortization event date {date} must lie inside (closing, maturity]"
                        )));
                    }
                }
                AmortizationEvent::CumulativeLoss { .. } => {
                    if seen_cumulative_loss {
                        return Err(invalid(
                            "duplicate cumulative_loss amortization_events are not allowed"
                                .to_string(),
                        ));
                    }
                    seen_cumulative_loss = true;
                }
                AmortizationEvent::ExcessSpread { .. } => {
                    if seen_excess_spread {
                        return Err(invalid(
                            "duplicate excess_spread amortization_events are not allowed"
                                .to_string(),
                        ));
                    }
                    seen_excess_spread = true;
                }
            }
        }
        self.borrowing_base_rules.validate()?;
        Ok(())
    }
}
