//! Capital-structure specifications, debt instrument wrappers, and FX policies.

use super::spec::FinancialModelSpec;
use crate::error::{Error, Result};
use crate::types::{ForecastSpec, NodeId, NodeSpec};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::rates::cap_floor::CapFloor;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// The model field semantic validation is checking.
#[derive(Clone, Copy)]
pub(super) enum SemanticLocation {
    /// A fixed JSON pointer; empty for the whole document.
    Field(&'static str),
    /// The node at this position of the node map.
    Node(usize),
}

impl SemanticLocation {
    /// The JSON pointer (RFC 6901) of this location in `model`.
    pub(super) fn pointer(self, model: &FinancialModelSpec) -> String {
        match self {
            Self::Field(pointer) => pointer.to_string(),
            Self::Node(index) => match model.nodes.get_index(index) {
                Some((node_id, _)) => format!(
                    "/nodes/{}",
                    node_id.as_str().replace('~', "~0").replace('/', "~1")
                ),
                None => "/nodes".to_string(),
            },
        }
    }
}

/// Validate explicit series units against their optional node declaration.
///
/// # Arguments
///
/// * `node` - Node whose explicit scalar or monetary series must use one type
///   and currency and agree with any declared units. Empty series infer no type.
///
/// # Errors
///
/// Returns a validation error for mixed series units or a declaration mismatch.
pub(crate) fn validated_explicit_value_type(
    node: &NodeSpec,
) -> Result<Option<crate::types::NodeValueType>> {
    let inferred = node
        .values
        .as_ref()
        .map(|values| crate::types::infer_series_value_type(values.values()))
        .transpose()?
        .flatten();
    if let (Some(declared), Some(actual)) = (node.value_type, inferred)
        && declared != actual
    {
        return Err(Error::build(format!(
            "Node '{}' declares {declared:?} but its explicit values have type {actual:?}",
            node.node_id
        )));
    }
    Ok(inferred)
}

/// Capital structure specification.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureSpec {
    /// Debt instruments (bonds, loans, swaps)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub debt_instruments: Vec<DebtInstrumentSpec>,

    /// Additional metadata
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub meta: IndexMap<String, serde_json::Value>,

    /// Optional reporting currency override for capital structure totals
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporting_currency: Option<finstack_quant_core::currency::Currency>,

    /// Optional FX conversion policy override.
    ///
    /// Required to consolidate instruments of more than one currency: there
    /// is no default. `period_end` converts each period's native-currency
    /// totals on the inclusive period-close date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_policy: Option<CapitalFxPolicy>,

    /// Optional waterfall specification for dynamic cash flow allocation
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waterfall: Option<crate::capital_structure::WaterfallSpec>,

    /// Optional closed-loop maintenance covenant package evaluated at period close
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covenants: Option<crate::capital_structure::CapitalStructureCovenantsSpec>,

    /// Margin grids that reprice loans on a metric of the borrower, read at each
    /// period close. A facility can be in one grid only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pricing_grids: Vec<crate::capital_structure::PricingGridSpec>,

    /// Optional extra margin while a facility is in default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_rate: Option<crate::capital_structure::DefaultRateSpec>,

    /// New debt that retires old debt on a date. The replacement is one of
    /// `debt_instruments` and is issued only if its refinancing goes ahead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refinancings: Vec<crate::capital_structure::RefinancingSpec>,
}

