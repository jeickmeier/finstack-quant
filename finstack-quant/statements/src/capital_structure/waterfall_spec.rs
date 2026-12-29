//! Waterfall configuration types for dynamic cash flow allocation.
//!
//! These are serializable specifications that define how payments are
//! prioritized and how excess cash flow sweeps and PIK toggles behave.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Waterfall specification for dynamic cash flow allocation.
///
/// Defines the priority of payments and sweep mechanics for capital structure.
///
/// Payment priorities and optional sweep / PIK controls model common leveraged
/// finance behavior where scheduled debt service, excess cash flow sweeps, and
/// equity leakage compete for the same cash pool.
///
/// # Limitations
///
/// - **Payment classes.** When `payment_classes` is empty, allocation within a
///   category is single-class pro-rata (today's behavior). When classes are
///   set, each category walks unique ranks and allocates pro-rata inside a
///   class before the next class sees remaining cash.
/// - **Original issue discount (OID) accretion is not modeled.** A prepayment
///   is made at par or at the loan's call price, as [`PrepaymentPrice`] elects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaterfallSpec {
    /// Priority order of payments (default: Fees > Interest > Amortization > Equity).
    /// Include each prepayment priority explicitly alongside its sizing configuration.
    #[serde(default = "default_priority_of_payments")]
    pub priority_of_payments: Vec<PaymentPriority>,

    /// Formula or node reference for the cash available to allocate.
    ///
    /// This is the cash pool **before debt service**: cash before the fees,
    /// interest, amortization and prepayments this waterfall allocates. Point
    /// it at a standalone cash or free-cash-flow node (`cash`,
    /// `cash_available`, `free_cash_flow`). It may not depend on any
    /// same-period `cs` component, directly or through the formulas and masks
    /// of the nodes it names: every such component is an output of this
    /// waterfall. A prior period read with `lag(...)` is allowed.
    ///
    /// A negative pool is a funding shortfall: it is reported and nothing is
    /// allocated. The cash left after the payment stack is an equity
    /// distribution when `Equity` is the terminal priority and retained cash
    /// when `Equity` is absent.
    pub available_cash_node: String,

    /// Excess Cash Flow (ECF) sweep specification.
    /// This specification and the `Sweep` payment priority must be supplied together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecf_sweep: Option<EcfSweepSpec>,

    /// PIK toggle specification for switching between cash and PIK interest
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pik_toggle: Option<PikToggleSpec>,

    /// Payment classes for intra-category seniority (e.g. 1L then 2L).
    ///
    /// Empty means one implicit class: today's single-class pro-rata. When
    /// non-empty, every contractual instrument must appear in exactly one
    /// class, ranks and ids must be unique, and allocation walks rank order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payment_classes: Vec<PaymentClassSpec>,

    /// The mandatory prepayment: its amount, eligible facilities and price.
    ///
    /// Supplied together with `MandatoryPrepayment` in
    /// `priority_of_payments`: neither is valid without the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mandatory_prepayment: Option<PrepaymentSpec>,

    /// The voluntary prepayment: its amount, eligible facilities and price.
    ///
    /// Supplied together with `VoluntaryPrepayment` in
    /// `priority_of_payments`: neither is valid without the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voluntary_prepayment: Option<PrepaymentSpec>,

    /// Optional boolean gate controlling whether residual cash may be
    /// distributed to equity. Requires `Equity` in `priority_of_payments`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distribution_gate: Option<DistributionGateSpec>,

    /// Optional minimum cash reserve held before prepayments, sweeps, and
    /// equity distributions: a node ID or inline formula in the waterfall
    /// currency. Must be finite and non-negative and may not depend on a
    /// same-period `cs` component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum_cash_node: Option<String>,

    /// Optional dynamic revolving-credit liquidity plug that auto-draws to
    /// cover cash shortfalls / minimum-cash deficits and auto-repays drawn
    /// revolvers from excess cash above `minimum_cash_node`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revolver_liquidity: Option<RevolverLiquiditySpec>,

    /// Reserve accounts (e.g. DSRA, cash-trap accounts) funded, drawn, or
    /// released at the `Reserve` priority rung.
    ///
    /// Supplied together with `PaymentPriority::Reserve` in
    /// `priority_of_payments`: neither is valid without the other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reserves: Vec<ReserveSpec>,

    /// Event-driven mandatory proceeds sweeps (asset sales, debt/equity
    /// issuance, insurance/condemnation recoveries, extraordinary receipts)
    /// executed at [`PaymentPriority::MandatoryPrepayment`] alongside (or
    /// instead of) [`mandatory_prepayment`](Self::mandatory_prepayment).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proceeds_sweeps: Vec<StatementProceedsSweepSpec>,
}

/// A seniority class for intra-category waterfall allocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaymentClassSpec {
    /// Class identifier (e.g. `"1L"`).
    pub id: String,
    /// Seniority rank; `0` is most senior. Ranks must be unique.
    pub rank: u32,
    /// Instrument ids that belong to this class. Each instrument may appear
    /// in at most one class.
    pub instrument_ids: Vec<String>,
}

impl Default for WaterfallSpec {
    fn default() -> Self {
        Self {
            priority_of_payments: default_priority_of_payments(),
            available_cash_node: "cash".into(),
            ecf_sweep: None,
            pik_toggle: None,
            payment_classes: Vec::new(),
            mandatory_prepayment: None,
            voluntary_prepayment: None,
            distribution_gate: None,
            minimum_cash_node: None,
            revolver_liquidity: None,
            reserves: Vec::new(),
            proceeds_sweeps: Vec::new(),
        }
    }
}

/// Default payment stack for scheduled debt service and equity distributions.
pub fn default_priority_of_payments() -> Vec<PaymentPriority> {
    vec![
        PaymentPriority::Fees,
        PaymentPriority::Interest,
        PaymentPriority::Amortization,
        PaymentPriority::Equity,
    ]
}

impl WaterfallSpec {
    /// Whether an excess-cash-flow sweep is configured.
    #[must_use]
    pub fn has_ecf_sweep(&self) -> bool {
        self.ecf_sweep.is_some()
    }

    /// Whether a payment-in-kind toggle is configured.
    #[must_use]
    pub fn has_pik_toggle(&self) -> bool {
        self.pik_toggle.is_some()
    }

