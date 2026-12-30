//! Structural model schemas for model equations, policies and dynamic solutions. The
//! simpler policy and response examples share one autoregressive law of motion.

use super::registry::econ_schema;
use crate::{
    AggregateLawFit, AggregateLawSpec, CohortFit, CohortSpec, CollocationFit, CollocationSpec,
    ContinuousFit, ContinuousSpec, CounterfactualFit, CounterfactualSpec, DefaultFit, DefaultSpec,
    DsgeVarFit, DsgeVarSpec, DynamicsFit, DynamicsSpec, EstimationFit, EstimationSpec, HankFit,
    HankSpec, HouseholdChoiceFit, HouseholdChoiceSpec, HouseholdFit, HouseholdSpec, InformationFit,
    InformationSpec, MatchFit, MatchSpec, MinimumFit, MinimumSpec, ModelSpec, ParticleFit,
    ParticleSpec, PerturbationFit, PerturbationSpec, PolicyFit, PolicySpec, RealizationFit,
    RealizationSpec, RecoveryFit, RecoverySpec, SteadyStateFit, TransitionFit, TransitionSpec,
    UtilityFit, UtilitySpec,
};
use finstack_quant_core::schema::SchemaArtifact;
pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        ModelSpec,
        "model_spec",
        Input,
        "Named economic equations, parameter limits, timed variables, agents and equilibrium controls.",
        super::model::spec()
    ),
    econ_schema!(
        SteadyStateFit,
        "steady_state_fit",
        Output,
        "Checked steady levels, equation diagnostics and dated residual derivatives.",
        crate::steady_state(&super::model::spec())?
    ),
    econ_schema!(
        PolicySpec,
        "policy_spec",
        Input,
        "Model, state ordering and generalized root classification and solution settings.",
        super::policy::spec()
    ),
    econ_schema!(
        PolicyFit,
        "policy_fit",
        Output,
        "Determinacy and conditioning diagnostics with transition and impact on a unique solution.",
        crate::solve_policy(&super::policy::spec())?
    ),
    econ_schema!(
        DynamicsSpec,
        "dynamics_spec",
        Input,
        "Declared policy, observation dates, initial levels, innovation rows and horizon including impact.",
        super::dynamics::spec()
    ),
    econ_schema!(
        DynamicsFit,
        "dynamics_fit",
        Output,
        "Level simulations, additive history, forecasts, impulse responses, forecast shares and stationary second moments.",
        crate::dynamics(&super::dynamics::spec())?
    ),
    econ_schema!(
        RecoverySpec,
        "recovery_spec",
        Input,
        "Named measurements of policy variables, noise variances, difference convention, subset size and VAR order.",
        super::recovery::spec()
    ),
    econ_schema!(
        RecoveryFit,
        "recovery_fit",
        Output,
        "Minimal state system, transmission zeros, innovations, recoverability by lead and projected responses.",
        crate::recoverability(&super::recovery::spec())?
    ),
    econ_schema!(
        PerturbationSpec,
        "perturbation_spec",
        Input,
        "Perturbation order, policy, innovation scale, common path draws and response horizon.",
        super::perturb::spec()
    ),
    econ_schema!(
        PerturbationFit,
        "perturbation_fit",
        Output,
        "Symmetric policy terms, risk corrections, pruned path components and paired responses.",
        crate::perturbation(&super::perturb::spec())?
    ),
    econ_schema!(
        UtilitySpec,
        "utility_spec",
        Input,
        "Growth, inflation and risk preferences with quadrature nodes and maturity horizon.",
        super::utility::spec()
    ),
    econ_schema!(
        UtilityFit,
        "utility_fit",
        Output,
        "Continuation values, stochastic discount factors, real and nominal prices and premia.",
        crate::recursive_utility(&super::utility::spec())?
    ),
    econ_schema!(
        TransitionSpec,
        "transition_spec",
        Input,
        "Dated shocks and information, terminal conditions and occasionally binding constraints.",
        super::constraints::spec()
    ),
    econ_schema!(
        TransitionFit,
        "transition_fit",
        Output,
        "Transition path, binding dates, equation errors and constraint multipliers.",
        crate::transition_path(&super::constraints::spec())?
    ),
    econ_schema!(
        MinimumSpec,
        "minimum_spec",
        Input,
        "Typed objective and constraint expressions with initial levels and bounds.",
        super::constraints::minimum()
    ),
    econ_schema!(
        MinimumFit,
        "minimum_fit",
        Output,
        "Optimizing levels, objective, multipliers and first-order residuals.",
        crate::constrained_minimum(&super::constraints::minimum())?
    ),
    econ_schema!(
        DefaultSpec,
        "default_spec",
        Input,
        "Income states, debt grid, reentry and lender pricing, preferences and default decisions.",
        super::defaults::spec()
    ),
    econ_schema!(
        DefaultFit,
        "default_fit",
        Output,
        "Equilibrium pricing, revenue, spreads, default and issuance policies and event diagnostics.",
        crate::sovereign_default(&super::defaults::spec())?
    ),
    econ_schema!(
        CollocationSpec,
        "collocation_spec",
        Input,
        "Controlled state law, bounded control, approximation grid and quadrature settings.",
        super::defaults::collocation()
    ),
    econ_schema!(
        CollocationFit,
        "collocation_fit",
        Output,
        "Approximating policy, values, domain checks and solution residuals.",
        crate::collocation(&super::defaults::collocation())?
    ),
    econ_schema!(
        EstimationSpec,
        "estimation_spec",
        Input,
        "Structural parameters, dated measurement definitions, observations, priors and estimation settings.",
        super::estimation::spec()
    ),
    econ_schema!(
        EstimationFit,
        "estimation_fit",
        Output,
        "Estimates, likelihood, identification and state or posterior diagnostics.",
        crate::estimate_model(&super::estimation::spec())?
    ),
    econ_schema!(
        MatchSpec,
        "match_spec",
        Input,
        "Equations, structural targets, weighting and shared innovation draws.",
        super::matching::spec()
    ),
    econ_schema!(
        MatchFit,
        "match_fit",
        Output,
        "Fitted calibration, matched targets and objective diagnostics.",
        crate::match_model(&super::matching::spec())?
    ),
    econ_schema!(
        DsgeVarSpec,
        "dsge_var_spec",
        Input,
        "Structural model, observed data, lag order and prior strength grid.",
        super::matching::dsge_var()
    ),
    econ_schema!(
        DsgeVarFit,
        "dsge_var_fit",
        Output,
        "Population projection, data evidence, structural rotations and model weights.",
        crate::dsge_var(&super::matching::dsge_var())?
    ),
    econ_schema!(
        ParticleSpec,
        "particle_spec",
        Input,
        "Particle model, calibration probabilities, observations, sampling schedule and seed.",
        super::particles::spec()
    ),
    econ_schema!(
        ParticleFit,
        "particle_fit",
        Output,
        "Sequential likelihood, effective sample sizes and calibration weights.",
        crate::particle_filter(&super::particles::spec())?
    ),
    econ_schema!(
        HouseholdSpec,
        "household_spec",
        Input,
        "Income states, asset grid, preferences, search, firms and transition experiments.",
        super::household::spec()
    ),
    econ_schema!(
        HouseholdFit,
        "household_fit",
        Output,
        "Optimal policies, stationary distributions, market aggregates and dated sensitivities.",
        crate::household(&super::household::spec())?
    ),
    econ_schema!(
        CohortSpec,
        "cohort_spec",
        Input,
        "Cohort or perpetual youth preferences, survival, retirement and policy settings.",
        super::generations::spec()
    ),
    econ_schema!(
        CohortFit,
        "cohort_fit",
        Output,
        "Savings, consumption, cohort weights and equilibrium paths.",
        crate::cohorts(&super::generations::spec())?
    ),
    econ_schema!(
        ContinuousSpec,
        "continuous_spec",
        Input,
        "Continuous-time preferences, asset grids, transition intensities and prices.",
        super::generations::continuous()
    ),
    econ_schema!(
        ContinuousFit,
        "continuous_fit",
        Output,
        "Upwind policies, invariant masses and flow diagnostics.",
        crate::continuous_economy(&super::generations::continuous())?
    ),
    econ_schema!(
        InformationSpec,
        "information_spec",
        Input,
        "Information costs or capacity, signals, loss function and updating convention.",
        super::information::spec()
    ),
    econ_schema!(
        InformationFit,
        "information_fit",
        Output,
        "Posterior risk, optimal attention and method-specific forecast diagnostics.",
        crate::information(&super::information::spec())?
    ),
    econ_schema!(
        CounterfactualSpec,
        "counterfactual_spec",
        Input,
        "Decision date, information vintage, dated response matrices, constraints and rule losses.",
        super::counterfactual::spec()
    ),
    econ_schema!(
        CounterfactualFit,
        "counterfactual_fit",
        Output,
        "Policy shifts, paths, implementation errors and optional risk and model-bank results.",
        crate::counterfactual(&super::counterfactual::spec())?
    ),
    econ_schema!(
        AggregateLawSpec,
        "aggregate_law_spec",
        Input,
        "Stationary household policies, distribution compression and aggregate forecast controls.",
        super::distribution::spec()
    ),
    econ_schema!(
        AggregateLawFit,
        "aggregate_law_fit",
        Output,
        "Density, linearized distribution dynamics and forecast errors.",
        crate::aggregate_law(&super::distribution::spec())?
    ),
    econ_schema!(
        RealizationSpec,
        "realization_spec",
        Input,
        "Block response matrices or household sensitivities, rank convention and optional observations.",
        super::realization::spec()
    ),
    econ_schema!(
        RealizationFit,
        "realization_fit",
        Output,
        "Reduced state realization with impulse reconstruction and optional filtered estimates.",
        crate::realize(&super::realization::spec())?
    ),
    econ_schema!(
        HouseholdChoiceSpec,
        "household_choice_spec",
        Input,
        "Household populations, feasible discrete choices and asset positions.",
        super::household::choices()
    ),
    econ_schema!(
        HouseholdChoiceFit,
        "household_choice_fit",
        Output,
        "Choice policies, stationary masses and aggregates by population.",
        crate::household_choices(&super::household::choices())?
    ),
    econ_schema!(
        HankSpec,
        "hank_spec",
        Input,
        "Household behavior, intermediary conditions, sticky prices and monetary rule.",
        super::hank::spec()
    ),
    econ_schema!(
        HankFit,
        "hank_fit",
        Output,
        "Market-clearing prices, employment, consumption and rate paths.",
        crate::hank(&super::hank::spec())?
    ),
];