impl CapitalStructureSpec {
    /// Validate the capital structure on its own, without the enclosing model.
    ///
    /// Runs [`WaterfallSpec::validate`](crate::capital_structure::WaterfallSpec::validate)
    /// on the optional waterfall, rejects swap, cap/floor and swaption PIK
    /// targets, and rejects bond, convertible, swap, cap/floor and swaption
    /// instruments when the waterfall carries a prepayment rung (`Sweep`,
    /// `MandatoryPrepayment` or `VoluntaryPrepayment`). Interest-rate swaps of
    /// either side are accepted. It does not check that
    /// referenced model nodes exist; [`FinancialModelSpec::validate_semantics`]
    /// calls this method as part of whole-model validation.
    ///
    /// # Errors
    ///
    /// Returns a build error for an invalid waterfall, a PIK election naming
    /// anything but a term loan of the structure, or a bond or derivative
    /// instrument alongside a prepayment rung.
    pub fn validate(&self) -> Result<()> {
        if let Some(waterfall) = &self.waterfall {
            waterfall.validate()?;
            // An election is applied through a term loan's own coupon
            // terms, so only a term loan of this structure can be authorized.
            if let Some(pik) = &waterfall.pik_toggle {
                for election in &pik.elections {
                    let Some(debt) = self
                        .debt_instruments
                        .iter()
                        .find(|debt| debt.id == election.instrument_id)
                    else {
                        return Err(Error::build(format!(
                            "WaterfallSpec: `pik_toggle.elections` names '{}', which is not \
                             a debt instrument of the capital structure.",
                            election.instrument_id
                        )));
                    };
                    if !matches!(debt.spec, FinancialStatementInstrument::TermLoan(_)) {
                        return Err(Error::build(format!(
                            "WaterfallSpec: `pik_toggle.elections` names '{}', which is not \
                             a term loan. A PIK election is applied through a term loan's \
                             coupon terms; no other instrument can elect PIK.",
                            election.instrument_id
                        )));
                    }
                }
            }
            // Each prepayment names its eligible facilities. Bonds, convertibles,
            // and interest-rate hedges may coexist in the capital structure
            // alongside swept loans, provided they are not targeted for
            // prepayment. A term loan with a call schedule needs an elected price.
            for (name, terms) in waterfall.prepayments() {
                match terms.facilities {
                    crate::capital_structure::FacilitySelection::Named(ids) => {
                        for id in ids {
                            let Some(debt) =
                                self.debt_instruments.iter().find(|debt| &debt.id == id)
                            else {
                                return Err(Error::build(format!(
                                    "WaterfallSpec: `{name}.facilities` names '{id}', which is \
                                     not a debt instrument of the capital structure."
                                )));
                            };
                            match &debt.spec {
                                FinancialStatementInstrument::Bond(_)
                                | FinancialStatementInstrument::ConvertibleBond(_) => {
                                    return Err(Error::build(format!(
                                        "WaterfallSpec: `{name}.facilities` targets bond '{}'; \
                                         bonds and convertibles cannot be prepaid by the \
                                         loan/revolver waterfall. Exclude it from `{name}.facilities`.",
                                        debt.id
                                    )));
                                }
                                FinancialStatementInstrument::InterestRateSwap(_)
                                | FinancialStatementInstrument::CapFloor(_)
                                | FinancialStatementInstrument::Swaption(_) => {
                                    return Err(Error::build(format!(
                                        "WaterfallSpec: `{name}.facilities` targets hedge '{}'; \
                                         swaps and options cannot be prepaid.",
                                        debt.id
                                    )));
                                }
                                FinancialStatementInstrument::TermLoan(loan) => {
                                    validate_prepayment_price(name, &debt.id, loan, terms.price)?;
                                }
                                FinancialStatementInstrument::RevolvingCredit(_) => {}
                            }
                        }
                    }
                    crate::capital_structure::FacilitySelection::AllEligible => {
                        let mut eligible_count = 0usize;
                        for debt in &self.debt_instruments {
                            match &debt.spec {
                                FinancialStatementInstrument::TermLoan(loan) => {
                                    validate_prepayment_price(name, &debt.id, loan, terms.price)?;
                                    eligible_count += 1;
                                }
                                FinancialStatementInstrument::RevolvingCredit(_) => {
                                    eligible_count += 1;
                                }
                                FinancialStatementInstrument::Bond(_)
                                | FinancialStatementInstrument::ConvertibleBond(_)
                                | FinancialStatementInstrument::InterestRateSwap(_)
                                | FinancialStatementInstrument::CapFloor(_)
                                | FinancialStatementInstrument::Swaption(_) => {}
                            }
                        }
                        if eligible_count == 0 {
                            return Err(Error::build(format!(
                                "WaterfallSpec: `{name}` targets `all_eligible`, but the capital \
                                 structure has no eligible term loan or revolver (bonds, \
                                 convertibles, and hedges cannot be prepaid)."
                            )));
                        }
                    }
                }
            }
            if let Some(ecf) = &waterfall.ecf_sweep
                && let Some(step_down) = &ecf.step_down
                && let Some(psl) = &step_down.pre_sweep_leverage
                && let crate::capital_structure::FacilitySelection::Named(ids) = &psl.facilities
            {
                for id in ids {
                    if !self.debt_instruments.iter().any(|debt| &debt.id == id) {
                        return Err(Error::build(format!(
                            "WaterfallSpec: `ecf_sweep.step_down.pre_sweep_leverage.facilities` \
                             names '{id}', which is not a debt instrument of the capital structure."
                        )));
                    }
                }
            }
            if let Some(revolver) = &waterfall.revolver_liquidity {
                for id in &revolver.facility_ids {
                    let Some(debt) = self.debt_instruments.iter().find(|debt| &debt.id == id)
                    else {
                        return Err(Error::build(format!(
                            "WaterfallSpec: `revolver_liquidity.facility_ids` names '{id}', \
                             which is not a debt instrument of the capital structure."
                        )));
                    };
                    match &debt.spec {
                        FinancialStatementInstrument::RevolvingCredit(facility) => {
                            if matches!(
                                facility.draw_repay_spec,
                                finstack_quant_valuations::instruments::fixed_income::revolving_credit::DrawRepaySpec::Stochastic(_)
                            ) {
                                return Err(Error::build(format!(
                                    "WaterfallSpec: `revolver_liquidity.facility_ids` names \
                                     stochastic revolver '{id}'; dynamic waterfall liquidity \
                                     requires deterministic revolving credit facilities."
                                )));
                            }
                        }
                        _ => {
                            return Err(Error::build(format!(
                                "WaterfallSpec: `revolver_liquidity.facility_ids` names '{id}', \
                                 which is not a revolving credit facility."
                            )));
                        }
                    }
                }
            }
        }
        if let Some(covenants) = &self.covenants {
            covenants.validate()?;
            if let crate::capital_structure::FacilitySelection::Named(ids) =
                &covenants.consequence_targets
            {
                for id in ids {
                    let Some(debt) = self.debt_instruments.iter().find(|debt| &debt.id == id)
                    else {
                        return Err(Error::build(format!(
                            "CapitalStructureCovenantsSpec: `consequence_targets` names '{id}', \
                             which is not a debt instrument of the capital structure."
                        )));
                    };
                    if !matches!(
                        debt.spec,
                        FinancialStatementInstrument::TermLoan(_)
                            | FinancialStatementInstrument::RevolvingCredit(_)
                    ) {
                        return Err(Error::build(format!(
                            "CapitalStructureCovenantsSpec: `consequence_targets` names '{id}', \
                             which is neither a term loan nor a revolving credit facility."
                        )));
                    }
                }
            }
            for spec in &covenants.specs {
                for consequence in &spec.covenant.consequences {
                    if let finstack_quant_covenants::CovenantConsequence::CashTrap {
                        reserve_id: Some(id),
                        ..
                    } = consequence
                    {
                        let exists = self
                            .waterfall
                            .as_ref()
                            .is_some_and(|w| w.reserves.iter().any(|r| &r.id == id));
                        if !exists {
                            return Err(Error::build(format!(
                                "CapitalStructureCovenantsSpec: covenant '{}' cash_trap targets reserve '{id}', \
                                 which is not defined in `waterfall.reserves`.",
                                spec.covenant.label
                            )));
                        }
                    }
                }
            }
        }
        self.validate_loan_pricing()?;
        self.validate_refinancings()
    }