    /// Validate that the spec represents an economically consistent waterfall.
    ///
    /// Enforces:
    /// - `priority_of_payments` contains no duplicate entries.
    /// - All configured prepayment priorities appear before `Equity`.
    /// - PIK toggles explicitly identify target instruments
    ///   ([`PikToggleSpec::validate`]).
    /// - `ecf_sweep.sweep_fraction` (when configured) lies in `[0.0, 1.0]`
    ///   ([`EcfSweepSpec::validate`]).
    /// - `Sweep` and `ecf_sweep` must be supplied together, including when the
    ///   sweep fraction is zero.
    /// - `payment_classes` ids and ranks are unique, each class lists at least
    ///   one instrument, and no instrument appears in more than one class.
    /// - `MandatoryPrepayment` / `VoluntaryPrepayment` require the matching
    ///   `mandatory_prepayment` / `voluntary_prepayment`, and each configured
    ///   prepayment requires its matching priority so every payment consumes
    ///   cash. Each prepayment names its eligible facilities.
    ///
    /// When `available_cash_node` is set, the fees, interest, and amortization
    /// priorities must all be listed so every cash-consuming category is capped
    /// against the same available-cash source. Equity, if included, must be
    /// terminal because the engine pays it from residual cash after the stack.
    ///
    /// # Errors
    ///
    /// Returns a build error for duplicate priorities, a non-terminal equity
    /// entry, incomplete cash-capping priorities, an empty PIK-toggle target
    /// set, a sweep fraction outside `[0, 1]`, invalid payment classes, or a
    /// prepayment priority and its sizing configuration supplied separately.
    /// The enclosing model and evaluation context check referenced model nodes
    /// and instruments.
    pub fn validate(&self) -> Result<()> {
        for (idx, priority) in self.priority_of_payments.iter().enumerate() {
            if self.priority_of_payments[..idx].contains(priority) {
                return Err(Error::build(format!(
                    "WaterfallSpec: duplicate entry {priority:?} in `priority_of_payments`. \
                     Each payment priority may appear at most once.",
                )));
            }
        }

        // Every cash-consuming category must appear in the stack. A category
        // omitted from `priority_of_payments` is never capped against available
        // cash, so its full planned amount would still be reported as paid
        // while the residual flows to equity — creating cash out of nothing
        // (uses > sources).
        for required in [
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
        ] {
            if !self.priority_of_payments.contains(&required) {
                return Err(Error::build(format!(
                    "WaterfallSpec: `{required:?}` must appear in `priority_of_payments`; \
                     otherwise its planned cash would be paid in full without consuming \
                     available cash, breaking cash conservation. List it explicitly (it \
                     caps to zero when there is no such flow)."
                )));
            }
        }

        if self.available_cash_node.trim().is_empty() {
            return Err(Error::build(
                "WaterfallSpec: `available_cash_node` must name a value or formula node \
                 supplying the period's available cash.",
            ));
        }
        for (setting, expression) in self.sizing_expressions() {
            reject_pool_output_dependence(&indexmap::IndexMap::new(), setting, expression)?;
        }
        validate_payment_classes(&self.payment_classes)?;
        let has_mandatory_priority = self
            .priority_of_payments
            .contains(&PaymentPriority::MandatoryPrepayment);
        let has_mandatory_spec =
            self.mandatory_prepayment.is_some() || !self.proceeds_sweeps.is_empty();
        match (has_mandatory_spec, has_mandatory_priority) {
            (true, true) => {
                if let Some(prepayment) = &self.mandatory_prepayment {
                    prepayment.validate("mandatory_prepayment")?;
                }
                let mut seen_sources = std::collections::BTreeSet::new();
                for sweep in &self.proceeds_sweeps {
                    if !seen_sources.insert(sweep.rule.source) {
                        return Err(Error::build(format!(
                            "WaterfallSpec: duplicate `proceeds_sweeps` entry for {:?}",
                            sweep.rule.source
                        )));
                    }
                    sweep.validate()?;
                }
            }
            (false, true) => {
                return Err(Error::build(
                    "WaterfallSpec: `MandatoryPrepayment` in `priority_of_payments` requires \
                     `mandatory_prepayment` or non-empty `proceeds_sweeps`.",
                ));
            }
            (true, false) => {
                return Err(Error::build(
                    "WaterfallSpec: `mandatory_prepayment` / `proceeds_sweeps` requires \
                     `MandatoryPrepayment` in `priority_of_payments` so its payment consumes \
                     available cash.",
                ));
            }
            (false, false) => {}
        }

        let has_voluntary_priority = self
            .priority_of_payments
            .contains(&PaymentPriority::VoluntaryPrepayment);
        match (&self.voluntary_prepayment, has_voluntary_priority) {
            (Some(prepayment), true) => prepayment.validate("voluntary_prepayment")?,
            (None, true) => {
                return Err(Error::build(
                    "WaterfallSpec: `VoluntaryPrepayment` in `priority_of_payments` requires \
                     `voluntary_prepayment`.",
                ));
            }
            (Some(_), false) => {
                return Err(Error::build(
                    "WaterfallSpec: `voluntary_prepayment` requires `VoluntaryPrepayment` in \
                     `priority_of_payments` so its payment consumes available cash.",
                ));
            }
            (None, false) => {}
        }

        // Equity, if present, must rank last: the engine distributes the
        // post-stack residual cash to equity after every other category, so a
        // non-terminal `Equity` position would be silently ignored.
        if let Some(equity_pos) = self
            .priority_of_payments
            .iter()
            .position(|p| *p == PaymentPriority::Equity)
            && equity_pos != self.priority_of_payments.len() - 1
        {
            return Err(Error::build(
                "WaterfallSpec: `Equity` must be the last entry in `priority_of_payments`; \
                     the engine always distributes residual cash to equity after every other \
                     category, so a non-terminal position would be silently ignored.",
            ));
        }

        if let Some(pik) = &self.pik_toggle {
            pik.validate()?;
        }

        if let Some(min_cash) = &self.minimum_cash_node
            && min_cash.trim().is_empty()
        {
            return Err(Error::build(
                "WaterfallSpec: `minimum_cash_node` must name a node or formula when set.",
            ));
        }

        if let Some(gate) = &self.distribution_gate {
            if !self.priority_of_payments.contains(&PaymentPriority::Equity) {
                return Err(Error::build(
                    "WaterfallSpec: `distribution_gate` requires `Equity` in \
                     `priority_of_payments`.",
                ));
            }
            gate.validate()?;
        }

        if let Some(revolver) = &self.revolver_liquidity {
            revolver.validate()?;
        }

        let has_reserve = self
            .priority_of_payments
            .contains(&PaymentPriority::Reserve);
        match (self.reserves.is_empty(), has_reserve) {
            (false, true) => {
                let mut seen_ids = HashSet::new();
                for reserve in &self.reserves {
                    reserve.validate()?;
                    if !seen_ids.insert(reserve.id.as_str()) {
                        return Err(Error::build(format!(
                            "WaterfallSpec: duplicate reserve account id '{}'.",
                            reserve.id
                        )));
                    }
                }
            }
            (true, true) => {
                return Err(Error::build(
                    "WaterfallSpec: `Reserve` in `priority_of_payments` requires at least one \
                     entry in `reserves`.",
                ));
            }
            (false, false) => {
                return Err(Error::build(
                    "WaterfallSpec: `reserves` requires the `Reserve` priority in \
                     `priority_of_payments`.",
                ));
            }
            (true, false) => {}
        }

        // (Prepayment-after-Equity is already rejected by the "Equity must be
        // last" rule above: if Equity is terminal, no prepayment can follow it.)

        let has_sweep = self.priority_of_payments.contains(&PaymentPriority::Sweep);
        match (&self.ecf_sweep, has_sweep) {
            (Some(ecf), true) => {
                ecf.validate()?;
                let uses_paid_voluntary = ecf
                    .deductions
                    .iter()
                    .chain(&ecf.credits)
                    .any(|term| matches!(term, EcfTerm::PaidVoluntaryPrepayment));
                if uses_paid_voluntary {
                    let vol_pos = self
                        .priority_of_payments
                        .iter()
                        .position(|p| *p == PaymentPriority::VoluntaryPrepayment);
                    let sweep_pos = self
                        .priority_of_payments
                        .iter()
                        .position(|p| *p == PaymentPriority::Sweep);
                    if !matches!((vol_pos, sweep_pos), (Some(v), Some(s)) if v < s) {
                        return Err(Error::build(
                            "WaterfallSpec: `PaidVoluntaryPrepayment` in `ecf_sweep` requires \
                             `VoluntaryPrepayment` to appear ahead of `Sweep` in \
                             `priority_of_payments`.",
                        ));
                    }
                }
                Ok(())
            }
            (Some(_), false) => Err(Error::build(
                "WaterfallSpec: `ecf_sweep` requires the `Sweep` priority in `priority_of_payments`.",
            )),
            (None, true) => Err(Error::build(
                "WaterfallSpec: `Sweep` in `priority_of_payments` requires `ecf_sweep`.",
            )),
            (None, false) => Ok(()),
        }
    }
}

fn validate_payment_classes(classes: &[PaymentClassSpec]) -> Result<()> {
    if classes.is_empty() {
        return Ok(());
    }
    let mut ids = HashSet::new();
    let mut ranks = HashSet::new();
    let mut instruments = HashSet::new();
    for class in classes {
        if class.id.trim().is_empty() {
            return Err(Error::build(
                "WaterfallSpec: `payment_classes` entries must have a non-empty `id`.",
            ));
        }
        if !ids.insert(class.id.as_str()) {
            return Err(Error::build(format!(
                "WaterfallSpec: duplicate payment class id '{}'.",
                class.id
            )));
        }
        if !ranks.insert(class.rank) {
            return Err(Error::build(format!(
                "WaterfallSpec: duplicate payment class rank {}.",
                class.rank
            )));
        }
        if class.instrument_ids.is_empty() {
            return Err(Error::build(format!(
                "WaterfallSpec: payment class '{}' must list at least one instrument.",
                class.id
            )));
        }
        for instrument_id in &class.instrument_ids {
            if !instruments.insert(instrument_id.as_str()) {
                return Err(Error::build(format!(
                    "WaterfallSpec: instrument '{instrument_id}' appears in more than one \
                     payment class."
                )));
            }
        }
    }
    Ok(())
}

