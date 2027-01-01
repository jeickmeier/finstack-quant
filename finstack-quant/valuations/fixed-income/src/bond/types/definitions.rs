//! Bond type definitions and deserialization.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::CashflowSpec;

/// One dated settled cash receipt in a [`SettledCashHistory`] ledger.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettledCashflow {
    /// Actual cash settlement date of the receipt.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Signed settled cash amount in the bond's native currency.
    pub amount: Money,
}

/// Authoritative frozen ledger of settled cash receipts through `through_date`
/// (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
///
/// Empty `flows` with a valid `through_date >= as_of` explicitly documents
/// zero settled receipts through the valuation cut.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettledCashHistory {
    /// Inclusive date through which settled cash receipts are covered.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub through_date: Date,
    /// Authoritative dated settled cash receipts on or before `through_date`.
    #[serde(default)]
    pub flows: Vec<SettledCashflow>,
}

/// Bond settlement and ex-coupon conventions.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BondSettlementConvention {
    /// Number of settlement days after trade date (e.g., 2 for T+2).
    #[serde(default)]
    pub settlement_days: u32,
    /// Calendar for counting the regular-way secondary-market settlement lag.
    /// When omitted, settlement uses the coupon schedule's calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Number of ex-coupon days before coupon date.
    #[serde(default)]
    pub ex_coupon_days: u32,
    /// Whether the offset denotes the last settlement carrying the coupon. For gilts,
    /// settlement goes ex on the next eligible business day after this record date.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ex_coupon_after_record: bool,
    /// Calendar identifier for ex-coupon day counting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ex_coupon_calendar_id: Option<finstack_quant_core::types::CalendarId>,
}

/// Bond instrument with fixed, floating, or amortizing cashflows.
///
/// Cashflow sign convention (holder view):
/// - All contractual cashflows **received by a long holder** (coupons,
///   amortization, final redemption) are represented as **positive** amounts.
/// - Cash outflows for the holder (e.g., purchase price, funding, short
///   positions) are represented as **negative** amounts and are handled at
///   trade level rather than in the bond's contractual schedule.
///
/// Supports call/put schedules, quoted prices for yield-to-maturity calculations,
/// and custom cashflow schedule overrides. Uses a clean `CashflowSpec` that wraps
/// the canonical builder coupon specs for maximum flexibility and parity.
///
/// [`finstack_quant_valuations_core::instruments::Instrument::value`] is the **dirty NPV at `as_of`**,
/// not the market dirty quote at settlement. Quoted YTM, z-spread, and DM
/// remain settlement-anchored.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
pub struct Bond {
    /// Unique identifier for the bond.
    pub id: InstrumentId,
    /// Principal amount of the bond.
    pub notional: Money,
    /// Issue date of the bond.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Maturity date of the bond.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Cashflow specification (fixed, floating, or amortizing).
    pub cashflow_spec: CashflowSpec,
    /// Quote compounding of the z-spread and OAS (spread pricing, quote
    /// inversion and CS01), stated independently of the coupon frequency (record
    /// CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
    pub quote_compounding: finstack_quant_core::math::Compounding,
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
    /// Optional credit curve identifier (default intensity). When present,
    /// credit-rate pricing is enabled.
    pub credit_curve_id: Option<CurveId>,
    /// Optional repo (financing) discount curve for carry cost computation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_curve_id: Option<CurveId>,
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
    /// Optional Merton Monte Carlo configuration for structural credit PIK/toggle pricing.
    ///
    /// Used when pricing this bond with the `"merton_mc"` model key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merton_mc_config: Option<Box<crate::MertonMcConfig>>,
    /// Optional call/put schedule (dates and redemption prices as % of par amount).
    pub call_put: Option<CallPutSchedule>,
    /// Optional guaranteed minimum-return ("return floor") call protection.
    ///
    /// When present, the bond is treated as prepayable across the protection
    /// window with redemption floored so the investor meets the target MOIC/XIRR.
    /// Deterministic pricing lowers it into `call_put`; stochastic
    /// rates-credit pricing evaluates it against each simulated distribution
    /// and balance path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_floor: Option<super::return_floor::ReturnFloorSpec>,
    /// Explicit original issue investment binding for issue-to-exit return
    /// metrics (`MetricId::Moic`, `MetricId::MoicToWorst`; VALUATIONS-BONDS-20 §1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_price: Option<super::return_floor::IssuePrice>,
    /// Authoritative frozen ledger of covered settled cash receipts through
    /// `through_date` for seasoned return-floor lowering and lifetime MOIC
    /// metrics (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_history: Option<SettledCashHistory>,
    /// Optional explicit quoted-yield compounding basis elected for registered
    /// yield-risk metrics (`DurationMac`, `DurationMod`, `Convexity`, `YieldDv01`)
    /// and constant-yield carry repricing (VALUATIONS-BONDS-14 & -19).
    ///
    /// When `None`, registered yield-risk metrics use the bond's canonical
    /// Street basis (`YieldCompounding::Street`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_risk_compounding: Option<crate::bond::YieldCompounding>,
    /// Optional explicit `(down_shock_bp, up_shock_bp)` asymmetric rate-bump
    /// widths in basis points for `EffectiveDuration` and `EffectiveConvexity`
    /// three-node unequal-grid stencils (VALUATIONS-BONDS-15 §6).
    ///
    /// Both widths must be finite and strictly positive. When `None`, symmetric
    /// bumps from `BumpConfig.rate_bump_bp` are used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_shocks_bp: Option<(f64, f64)>,
    /// Optional rates-only lattice grid admission policy (VALUATIONS-BONDS-04 §4
    /// & Owner Decision #29).
    ///
    /// Defaults to [`TreeGridPolicy::ExactNodes`] (strict `N * d = j * D` on
    /// uniform BDT/BK grids, no snapping or cash splitting). Set
    /// [`TreeGridPolicy::SnappedSteps`] explicitly only for legacy fixed-step
    /// vendor screens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_grid_policy: Option<TreeGridPolicy>,
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
    /// Settlement and ex-coupon conventions.
    #[serde(flatten, default, skip_serializing_if = "Option::is_none")]
    pub settlement_convention: Option<BondSettlementConvention>,
    /// Internal pre-projected schedule cache for multi-bump repricing. Never
    /// serialized or exposed on the public builder.
    #[builder(skip)]
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) cached_schedule: Option<CashFlowSchedule>,
    /// Continuously compounded spread, as a decimal, at which the default model
    /// (`hazard_rate` or `rates_credit`) reproduces the bond's quote. Risk
    /// calculations set it on their own copy of the bond, in place of the quote,
    /// and hold it while curves move. It is not a term of the bond and never
    /// appears in its JSON.
    #[builder(skip)]
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) curve_fit_spread: Option<f64>,
}