    /// Validate `pricing_grids` and `default_rate` against the instruments and
    /// the covenants.
    fn validate_loan_pricing(&self) -> Result<()> {
        let mut priced = std::collections::HashSet::new();
        for grid in &self.pricing_grids {
            grid.validate()?;
            for id in self.repriced_facilities("pricing_grids", &grid.facilities)? {
                if !priced.insert(id) {
                    return Err(Error::build(format!(
                        "PricingGridSpec: '{id}' is in more than one of `pricing_grids`; a \
                         facility follows one grid."
                    )));
                }
            }
        }
        let Some(default_rate) = &self.default_rate else {
            return Ok(());
        };
        default_rate.validate()?;
        let facilities = self.repriced_facilities("default_rate", &default_rate.facilities)?;
        if default_rate.on_covenant_default
            && !self.covenants.as_ref().is_some_and(|covenants| {
                covenants.enforce_consequences
                    && covenants.specs.iter().any(|spec| {
                        spec.covenant
                            .consequences
                            .contains(&finstack_quant_covenants::CovenantConsequence::Default)
                    })
                    && facilities
                        .iter()
                        .any(|id| covenants.consequence_targets.includes(id))
            })
        {
            return Err(Error::build(
                "DefaultRateSpec: `on_covenant_default` needs `covenants` that enforce their \
                 consequences on one of its facilities and include a `default` consequence.",
            ));
        }
        Ok(())
    }