/// Reject a cash pool that depends, in the same period, on an output of the
/// waterfall it funds.
///
/// The pool is cash before debt service. Every same-period capital-structure
/// component (`cs.*`: interest, fees, principal, balances, accruals, arrears)
/// is an output of the allocation, so the pool expression may not read one,
/// directly or through the formulas and masks of the nodes it names. A lagged
/// reference (`lag(cs.debt_balance.total, 1)`) reads a committed prior period
/// and is allowed.
///
/// # Arguments
///
/// * `nodes` - The model's nodes, searched transitively through their
///   formulas and `where` masks. Empty checks the expression alone.
/// * `setting` - Name of the waterfall setting that holds the expression,
///   for the error.
/// * `expression` - The pool or sizing input: a node id or an inline formula.
///
/// # Errors
///
/// Returns a build error naming the `cs` component and the chain of nodes
/// that reaches it, or a parse error for an invalid formula.
pub(crate) fn reject_pool_output_dependence(
    nodes: &indexmap::IndexMap<crate::types::NodeId, crate::types::NodeSpec>,
    setting: &str,
    expression: &str,
) -> Result<()> {
    use crate::utils::formula::extract_direct_dependencies;
    let same_period = |text: &str| -> Result<Vec<String>> {
        Ok(
            extract_direct_dependencies(&crate::dsl::parse_formula(text)?)
                .into_iter()
                .map(|id| id.as_str().to_string())
                .collect(),
        )
    };
    let mut pending: Vec<(String, Vec<String>)> = if nodes.contains_key(expression) {
        vec![(expression.to_string(), Vec::new())]
    } else {
        same_period(expression)?
            .into_iter()
            .map(|id| (id, Vec::new()))
            .collect()
    };
    let mut visited = HashSet::new();
    while let Some((identifier, path)) = pending.pop() {
        if identifier.starts_with("cs.") {
            let via = if path.is_empty() {
                String::new()
            } else {
                format!(" through {}", path.join(" -> "))
            };
            return Err(Error::build(format!(
                "WaterfallSpec: `{setting}` is an input measured before debt service, but it \
                 reads `{identifier}`{via} in the same period. Every same-period `cs` \
                 component is an output of the waterfall this input feeds; read a prior \
                 period with `lag(...)` or name an input that does not depend on it."
            )));
        }
        if !visited.insert(identifier.clone()) {
            continue;
        }
        let Some(node) = nodes.get(identifier.as_str()) else {
            continue;
        };
        let mut chain = path;
        chain.push(identifier);
        for text in [node.formula_text.as_deref(), node.where_text.as_deref()]
            .into_iter()
            .flatten()
        {
            for dependency in same_period(text)? {
                pending.push((dependency, chain.clone()));
            }
        }
    }
    Ok(())
}

/// Payment priority levels in the waterfall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PaymentPriority {
    /// Fees (commitment fees, facility fees, etc.)
    Fees,
    /// Cash interest payments
    Interest,
    /// Scheduled amortization
    Amortization,
    /// Reserve account replenishment, release, and cash trapping (e.g. DSRA)
    Reserve,
    /// Mandatory prepayments
    MandatoryPrepayment,
    /// Voluntary prepayments
    VoluntaryPrepayment,
    /// Excess cash flow sweep
    Sweep,
    /// Equity distributions
    Equity,
}

/// The facilities a prepayment may repay.
///
/// Eligibility is elected, never implied: either every eligible facility of
/// the structure (its term loans and revolvers), or the named ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FacilitySelection {
    /// Every term loan and revolver of the capital structure.
    AllEligible,
    /// The listed instrument ids only. Each must be a term loan or revolver
    /// of the structure.
    Named(Vec<String>),
}

impl FacilitySelection {
    /// Whether `instrument_id` may be repaid under this selection.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Exact debt instrument id of the capital structure.
    #[must_use]
    pub fn includes(&self, instrument_id: &str) -> bool {
        match self {
            Self::AllEligible => true,
            Self::Named(ids) => ids.iter().any(|id| id == instrument_id),
        }
    }

    pub(crate) fn validate(&self, owner: &str) -> Result<()> {
        let Self::Named(ids) = self else {
            return Ok(());
        };
        if ids.is_empty() {
            return Err(Error::build(format!(
                "FacilitySelection: `{owner}.facilities` names no facility; list at least one \
                 instrument or elect `all_eligible`."
            )));
        }
        let mut seen = HashSet::new();
        for id in ids {
            if id.trim().is_empty() || !seen.insert(id.as_str()) {
                return Err(Error::build(format!(
                    "FacilitySelection: `{owner}.facilities` lists an empty or repeated \
                     instrument id '{id}'."
                )));
            }
        }
        Ok(())
    }
}

/// What a prepayment costs the borrower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrepaymentPrice {
    /// Principal is repaid at 100%, whatever the loan's call schedule says, and
    /// also before its first call date. Agreements usually charge no premium on
    /// a cash-flow or asset-sale sweep.
    AtPar,
    /// Each loan is repaid at its own call schedule's price on the last day of
    /// the period: the provision dated on or before that day. A loan with no
    /// provision in force yet cannot be called and is skipped. A soft-call
    /// premium is owed only on a repricing, so these prepayments pay par under
    /// a soft call.
    CallSchedule,
}

/// The facilities one prepayment may repay and the price it pays.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrepaymentTerms<'a> {
    /// Eligible facilities.
    pub(crate) facilities: &'a FacilitySelection,
    /// Elected price, `None` when the specification states none.
    pub(crate) price: Option<PrepaymentPrice>,
}

/// A mandatory or voluntary prepayment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrepaymentSpec {
    /// Formula or node for the principal requested in the period, in the
    /// waterfall currency. It must be finite and non-negative: a negative
    /// request is an error, not zero. It may not depend on a same-period
    /// `cs` component. A call premium is paid on top of it.
    pub amount: String,
    /// The facilities the prepayment may repay.
    pub facilities: FacilitySelection,
    /// What a repaid loan costs. Required when an elected term loan has a call
    /// schedule; a loan without one, and a revolver, is repaid at par either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<PrepaymentPrice>,
}

impl PrepaymentSpec {
    pub(crate) fn terms(&self) -> PrepaymentTerms<'_> {
        PrepaymentTerms {
            facilities: &self.facilities,
            price: self.price,
        }
    }

    pub(crate) fn validate(&self, owner: &str) -> Result<()> {
        if self.amount.trim().is_empty() {
            return Err(Error::build(format!(
                "WaterfallSpec: `{owner}.amount` must name a node or formula."
            )));
        }
        self.facilities.validate(owner)
    }
}

/// One elected deduction from, or credit to, the excess-cash-flow measure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EcfTerm {
    /// A model amount: a node or formula in the waterfall currency, signed
    /// as the model states it. It may not depend on a same-period `cs`
    /// component.
    Input {
        /// Node id or formula.
        expression: String,
    },
    /// Cash interest actually paid by the priorities ahead of the sweep in
    /// this period, including carried arrears. PIK and unpaid interest are
    /// not cash and are not included.
    PaidCashInterest,
    /// Fees actually paid by the priorities ahead of the sweep.
    PaidFees,
    /// Scheduled principal actually paid by the priorities ahead of the
    /// sweep, including carried arrears. Other prepayments are not included.
    PaidScheduledPrincipal,
    /// Principal actually repaid by a `VoluntaryPrepayment` rung ranking ahead
    /// of the sweep in this period (dollar-for-dollar credit). A call premium
    /// paid with it is not included.
    PaidVoluntaryPrepayment,
}

/// One threshold rung of an excess-cash-flow step-down schedule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EcfSweepTier {
    /// Inclusive upper bound on the step-down metric (e.g. `3.5` for 3.5x
    /// leverage). Tiers must be strictly ascending.
    pub max_threshold: f64,
    /// Fraction of positive ECF to sweep when this tier matches: a decimal
    /// in `[0, 1]` (`0.25` for 25%).
    pub sweep_fraction: f64,
}

/// Built-in DAG-safe pre-sweep leverage ratio (`pre_sweep_debt / eval(denominator)`).
///
/// Evaluated inline at the `Sweep` rung from each selected facility's remaining
/// economic principal prior to the sweep divided by `denominator`, avoiding
/// same-period circularity in the statement graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreSweepLeverageSpec {
    /// Node reference or formula for the denominator (for example `"ebitda"` or
    /// `"ltm_ebitda"`), in the waterfall currency. May not depend on a
    /// same-period `cs` component.
    pub denominator: String,
    /// Facilities whose pre-sweep economic principal balance forms the numerator.
    pub facilities: FacilitySelection,
}

