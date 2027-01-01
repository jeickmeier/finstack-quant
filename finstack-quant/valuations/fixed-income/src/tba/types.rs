//! Agency TBA (To-Be-Announced) forward types, SIFMA Ch. 8 allocations,
//! DVP lifecycle state, and typed physical exchange contract (Rec 15).

use crate::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, FactorVintage, MbsPaymentRule, PrepaymentResponseSpec,
};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, SifmaSettlementClass};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PoolId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::impl_instrument_base;
use time::macros::date;

/// TBA term enumeration (original loan term).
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
pub enum TbaTerm {
    /// 15-year original term
    FifteenYear,
    /// 20-year original term
    TwentyYear,
    /// 30-year original term
    ThirtyYear,
}

impl TbaTerm {
    /// Get the term in years.
    pub fn years(&self) -> u32 {
        match self {
            TbaTerm::FifteenYear => 15,
            TbaTerm::TwentyYear => 20,
            TbaTerm::ThirtyYear => 30,
        }
    }

    /// Get the term in months.
    pub fn months(&self) -> u32 {
        self.years() * 12
    }
}

/// Expressly authored generic collateral assumption snapshot for TBA valuation
/// when neither a representative `assumed_pool` nor a `delivery_allocation` is
/// supplied (Rec 15 §2).
///
/// Replaces the retired embedded `tba_assumptions.v1.json` defaults.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenericPoolAssumptions {
    /// Current-to-original face factor in `(0, 1]`.
    pub pool_factor: f64,
    /// Gross weighted average mortgage coupon (annual decimal, finite, `>= 0`).
    pub wac: f64,
    /// Optional disclosed annual servicing fee in basis points (provenance only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servicing_fee_bp: Option<f64>,
    /// Optional disclosed annual guarantee fee in basis points (provenance only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guarantee_fee_bp: Option<f64>,
    /// Remaining weighted average maturity in whole months (`>= 1`).
    pub wam_months: u32,
    /// Issue date of the generic collateral snapshot.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Weighted average loan age at issue month start, in whole months.
    pub issue_loan_age_months: u32,
    /// Legal final maturity date of the generic collateral snapshot.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Explicit payment and calendar rule under Rec 13 §2.
    pub payment_rule: MbsPaymentRule,
    /// Explicit prepayment model specification.
    pub prepayment_spec: PrepaymentModelSpec,
    /// Optional explicit refinancing-rate response policy under Rec 14 §§2–3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepayment_response: Option<PrepaymentResponseSpec>,
}

impl GenericPoolAssumptions {
    /// Validate all authored generic collateral assumptions.
    pub fn validate(&self) -> Result<()> {
        if !self.pool_factor.is_finite() || self.pool_factor <= 0.0 || self.pool_factor > 1.0 {
            return Err(Error::Validation(format!(
                "TBA generic_assumptions.pool_factor must be finite in (0, 1], got {}",
                self.pool_factor
            )));
        }
        if !self.wac.is_finite() || self.wac < 0.0 {
            return Err(Error::Validation(format!(
                "TBA generic_assumptions.wac must be finite and non-negative, got {}",
                self.wac
            )));
        }
        for (label, fee) in [
            ("servicing_fee_bp", self.servicing_fee_bp),
            ("guarantee_fee_bp", self.guarantee_fee_bp),
        ] {
            if let Some(v) = fee
                && (!v.is_finite() || v < 0.0)
            {
                return Err(Error::Validation(format!(
                    "TBA generic_assumptions.{label} must be finite and non-negative, got {v}"
                )));
            }
        }
        if self.wam_months == 0 {
            return Err(Error::Validation(
                "TBA generic_assumptions.wam_months must be positive".into(),
            ));
        }
        finstack_quant_core::validation::validate_date_range_strict(
            self.issue_date,
            self.maturity,
            "TBA generic_assumptions issue-to-maturity",
        )?;
        self.payment_rule.validate()?;
        self.prepayment_spec.validate()?;
        if let Some(resp) = &self.prepayment_response {
            resp.validate()?;
        }
        Ok(())
    }
}