impl<'de> serde::Deserialize<'de> for Bond {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct BondHelper {
            id: InstrumentId,
            notional: Money,
            issue_date: Date,
            maturity: Date,
            cashflow_spec: CashflowSpec,
            quote_compounding: finstack_quant_core::math::Compounding,
            discount_curve_id: CurveId,
            credit_curve_id: Option<CurveId>,
            #[serde(default)]
            repo_curve_id: Option<CurveId>,
            #[serde(default)]
            instrument_pricing_overrides:
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
            #[serde(default)]
            metric_pricing_overrides:
                finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
            #[serde(default)]
            scenario_pricing_overrides:
                finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
            #[serde(default)]
            merton_mc_config: Option<Box<crate::MertonMcConfig>>,
            call_put: Option<CallPutSchedule>,
            #[serde(default)]
            return_floor: Option<super::return_floor::ReturnFloorSpec>,
            #[serde(default)]
            issue_price: Option<super::return_floor::IssuePrice>,
            #[serde(default)]
            settled_history: Option<SettledCashHistory>,
            #[serde(default)]
            yield_risk_compounding: Option<crate::bond::YieldCompounding>,
            #[serde(default)]
            effective_shocks_bp: Option<(f64, f64)>,
            #[serde(default)]
            tree_grid_policy: Option<TreeGridPolicy>,
            attributes: Attributes,
            settlement_days: Option<u32>,
            settlement_calendar_id: Option<finstack_quant_core::types::CalendarId>,
            ex_coupon_days: Option<u32>,
            ex_coupon_after_record: Option<bool>,
            ex_coupon_calendar_id: Option<String>,
        }

        let helper = BondHelper::deserialize(deserializer)?;