impl PreSweepLeverageSpec {
    /// Validate the pre-sweep leverage specification on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when `denominator` is empty or `facilities` is invalid.
    pub fn validate(&self) -> Result<()> {
        if self.denominator.trim().is_empty() {
            return Err(Error::build(
                "PreSweepLeverageSpec: `denominator` must name a node or formula.",
            ));
        }
        self.facilities
            .validate("ecf_sweep.step_down.pre_sweep_leverage")
    }
}

/// Metric-driven step-down schedule for an excess-cash-flow sweep.
///
/// The step-down metric (either an explicit pre-waterfall `metric` expression
/// or the built-in DAG-safe `pre_sweep_leverage` ratio) is evaluated each
/// period and compared against `tiers` in ascending `max_threshold` order. The
/// first tier satisfying `metric <= tier.max_threshold` supplies the effective
/// sweep fraction; values strictly above the highest tier use
/// [`EcfSweepSpec::sweep_fraction`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EcfStepDownSpec {
    /// Node reference or formula (for example `"lag(first_lien_net_leverage, 1)"`).
    /// Must evaluate to a finite number and may not depend on a same-period `cs`
    /// component. Required unless `pre_sweep_leverage` is set; must be empty
    /// when `pre_sweep_leverage` is set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub metric: String,
    /// Built-in DAG-safe pre-sweep leverage metric evaluated inline at the
    /// `Sweep` rung. Mutually exclusive with `metric`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_sweep_leverage: Option<PreSweepLeverageSpec>,
    /// Non-empty tiers ordered strictly ascending by `max_threshold`.
    #[schemars(length(min = 1))]
    pub tiers: Vec<EcfSweepTier>,
}

impl EcfStepDownSpec {
    /// Validate the step-down schedule on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when neither or both of `metric` and
    /// `pre_sweep_leverage` are set, `tiers` is empty, any threshold is
    /// non-finite or not strictly ascending, or any tier's `sweep_fraction`
    /// lies outside `[0.0, 1.0]`.
    pub fn validate(&self) -> Result<()> {
        let has_metric = !self.metric.trim().is_empty();
        let has_pre_sweep = self.pre_sweep_leverage.is_some();
        match (has_metric, has_pre_sweep) {
            (false, false) => {
                return Err(Error::build(
                    "EcfStepDownSpec: supply either `metric` or `pre_sweep_leverage`.",
                ));
            }
            (true, true) => {
                return Err(Error::build(
                    "EcfStepDownSpec: `metric` and `pre_sweep_leverage` are mutually exclusive.",
                ));
            }
            (false, true) => {
                if let Some(psl) = &self.pre_sweep_leverage {
                    psl.validate()?;
                }
            }
            (true, false) => {}
        }
        if self.tiers.is_empty() {
            return Err(Error::build(
                "EcfStepDownSpec: `tiers` must list at least one step-down tier.",
            ));
        }
        let mut prev: Option<f64> = None;
        for tier in &self.tiers {
            if !tier.max_threshold.is_finite() {
                return Err(Error::build(format!(
                    "EcfStepDownSpec: `max_threshold` must be finite, got {}",
                    tier.max_threshold
                )));
            }
            if prev.is_some_and(|prior| tier.max_threshold <= prior) {
                return Err(Error::build(
                    "EcfStepDownSpec: `tiers` must be ordered strictly ascending by `max_threshold`.",
                ));
            }
            if !(0.0..=1.0).contains(&tier.sweep_fraction) {
                return Err(Error::build(format!(
                    "EcfStepDownSpec: tier `sweep_fraction` must be in [0.0, 1.0], got {}",
                    tier.sweep_fraction
                )));
            }
            prev = Some(tier.max_threshold);
        }
        Ok(())
    }

    /// Resolve the effective sweep fraction for `metric_value`, falling back
    /// to `default_fraction` when `metric_value` exceeds every tier bound.
    ///
    /// # Arguments
    ///
    /// * `metric_value` - Finite evaluated value of the step-down metric in its own units.
    /// * `default_fraction` - Top-tier sweep fraction from [`EcfSweepSpec::sweep_fraction`].
    #[must_use]
    pub fn resolve_fraction(&self, metric_value: f64, default_fraction: f64) -> f64 {
        for tier in &self.tiers {
            if metric_value <= tier.max_threshold {
                return tier.sweep_fraction;
            }
        }
        default_fraction
    }
}

fn default_one() -> f64 {
    1.0
}

/// Target balance rule for a waterfall reserve account (such as a DSRA).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReserveTargetSpec {
    /// Fixed target reserve balance in the waterfall currency.
    Fixed {
        /// Non-negative target amount.
        amount: finstack_quant_core::money::Money,
    },
    /// Pre-waterfall node or inline formula sizing the target balance.
    Expression {
        /// Node id or formula evaluating to a non-negative amount in waterfall currency.
        expression: String,
    },
    /// Target equal to `months` months of period scheduled debt service
    /// (`paid_fees + paid_cash_interest + paid_scheduled_principal`), scaled by
    /// `months / period_months` from debt service paid ahead of the reserve rung.
    MonthsOfDebtService {
        /// Number of months of scheduled debt service to hold (e.g. `6` for a 6-month DSRA).
        months: u32,
    },
}

/// Trigger condition for an inline reserve cash trap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CashTrapTrigger {
    /// Trap cash whenever `eval(cash_measure) / paid_debt_service < threshold`
    /// (evaluated inline against debt service already paid in this period).
    MinPaidDscr {
        /// Pre-waterfall CFADS/cash-measure node or formula in the waterfall currency.
        cash_measure: String,
        /// Minimum DSCR required to keep distributions open (positive finite turns).
        threshold: f64,
    },
    /// Trap cash whenever a strict Boolean pre-waterfall expression evaluates to `true`.
    Expression {
        /// Strict Boolean DSL expression (may not read same-period `cs.*`).
        condition: String,
    },
}

/// Cash-trap trigger attached to a waterfall reserve account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashTrapSpec {
    /// Trigger condition that activates cash trapping.
    pub trigger: CashTrapTrigger,
    /// Fraction of remaining excess cash to trap while triggered, in `(0, 1]`.
    /// Defaults to `1.0`.
    #[serde(default = "default_one")]
    pub trap_fraction: f64,
}

