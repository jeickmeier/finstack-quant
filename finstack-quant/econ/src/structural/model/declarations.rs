use super::CompiledModel;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn one() -> f64 {
    1.
}
fn tolerance() -> f64 {
    1e-10
}
fn iterations() -> usize {
    100
}

/// Endogenous variable, including an unknown calibrated against a target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelVariable {
    /// Unique symbol, shared across all dated references.
    pub name: String,
    /// Starting level or supplied analytic steady state.
    pub initial: f64,
    /// Strict lower bound in levels, omitted for an unbounded domain.
    pub lower: Option<f64>,
    /// Strict upper bound in levels, omitted for an unbounded domain.
    pub upper: Option<f64>,
    /// Positive size of one normalized Newton step, default one.
    #[serde(default = "one")]
    pub scale: f64,
}
impl Default for ModelVariable {
    fn default() -> Self {
        Self {
            name: String::new(),
            initial: 0.,
            lower: None,
            upper: None,
            scale: 1.,
        }
    }
}

/// A fixed real parameter with optional open interval restrictions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelParameter {
    /// Unique parameter symbol.
    pub name: String,
    /// Finite value in the units used by the equations.
    pub value: f64,
    /// Strict lower bound, absent if unrestricted below.
    pub lower: Option<f64>,
    /// Strict upper bound, absent if unrestricted above.
    pub upper: Option<f64>,
}

/// Postfix scalar operations. Binary operators consume the left operand
/// followed by the right. A complete formula leaves exactly one value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelOp {
    /// Finite real constant.
    Constant(f64),
    /// Value of a declared parameter.
    Parameter(String),
    /// Endogenous variable at t−1.
    Lag(String),
    /// Endogenous variable at t.
    Current(String),
    /// Endogenous variable at t+1, evaluated at the supplied continuation.
    Lead(String),
    /// Innovation at t.
    Shock(String),
    /// Point on a named quadrature grid, scoped by Integrate.
    Point(String),
    /// Sum.
    Add,
    /// Left minus right.
    Sub,
    /// Product.
    Mul,
    /// Left divided by nonzero right.
    Div,
    /// Change sign.
    Neg,
    /// Natural logarithm of a positive argument.
    Log,
    /// Natural exponential.
    Exp,
    /// Raise the argument to a finite constant power.
    Pow(f64),
    /// Integrate the preceding expression on a declared probability grid.
    Integrate(String),
    /// Conditional expectation under a declared information set. The
    /// built-in "public" conditions on all supplied shocks and continuations.
    Expect(String),
}

/// A custom quadrature grid for laws, objectives and information costs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelGrid {
    /// Unique grid symbol.
    pub name: String,
    /// Finite, strictly increasing support.
    pub points: Vec<f64>,
    /// Positive probabilities summing to one, in point order.
    pub weights: Vec<f64>,
}

/// Conditional distribution of hidden innovations at a given information set.
/// Other innovations and all dated levels are conditioned on as supplied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelInformation {
    /// Unique information set, distinct from the built-in "public".
    pub name: String,
    /// Innovation symbols integrated out in each conditional expectation.
    pub hidden: Vec<String>,
    /// Joint shock realizations, one row per outcome in hidden symbol order.
    pub outcomes: Vec<Vec<f64>>,
    /// Positive conditional probabilities summing to one.
    pub weights: Vec<f64>,
}

/// Economic role of a residual, retained in the compiled equation metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    /// Generic equilibrium restriction.
    #[default]
    Identity,
    /// Shock or state transition.
    Process,
    /// Aggregate net supply minus demand.
    MarketClearing,
    /// Moment or target deviation identifying a calibrated unknown.
    Calibration,
    /// Private state transition or budget constraint.
    AgentLaw,
    /// Marginal objective condition.
    Optimality,
}

/// A labelled restriction with the convention residual equals zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelEquation {
    /// Unique diagnostic identifier across the model.
    pub label: String,
    /// Scalar postfix expression.
    pub residual: Vec<ModelOp>,
    /// Optional source reference such as a file and line or paper equation.
    pub source: Option<String>,
    /// Interpretation of the equality, default identity.
    #[serde(default)]
    pub role: ModelRole,
    /// Positive residual divisor for convergence checks, default one.
    #[serde(default = "one")]
    pub scale: f64,
}
impl Default for ModelEquation {
    fn default() -> Self {
        Self {
            label: String::new(),
            residual: Vec::new(),
            source: None,
            role: ModelRole::Identity,
            scale: 1.,
        }
    }
}