    /// Check each refinancing against the debt it names.
    fn validate_refinancings(&self) -> Result<()> {
        let mut retired_ids = std::collections::HashSet::new();
        let mut replacement_ids = std::collections::HashSet::new();
        for refinancing in &self.refinancings {
            refinancing.validate()?;
            let (retires, replacement) = (&refinancing.retires, &refinancing.replacement);
            let invalid = |why: String| Error::build(format!("RefinancingSpec: {why}"));
            let find = |id: &str| {
                self.debt_instruments
                    .iter()
                    .find(|debt| debt.id == id)
                    .map(|debt| &debt.spec)
                    .ok_or_else(|| {
                        invalid(format!(
                            "'{id}' is not a debt instrument of the capital structure."
                        ))
                    })
            };
            if !retired_ids.insert(retires) {
                return Err(invalid(format!(
                    "'{retires}' is retired by more than one refinancing."
                )));
            }
            if !replacement_ids.insert(replacement) {
                return Err(invalid(format!(
                    "'{replacement}' is the replacement of more than one refinancing."
                )));
            }
            let (issued, currency) = match find(retires)? {
                FinancialStatementInstrument::TermLoan(loan) => (loan.issue_date, loan.currency),
                FinancialStatementInstrument::Bond(bond) => {
                    (bond.issue_date, bond.notional.currency())
                }
                FinancialStatementInstrument::RevolvingCredit(revolver)
                    if revolver.is_deterministic() =>
                {
                    (revolver.issue_date, revolver.commitment.currency())
                }
                _ => {
                    return Err(invalid(format!(
                        "'{retires}' is not a term loan, a bond or a deterministic revolver, so \
                         it cannot be refinanced."
                    )));
                }
            };
            let new_debt = find(replacement)?;
            let (date, new_currency) = replacement_terms(new_debt)
                .map_err(|why| invalid(format!("'{replacement}' cannot be sized: {why}")))?;
            if new_currency != currency
                || refinancing
                    .new_money
                    .is_some_and(|new_money| new_money.currency() != currency)
            {
                return Err(invalid(format!(
                    "'{replacement}' and its `new_money` must be in {currency}, the currency of \
                     '{retires}'."
                )));
            }
            if date <= issued {
                return Err(invalid(format!(
                    "'{replacement}' is issued on {date}, but '{retires}' only on {issued}. A \
                     replacement comes after the debt it retires."
                )));
            }
        }
        Ok(())
    }

    /// Ids under `facilities` that loan pricing terms can reprice. A named
    /// facility that cannot be repriced is an error, and so is an empty result.
    fn repriced_facilities(
        &self,
        owner: &str,
        facilities: &crate::capital_structure::FacilitySelection,
    ) -> Result<Vec<&str>> {
        if let crate::capital_structure::FacilitySelection::Named(ids) = facilities
            && let Some(id) = ids
                .iter()
                .find(|id| !self.debt_instruments.iter().any(|debt| &debt.id == *id))
        {
            return Err(Error::build(format!(
                "CapitalStructureSpec: `{owner}.facilities` names '{id}', which is not a debt \
                 instrument of the capital structure."
            )));
        }
        let mut repriced = Vec::new();
        for debt in &self.debt_instruments {
            if !facilities.includes(&debt.id) {
                continue;
            }
            let eligible = match &debt.spec {
                FinancialStatementInstrument::TermLoan(_) => true,
                FinancialStatementInstrument::RevolvingCredit(revolver) => {
                    revolver.is_deterministic()
                }
                _ => false,
            };
            if eligible {
                repriced.push(debt.id.as_str());
            } else if matches!(
                facilities,
                crate::capital_structure::FacilitySelection::Named(_)
            ) {
                return Err(Error::build(format!(
                    "CapitalStructureSpec: `{owner}.facilities` names '{}', which is neither a \
                     term loan nor a deterministic revolving credit facility.",
                    debt.id
                )));
            }
        }
        if repriced.is_empty() {
            return Err(Error::build(format!(
                "CapitalStructureSpec: `{owner}.facilities` covers no term loan or deterministic \
                 revolving credit facility."
            )));
        }
        Ok(repriced)
    }
}