impl CashTrapSpec {
    /// Validate the cash-trap specification on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error for a `trap_fraction` outside `(0, 1]` or an
    /// invalid trigger.
    pub fn validate(&self) -> Result<()> {
        if !self.trap_fraction.is_finite() || self.trap_fraction <= 0.0 || self.trap_fraction > 1.0
        {
            return Err(Error::build(format!(
                "CashTrapSpec: `trap_fraction` must be in (0, 1], got {}",
                self.trap_fraction
            )));
        }
        match &self.trigger {
            CashTrapTrigger::MinPaidDscr {
                cash_measure,
                threshold,
            } => {
                if cash_measure.trim().is_empty() {
                    return Err(Error::build(
                        "CashTrapSpec: `cash_measure` must name a node or formula.",
                    ));
                }
                if !threshold.is_finite() || *threshold <= 0.0 {
                    return Err(Error::build(format!(
                        "CashTrapSpec: `threshold` must be positive and finite, got {threshold}"
                    )));
                }
            }
            CashTrapTrigger::Expression { condition } => {
                if condition.trim().is_empty() {
                    return Err(Error::build(
                        "CashTrapSpec: `condition` must name a Boolean node or formula.",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Multi-period waterfall reserve account (for example a DSRA or cash-trap account).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReserveSpec {
    /// Unique non-empty reserve account identifier (for example `"dsra"`).
    pub id: String,
    /// Opening balance carried into the first period of the model (non-negative).
    pub opening_balance: finstack_quant_core::money::Money,
    /// Target balance rule evaluated each period at the `Reserve` rung.
    pub target: ReserveTargetSpec,
    /// Allow drawing this reserve to cover scheduled debt service (`Fees`,
    /// `Interest`, `Amortization`) before shortfalls or revolver draws occur.
    /// Defaults to `true`.
    #[serde(default = "default_true")]
    pub allow_debt_service_draw: bool,
    /// Release balance above `target` back into waterfall cash when no cash
    /// trap is active. Defaults to `true`.
    #[serde(default = "default_true")]
    pub release_excess: bool,
    /// Optional inline cash-trap trigger trapping excess cash into this account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_trap: Option<CashTrapSpec>,
    /// Optional facilities to sweep trapped cash into instead of retaining it
    /// in the reserve balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweep_trapped_to: Option<FacilitySelection>,
    /// What a loan repaid from trapped cash costs. The premium comes out of the
    /// trapped cash. Required when an elected term loan has a call schedule and
    /// invalid without `sweep_trapped_to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweep_trapped_price: Option<PrepaymentPrice>,
}

impl ReserveSpec {
    /// The prepayment made from trapped cash, when one is elected.
    pub(crate) fn terms(&self) -> Option<PrepaymentTerms<'_>> {
        self.sweep_trapped_to
            .as_ref()
            .map(|facilities| PrepaymentTerms {
                facilities,
                price: self.sweep_trapped_price,
            })
    }

    /// Validate the reserve account specification on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error for an empty id, negative opening balance or fixed
    /// target, invalid target expression, invalid cash trap, or invalid sweep
    /// facility selection.
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(Error::build(
                "ReserveSpec: `id` must be a non-empty reserve identifier.",
            ));
        }
        if self.opening_balance.amount_decimal() < rust_decimal::Decimal::ZERO {
            return Err(Error::build(format!(
                "ReserveSpec '{}': `opening_balance` must be non-negative, got {}",
                self.id, self.opening_balance
            )));
        }
        match &self.target {
            ReserveTargetSpec::Fixed { amount } => {
                if amount.amount_decimal() < rust_decimal::Decimal::ZERO {
                    return Err(Error::build(format!(
                        "ReserveSpec '{}': fixed target must be non-negative, got {amount}",
                        self.id
                    )));
                }
                if amount.currency() != self.opening_balance.currency() {
                    return Err(Error::CurrencyMismatch(
                        self.opening_balance.currency(),
                        amount.currency(),
                    ));
                }
            }
            ReserveTargetSpec::Expression { expression } => {
                if expression.trim().is_empty() {
                    return Err(Error::build(format!(
                        "ReserveSpec '{}': target `expression` must be non-empty.",
                        self.id
                    )));
                }
            }
            ReserveTargetSpec::MonthsOfDebtService { .. } => {}
        }
        if let Some(trap) = &self.cash_trap {
            trap.validate()?;
        }
        if let Some(facs) = &self.sweep_trapped_to {
            facs.validate("reserves.sweep_trapped_to")?;
        } else if self.sweep_trapped_price.is_some() {
            return Err(Error::build(format!(
                "ReserveSpec '{}': `sweep_trapped_price` requires `sweep_trapped_to`.",
                self.id
            )));
        }
        Ok(())
    }
}

/// Conditional gate controlling whether residual cash may be distributed to equity.
///
/// In each period with residual cash after the payment stack, `condition` is
/// evaluated as a strict Boolean expression (truthiness is never inferred).
/// When `true`, residual cash flows to `Equity`; when `false`, distributions
/// are blocked and residual cash is either swept to `trap_sweep_facilities`
/// (if set) or retained on the balance sheet in `retained_cash`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributionGateSpec {
    /// Strict Boolean DSL expression (e.g., `"lag(dscr, 1) >= 1.25"`).
    /// May not depend on a same-period `cs` component.
    pub condition: String,
    /// Optional facilities to sweep trapped cash into when the gate is closed.
    /// When `None`, trapped cash stays in `retained_cash`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trap_sweep_facilities: Option<FacilitySelection>,
    /// What a loan repaid from blocked cash costs. The premium comes out of the
    /// blocked cash. Required when an elected term loan has a call schedule and
    /// invalid without `trap_sweep_facilities`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trap_sweep_price: Option<PrepaymentPrice>,
}

impl DistributionGateSpec {
    /// The prepayment made from trapped cash, when one is elected.
    pub(crate) fn terms(&self) -> Option<PrepaymentTerms<'_>> {
        self.trap_sweep_facilities
            .as_ref()
            .map(|facilities| PrepaymentTerms {
                facilities,
                price: self.trap_sweep_price,
            })
    }

    /// Validate the distribution gate on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when `condition` is empty,
    /// `trap_sweep_facilities` is invalid, or `trap_sweep_price` is set
    /// without them.
    pub fn validate(&self) -> Result<()> {
        if self.condition.trim().is_empty() {
            return Err(Error::build(
                "DistributionGateSpec: `condition` must name a Boolean node or formula.",
            ));
        }
        if let Some(facilities) = &self.trap_sweep_facilities {
            facilities.validate("distribution_gate.trap_sweep_facilities")?;
        } else if self.trap_sweep_price.is_some() {
            return Err(Error::build(
                "DistributionGateSpec: `trap_sweep_price` requires `trap_sweep_facilities`.",
            ));
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

/// Dynamic revolving-credit liquidity plug for the waterfall.
///
/// In forecast periods, `auto_draw` draws listed revolvers (in order, up to
/// each facility's period-close undrawn commitment) whenever pre-debt-service
/// cash is below scheduled debt service plus `minimum_cash_node`. Excess cash
/// above `minimum_cash_node` automatically repays drawn balances on listed
/// revolvers ahead of other prepayments when `auto_repay` is enabled. Actual
/// periods are never modified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevolverLiquiditySpec {
    /// Non-empty, unique list of revolving-credit facility IDs in draw order.
    #[schemars(length(min = 1))]
    pub facility_ids: Vec<String>,
    /// Automatically draw available commitment to cover operating shortfalls,
    /// scheduled debt service, and `minimum_cash_node`. Defaults to `true`.
    #[serde(default = "default_true")]
    pub auto_draw: bool,
    /// Automatically repay drawn balances on `facility_ids` from excess cash
    /// above `minimum_cash_node`. Defaults to `true`.
    #[serde(default = "default_true")]
    pub auto_repay: bool,
}

impl RevolverLiquiditySpec {
    /// Validate the liquidity plug specification on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when `facility_ids` is empty or contains blank
    /// or repeated IDs, or when both `auto_draw` and `auto_repay` are false.
    pub fn validate(&self) -> Result<()> {
        if self.facility_ids.is_empty() {
            return Err(Error::build(
                "RevolverLiquiditySpec: `facility_ids` must name at least one revolving credit \
                 facility.",
            ));
        }
        if !self.auto_draw && !self.auto_repay {
            return Err(Error::build(
                "RevolverLiquiditySpec: at least one of `auto_draw` or `auto_repay` must be true.",
            ));
        }
        let mut seen = HashSet::new();
        for id in &self.facility_ids {
            if id.trim().is_empty() || !seen.insert(id.as_str()) {
                return Err(Error::build(format!(
                    "RevolverLiquiditySpec: `facility_ids` lists an empty or repeated facility id \
                     '{id}'."
                )));
            }
        }
        Ok(())
    }
}

/// Excess Cash Flow (ECF) sweep specification.
///
/// The agreement's formula is elected in full: a cash measure, each
/// deduction and each credit. Nothing is deducted automatically.
///
/// ```text
/// ECF     = cash_measure - Σ deductions + Σ credits
/// request = sweep_fraction × ECF   when ECF is positive, otherwise zero
/// ```
///
/// The request is principal, paid from the cash the earlier priorities left, up
/// to the eligible principal net of reserves. `price` elects whether a call
/// premium is paid on top. It is sized, paid and applied
/// to principal in the same reporting period.
///
/// # References
///
/// - Fixed-income and leverage context: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EcfSweepSpec {
    /// Formula or node for the agreement's cash measure before deductions
    /// (for example `ebitda`), in the waterfall currency. Signed and finite.
    /// It may not depend on a same-period `cs` component.
    pub cash_measure: String,

    /// Amounts subtracted from the cash measure, each elected explicitly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deductions: Vec<EcfTerm>,

    /// Amounts added to the cash measure, each elected explicitly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<EcfTerm>,

    /// Fraction of positive ECF to sweep: a decimal in `[0, 1]` (0.5 for 50%).
    pub sweep_fraction: f64,

    /// The facilities the sweep may repay.
    pub facilities: FacilitySelection,

    /// What a repaid loan costs. Required when an elected term loan has a call
    /// schedule; a loan without one, and a revolver, is repaid at par either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<PrepaymentPrice>,

    /// Days from the close of the measured period to the date the sweep is
    /// due. When set, the amount measured in a period is a dated obligation:
    /// it is paid in the period that contains its due date, and what cash or
    /// eligible principal cannot pay is carried as arrears and paid first at
    /// the next sweep. `0` is due at the close of the measured period. When
    /// omitted the sweep is paid in the period it is measured and an unpaid
    /// amount is reported, not carried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_lag_days: Option<u32>,

    /// Optional metric-driven step-down schedule (for example 50% sweep
    /// stepping down to 25% at 4.0x leverage and 0% at 3.5x). When set, the
    /// matching tier's fraction overrides `sweep_fraction`; values above
    /// every tier keep `sweep_fraction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_down: Option<EcfStepDownSpec>,
}

impl EcfSweepSpec {
    pub(crate) fn terms(&self) -> PrepaymentTerms<'_> {
        PrepaymentTerms {
            facilities: &self.facilities,
            price: self.price,
        }
    }

    /// Validate the sweep on its own.
    ///
    /// `sweep_fraction` must be a finite decimal fraction in `[0.0, 1.0]`
    /// (`0.5` sweeps half of excess cash flow), the cash measure and every
    /// input term must name an expression, any `step_down` schedule must be
    /// valid, and a named facility list must be non-empty and free of repeats.
    /// [`WaterfallSpec::validate`] calls this and additionally requires the
    /// `Sweep` priority.
    ///
    /// # Errors
    ///
    /// Returns a build error for a fraction outside `[0.0, 1.0]` or not
    /// finite, an empty expression, an invalid step-down schedule, or an
    /// invalid facility list.
    pub fn validate(&self) -> Result<()> {
        if !(0.0..=1.0).contains(&self.sweep_fraction) {
            return Err(Error::build(format!(
                "EcfSweepSpec: `sweep_fraction` must be in [0.0, 1.0], got {}",
                self.sweep_fraction
            )));
        }
        if self
            .expressions()
            .any(|expression| expression.trim().is_empty())
        {
            return Err(Error::build(
                "EcfSweepSpec: the cash measure and every input term must name a node or formula.",
            ));
        }
        if let Some(step_down) = &self.step_down {
            step_down.validate()?;
        }
        self.facilities.validate("ecf_sweep")
    }

    /// The model expressions the sweep reads: the cash measure, every input
    /// deduction and credit, and any step-down metric.
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.cash_measure.as_str())
            .chain(
                self.deductions
                    .iter()
                    .chain(&self.credits)
                    .filter_map(|term| match term {
                        EcfTerm::Input { expression } => Some(expression.as_str()),
                        _ => None,
                    }),
            )
            .chain(self.step_down.iter().filter_map(|spec| {
                if !spec.metric.trim().is_empty() {
                    Some(spec.metric.as_str())
                } else {
                    spec.pre_sweep_leverage
                        .as_ref()
                        .map(|psl| psl.denominator.as_str())
                }
            }))
    }
}