/// One allocated pool piece within a SIFMA Chapter 8 delivery lot (Rec 15 §2).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TbaAllocatedPool {
    /// Delivered mortgage pool contract.
    pub pool: AgencyMbsPassthrough,
    /// Original loan term of the mortgage pool (must match the TBA term).
    pub original_term: TbaTerm,
    /// Explicit UMBS good-delivery eligibility evidence. Required `true` for
    /// FNMA/FHLMC UMBS delivery; issuer alone is insufficient (for example,
    /// legacy Freddie Mac Gold PCs are not UMBS-eligible).
    pub umbs_eligible: bool,
    /// Authorized settlement current face delivered from this pool (`B_i`).
    pub delivered_current_face: Money,
    /// Authorized original face delivered from this pool (`O_i`).
    pub delivered_original_face: Money,
    /// Applicable published factor reconciling `O_i * factor == B_i`.
    pub factor: f64,
    /// Optional exact original-face stipulation for specified-pool trades.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stipulated_original_face: Option<Money>,
}

/// One SIFMA Chapter 8 delivery lot (standard $1M lot or odd-lot balance).
///
/// Variance (±0.01% of `target_current_face`) and maximum pool count (up to
/// 3 pools per lot) are enforced independently on every lot so a multi-million
/// aggregate cannot mask a single-lot variance breach.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TbaDeliveryLot {
    /// Agreed target current face of this lot (for example $1,000,000).
    pub target_current_face: Money,
    /// Allocated pool pieces delivering into this lot (1..=3 pools per lot).
    pub pools: Vec<TbaAllocatedPool>,
}

/// Settlement and delivery lifecycle state of a TBA forward (Rec 15 §1).
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum TbaDeliveryState {
    /// Open pre-DVP forward obligation. Remains live on settlement day
    /// (unit invoice factor) until authenticated DVP or termination.
    #[default]
    Open,
    /// Authenticated DVP completion or termination; all forward obligations
    /// are resolved and the forward contributes zero PV. Delivered MBS pass
    /// to a separate holder position.
    CompletedDvp {
        /// Authenticated DVP completion date.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        completion_date: Date,
        /// Confirmed dirty invoice cash exchanged at DVP.
        confirmed_invoice_cash: Money,
        /// Confirmed delivered current face.
        delivered_current_face: Money,
        /// Confirmed delivered original face.
        delivered_original_face: Money,
    },
    /// Delivery fail past original scheduled settlement, requiring
    /// authoritative open face and an optional authorized rescheduled
    /// settlement date.
    Failed {
        /// Original scheduled settlement date that failed.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        original_settlement_date: Date,
        /// Authoritative remaining open current face.
        open_current_face: Money,
        /// Authorized rescheduled settlement date. When `None`, valuation of
        /// the failed trade is unavailable and returns a validation error.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        rescheduled_settlement_date: Option<Date>,
        /// Optional confirmed fail compensation / TMPG fail charge paid/received
        /// at rescheduled settlement (signed from long holder perspective).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fail_compensation: Option<Money>,
    },
    /// Partial delivery: part of the trade settled DVP while an authoritative
    /// open current face remains deliverable.
    PartialDelivery {
        /// Date on which the partial delivery settled DVP.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        partial_settlement_date: Date,
        /// Confirmed settled current face.
        settled_current_face: Money,
        /// Confirmed dirty invoice cash exchanged for the settled portion.
        settled_invoice_cash: Money,
        /// Authoritative remaining open current face.
        open_current_face: Money,
        /// Authorized settlement date for the remaining open face. When `None`,
        /// valuation is unavailable.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        remaining_settlement_date: Option<Date>,
        /// Optional signed due-bill or compensation adjustment on the open portion.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compensation: Option<Money>,
    },
}