/// Issue date and currency of refinancing debt, or why its principal cannot be
/// changed without changing its other terms.
fn replacement_terms(
    debt: &FinancialStatementInstrument,
) -> std::result::Result<
    (
        finstack_quant_core::dates::Date,
        finstack_quant_core::currency::Currency,
    ),
    &'static str,
> {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let scales = |amortization: &AmortizationSpec| {
        matches!(
            amortization,
            AmortizationSpec::None
                | AmortizationSpec::PercentOfOriginalPerPeriod { .. }
                | AmortizationSpec::PercentOfRemainingPerPeriod { .. }
                | AmortizationSpec::LinearBetween { .. }
        )
    };
    const AMOUNTS: &str = "its amortization is stated in amounts. State it in percent.";
    match debt {
        FinancialStatementInstrument::TermLoan(loan) => {
            if !scales(&loan.amortization) {
                return Err(AMOUNTS);
            }
            if loan.ddtl.as_ref().is_some_and(|ddtl| {
                ddtl.commitment != loan.notional_limit
                    || !ddtl.commitment_steps.is_empty()
                    || !matches!(
                        ddtl.draws.as_slice(),
                        [draw] if draw.date == loan.issue_date && draw.amount == ddtl.commitment
                    )
            }) {
                return Err("its `ddtl` must draw the whole commitment on the issue date.");
            }
            Ok((loan.issue_date, loan.currency))
        }
        FinancialStatementInstrument::Bond(bond) => {
            if bond.has_custom_cashflows() {
                return Err("it has custom cashflows.");
            }
            if let CashflowSpec::Amortizing { schedule, .. } = &bond.cashflow_spec
                && !scales(schedule)
            {
                return Err(AMOUNTS);
            }
            Ok((bond.issue_date, bond.notional.currency()))
        }
        _ => Err("it is not a term loan or a bond."),
    }
}

/// A loan with a call schedule states its own payoff terms, so a prepayment that
/// may repay it must elect the price, and can pay the schedule's price only when
/// that is at or above par.
fn validate_prepayment_price(
    name: &str,
    id: &str,
    loan: &finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan,
    price: Option<crate::capital_structure::PrepaymentPrice>,
) -> Result<()> {
    use crate::capital_structure::PrepaymentPrice;
    let Some(schedule) = &loan.call_schedule else {
        return Ok(());
    };
    match price {
        None => Err(Error::build(format!(
            "WaterfallSpec: `{name}` may repay '{id}', which has a call schedule, and states no \
             price. Set its price to `at_par` or `call_schedule`."
        ))),
        Some(PrepaymentPrice::AtPar) => Ok(()),
        Some(PrepaymentPrice::CallSchedule) => {
            match schedule
                .calls
                .iter()
                .find(|call| call.price_pct_of_par < 100.0)
            {
                Some(call) => Err(Error::build(format!(
                    "WaterfallSpec: `{name}` pays the call schedule of '{id}', which is callable \
                     below par ({}% from {}); a prepayment cannot pay less than the principal it \
                     repays.",
                    call.price_pct_of_par, call.date
                ))),
                None => Ok(()),
            }
        }
    }
}

/// How capital-structure totals are converted into the reporting currency.
///
/// Period-close conversion is the only supported policy. It must still be
/// chosen explicitly before instruments of more than one currency are
/// consolidated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapitalFxPolicy {
    /// Convert each period's native-currency totals at the rate of the
    /// inclusive period-close date.
    PeriodEnd,
}

impl std::fmt::Display for CapitalFxPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("period_end")
    }
}

impl std::str::FromStr for CapitalFxPolicy {
    type Err = Error;

    fn from_str(label: &str) -> Result<Self> {
        match label {
            "period_end" => Ok(Self::PeriodEnd),
            other => Err(Error::build(format!(
                "unknown capital-structure FX policy '{other}': the only policy is 'period_end'"
            ))),
        }
    }
}

