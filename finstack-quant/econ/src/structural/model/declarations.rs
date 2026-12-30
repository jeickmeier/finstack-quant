//! Structural declarations and the public axes of a solved system.
//!
//! Builders preserve insertion order. Validation happens at [`ModelSpec::build`]
//! or when a solver compiles the declaration, so equations may refer to symbols
//! supplied later in the chain.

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
    /// Finite starting level strictly inside any bounds. With
    /// [`crate::SteadySolver::Analytic`] this is the proposed equilibrium.
    pub initial: f64,
    /// Strict lower bound in levels, omitted for an unbounded domain.
    pub lower: Option<f64>,
    /// Strict upper bound in levels, omitted for an unbounded domain.
    pub upper: Option<f64>,
    /// Positive level change per normalized step for both numerical solvers, default one.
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
    /// Parameter name in the shared symbol table, used verbatim in expressions.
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
///
/// For example, `[Current("x".into()), Constant(2.), Sub]` represents
/// `x(t) − 2`. Use [`ModelOp::Integrate`] to bind a grid point and
/// [`ModelOp::Expect`] to average over hidden innovations. See
/// [`crate::steady_state()`] for an equation with a dated variable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelOp {
    /// Push a finite literal in the units required by the surrounding formula.
    Constant(f64),
    /// Push a fixed coefficient by its declared parameter name.
    Parameter(String),
    /// Read the named endogenous level one model period before the equation date.
    Lag(String),
    /// Read the named endogenous level at the equation date.
    Current(String),
    /// Endogenous variable at t+1, evaluated at the supplied continuation.
    Lead(String),
    /// Read the named contemporaneous innovation, zero at deterministic equilibrium.
    Shock(String),
    /// Point on a named quadrature grid, scoped by Integrate.
    Point(String),
    /// Add the two topmost scalar operands.
    Add,
    /// Subtract the top value from the one immediately below it.
    Sub,
    /// Multiply the two topmost scalar operands.
    Mul,
    /// Left divided by nonzero right.
    Div,
    /// Replace the top scalar by its additive inverse.
    Neg,
    /// Natural logarithm of a positive argument.
    Log,
    /// Apply the natural exponential to the top scalar.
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
    /// Name shared by the point operator and its enclosing integration operator.
    pub name: String,
    /// Nonempty, strictly increasing finite support in the units of the integrand’s input.
    pub points: Vec<f64>,
    /// One positive probability per point in support order, summing to one within `1e-12`.
    pub weights: Vec<f64>,
}

/// Conditional distribution of hidden innovations at a given information set.
/// Other innovations and all dated levels are conditioned on as supplied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelInformation {
    /// Unique information set, distinct from the built-in "public".
    pub name: String,
    /// Nonempty, distinct declared shock names, fixing the column order of `outcomes`.
    pub hidden: Vec<String>,
    /// Nonempty rows of finite joint innovations in the equation units of the hidden shocks.
    pub outcomes: Vec<Vec<f64>>,
    /// One positive conditional probability per outcome row, summing to one within `1e-12`.
    pub weights: Vec<f64>,
}

/// Economic role of a residual, retained in the compiled equation metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    /// Generic equality, the default role for an unclassified residual.
    #[default]
    Identity,
    /// Evolution equation linking a state to prior levels or innovations.
    Process,
    /// Market balance expressed as aggregate net supply minus demand.
    MarketClearing,
    /// Moment or target deviation identifying a calibrated unknown.
    Calibration,
    /// Private state transition or budget constraint.
    AgentLaw,
    /// First-order stationarity condition, also assigned to generated agent rows.
    Optimality,
}

/// A labelled restriction with the convention residual equals zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelEquation {
    /// Unique diagnostic identifier across the model.
    pub label: String,
    /// Postfix operations yielding one scalar in the equation’s residual units.
    pub residual: Vec<ModelOp>,
    /// File location or paper equation for diagnostics. If absent, the compiled
    /// row records its path through the declaration.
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
    /// Nonblank name used by other blocks when declaring dependencies.
    pub name: String,
    /// Names of blocks that must precede this one. Dependencies may be
    /// declared later but cycles are invalid. Defaults to no dependencies.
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
    /// Unique agent label forming row names of the form `agent.foc.control`.
    pub name: String,
    /// Controls in first-order condition order. Each must be a declared variable
    /// and may be optimized only once across all agents.
    pub controls: Vec<String>,
    /// One period’s scalar payoff before information costs, in postfix order.
    pub objective: Vec<ModelOp>,
    /// Optional postfix cost in payoff units subtracted before differentiation.
    /// Leave empty for a zero information cost.
    #[serde(default)]
    pub information_cost: Vec<ModelOp>,
    /// Per-period discount factor in `(0, 1]`, default one. A control entering
    /// a future flow as a lag contributes its discounted marginal payoff.
    #[serde(default = "one")]
    pub discount: f64,
    /// Information set for conditional marginal payoffs. Defaults to public.
    pub information: Option<String>,
    /// Additional residuals appended after this agent’s optimality conditions,
    /// default empty. They do not add multipliers to the objective automatically.
    #[serde(default)]
    pub laws: Vec<ModelEquation>,
}