impl TbaDeliveryState {
    /// Returns `true` if this delivery state represents a closed forward (`CompletedDvp`).
    #[must_use]
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::CompletedDvp { .. })
    }

    /// Validate currency consistency and non-negative/positive quantities.
    ///
    /// # Arguments
    ///
    /// * `currency` - Expected trade currency.
    pub fn validate(&self, currency: Currency) -> Result<()> {
        match self {
            Self::Open => Ok(()),
            Self::CompletedDvp {
                confirmed_invoice_cash,
                delivered_current_face,
                delivered_original_face,
                ..
            } => {
                for (label, money) in [
                    ("confirmed_invoice_cash", confirmed_invoice_cash),
                    ("delivered_current_face", delivered_current_face),
                    ("delivered_original_face", delivered_original_face),
                ] {
                    if money.currency() != currency {
                        return Err(Error::Validation(format!(
                            "TBA CompletedDvp.{label} currency {} must match trade currency {currency}",
                            money.currency()
                        )));
                    }
                    if !money.amount().is_finite() || money.amount() <= 0.0 {
                        return Err(Error::Validation(format!(
                            "TBA CompletedDvp.{label} must be finite and positive, got {}",
                            money.amount()
                        )));
                    }
                }
                Ok(())
            }
            Self::Failed {
                open_current_face,
                fail_compensation,
                ..
            } => {
                if open_current_face.currency() != currency
                    || !open_current_face.amount().is_finite()
                    || open_current_face.amount() <= 0.0
                {
                    return Err(Error::Validation(
                        "TBA Failed.open_current_face must be positive and in trade currency"
                            .into(),
                    ));
                }
                if let Some(comp) = fail_compensation
                    && (comp.currency() != currency || !comp.amount().is_finite())
                {
                    return Err(Error::Validation(
                        "TBA Failed.fail_compensation must be finite and in trade currency".into(),
                    ));
                }
                Ok(())
            }
            Self::PartialDelivery {
                settled_current_face,
                settled_invoice_cash,
                open_current_face,
                compensation,
                ..
            } => {
                for (label, money) in [
                    ("settled_current_face", settled_current_face),
                    ("settled_invoice_cash", settled_invoice_cash),
                    ("open_current_face", open_current_face),
                ] {
                    if money.currency() != currency
                        || !money.amount().is_finite()
                        || money.amount() <= 0.0
                    {
                        return Err(Error::Validation(format!(
                            "TBA PartialDelivery.{label} must be positive and in trade currency"
                        )));
                    }
                }
                if let Some(comp) = compensation
                    && (comp.currency() != currency || !comp.amount().is_finite())
                {
                    return Err(Error::Validation(
                        "TBA PartialDelivery.compensation must be finite and in trade currency"
                            .into(),
                    ));
                }
                Ok(())
            }
        }
    }
}

/// Trade side of a physical TBA exchange.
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
pub enum PhysicalExchangeSide {
    /// Buyer pays dirty invoice cash (negative cash) and receives MBS face (+).
    Buy,
    /// Seller receives dirty invoice cash (positive cash) and delivers MBS face (-).
    Sell,
}

/// Confirmation status of a reported physical TBA exchange (Rec 15 §7).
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
pub enum PhysicalExchangeStatus {
    /// Projected pre-DVP physical exchange based on assumed collateral or allocation.
    Projected,
    /// Confirmed completed DVP exchange.
    Confirmed,
    /// Delivery fail with open remaining quantity.
    Failed,
    /// Partial delivery with both confirmed settled and remaining open quantities.
    Partial,
}

/// Security-stock leg of a TBA physical exchange (Rec 15 §7).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeliveredPoolLeg {
    /// Delivered pool identifier.
    pub pool_id: PoolId,
    /// Issuing agency program.
    pub agency: AgencyProgram,
    /// Signed delivered original face (`+` received by buyer, `-` delivered by seller).
    pub signed_original_face: Money,
    /// Signed delivered current face (`+` received by buyer, `-` delivered by seller).
    pub signed_current_face: Money,
    /// Applicable factor (`current_face / original_face`).
    pub factor: f64,
    /// Optional factor-vintage provenance carried from the delivered pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_vintage: Option<FactorVintage>,
    /// Number of SIFMA 30/360 accrued days (`settlement_day - 1`).
    pub accrued_days: u32,
    /// First calendar day of the accrual month transferred to the buyer.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub transferred_accrual_start: Date,
}