/// Instruments supported by company financial statement capital structures.
///
/// This intentionally smaller union keeps the financial statement schema
/// focused on debt and its common interest-rate hedges. The payloads are
/// converted to the canonical valuations registry only when a model is
/// evaluated.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    rename_all = "snake_case",
    tag = "type",
    content = "spec",
    deny_unknown_fields
)]
#[non_exhaustive]
pub enum FinancialStatementInstrument {
    /// Fixed- or floating-rate corporate or government bond.
    Bond(Bond),
    /// Convertible bond with an equity conversion feature.
    ConvertibleBond(ConvertibleBond),
    /// Revolving credit facility.
    RevolvingCredit(RevolvingCredit),
    /// Bilateral or institutional term loan.
    TermLoan(TermLoan),
    /// Plain-vanilla interest-rate swap used to hedge financing exposure.
    InterestRateSwap(InterestRateSwap),
    /// Interest-rate cap, floor, or collar.
    CapFloor(CapFloor),
    /// Option on an interest-rate swap.
    Swaption(Swaption),
}

impl FinancialStatementInstrument {
    /// Whether a debt instrument carries a floating (`Some(true)`) or fixed
    /// (`Some(false)`) rate structure.
    ///
    /// Returns `None` for interest-rate hedges (`InterestRateSwap`, `CapFloor`,
    /// `Swaption`), which are not debt tranches.
    #[must_use]
    pub fn is_floating_rate(&self) -> Option<bool> {
        use finstack_quant_cashflows::builder::RateSpec;
        use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;

        fn cashflow_spec_is_floating(spec: &CashflowSpec) -> bool {
            match spec {
                CashflowSpec::Floating(_) => true,
                CashflowSpec::Fixed(_)
                | CashflowSpec::StepUp(_)
                | CashflowSpec::ZeroCoupon(_)
                | CashflowSpec::Custom(_) => false,
                CashflowSpec::Amortizing { base, .. } => cashflow_spec_is_floating(base),
            }
        }

        match self {
            Self::Bond(bond) => Some(cashflow_spec_is_floating(&bond.cashflow_spec)),
            Self::ConvertibleBond(bond) => Some(cashflow_spec_is_floating(&bond.cashflow_spec)),
            Self::TermLoan(loan) => Some(matches!(loan.rate, RateSpec::Floating(_))),
            Self::RevolvingCredit(revolver) => Some(matches!(revolver.rate, RateSpec::Floating(_))),
            Self::InterestRateSwap(_) | Self::CapFloor(_) | Self::Swaption(_) => None,
        }
    }
}

impl From<FinancialStatementInstrument> for InstrumentJson {
    fn from(instrument: FinancialStatementInstrument) -> Self {
        match instrument {
            FinancialStatementInstrument::Bond(value) => Self::Bond(value),
            FinancialStatementInstrument::ConvertibleBond(value) => Self::ConvertibleBond(value),
            FinancialStatementInstrument::RevolvingCredit(value) => Self::RevolvingCredit(value),
            FinancialStatementInstrument::TermLoan(value) => Self::TermLoan(value),
            FinancialStatementInstrument::InterestRateSwap(value) => Self::InterestRateSwap(value),
            FinancialStatementInstrument::CapFloor(value) => Self::CapFloor(value),
            FinancialStatementInstrument::Swaption(value) => Self::Swaption(value),
        }
    }
}

impl TryFrom<InstrumentJson> for FinancialStatementInstrument {
    type Error = crate::Error;

    fn try_from(instrument: InstrumentJson) -> std::result::Result<Self, Self::Error> {
        match instrument {
            InstrumentJson::Bond(value) => Ok(Self::Bond(value)),
            InstrumentJson::ConvertibleBond(value) => Ok(Self::ConvertibleBond(value)),
            InstrumentJson::RevolvingCredit(value) => Ok(Self::RevolvingCredit(value)),
            InstrumentJson::TermLoan(value) => Ok(Self::TermLoan(value)),
            InstrumentJson::InterestRateSwap(value) => Ok(Self::InterestRateSwap(value)),
            InstrumentJson::CapFloor(value) => Ok(Self::CapFloor(value)),
            InstrumentJson::Swaption(value) => Ok(Self::Swaption(value)),
            unsupported => Err(crate::Error::invalid_input(format!(
                "instrument type '{}' is not supported in a financial statement capital structure",
                unsupported.type_tag()
            ))),
        }
    }
}

/// Debt instrument specification.
///
/// An identifier paired with a supported financial-statement instrument.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DebtInstrumentSpec {
    /// Instrument identifier (key within the capital structure).
    pub id: String,
    /// Tagged instrument payload: `{"type": "...", "spec": {...}}`.
    pub spec: FinancialStatementInstrument,
}

