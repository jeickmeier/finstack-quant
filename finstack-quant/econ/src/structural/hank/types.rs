//! Inputs and paths for [`crate::hank()`]. Rates are per-period net decimals. Balance
//! sheets report end-of-date stocks while household state shares refer to the start of
//! the date.

use crate::HouseholdSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One-period nominal policy rate rule, in deviations from the steady real rate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankRule {
    /// Nonnegative response to current decimal inflation before smoothing.
    pub inflation: f64,
    /// Nonnegative response to the log output gap before smoothing.
    pub output: f64,
    /// Weight on the last nominal rate in [0,1).
    pub smoothing: f64,
    /// Optional lower limit on the net nominal rate, above −1 and at most the steady rate.
    pub floor: Option<f64>,
}

/// Bank balance sheet, loan pricing and investment demand.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankBank {
    /// Steady loans divided by net worth, strictly above one.
    pub leverage: f64,
    /// Positive steady loan spread over the deposit rate in decimal units.
    pub spread: f64,
    /// Nonnegative elasticity of the loan spread to end-of-date leverage.
    pub sensitivity: f64,
    /// Positive semi-elasticity of desired financed capital to its net loan rate.
    pub duration: f64,
    /// Fraction of lagged excess net worth paid out each date, in `[0, 1]`.
    pub payout: f64,
}

/// Deterministic news known at date zero. Omitted amounts are zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HankShock {
    /// Additive net nominal interest rate shock after smoothing, before the floor.
    pub monetary: f64,
    /// Additive Phillips curve cost shock in decimal inflation.
    pub cost: f64,
    /// Nonnegative goods purchases financed by a uniform household tax.
    pub purchases: f64,
    /// Fraction of inherited loan principal written off and credited to the firm, in `[0, 1]`.
    pub default: f64,
    /// Additive change to the transition probability from state zero to one. Use zero
    /// unless there are exactly two income states.
    pub finding: f64,
    /// Additive change to the transition probability from state one to zero. Use zero
    /// unless there are exactly two income states.
    pub separation: f64,
}

fn tolerance() -> f64 {
    1e-9
}
fn iterations() -> usize {
    40
}

/// Joint perfect-foresight path with a one-asset Markov household sector.
///
/// [`crate::hank()`] treats the entire shock path as known before the first decision.
/// Include zero-shock periods to observe adjustment after the disturbances. Each rule
/// starts with the same household distribution and bank equity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankSpec {
    /// Stationary income process and household preferences. Supply a fixed real
    /// rate yielding positive aggregate savings. Omit household market, search,
    /// sequence inputs, curvature step and shocks. Set the household horizon to zero.
    /// The household step controls central log-output differences, default 1e-5.
    pub household: HouseholdSpec,
    /// Positive coefficient on the log output gap in the forward Phillips curve.
    pub slope: f64,
    /// Stationary leverage, pricing, payout and firm demand parameters shared by both
    /// policy paths.
    pub bank: HankBank,
    /// Monetary rule applied to every date of the baseline experiment.
    pub rule: HankRule,
    /// Optional alternative rule, solved again with the identical stationary economy and news.
    pub counterfactual: Option<HankRule>,
    /// One row per period starting at date zero. Supply at least one row and
    /// include any desired recovery periods with zero disturbances.
    pub shocks: Vec<HankShock>,
    /// Absolute equilibrium residual tolerance in (0, 1), applied separately to each
    /// rule. Defaults to 1e-9.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Positive Newton update limit for each rule independently. Defaults to 40.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}

/// Equilibrium levels and flows at one date. All rates are net decimal rates.
///
/// The current default applies to inherited principal. New deposit and loan quotes
/// apply between this date and the next. Compare the shadow and nominal rates to see
/// the effect of the policy floor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankPeriod {
    /// Zero-based position in the announced sequence of shock rows.
    pub date: usize,
    /// Real production per person at this date, in consumption goods.
    pub output: f64,
    /// Log deviation of output from steady production.
    pub gap: f64,
    /// Current inflation, with zero inflation immediately after the horizon.
    pub inflation: f64,
    /// Unconstrained policy rate before applying the floor.
    pub shadow_rate: f64,
    /// Nominal policy rate between this date and the next.
    pub nominal_rate: f64,
    /// Real deposit return from this date to the next, via the gross Fisher equation.
    pub real_rate: f64,
    /// Loan rate quoted today, before any next-date write-down.
    pub loan_rate: f64,
    /// New loan rate less new real deposit rate.
    pub spread: f64,
    /// Real pay per unit of idiosyncratic household efficiency.
    pub wage: f64,
    /// Corporate net distribution to household owners, negative for a capital call.
    pub profits: f64,
    /// Bank distribution to household owners, negative for a capital call.
    pub dividends: f64,
    /// Per-person net distribution after government purchases.
    pub transfer: f64,
    /// Real loan balance per person after new financing, also the end-of-date capital
    /// stock.
    pub loans: f64,
    /// Current capital formation, equal to the change in the stock of financed capital.
    pub investment: f64,
    /// End-of-period bank equity after coupon income, defaults and distributions.
    pub net_worth: f64,
    /// End-of-period loans divided by bank equity.
    pub leverage: f64,
    /// Household savings supplied to the bank at the end of the date.
    pub deposits: f64,
    /// Aggregate real household consumption.
    pub consumption: f64,
    /// Beginning-of-date population probabilities in income order.
    pub state_mass: Vec<f64>,
    /// Contributions to consumption by income state, in goods per total population.
    pub consumption_by_state: Vec<f64>,
    /// Beginning-of-date fraction of households at the lowest asset node.
    pub lower_mass: f64,
    /// Deposits plus net worth less loans.
    pub credit_error: f64,
    /// Output less consumption, public purchases and investment.
    pub goods_error: f64,
    /// Absolute discrepancy in the aggregate household budget.
    pub budget_error: f64,
    /// Absolute discrepancy in loan demand in real goods.
    pub loan_error: f64,
}

/// Equilibrium path under one monetary rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankPath {
    /// Rule applied to current inflation and log output deviations.
    pub rule: HankRule,
    /// Dated endogenous variables and clearing residuals.
    pub periods: Vec<HankPeriod>,
    /// Dates on which the nominal floor limits the policy rate.
    pub active_dates: Vec<usize>,
    /// Mass after the last transition, by income then asset node.
    pub terminal_distribution: Vec<Vec<f64>>,
    /// Largest absolute market, budget, loan-demand or mass discrepancy.
    pub max_error: f64,
    /// Newton updates accepted for this path.
    pub iterations: usize,
}

/// Common stationary calibration and fully re-solved policy paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HankFit {
    /// Real asset grid used for each rule.
    pub grid: Vec<f64>,
    /// Initial household mass by income and asset node.
    pub distribution: Vec<Vec<f64>>,
    /// Real output and consumption in the stationary economy.
    pub steady_output: f64,
    /// Stationary household deposits per person before the first shock.
    pub steady_deposits: f64,
    /// Stationary loans and corresponding productive capital.
    pub steady_loans: f64,
    /// Equity per person available to finance the initial loan book alongside
    /// deposits.
    pub steady_net_worth: f64,
    /// Baseline equilibrium with the supplied news.
    pub baseline: HankPath,
    /// Second equilibrium under identical news and the alternative rule. Absent when
    /// no comparison rule was supplied.
    pub counterfactual: Option<HankPath>,
}