        let settlement_convention = if helper.settlement_days.is_some()
            || helper.settlement_calendar_id.is_some()
            || helper.ex_coupon_days.is_some()
            || helper.ex_coupon_after_record.is_some()
            || helper.ex_coupon_calendar_id.is_some()
        {
            Some(BondSettlementConvention {
                settlement_days: helper.settlement_days.unwrap_or(0),
                settlement_calendar_id: helper.settlement_calendar_id,
                ex_coupon_days: helper.ex_coupon_days.unwrap_or(0),
                ex_coupon_after_record: helper.ex_coupon_after_record.unwrap_or(false),
                ex_coupon_calendar_id: helper.ex_coupon_calendar_id.map(Into::into),
            })
        } else {
            None
        };

        let bond = Bond {
            id: helper.id,
            notional: helper.notional,
            issue_date: helper.issue_date,
            maturity: helper.maturity,
            cashflow_spec: helper.cashflow_spec,
            quote_compounding: helper.quote_compounding,
            discount_curve_id: helper.discount_curve_id,
            credit_curve_id: helper.credit_curve_id,
            repo_curve_id: helper.repo_curve_id,
            instrument_pricing_overrides: helper.instrument_pricing_overrides,
            metric_pricing_overrides: helper.metric_pricing_overrides,
            scenario_pricing_overrides: helper.scenario_pricing_overrides,
            merton_mc_config: helper.merton_mc_config,
            call_put: helper.call_put,
            return_floor: helper.return_floor,
            issue_price: helper.issue_price,
            settled_history: helper.settled_history,
            yield_risk_compounding: helper.yield_risk_compounding,
            effective_shocks_bp: helper.effective_shocks_bp,
            tree_grid_policy: helper.tree_grid_policy,
            attributes: helper.attributes,
            settlement_convention,
            cached_schedule: None,
            curve_fit_spread: None,
        };
        bond.validate().map_err(serde::de::Error::custom)?;
        Ok(bond)
    }
}

/// Lattice time-grid admission policy for rates-only bond trees
/// (VALUATIONS-BONDS-04 §4 & Owner Decision #29).
///
/// - [`Self::ExactNodes`] (default): enforces exact integer uniform-grid
///   event placement `N * d = j * D` on BDT/BK lattices and rejects off-grid
///   cashflow or exercise nodes with no snapping, splitting, or compensating
///   discount adjustments.
/// - [`Self::SnappedSteps`]: explicit opt-in exclusively for legacy fixed-step
///   vendor screens (such as 200-step Bloomberg BDT OAS displays) whose
///   contractual dates do not divide the uniform horizon evenly.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TreeGridPolicy {
    /// Default: exact lattice nodes only (`N * d = j * D` on uniform grids).
    #[default]
    ExactNodes,
    /// Explicit opt-in for legacy fixed-step vendor screens permitting snapped
    /// exercise nodes and split off-grid cashflows with `event_df / step_df`.
    SnappedSteps,
}

/// Call or put option on a bond.
///
/// Represents a single call or put option with an exercise period and redemption price.
/// Call options allow the issuer to redeem early; put options allow the holder to redeem early.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::bond::CallPut;
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// // Discrete call option: issuer can redeem at 102% of par on Jan 1, 2027
/// let call = CallPut {
///     start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
///     end: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
///     price_pct_of_par: 102.0,
///     make_whole: None,
/// };
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallPut {
    /// First date when the option can be exercised.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Last date when the option can be exercised, inclusive.
    ///
    /// Use the same value as `start` for one-day/discrete exercise.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Clean redemption price as percentage of par amount (100 means par).
    /// Accrued coupon interest at exercise is added to determine the cash payment.
    pub price_pct_of_par: f64,
    /// Optional make-whole call specification.
    ///
    /// When set, the call price is computed as:
    ///   `max(clean_floor, PV of remaining cashflows - accrued) + accrued`
    ///
    /// Here `clean_floor` is notional times `price_pct_of_par / 100`; the
    /// reference PV discounts remaining cashflows at the reference curve plus
    /// spread, and accrued interest is paid exactly once.
    ///
    /// This ensures the holder is compensated at treasury + spread for early redemption.
    /// Common in investment-grade corporate and convertible bonds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make_whole: Option<MakeWholeSpec>,
}

/// Make-whole call specification.
///
/// Defines the reference curve and spread used to compute the make-whole redemption
/// price. The issuer pays the holder the greater of par and the present value of
/// remaining cashflows discounted at the reference rate plus a spread.
///
/// # Industry Practice
///
/// - Investment-grade corporates: typically Treasury + 25-50 bp
/// - High-yield: typically Treasury + 50-100 bp
/// - Convertibles: typically Treasury + 50 bp
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MakeWholeSpec {
    /// Reference curve identifier (e.g., "USD-TREASURY").
    pub reference_curve_id: CurveId,
    /// Spread over the reference curve in basis points (e.g., 50.0 = T+50bps).
    pub spread_bp: f64,
}