impl FinancialModelSpec {
    /// Static checks of one node's forecast: the method's own requirements,
    /// then the ones that need the model. They apply even when explicit
    /// observations cover every forecast period.
    pub(super) fn validate_forecast(
        &self,
        node_id: &NodeId,
        forecast: &ForecastSpec,
    ) -> Result<()> {
        use crate::types::{DistributionParams, MeanRevertingParams};

        forecast
            .validate()
            .map_err(|error| Error::build(format!("Node '{node_id}': {error}")))?;
        let peer = match forecast {
            // A growth curve covers exactly the model's forecast periods.
            ForecastSpec::CurvePct(params) => {
                let horizon = self.periods.iter().filter(|p| !p.is_actual()).count();
                if params.curve.len() != horizon {
                    return Err(Error::build(format!(
                        "Node '{node_id}': the growth curve has {} rates but the model has \
                         {horizon} forecast periods",
                        params.curve.len()
                    )));
                }
                None
            }
            // Override keys are periods of this model's plan.
            ForecastSpec::Override(params) => {
                for key in params.overrides.keys() {
                    let in_plan = key
                        .parse::<PeriodId>()
                        .is_ok_and(|id| self.periods.iter().any(|period| period.get_id() == id));
                    if !in_plan {
                        return Err(Error::build(format!(
                            "Node '{node_id}': forecast override key '{key}' is not a period of \
                             the model"
                        )));
                    }
                }
                None
            }
            ForecastSpec::Normal(DistributionParams {
                correlation_with, ..
            })
            | ForecastSpec::LogNormal(DistributionParams {
                correlation_with, ..
            })
            | ForecastSpec::MeanReverting(MeanRevertingParams {
                correlation_with, ..
            }) => correlation_with.as_deref(),
            _ => None,
        };
        // A correlation peer is another stochastic forecast of the model.
        let Some(peer) = peer else {
            return Ok(());
        };
        let stochastic_peer = peer != node_id.as_str()
            && self
                .get_node(peer)
                .and_then(|node| node.forecast.as_ref())
                .is_some_and(|peer| {
                    matches!(
                        peer,
                        ForecastSpec::Normal(_)
                            | ForecastSpec::LogNormal(_)
                            | ForecastSpec::MeanReverting(_)
                    )
                });
        if !stochastic_peer {
            return Err(Error::build(format!(
                "Node '{node_id}': correlation peer '{peer}' is not another node with a normal, \
                 log_normal or mean_reverting forecast"
            )));
        }
        // An active (non-zero) correlation mixes standardized shocks, so
        // both nodes need positive volatility and the peer chain must end.
        fn active(forecast: &ForecastSpec) -> Option<(&str, f64)> {
            let (peer, rho, std_dev) = match forecast {
                ForecastSpec::Normal(p) | ForecastSpec::LogNormal(p) => {
                    (p.correlation_with.as_deref(), p.correlation, p.std_dev)
                }
                ForecastSpec::MeanReverting(p) => {
                    (p.correlation_with.as_deref(), p.correlation, p.std_dev)
                }
                _ => return None,
            };
            peer.filter(|_| rho.is_some_and(|rho| rho != 0.0))
                .map(|peer| (peer, std_dev))
        }
        let Some((mut next, std_dev)) = active(forecast) else {
            return Ok(());
        };
        if std_dev == 0.0 {
            return Err(Error::build(format!(
                "Node '{node_id}': a non-zero correlation needs a positive 'std_dev'"
            )));
        }
        for _ in 0..self.nodes.len() {
            if next == node_id.as_str() {
                return Err(Error::build(format!(
                    "Node '{node_id}': its correlation peers form a cycle"
                )));
            }
            let peer_forecast = self.get_node(next).and_then(|node| node.forecast.as_ref());
            let std_dev = match peer_forecast {
                Some(ForecastSpec::Normal(p) | ForecastSpec::LogNormal(p)) => p.std_dev,
                Some(ForecastSpec::MeanReverting(p)) => p.std_dev,
                _ => 0.0,
            };
            if std_dev == 0.0 {
                return Err(Error::build(format!(
                    "Node '{node_id}': correlation peer '{next}' needs a positive 'std_dev' to \
                     supply shocks"
                )));
            }
            match peer_forecast.and_then(active) {
                Some((peer, _)) => next = peer,
                None => return Ok(()),
            }
        }
        // A chain longer than the node count has a cycle that does not pass
        // through this node; the nodes on it report it.
        Ok(())
    }
}