/// How [`crate::steady_state()`] verifies or solves the static residual equations.
///
/// # References
///
/// Powell (1970), [A hybrid method for nonlinear equations](https://ndlsearch.ndl.go.jp/en/books/R100000136-I1570009750475515264).
/// The trust-region variant uses the dogleg step in scaled coordinates and
/// reevaluates derivatives from the declared residuals.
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
///
/// Supply one residual per endogenous unknown, counting generated agent
/// conditions and laws. Variables, parameters, shocks, grids and information
/// sets share a symbol table. Use unique names without surrounding whitespace.
/// [`Self::build`] checks the completed declaration. Call
/// [`crate::steady_state()`] to test numerical solvability or see a worked example.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The cross-crate wire registry reserves ModelSpec for curve fitting.
#[schemars(rename = "StructuralModelSpec")]
pub struct ModelSpec {
    /// Nonempty endogenous axis in derivative column order, including calibrated unknowns.
    pub variables: Vec<ModelVariable>,
    /// Contemporaneous innovations in model units, default empty.
    #[serde(default)]
    pub shocks: Vec<String>,
    /// Fixed coefficients referenced by name in residuals and objectives, default empty.
    #[serde(default)]
    pub parameters: Vec<ModelParameter>,
    /// Probability grids available to point and integration operators, default empty.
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
    /// Strategy for solving the constant-level equations, default scaled Newton.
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
    ///
    /// # Returns
    ///
    /// An unchecked declaration with no symbols or rows, scaled Newton iteration,
    /// tolerance `1e-10` and a limit of 100 steps. Finish with [`Self::build`].
    pub fn builder() -> Self {
        Self::default()
    }
    /// Append an endogenous symbol.
    ///
    /// # Arguments
    ///
    /// * `variable` - A named [`crate::ModelVariable`] whose insertion position
    ///   fixes its level and lag, current and lead derivative columns. Supply
    ///   a finite starting level strictly inside any bounds, in the units used
    ///   by the equations. The positive scale sets the size of one normalized
    ///   step in those units. An analytic solve checks the starting level as given.
    ///
    /// # Returns
    ///
    /// The model with one more unknown, which requires one additional residual.
    #[must_use]
    pub fn variable(mut self, variable: ModelVariable) -> Self {
        self.variables.push(variable);
        self
    }
    /// Append a shock symbol.
    ///
    /// # Arguments
    ///
    /// * `name` - Nonempty innovation label without surrounding whitespace,
    ///   distinct from all other model symbols. The model stores the converted
    ///   string and resolves [`crate::ModelOp::Shock`] references by exact name.
    ///   Declaration order sets the innovation axis. A deterministic equilibrium
    ///   supplies zero for each realized innovation.
    ///
    /// # Returns
    ///
    /// The model with this name appended to the innovation derivative axis.
    #[must_use]
    pub fn shock(mut self, name: impl Into<String>) -> Self {
        self.shocks.push(name.into());
        self
    }
    /// Add a fixed parameter.
    ///
    /// # Arguments
    ///
    /// * `parameter` - A [`crate::ModelParameter`] with a unique symbol and a
    ///   finite value in the units of the formula that references it. Any finite
    ///   bounds are strict. The coefficient stays fixed during the equilibrium
    ///   solve. Selecting its name in [`crate::EstimationSpec`] makes this value
    ///   the starting point for inference.
    ///
    /// # Returns
    ///
    /// The model with another named coefficient available to [`ModelOp::Parameter`].
    #[must_use]
    pub fn parameter(mut self, parameter: ModelParameter) -> Self {
        self.parameters.push(parameter);
        self
    }
    /// Declare a discrete probability grid for integrated expressions.
    ///
    /// # Arguments
    ///
    /// * `grid` - A [`crate::ModelGrid`] pairing strictly increasing finite
    ///   points with positive probabilities in the same order. Supply at least
    ///   one point and weights summing to one. In a postfix formula, use the
    ///   grid name in both `Point` and its enclosing `Integrate` to average
    ///   the expression over that support.
    ///
    /// # Returns
    ///
    /// The model with this support available to point and integration operators.
    #[must_use]
    pub fn grid(mut self, grid: ModelGrid) -> Self {
        self.grids.push(grid);
        self
    }
    /// Set the conditional distribution of a subset of innovations.
    ///
    /// # Arguments
    ///
    /// * `information` - A [`crate::ModelInformation`] named separately from
    ///   the reserved `public` set. Supply one column per hidden shock in the
    ///   declared hidden order, one row per joint outcome and one positive
    ///   probability per row, summing to one. Conditional expectations average
    ///   over these shocks while holding other shocks and dated levels fixed.
    ///
    /// # Returns
    ///
    /// The model with an additional conditioning law for expectations and agent payoffs.
    #[must_use]
    pub fn information_set(mut self, information: ModelInformation) -> Self {
        self.information.push(information);
        self
    }
    /// Append a top-level restriction.
    ///
    /// # Arguments
    ///
    /// * `equation` - A [`crate::ModelEquation`] with a unique row label and
    ///   a postfix expression yielding one scalar. Write the two sides as a
    ///   difference that vanishes at equilibrium. The positive equation scale
    ///   divides that residual for convergence checks and defaults to one.
    ///   Rows keep their insertion order ahead of blocks and agent conditions.
    ///
    /// # Returns
    ///
    /// The model with a new residual row before block and agent equations.
    #[must_use]
    pub fn equation(mut self, equation: ModelEquation) -> Self {
        self.equations.push(equation);
        self
    }
    /// Compose a named set of restrictions.
    ///
    /// # Arguments
    ///
    /// * `block` - A uniquely named [`crate::ModelBlock`] containing ordered
    ///   residuals. List any prerequisite block names in `requires`. They may
    ///   be declared later but must exist by compilation and form an acyclic
    ///   graph. Independent ready blocks follow declaration order.
    ///
    /// # Returns
    ///
    /// The model with the block queued for dependency ordering at compilation.
    #[must_use]
    pub fn block(mut self, block: ModelBlock) -> Self {
        self.blocks.push(block);
        self
    }
    /// Add a discounted optimizing agent.
    ///
    /// # Arguments
    ///
    /// * `agent` - A [`crate::ModelAgent`] with a postfix flow payoff and at
    ///   least one declared control used in the net payoff. Only one agent
    ///   may optimize a given variable. The compiler subtracts any information
    ///   cost, differentiates by control and conditions on the named information
    ///   set (default `public`). Include constraint multipliers in the payoff
    ///   if the separately supplied laws should affect marginal incentives.
    ///
    /// # Returns
    ///
    /// The model with one marginal condition per control followed by the agent’s laws
    /// when compiled.
    #[must_use]
    pub fn agent(mut self, agent: ModelAgent) -> Self {
        self.agents.push(agent);
        self
    }
    /// Apply a Rust declaration transform and revalidate the complete system.
    ///
    /// # Arguments
    ///
    /// * `extension` - Closure invoked once with mutable access to the owned
    ///   [`crate::ModelSpec`]. Apply related changes together, for example
    ///   adding an unknown and its identifying equation. Validation runs on
    ///   the complete edited system after the closure returns. A failed edit
    ///   consumes the declaration and returns the validation error.
    ///
    /// # Returns
    ///
    /// The edited declaration after the same checks as [`Self::build`].
    ///
    /// # Errors
    ///
    /// Propagates compilation errors if the edit leaves invalid declarations,
    /// unresolvable references or an unequal number of equations and unknowns.
    pub fn transform(mut self, extension: impl FnOnce(&mut Self)) -> Result<Self> {
        extension(&mut self);
        self.build()
    }
    /// Validate symbols, formulas, dependencies and closure before solving.
    ///
    /// # Returns
    ///
    /// The original owned declaration after successful compilation. The compiled
    /// programs are discarded. [`crate::steady_state()`] checks whether the
    /// equations have a regular solution at the requested tolerance.
    ///
    /// # Errors
    ///
    /// Rejects an empty variable axis, duplicate or missing symbols, invalid
    /// bounds or scales, malformed probability laws or expressions, cyclic block
    /// dependencies, invalid agent timing, non-square systems and resource excess.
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
    /// Role declared by the caller or assigned while compiling agent conditions.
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
    /// Variable labels shared by levels and all three dated derivative blocks.
    pub variables: Vec<String>,
    /// Innovation derivative column labels in declaration order, empty without shocks.
    pub shocks: Vec<String>,
    /// Row labels for residuals and derivative matrices, including generated optimality conditions.
    pub equations: Vec<String>,
    /// Provenance and sparsity in equation order.
    pub rows: Vec<ModelRow>,
    /// One equilibrium level per unknown, including calibrated variables in declaration order.
    pub levels: Vec<f64>,
    /// Raw residuals at the solution, one per compiled equation before scaling.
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
    /// Equation-by-variable matrix in row-major order, summing the three
    /// dated derivatives because a static displacement moves all dates together.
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