impl WaterfallSpec {
    /// Every prepayment the waterfall configures: its name in the
    /// specification, its eligible facilities and its price.
    pub(crate) fn prepayments(&self) -> Vec<(&'static str, PrepaymentTerms<'_>)> {
        let mut prepayments = Vec::new();
        if let Some(spec) = &self.mandatory_prepayment {
            prepayments.push(("mandatory_prepayment", spec.terms()));
        }
        if let Some(spec) = &self.voluntary_prepayment {
            prepayments.push(("voluntary_prepayment", spec.terms()));
        }
        if let Some(spec) = &self.ecf_sweep {
            prepayments.push(("ecf_sweep", spec.terms()));
        }
        if let Some(terms) = self
            .distribution_gate
            .as_ref()
            .and_then(DistributionGateSpec::terms)
        {
            prepayments.push(("distribution_gate.trap_sweep_facilities", terms));
        }
        for terms in self.reserves.iter().filter_map(ReserveSpec::terms) {
            prepayments.push(("reserves.sweep_trapped_to", terms));
        }
        for sweep in &self.proceeds_sweeps {
            prepayments.push(("proceeds_sweeps", sweep.terms()));
        }
        prepayments
    }

    /// Every model expression that sizes a waterfall amount, with the name
    /// of the setting that holds it.
    pub(crate) fn sizing_expressions(&self) -> Vec<(&'static str, &str)> {
        let mut expressions = vec![("available_cash_node", self.available_cash_node.as_str())];
        if let Some(min_cash) = &self.minimum_cash_node {
            expressions.push(("minimum_cash_node", min_cash.as_str()));
        }
        if let Some(spec) = &self.mandatory_prepayment {
            expressions.push(("mandatory_prepayment.amount", spec.amount.as_str()));
        }
        if let Some(spec) = &self.voluntary_prepayment {
            expressions.push(("voluntary_prepayment.amount", spec.amount.as_str()));
        }
        if let Some(spec) = &self.ecf_sweep {
            expressions.extend(spec.expressions().map(|text| ("ecf_sweep", text)));
        }
        // The election is decided before the period's cash is allocated, so
        // its metric is an input of the stage like the pool and the sizing.
        if let Some(spec) = &self.pik_toggle {
            expressions.push((
                "pik_toggle.liquidity_metric",
                spec.liquidity_metric.as_str(),
            ));
        }
        if let Some(gate) = &self.distribution_gate {
            expressions.push(("distribution_gate.condition", gate.condition.as_str()));
        }
        for reserve in &self.reserves {
            if let ReserveTargetSpec::Expression { expression } = &reserve.target {
                expressions.push(("reserves.target.expression", expression.as_str()));
            }
            if let Some(trap) = &reserve.cash_trap {
                match &trap.trigger {
                    CashTrapTrigger::MinPaidDscr { cash_measure, .. } => {
                        expressions.push((
                            "reserves.cash_trap.trigger.cash_measure",
                            cash_measure.as_str(),
                        ));
                    }
                    CashTrapTrigger::Expression { condition } => {
                        expressions
                            .push(("reserves.cash_trap.trigger.condition", condition.as_str()));
                    }
                }
            }
        }
        for sweep in &self.proceeds_sweeps {
            expressions.push((
                "proceeds_sweeps.proceeds_expression",
                sweep.proceeds_expression.as_str(),
            ));
            if let Some(reinv) = &sweep.reinvestment_expression {
                expressions.push(("proceeds_sweeps.reinvestment_expression", reinv.as_str()));
            }
        }
        expressions
    }
}

/// Statement-level event-driven mandatory proceeds sweep specification.
///
/// Evaluated at [`PaymentPriority::MandatoryPrepayment`] alongside (or instead
/// of) [`WaterfallSpec::mandatory_prepayment`]. Reads `proceeds_expression`
/// (and optional `reinvestment_expression`) per period and applies [`rule`](Self::rule)
/// (`de_minimis_threshold`, `sweep_fraction`, `reinvestment_window_days`).
/// When `rule.reinvestment_window_days` is set, un-reinvested proceeds become
/// dated obligations due `close + window_days`, paid in the period containing
/// their due date with unpaid arrears carried forward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementProceedsSweepSpec {
    /// Contractual proceeds sweep rule (source, sweep fraction, optional
    /// de-minimis threshold, optional reinvestment window, optional order).
    pub rule: finstack_quant_valuations::instruments::fixed_income::loan_terms::ProceedsSweepRule,
    /// Pre-waterfall node or formula yielding non-negative net proceeds for
    /// the period in the waterfall currency (zero in periods with no event).
    pub proceeds_expression: String,
    /// Optional pre-waterfall node or formula yielding the reinvested portion
    /// of proceeds in the waterfall currency (`0 <= reinvested <= proceeds`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinvestment_expression: Option<String>,
    /// Eligible borrowing facilities that receive the mandatory prepayment.
    pub facilities: FacilitySelection,
    /// What a repaid loan costs. Required when an elected term loan has a call
    /// schedule; a loan without one, and a revolver, is repaid at par either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<PrepaymentPrice>,
}

impl StatementProceedsSweepSpec {
    pub(crate) fn terms(&self) -> PrepaymentTerms<'_> {
        PrepaymentTerms {
            facilities: &self.facilities,
            price: self.price,
        }
    }

    /// Validate this proceeds sweep specification on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error when `rule` is invalid, `proceeds_expression` is
    /// empty, `reinvestment_expression` is `Some("")`, or `facilities` is
    /// invalid.
    pub fn validate(&self) -> Result<()> {
        self.rule
            .validate(None)
            .map_err(|err| Error::build(format!("StatementProceedsSweepSpec: {err}")))?;
        if self.proceeds_expression.trim().is_empty() {
            return Err(Error::build(
                "StatementProceedsSweepSpec: `proceeds_expression` must name a node or formula.",
            ));
        }
        if let Some(reinv) = &self.reinvestment_expression
            && reinv.trim().is_empty()
        {
            return Err(Error::build(
                "StatementProceedsSweepSpec: `reinvestment_expression` must be non-empty when set.",
            ));
        }
        self.facilities.validate("proceeds_sweeps")
    }
}