/// Typed physical exchange report for an agency TBA (Rec 15 §7).
///
/// Maintains invoice cash and delivered security stock separately rather than
/// encoding physical settlement as a money-only cashflow schedule.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TbaPhysicalExchange {
    /// Instrument identifier of this TBA leg.
    pub leg_id: InstrumentId,
    /// Buyer or seller side.
    pub side: PhysicalExchangeSide,
    /// Settlement or completion date of the exchange.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Lifecycle status (`Projected`, `Confirmed`, `Failed`, `Partial`).
    pub status: PhysicalExchangeStatus,
    /// Agreed contractual current-face target.
    pub agreed_current_face: Money,
    /// Total delivered (or open-deliverable) current face.
    pub delivered_current_face: Money,
    /// Total delivered (or open-deliverable) original face.
    pub delivered_original_face: Money,
    /// Aggregate clean invoice principal (`sum(B_i * clean_points / 100)`).
    pub clean_invoice_amount: Money,
    /// Aggregate SIFMA 30/360 settlement accrued interest (`sum(B_i * coupon_i * N_i / 360)`).
    pub accrued_interest: Money,
    /// Signed bilateral dirty invoice cash rounded half-up to 2 decimal places
    /// (`-dirty` for buyer paying cash, `+dirty` for seller receiving cash).
    pub signed_invoice_cash: Money,
    /// Individual security stock legs transferred in the exchange.
    pub security_legs: Vec<DeliveredPoolLeg>,
}