/// Schedule of call and put options for a bond.
///
/// Contains lists of call and put options that can be exercised during the bond's life.
/// Used for pricing callable/putable bonds and calculating yield-to-worst.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// let mut schedule = CallPutSchedule::default();
/// schedule.calls.push(CallPut {
///     start: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
///     end: Date::from_calendar_date(2027, Month::January, 1).unwrap(),
///     price_pct_of_par: 102.0,
///     make_whole: None,
/// });
/// ```
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallPutSchedule {
    /// Call options (issuer can redeem early).
    pub calls: Vec<CallPut>,
    /// Put options (holder can redeem early).
    pub puts: Vec<CallPut>,
}

impl CallPutSchedule {
    /// Check if this schedule has any active call or put options.
    ///
    /// # Returns
    ///
    /// `true` if the schedule contains at least one call or put option, `false` otherwise.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::bond::CallPutSchedule;
    ///
    /// let schedule = CallPutSchedule::default();
    /// assert!(!schedule.has_options());
    /// ```
    pub fn has_options(&self) -> bool {
        !self.calls.is_empty() || !self.puts.is_empty()
    }

    /// Validate call and put entries against an instrument's contractual life.
    pub(crate) fn validate_for_life(
        &self,
        issue_date: Date,
        maturity: Date,
        instrument_name: &str,
    ) -> finstack_quant_core::Result<()> {
        validate_call_put_entries(&self.calls, "call", issue_date, maturity, instrument_name)?;
        validate_call_put_entries(&self.puts, "put", issue_date, maturity, instrument_name)
    }
}

fn validate_call_put_entries(
    entries: &[CallPut],
    side: &str,
    issue_date: Date,
    maturity: Date,
    instrument_name: &str,
) -> finstack_quant_core::Result<()> {
    for entry in entries {
        if !entry.price_pct_of_par.is_finite() || entry.price_pct_of_par <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{instrument_name} {side} price must be finite and positive, got {} for period [{}, {}]",
                entry.price_pct_of_par, entry.start, entry.end
            )));
        }
        if entry.start < issue_date || entry.start > maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{instrument_name} {side} exercise start date {} is outside instrument life [{}, {}]",
                entry.start, issue_date, maturity
            )));
        }
        if entry.end > maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{instrument_name} {side} exercise end date {} is after maturity {}",
                entry.end, maturity
            )));
        }
        if entry.start > entry.end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{instrument_name} {side} exercise start date {} is after end date {}",
                entry.start, entry.end
            )));
        }
        if let Some(make_whole) = &entry.make_whole {
            if side == "put" {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{instrument_name} put cannot carry a make-whole redemption spec for period [{}, {}] (VALUATIONS-BONDS-04 §6)",
                    entry.start, entry.end
                )));
            }
            if !make_whole.spread_bp.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{instrument_name} {side} make-whole spread must be finite, got {} for period [{}, {}]",
                    make_whole.spread_bp, entry.start, entry.end
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod return_floor_field_tests {
    use crate::bond::types::return_floor::{IssuePrice, ProtectionWindow, ReturnFloorSpec};

    #[test]
    fn bond_roundtrips_return_floor_via_serde() {
        let mut bond = crate::bond::Bond::example().unwrap();
        // VALUATIONS-BONDS-05 §1: return_floor requires separately authorized issuer calls.
        bond.call_put = Some(crate::bond::CallPutSchedule {
            calls: vec![crate::bond::CallPut {
                start: time::macros::date!(2027 - 01 - 15),
                end: time::macros::date!(2027 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        let floor = ReturnFloorSpec::moic(1.25, IssuePrice::Par, ProtectionWindow::Full);
        bond.return_floor = Some(floor.clone());
        let json = serde_json::to_string(&bond).unwrap();
        assert!(json.contains("return_floor"));
        let back: crate::bond::Bond = serde_json::from_str(&json).unwrap();
        assert_eq!(back.return_floor, Some(floor));
    }

    #[test]
    fn bond_omits_return_floor_from_json_when_none() {
        let bond = crate::bond::Bond::example().unwrap();
        assert!(bond.return_floor.is_none());
        let json = serde_json::to_string(&bond).unwrap();
        assert!(!json.contains("return_floor"));
    }
}