/// A reusable collection of equations with explicit assembly dependencies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelBlock {
    /// Unique block name.
    pub name: String,
    /// Other blocks that must precede this one. Defaults to none.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Residuals in declaration order within the block.
    pub equations: Vec<ModelEquation>,
}

/// Discounted flow objective or Lagrangian. Include multipliers in the
/// objective explicitly when constraints affect marginal incentives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelAgent {
    /// Agent label used as a prefix on generated optimality conditions.
    pub name: String,
    /// Endogenous symbols optimized by this agent.
    pub controls: Vec<String>,
    /// Flow payoff in postfix order.
    pub objective: Vec<ModelOp>,
    /// Optional flow information cost subtracted before differentiation.
    #[serde(default)]
    pub information_cost: Vec<ModelOp>,
    /// Discount factor in (0, 1], default one.
    #[serde(default = "one")]
    pub discount: f64,
    /// Information set for conditional marginal payoffs. Defaults to public.
    pub information: Option<String>,
    /// Additional constraints or laws of motion, default empty.
    #[serde(default)]
    pub laws: Vec<ModelEquation>,
}

/// Nonlinear root strategy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SteadySolver {
    /// Verify supplied levels without taking a numerical step.
    Analytic,
    /// Scaled Newton iteration with feasibility and descent backtracking.
    #[default]
    Newton,
    /// Scaled Powell dogleg with actual versus predicted reduction.
    TrustRegion,
}