/// TBA (To-Be-Announced) forward trade.
///
/// Represents a forward contract to buy or sell agency MBS at a specified
/// price for a future settlement date. Requires explicit collateral authority
/// via `assumed_pool`, `generic_assumptions`, or `delivery_allocation` (no
/// embedded default assumptions).
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct AgencyTba {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Agency program (FNMA, FHLMC, GNMA I, GNMA II).
    pub agency: AgencyProgram,
    /// Pass-through coupon rate (e.g. `0.04` for 4%).
    pub coupon: f64,
    /// Original loan term.
    pub term: TbaTerm,
    /// Settlement year.
    pub settlement_year: i32,
    /// Settlement month (`1..=12`).
    pub settlement_month: u8,
    /// SIFMA settlement class of the deliverable pools (A/B/C/D).
    pub settlement_class: SifmaSettlementClass,
    /// Explicit contractual settlement date override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub settlement_date: Option<Date>,
    /// Agreed trade current face target, in the trade currency.
    pub notional: Money,
    /// Clean trade price (percentage of par, e.g. `98.5`).
    pub trade_price: f64,
    /// Optional trade date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub trade_date: Option<Date>,
    /// Optional current/original face factor in `(0, 1]` used to reconcile
    /// against `assumed_pool` or `generic_assumptions` when specified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_factor: Option<f64>,
    /// Optional representative assumed pool for valuation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumed_pool: Option<Box<AgencyMbsPassthrough>>,
    /// Expressly authored generic collateral assumptions when no specific
    /// `assumed_pool` or `delivery_allocation` is supplied (Rec 15 §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generic_assumptions: Option<GenericPoolAssumptions>,
    /// Complete authorized SIFMA Chapter 8 multi-lot delivery allocation
    /// (Rec 15 §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_allocation: Option<Vec<TbaDeliveryLot>>,
    /// Settlement and DVP delivery lifecycle state (Rec 15 §1).
    #[builder(default)]
    #[serde(default)]
    pub delivery_state: TbaDeliveryState,
    /// Discount curve identifier for the trade invoice leg.
    pub discount_curve_id: CurveId,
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
    /// Attributes for tagging and selection.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(AgencyTba);

impl AgencyTba {
    /// Validate the TBA economic contract, delivery state, and explicit
    /// collateral election.
    pub fn validate(&self) -> Result<()> {
        let context = format!("Agency TBA '{}'", self.id.as_str());
        if !self.coupon.is_finite() || !(0.0..=1.0).contains(&self.coupon) {
            return Err(Error::Validation(format!(
                "{context} coupon must be a finite decimal rate in [0, 1]"
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "{context} notional must be positive and finite"
            )));
        }
        if !self.trade_price.is_finite() || self.trade_price <= 0.0 {
            return Err(Error::Validation(format!(
                "{context} trade_price must be positive and finite"
            )));
        }
        if self
            .pool_factor
            .is_some_and(|factor| !factor.is_finite() || factor <= 0.0 || factor > 1.0)
        {
            return Err(Error::Validation(format!(
                "{context} pool_factor must be finite and in (0, 1]"
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty() {
            return Err(Error::Validation(format!(
                "{context} requires a non-empty discount_curve_id"
            )));
        }
        if !(1..=12).contains(&self.settlement_month) {
            return Err(Error::Validation(format!(
                "{context} settlement_month must be in 1..=12"
            )));
        }
        let settlement = self.effective_settlement_date()?;
        if let Some(trade) = self.trade_date
            && trade > settlement
        {
            return Err(Error::Validation(format!(
                "{context} trade_date cannot follow settlement"
            )));
        }
        self.delivery_state.validate(self.notional.currency())?;

        // Exactly one explicit collateral source is required (no embedded defaults).
        let sources = usize::from(self.assumed_pool.is_some())
            + usize::from(self.generic_assumptions.is_some())
            + usize::from(self.delivery_allocation.is_some());
        if sources == 0 {
            return Err(Error::Validation(format!(
                "{context} requires explicit collateral: supply assumed_pool, generic_assumptions, \
                 or delivery_allocation (embedded tba_assumptions defaults are retired per Rec 15 §2)"
            )));
        }
        if sources > 1 {
            return Err(Error::Validation(format!(
                "{context} must supply only one of assumed_pool, generic_assumptions, or delivery_allocation"
            )));
        }

        if let Some(pool) = &self.assumed_pool {
            finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(
                pool.as_ref(),
            )?;
            if pool.current_face.currency() != self.notional.currency() {
                return Err(Error::Validation(format!(
                    "{context} assumed-pool currency must match TBA notional currency"
                )));
            }
        }
        if let Some(assumptions) = &self.generic_assumptions {
            assumptions.validate()?;
            if let Some(factor) = self.pool_factor
                && (factor - assumptions.pool_factor).abs() > 1e-12
            {
                return Err(Error::Validation(format!(
                    "{context} pool_factor ({factor}) must agree with generic_assumptions.pool_factor ({})",
                    assumptions.pool_factor
                )));
            }
        }
        if let Some(lots) = &self.delivery_allocation {
            crate::tba::pricer::validate_delivery_allocation(self, lots)?;
        }
        Ok(())
    }

    /// Create a canonical example TBA with expressly authored generic
    /// assumptions for testing and documentation.
    pub fn example() -> Result<Self> {
        let generic = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2027 - 03 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2057 - 03 - 01),
            payment_rule: MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny")?,
            prepayment_spec: PrepaymentModelSpec::psa(1.0)?,
            prepayment_response: Some(PrepaymentResponseSpec::responsive(
                std::f64::consts::LN_2 / 0.01,
                120,
                None,
            )?),
        };
        Self::builder()
            .id(InstrumentId::new("FN30-4.0-202703"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2027)
            .settlement_month(3)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .generic_assumptions(generic)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("tba")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Resolve the effective settlement date.
    ///
    /// Returns the explicit `settlement_date` override when set. Otherwise
    /// returns the published SIFMA settlement date for `settlement_class` in
    /// `settlement_year`/`settlement_month`. Missing coverage fails the lookup.
    pub fn effective_settlement_date(&self) -> Result<Date> {
        if let Some(date) = self.settlement_date {
            return Ok(date);
        }
        sifma_settlement(
            self.settlement_year,
            self.settlement_month,
            self.settlement_class,
        )
    }

    /// Resolve the TBA contractual expiry / settlement date, propagating any
    /// SIFMA calendar lookup failure rather than swallowing it into `None`
    /// (Rec 15 §1).
    pub fn expiry(&self) -> Result<Date> {
        self.effective_settlement_date()
    }

    /// Report the typed physical exchange (signed bilateral dirty invoice cash
    /// plus delivered security legs) per Rec 15 §7.
    ///
    /// # Arguments
    ///
    /// * `side` - Buyer (`Buy`: negative invoice cash, positive security face)
    ///   or seller (`Sell`: positive invoice cash, negative security face).
    pub fn physical_exchange(&self, side: PhysicalExchangeSide) -> Result<TbaPhysicalExchange> {
        crate::tba::pricer::build_physical_exchange(self, side)
    }
}

/// Published SIFMA settlement date of `class` for the `year`/`month` TBA
/// settlement month.
pub(crate) fn sifma_settlement(year: i32, month: u8, class: SifmaSettlementClass) -> Result<Date> {
    let calendar_month =
        time::Month::try_from(month).map_err(|e| Error::Validation(e.to_string()))?;
    finstack_quant_core::dates::sifma_settlement_date(calendar_month, year, class)
}

impl finstack_quant_cashflows::CashflowScheduleSource for AgencyTba {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        Err(Error::Validation(format!(
            "AgencyTba '{}' is a physically settled forward and has no standalone cashflow schedule; \
             use AgencyTba::physical_exchange to inspect invoice cash and delivered securities",
            self.id
        )))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AgencyTba {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AgencyTba,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if self.delivery_state.is_closed() {
            return Ok(deps);
        }
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(pool) = &self.assumed_pool {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    pool.as_ref(),
                )?,
            );
        }
        if let Some(generic) = &self.generic_assumptions
            && let Some(PrepaymentResponseSpec::Responsive {
                refinance_curve_id: Some(refi_id),
                ..
            }) = &generic.prepayment_response
        {
            deps.add_discount_curve(refi_id.clone());
        }
        if let Some(lots) = &self.delivery_allocation {
            for lot in lots {
                for piece in &lot.pools {
                    deps.merge(
                        finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                            &piece.pool,
                        )?,
                    );
                }
            }
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        crate::tba::pricer::price_tba(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        Ok((
            crate::tba::pricer::price_tba_raw(self, market, as_of)?,
            self.notional.currency(),
        ))
    }

    fn rate_risk_rebuild(
        &self,
        base: &finstack_quant_core::market_data::context::MarketContext,
        bumped: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        use crate::mbs_passthrough::metrics::duration::rate_risk_pool;
        if self.delivery_state.is_closed() {
            return Ok(Some(Box::new(self.clone())));
        }
        let mut rebuilt = self.clone();
        if let Some(pool) = &self.assumed_pool {
            rebuilt.assumed_pool = Some(Box::new(rate_risk_pool(pool, base, bumped, as_of)?));
        } else if let Some(lots) = &self.delivery_allocation {
            let mut rebuilt_lots = Vec::with_capacity(lots.len());
            for lot in lots {
                let mut rebuilt_pools = Vec::with_capacity(lot.pools.len());
                for piece in &lot.pools {
                    let mut next_piece = piece.clone();
                    next_piece.pool = rate_risk_pool(&piece.pool, base, bumped, as_of)?;
                    rebuilt_pools.push(next_piece);
                }
                rebuilt_lots.push(TbaDeliveryLot {
                    target_current_face: lot.target_current_face,
                    pools: rebuilt_pools,
                });
            }
            rebuilt.delivery_allocation = Some(rebuilt_lots);
        } else {
            let generic = crate::tba::pricer::create_assumed_pool(self)?;
            let shifted = rate_risk_pool(&generic, base, bumped, as_of)?;
            if let Some(assumptions) = &mut rebuilt.generic_assumptions {
                assumptions.prepayment_spec = shifted.prepayment_spec;
            }
        }
        Ok(Some(Box::new(rebuilt)))
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> Result<Option<Date>> {
        Ok(Some(self.effective_settlement_date()?))
    }

    fn expiry(&self) -> Option<Date> {
        // Never perform a fallible SIFMA lookup here and swallow its error into
        // `None` (Rec 15 §1). Callers needing SIFMA resolution use the fallible
        // `AgencyTba::expiry(&self) -> Result<Date>` or `effective_settlement_date()`.
        self.settlement_date
    }

    fn projected_fixing_observations(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        _horizon: Date,
    ) -> Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        Ok(Vec::new())
    }

    fn period_cash_override(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _start_date: Date,
        end_date: Date,
        base_currency: Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        if end_date < self.effective_settlement_date()? {
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        Ok(None)
    }

    fn theta_observed_state(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        let settlement = self.effective_settlement_date()?;
        if rolled_date >= settlement {
            return Err(Error::Validation(format!(
                "AgencyTba '{}' theta horizon reaches physical settlement on {settlement}. \
                 Represent the delivered pool separately.",
                self.id
            )));
        }
        Ok(None)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn tba_expiry_propagates_sifma_lookup_failure_instead_of_swallowing() {
        let mut tba = AgencyTba::example().expect("example");
        tba.settlement_date = None;
        tba.settlement_year = 1990; // Outside SIFMA published coverage
        tba.settlement_month = 3;

        // Fallible inherent `expiry()` propagates the SIFMA error.
        assert!(tba.expiry().is_err());
        // Fallible `Instrument::last_payment_date` propagates the SIFMA error.
        assert!(
            finstack_quant_valuations_core::instruments::Instrument::last_payment_date(
                &tba,
                &finstack_quant_core::market_data::context::MarketContext::new(),
                date!(2026 - 01 - 01),
            )
            .is_err()
        );
    }

    #[test]
    fn tba_requires_explicit_collateral_source_no_embedded_defaults() {
        let err = AgencyTba::builder()
            .id(InstrumentId::new("FN30-NO-COLLATERAL"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .settlement_year(2027)
            .settlement_month(3)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect_err("TBA without explicit collateral must be rejected");
        assert!(err.to_string().contains("explicit collateral"), "{err}");
    }

    #[test]
    fn test_tba_example_and_roundtrip() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");
        assert_eq!(tba.agency, AgencyProgram::Fnma);
        assert!((tba.coupon - 0.04).abs() < 1e-10);
        assert_eq!(tba.term, TbaTerm::ThirtyYear);
        let settle = tba.expiry().expect("valid SIFMA date");
        assert_eq!(settle.month(), Month::March);
        assert_eq!(settle.year(), 2027);

        let json = serde_json::to_string(&tba).expect("serialize");
        let rt: AgencyTba = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(tba, rt);
    }

    #[test]
    fn market_dependencies_merge_assumed_pool_and_skip_closed_dvp() {
        let mut tba = AgencyTba::example().expect("example TBA");
        let mut pool = AgencyMbsPassthrough::example().expect("example pool");
        pool.discount_curve_id = CurveId::new("USD-MBS-DISC");
        let pool_curve = pool.discount_curve_id.clone();
        tba.generic_assumptions = None;
        tba.assumed_pool = Some(Box::new(pool));

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&tba)
                .expect("dependencies");
        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            &[tba.discount_curve_id.clone(), pool_curve]
        );

        // Once closed DVP, no market dependencies remain.
        tba.delivery_state = TbaDeliveryState::CompletedDvp {
            completion_date: date!(2027 - 03 - 11),
            confirmed_invoice_cash: Money::from((9_861_111_i64, Currency::USD)),
            delivered_current_face: tba.notional,
            delivered_original_face: tba.notional,
        };
        let closed_deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&tba)
                .expect("closed deps");
        assert!(closed_deps.curves.discount_curves.is_empty());
    }
}