/// PIK toggle: the modeled exercise of a borrower's PIK election.
///
/// In each forecast period the liquidity metric is compared with the
/// threshold. A metric below the threshold requests PIK and a metric at or
/// above it requests the loan's base coupon terms. The request takes effect
/// at the start of each listed loan's next coupon period after the period
/// close, never on a coupon already running, and is applied through the
/// loan's own coupon terms: the elected share of each covered coupon is zero
/// cash and capitalizes once, on the coupon date. Overdue cash interest and
/// fees stay cash claims and are never capitalized by an election.
///
/// Actual periods are not exercised: record a historical election on the
/// loan itself (`covenants.pik_toggles`).
///
/// The threshold is in the units of `liquidity_metric`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PikToggleSpec {
    /// Node reference or formula for the liquidity metric (for example
    /// `"cash_balance"` or `"ebitda / interest_expense"`). It must evaluate to
    /// a finite number in every forecast period.
    pub liquidity_metric: String,

    /// Finite threshold in the metric's units: a metric below it requests
    /// PIK, a metric at or above it requests the base coupon terms.
    pub threshold: f64,

    /// The loans authorized to elect PIK, one entry each. Must not be empty.
    #[schemars(length(min = 1))]
    pub elections: Vec<PikElectionSpec>,
}

/// One loan's PIK authorization under a [`PikToggleSpec`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PikElectionSpec {
    /// Term loan authorized to elect PIK.
    pub instrument_id: String,

    /// Share of each elected coupon that capitalizes, a decimal in `(0, 1]`
    /// (`0.4` capitalizes 40% and pays 60% in cash; `1` is full PIK).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub pik_fraction: rust_decimal::Decimal,

    /// Days of notice an election needs: it takes effect at the first coupon
    /// period that starts at least this many days after the close of the
    /// period that observed the metric. `0` is the next coupon period.
    #[serde(default)]
    pub notice_days: u32,

    /// Minimum number of consecutive coupon periods a PIK election lasts,
    /// counting the first elected period. With `0` a request for cash before
    /// the election starts withdraws it; with `1` an election, once made,
    /// covers its first coupon period.
    #[serde(default)]
    pub min_coupon_periods: usize,

    /// Optional interest-rate margin step-up in basis points applied while the
    /// PIK election is active (for example `75` for +75 bp during PIK, stepped
    /// back down when reverting to cash). Defaults to `0`.
    #[serde(
        default,
        skip_serializing_if = "rust_decimal::Decimal::is_zero",
        with = "finstack_quant_core::wire::decimal"
    )]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub pik_margin_step_bp: rust_decimal::Decimal,
}