/// A closed system of structural equations. Variable and shock order
/// fixes every derivative column. Observations and priors are separate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The cross-crate wire registry reserves ModelSpec for curve fitting.
#[schemars(rename = "StructuralModelSpec")]
pub struct ModelSpec {
    /// Endogenous axis, including calibrated unknowns.
    pub variables: Vec<ModelVariable>,
    /// Contemporaneous innovations in model units, default empty.
    #[serde(default)]
    pub shocks: Vec<String>,
    /// Fixed coefficients, default empty.
    #[serde(default)]
    pub parameters: Vec<ModelParameter>,
    /// Custom quadrature declarations, default empty.
    #[serde(default)]
    pub grids: Vec<ModelGrid>,
    /// Conditional information sets beyond public, default empty.
    #[serde(default)]
    pub information: Vec<ModelInformation>,
    /// Top-level restrictions in residual row order, default empty.
    #[serde(default)]
    pub equations: Vec<ModelEquation>,
    /// Additional equations in stable dependency order, default empty.
    #[serde(default)]
    pub blocks: Vec<ModelBlock>,
    /// Optimizing agents in declaration order, default empty.
    #[serde(default)]
    pub agents: Vec<ModelAgent>,
    /// Solution method, default scaled Newton.
    #[serde(default)]
    pub solver: SteadySolver,
    /// Positive maximum absolute scaled residual, default 1e−10.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Positive maximum numerical iterations, default 100.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}
impl Default for ModelSpec {
    fn default() -> Self {
        Self {
            variables: vec![],
            shocks: vec![],
            parameters: vec![],
            grids: vec![],
            information: vec![],
            equations: vec![],
            blocks: vec![],
            agents: vec![],
            solver: SteadySolver::Newton,
            tolerance: tolerance(),
            max_iterations: iterations(),
        }
    }
}
impl ModelSpec {
    /// Start an empty model. Add declarations in their desired axis order.
    pub fn builder() -> Self {
        Self::default()
    }
    /// Append an endogenous symbol.
    ///
    /// # Arguments
    ///
    /// * `variable` - Initial level, scale and feasibility bounds of the next unknown.
    #[must_use]
    pub fn variable(mut self, variable: ModelVariable) -> Self {
        self.variables.push(variable);
        self
    }
    /// Append a shock symbol.
    ///
    /// # Arguments
    ///
    /// * `name` - Unique label of the next innovation column.
    #[must_use]
    pub fn shock(mut self, name: impl Into<String>) -> Self {
        self.shocks.push(name.into());
        self
    }
    /// Add a fixed parameter.
    ///
    /// # Arguments
    ///
    /// * `parameter` - Coefficient value and its open domain.
    #[must_use]
    pub fn parameter(mut self, parameter: ModelParameter) -> Self {
        self.parameters.push(parameter);
        self
    }
    /// Declare a discrete probability grid for integrated expressions.
    ///
    /// # Arguments
    ///
    /// * `grid` - Named increasing support and positive probability weights.
    #[must_use]
    pub fn grid(mut self, grid: ModelGrid) -> Self {
        self.grids.push(grid);
        self
    }
    /// Set the conditional distribution of a subset of innovations.
    ///
    /// # Arguments
    ///
    /// * `information` - Named joint outcomes and weights for hidden shocks.
    #[must_use]
    pub fn information_set(mut self, information: ModelInformation) -> Self {
        self.information.push(information);
        self
    }
    /// Append a top-level restriction.
    ///
    /// # Arguments
    ///
    /// * `equation` - Labelled residual to set to zero.
    #[must_use]
    pub fn equation(mut self, equation: ModelEquation) -> Self {
        self.equations.push(equation);
        self
    }
    /// Compose a named set of restrictions.
    ///
    /// # Arguments
    ///
    /// * `block` - Equations and dependencies to assemble before agent conditions.
    #[must_use]
    pub fn block(mut self, block: ModelBlock) -> Self {
        self.blocks.push(block);
        self
    }
    /// Add a discounted optimizing agent.
    ///
    /// # Arguments
    ///
    /// * `agent` - Payoff, controls and state laws to lower into residuals.
    #[must_use]
    pub fn agent(mut self, agent: ModelAgent) -> Self {
        self.agents.push(agent);
        self
    }
    /// Apply a Rust declaration transform and revalidate the complete system.
    ///
    /// # Arguments
    ///
    /// * `extension` - One-time edit of the typed declaration before compilation.
    pub fn transform(mut self, extension: impl FnOnce(&mut Self)) -> Result<Self> {
        extension(&mut self);
        self.build()
    }
    /// Validate symbols, formulas, dependencies and closure before solving.
    pub fn build(self) -> Result<Self> {
        CompiledModel::new(&self)?;
        Ok(self)
    }
}

/// A compiled equation's provenance and structural derivative pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelRow {
    /// Original source reference or deterministic declaration path.
    pub source: String,
    /// Economic purpose of the equation.
    pub role: ModelRole,
    /// Sorted zero-based columns in lag, current, lead, innovation order.
    pub inputs: Vec<usize>,
    /// Number of scalar instructions after lowering.
    pub operations: usize,
}

/// Residual-checked equilibrium and unscaled local derivatives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SteadyStateFit {
    /// Variable axis in declaration order.
    pub variables: Vec<String>,
    /// Shock axis in declaration order.
    pub shocks: Vec<String>,
    /// Equation labels in execution order.
    pub equations: Vec<String>,
    /// Provenance and sparsity in equation order.
    pub rows: Vec<ModelRow>,
    /// Solved levels in variable order.
    pub levels: Vec<f64>,
    /// Raw equation residuals.
    pub residuals: Vec<f64>,
    /// Largest absolute residual divided by its equation scale.
    pub max_residual: f64,
    /// Derivatives with respect to lagged levels, row-major.
    pub lag: Vec<f64>,
    /// Derivatives with respect to current levels, row-major.
    pub current: Vec<f64>,
    /// Derivatives with respect to next-period levels, row-major.
    pub lead: Vec<f64>,
    /// Derivatives with respect to contemporaneous innovations, row-major.
    pub innovation: Vec<f64>,
    /// Derivative of the static system with all dates at the same level.
    pub jacobian: Vec<f64>,
    /// Number of accepted Newton or attempted dogleg steps.
    pub iterations: usize,
    /// Method used to verify this solution.
    pub solver: SteadySolver,
    /// Conservative reserved bytes for compilation, derivatives and host copies.
    pub workspace_bytes: usize,
}
pub(super) fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(format!("Structural model: {}", message.into()))
}