impl PikToggleSpec {
    /// Validate the toggle on its own.
    ///
    /// [`WaterfallSpec::validate`] calls this for a configured `pik_toggle`.
    ///
    /// # Errors
    ///
    /// Returns a build error when the threshold is not finite, the metric is
    /// empty, no election is listed, a loan is listed twice or with an empty
    /// id, or a `pik_fraction` is outside `(0, 1]`.
    pub fn validate(&self) -> Result<()> {
        if !self.threshold.is_finite() {
            return Err(Error::build(format!(
                "PikToggleSpec: `threshold` must be finite, got {}",
                self.threshold
            )));
        }
        if self.liquidity_metric.trim().is_empty() {
            return Err(Error::build(
                "PikToggleSpec: `liquidity_metric` must name a node or formula",
            ));
        }
        if self.elections.is_empty() {
            return Err(Error::build(
                "PikToggleSpec: `elections` must list each loan authorized to elect PIK; an \
                 election is never implied for every instrument.",
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for election in &self.elections {
            if election.instrument_id.trim().is_empty() {
                return Err(Error::build(
                    "PikToggleSpec: an election has an empty `instrument_id`",
                ));
            }
            if !seen.insert(election.instrument_id.as_str()) {
                return Err(Error::build(format!(
                    "PikToggleSpec: `elections` lists '{}' more than once",
                    election.instrument_id
                )));
            }
            if election.pik_fraction <= rust_decimal::Decimal::ZERO
                || election.pik_fraction > rust_decimal::Decimal::ONE
            {
                return Err(Error::build(format!(
                    "PikToggleSpec: `pik_fraction` for '{}' must be in (0, 1], got {}",
                    election.instrument_id, election.pik_fraction
                )));
            }
            if election.pik_margin_step_bp < rust_decimal::Decimal::ZERO {
                return Err(Error::build(format!(
                    "PikToggleSpec: `pik_margin_step_bp` for '{}' must be non-negative, got {}",
                    election.instrument_id, election.pik_margin_step_bp
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {

    /// Minimal valid spec for tests: a priority stack and a cash node.
    fn spec_with(priority: Vec<PaymentPriority>) -> WaterfallSpec {
        WaterfallSpec {
            priority_of_payments: priority,
            available_cash_node: "cash".into(),
            ecf_sweep: None,
            pik_toggle: None,
            ..WaterfallSpec::default()
        }
    }

    /// Minimal valid spec carrying an ECF sweep.
    fn spec_with_sweep(priority: Vec<PaymentPriority>, sweep: EcfSweepSpec) -> WaterfallSpec {
        WaterfallSpec {
            ecf_sweep: Some(sweep),
            ..spec_with(priority)
        }
    }
    use super::*;

    fn sweep_spec(fraction: f64) -> EcfSweepSpec {
        EcfSweepSpec {
            cash_measure: "ebitda".into(),
            deductions: vec![
                crate::capital_structure::EcfTerm::PaidCashInterest,
                crate::capital_structure::EcfTerm::PaidFees,
                crate::capital_structure::EcfTerm::PaidScheduledPrincipal,
            ],
            credits: Vec::new(),
            sweep_fraction: fraction,
            facilities: crate::capital_structure::FacilitySelection::AllEligible,
            payment_lag_days: None,
            step_down: None,
            price: None,
        }
    }

    fn sweep_priorities() -> Vec<PaymentPriority> {
        vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ]
    }

    #[test]
    fn validate_rejects_duplicate_priorities() {
        let spec = spec_with(vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Fees,
        ]);
        let err = spec.validate().expect_err("duplicates must be rejected");
        assert!(err.to_string().contains("duplicate"));
    }

    #[test]
    fn validate_rejects_sweep_fraction_outside_unit_interval() {
        for pct in [-0.1, 1.5] {
            let spec = spec_with_sweep(sweep_priorities(), sweep_spec(pct));
            let err = spec
                .validate()
                .expect_err("out-of-range sweep_fraction must be rejected");
            assert!(err.to_string().contains("sweep_fraction"));
        }
    }

    #[test]
    fn validate_requires_sweep_priority_when_ecf_is_configured() {
        for pct in [0.0, 0.5] {
            let spec = spec_with_sweep(default_priority_of_payments(), sweep_spec(pct));
            let err = spec
                .validate()
                .expect_err("configured ECF without the Sweep priority must be rejected");
            assert!(err.to_string().contains("requires the `Sweep`"));
        }
    }

    #[test]
    fn validate_requires_ecf_config_for_sweep_priority() {
        let spec = spec_with(sweep_priorities());
        let err = spec
            .validate()
            .expect_err("the Sweep priority without ECF config must be rejected");
        assert!(err.to_string().contains("requires `ecf_sweep`"));
    }

    #[test]
    fn validate_rejects_prepayment_after_equity() {
        let spec = WaterfallSpec {
            priority_of_payments: vec![
                PaymentPriority::Amortization,
                PaymentPriority::Fees,
                PaymentPriority::Interest,
                PaymentPriority::Equity,
                PaymentPriority::MandatoryPrepayment,
            ],
            mandatory_prepayment: Some(crate::capital_structure::PrepaymentSpec {
                amount: "mandatory".into(),
                facilities: crate::capital_structure::FacilitySelection::AllEligible,
                price: None,
            }),
            ..spec_with(default_priority_of_payments())
        };
        // A prepayment after Equity means Equity is not last, which the
        // "Equity must be the last entry" rule rejects.
        let err = spec
            .validate()
            .expect_err("prepayment after equity must be rejected");
        assert!(err.to_string().contains("must be the last entry"));
    }

    fn pik(elections: Vec<PikElectionSpec>) -> PikToggleSpec {
        PikToggleSpec {
            liquidity_metric: "liquidity".into(),
            threshold: 100.0,
            elections,
        }
    }

    fn election(id: &str, fraction: rust_decimal::Decimal) -> PikElectionSpec {
        PikElectionSpec {
            instrument_id: id.into(),
            pik_fraction: fraction,
            min_coupon_periods: 0,
            notice_days: 0,
            pik_margin_step_bp: rust_decimal::Decimal::ZERO,
        }
    }

    #[test]
    fn validate_rejects_a_toggle_without_elections() {
        let spec = WaterfallSpec {
            pik_toggle: Some(pik(Vec::new())),
            ..spec_with(default_priority_of_payments())
        };
        let err = spec
            .validate()
            .expect_err("an implied election must be rejected");
        assert!(err.to_string().contains("elections"));
    }

    /// The sweep and PIK rules run on the sub-specs alone, so a host can
    /// validate an `EcfSweepSpec` or `PikToggleSpec` without a waterfall.
    #[test]
    fn sub_specs_validate_standalone() {
        for pct in [-0.1, 1.5, f64::NAN] {
            let err = sweep_spec(pct)
                .validate()
                .expect_err("out-of-range sweep_fraction must be rejected");
            assert!(err.to_string().contains("sweep_fraction"), "{err}");
        }
        sweep_spec(0.0).validate().expect("zero sweep is valid");
        sweep_spec(1.0).validate().expect("full sweep is valid");

        use rust_decimal::Decimal;
        let err = pik(Vec::new())
            .validate()
            .expect_err("no election is rejected");
        assert!(err.to_string().contains("elections"), "{err}");
        pik(vec![election("TL-PIK", Decimal::new(4, 1))])
            .validate()
            .expect("an explicit election is valid");
        // The fraction is in (0, 1], a loan is listed once and the threshold
        // is finite.
        for fraction in [Decimal::ZERO, Decimal::new(-1, 1), Decimal::new(11, 1)] {
            let err = pik(vec![election("TL-PIK", fraction)])
                .validate()
                .expect_err("fraction outside (0, 1]");
            assert!(err.to_string().contains("pik_fraction"), "{err}");
        }
        let err = pik(vec![
            election("TL-PIK", Decimal::ONE),
            election("TL-PIK", Decimal::ONE),
        ])
        .validate()
        .expect_err("a loan listed twice");
        assert!(err.to_string().contains("more than once"), "{err}");
        for threshold in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spec = pik(vec![election("TL-PIK", Decimal::ONE)]);
            spec.threshold = threshold;
            let err = spec.validate().expect_err("non-finite threshold");
            assert!(err.to_string().contains("threshold"), "{err}");
        }
    }

    #[test]
    fn validate_rejects_available_cash_that_deducts_cs_debt_service() {
        let spec = WaterfallSpec {
            available_cash_node: "ebitda - cs.interest_expense_cash.total".into(),
            ..spec_with(default_priority_of_payments())
        };
        let err = spec
            .validate()
            .expect_err("deducting cs debt service from available cash must be rejected");
        assert!(
            err.to_string().contains("before debt service"),
            "error must name the pre-debt-service contract: {err}"
        );
    }

    #[test]
    fn the_pool_may_not_reach_a_same_period_cs_output_through_any_chain() {
        use crate::types::{NodeId, NodeSpec, NodeType};
        let node = |id: &str, formula: &str| {
            (
                NodeId::new(id),
                NodeSpec::new(id, NodeType::Calculated).with_formula(formula),
            )
        };
        let mut masked = NodeSpec::new("masked", NodeType::Calculated).with_formula("ebitda");
        masked.where_text = Some("cs.debt_balance.total > 0 * cs.debt_balance.total".into());
        let nodes: indexmap::IndexMap<NodeId, NodeSpec> = [
            node("cash", "ebitda - capex"),
            node("direct", "ebitda - cs.principal_payment.total"),
            node("alias", "net_cash"),
            node("net_cash", "ebitda - interest_paid"),
            node("interest_paid", "cs.interest_expense_cash.total"),
            node("accrual", "ebitda - cs.accrued_interest.total"),
            node("lagged", "ebitda - lag(cs.debt_balance.total, 1)"),
            (NodeId::new("masked"), masked),
        ]
        .into_iter()
        .collect();

        // A pool with no capital dependence, and one that reads a prior period.
        for pool in ["cash", "lagged", "ebitda - capex"] {
            reject_pool_output_dependence(&nodes, "available_cash_node", pool).expect(pool);
        }
        // Direct, aliased, masked and inline dependence, on any component.
        for (pool, component) in [
            ("direct", "cs.principal_payment.total"),
            ("alias", "cs.interest_expense_cash.total"),
            ("accrual", "cs.accrued_interest.total"),
            ("masked", "cs.debt_balance.total"),
            ("ebitda - cs.fees.total", "cs.fees.total"),
        ] {
            let error = reject_pool_output_dependence(&nodes, "available_cash_node", pool)
                .expect_err(pool)
                .to_string();
            assert!(error.contains(component), "{pool}: {error}");
        }
        // The chain that reaches the output is named.
        let error = reject_pool_output_dependence(&nodes, "available_cash_node", "alias")
            .expect_err("alias")
            .to_string();
        assert!(
            error.contains("alias -> net_cash -> interest_paid"),
            "{error}"
        );
    }

    #[test]
    fn validate_accepts_explicit_sweep_with_ecf_config() {
        for pct in [0.0, 0.5] {
            assert!(
                spec_with_sweep(sweep_priorities(), sweep_spec(pct))
                    .validate()
                    .is_ok()
            );
        }
    }

    #[test]
    fn validate_rejects_mandatory_prepayment_without_node() {
        let spec = spec_with(vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::MandatoryPrepayment,
            PaymentPriority::Equity,
        ]);
        let err = spec
            .validate()
            .expect_err("MandatoryPrepayment requires mandatory_prepayment");
        assert!(err.to_string().contains("mandatory_prepayment"));
    }

    #[test]
    fn validate_rejects_duplicate_payment_class_id() {
        let spec = WaterfallSpec {
            payment_classes: vec![
                PaymentClassSpec {
                    id: "1L".into(),
                    rank: 0,
                    instrument_ids: vec!["A".into()],
                },
                PaymentClassSpec {
                    id: "1L".into(),
                    rank: 1,
                    instrument_ids: vec!["B".into()],
                },
            ],
            ..spec_with(default_priority_of_payments())
        };
        let err = spec
            .validate()
            .expect_err("duplicate class ids must be rejected");
        assert!(err.to_string().contains("duplicate payment class id"));
    }
    #[test]
    fn pik_elections_are_required_on_the_wire_and_checked_when_validated() {
        for value in [
            serde_json::json!({"liquidity_metric":"cash","threshold":1.0}),
            serde_json::json!({"liquidity_metric":"cash","threshold":1.0,"elections":null}),
            // The retired shape is not read.
            serde_json::json!({"liquidity_metric":"cash","threshold":1.0,"target_instrument_ids":["TL"]}),
            // A threshold the wire cannot state as a finite number.
            serde_json::json!({"liquidity_metric":"cash","threshold":"nan","elections":[]}),
            serde_json::json!({"liquidity_metric":"cash","threshold":null,"elections":[]}),
        ] {
            assert!(serde_json::from_value::<PikToggleSpec>(value).is_err());
        }
        let mut value =
            serde_json::json!({"liquidity_metric":"cash","threshold":1.0,"elections":[]});
        assert!(
            serde_json::from_value::<PikToggleSpec>(value.clone())
                .expect("vector parses")
                .validate()
                .is_err()
        );
        value["elections"] = serde_json::json!([{"instrument_id":"TL","pik_fraction":"0.4"}]);
        let spec: PikToggleSpec = serde_json::from_value(value.clone()).expect("explicit election");
        spec.validate().expect("valid election");
        assert_eq!(spec.elections[0].min_coupon_periods, 0);
        assert_eq!(
            serde_json::to_value(&spec).expect("serialize")["elections"][0]["pik_fraction"],
            serde_json::json!("0.4")
        );
        // An unknown field of an election is rejected.
        value["elections"][0]["min_periods_in_pik"] = serde_json::json!(2);
        assert!(serde_json::from_value::<PikToggleSpec>(value).is_err());
    }
}
