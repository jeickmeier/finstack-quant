// Generated from the finstack-quant-econ JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  DateWire,
} from '../_common.js';

/**
 * Loss used to compare pairs of predictions on their common sample.
 */
export type ForecastLoss = "absolute" | "squared";
/**
 * Version of each outcome to use for scoring.
 */
export type ReleasePolicy = "first" | "latest";
/**
 * Diagnostic for a prediction set outside the common evaluation sample.
 */
export type ForecastExclusion = "incomplete" | "failed" | "superseded" | "unmatured" | "actual_unavailable";
/**
 * Reference law and adjustment applied to the Diebold–Mariano statistic.
 */
export type ForecastAdjustment = "hln" | "asymptotic";
/**
 * Deterministic terms in the test regression and its matching null law.
 */
export type AdfRegression = "none" | "constant" | "trend";
/**
 * Construction of the treatment contrast.
 */
export type AdoptionMethod = "group_time" | "sun_abraham" | "dynamic_twfe" | "imputation" | "switching" | "lp_did";
/**
 * Exposure history allowed in a clean-control local projection.
 */
export type ExposureRule = "absorbing" | "reversible" | "one_off";
/**
 * Density, linearized distribution dynamics and forecast errors.
 */
export type AggregateLawFit =
  | {
      /**
       * Multipliers of centered standardized powers in increasing order.
       */
      coefficients: number[];
      /**
       * Accepted Newton steps.
       */
      iterations: number;
      /**
       * Log integral of the unnormalized centered exponential in level units.
       */
      log_normalizer: number;
      method: "density";
      /**
       * Ordered asset quadrature nodes.
       */
      nodes: number[];
      /**
       * Probability mass per node, including the quadrature weight.
       */
      probabilities: number[];
      /**
       * Recovered mean and centered moments in original asset units.
       */
      recovered: number[];
      /**
       * Largest absolute standardized moment error.
       */
      residual: number;
    }
  | {
      /**
       * Changes in end-of-period aggregate assets in goods.
       */
      assets: number[];
      /**
       * Orthonormal basis by flattened cell then retained coordinate.
       */
      basis: number[][];
      /**
       * Conditional smooth stationary wealth densities by income, when requested.
       */
      densities: WealthDensity[];
      /**
       * First-order changes in density multipliers using the stationary standardized
       * basis. Rows are dates, columns are income then moment, absent without densities.
       */
      density_changes?: number[][] | null;
      /**
       * End-of-date mass deviations by date and flattened cell.
       */
      distribution: number[][];
      /**
       * First-order changes in the wealth Gini, absent at nonpositive stationary mean.
       */
      gini?: number[] | null;
      /**
       * Maximum absolute deviation in total mass across dates.
       */
      mass_error: number;
      method: "reiter";
      /**
       * Singular values retained from the mass-preserving histogram operator.
       */
      singular_values: number[];
      /**
       * Stationary probability by income then asset, flattened.
       */
      stationary: number[];
    }
  | {
      /**
       * Held-out capital comparisons, initialized at steady state only once.
       */
      audit: ForecastAudit;
      /**
       * Intercept, log capital and log productivity coefficients used in household expectations.
       *
       * @minItems 3
       * @maxItems 3
       */
      coefficients: [number, number, number];
      /**
       * Number of outer iterations, including the convergence check.
       */
      iterations: number;
      method: "krusell_smith";
      /**
       * Post-burn-in coefficient of determination of the unrestricted regression.
       */
      r_squared: number;
      /**
       * Maximum absolute difference between perceived and refitted coefficients.
       */
      residual: number;
    }
  | {
      /**
       * Absolute log error times 100, by date.
       */
      errors: number[];
      /**
       * Capital predicted from the previous forecast at each step.
       */
      forecast: number[];
      /**
       * Largest absolute log error times 100.
       */
      maximum: number;
      /**
       * Average absolute log error times 100.
       */
      mean: number;
      method: "den_haan";
      /**
       * Reference capital path after the starting date.
       */
      reference: number[];
    };
/**
 * Stationary household policies, distribution compression and aggregate forecast controls.
 */
export type AggregateLawSpec =
  | {
      /**
       * Finite lower and upper asset limits.
       *
       * @minItems 2
       * @maxItems 2
       */
      bounds: [number, number];
      method: "density";
      /**
       * Mean followed by centered moments of orders two through six at most.
       */
      moments: number[];
      /**
       * Positive count of equal panels, each integrated with eight Legendre nodes.
       */
      segments: number;
    }
  | {
      /**
       * Number of response dates including the surprise date.
       */
      horizon: number;
      /**
       * Fixed-grid stationary endowment or production economy, without matching.
       */
      household: HouseholdSpec;
      method: "reiter";
      /**
       * Optional number of stationary conditional moments to fit per income, two through six.
       */
      moments?: number | null;
      /**
       * Positive number of independent distribution modes to keep.
       */
      rank: number;
      /**
       * One-date common transfer in goods per household.
       */
      transfer: number;
    }
  | {
      /**
       * Separate zero-based regime path for the unanchored forecast test.
       */
      audit: number[];
      /**
       * Number of initial training dates excluded from regression.
       */
      burn_in: number;
      /**
       * Increasing positive aggregate capital nodes bracketing the stationary and simulated economies.
       */
      capital_grid: number[];
      /**
       * Fixed-grid production household with firm and constant bond supply.
       */
      household: HouseholdSpec;
      /**
       * Positive limit for outer policy and forecast iterations.
       */
      max_iterations: number;
      method: "krusell_smith";
      /**
       * Distinct log productivity deviations from the stationary firm's productivity.
       */
      productivity: number[];
      /**
       * Maximum absolute coefficient fixed-point residual, in (0, 0.001].
       */
      tolerance: number;
      /**
       * Consecutive zero-based aggregate regimes for policy fitting.
       */
      training: number[];
      /**
       * Current-by-next aggregate regime probabilities, independent of household income transitions.
       */
      transition: number[][];
    }
  | {
      /**
       * Intercept, log capital slope and log productivity slope.
       *
       * @minItems 3
       * @maxItems 3
       */
      coefficients: [number, number, number];
      /**
       * Starting aggregate capital, strictly positive.
       */
      initial: number;
      method: "den_haan";
      /**
       * Consecutive log productivity deviations, starting with the initial date.
       */
      productivity: number[];
      /**
       * Positive realized levels following each productivity observation.
       */
      reference: number[];
    };
/**
 * An input column family for partial sequence-space derivatives.
 */
export type HouseholdInput = "rate" | "transfer" | "wage" | "finding" | "separation" | "productivity";
/**
 * Constant returns matching technologies.
 */
export type HouseholdMatching =
  | {
      cobb_douglas: {
        /**
         * Matching efficiency, strictly positive.
         */
        efficiency: number;
        /**
         * Elasticity with respect to unemployed workers, in (0,1).
         */
        elasticity: number;
      };
    }
  | {
      drw: {
        /**
         * Positive shape exponent.
         */
        curvature: number;
      };
    };
/**
 * Conversion of monthly levels into the bridge predictor.
 */
export type Aggregation = "sum" | "last" | "average";
/**
 * Evidence counted against the specified null for all members of a family.
 */
export type Alternative = "two_sided" | "greater" | "less";
/**
 * Sampling covariance of the coefficient vector.
 */
export type Covariance =
  | "classical"
  | "hc0"
  | "hc1"
  | "hc2"
  | "hc3"
  | {
      hac: {
        /**
         * HAC bandwidth from zero through sample size minus one. Zero gives HC0.
         */
        bandwidth: number;
        /**
         * Lag window at scale bandwidth + 1. Quadratic spectral uses all pairs at positive bandwidth.
         */
        kernel: HacKernel;
      };
    }
  | "cr0"
  | "cr1"
  | "cr0_two_way"
  | "cr1_two_way";
/**
 * Weight at lag h, with u equal to h divided by one plus the bandwidth.
 */
export type HacKernel = "bartlett" | "parzen" | "tukey_hanning" | "quadratic_spectral";
/**
 * Reference distribution of a joint excluded-instrument test.
 */
export type TestLaw = "f" | "chi_squared";
/**
 * Evidence against the null of no levels relationship at the specified size.
 */
export type ArdlDecision = "reject" | "do_not_reject" | "inconclusive";
/**
 * Deterministic cases in Pesaran, Shin and Smith (2001).
 */
export type ArdlCase = "none" | "restricted_constant" | "constant" | "restricted_trend" | "trend";
/**
 * Design used to estimate a vector of coefficients.
 */
export type LinearDesign = "with_intercept" | "through_origin" | "absorbed" | "instrumented";
/**
 * Penalized Gaussian likelihood on a common estimation sample.
 */
export type ArdlCriterion = "aic" | "bic" | "hq";
/**
 * Source of the I(0) and I(1) critical points.
 */
export type ArdlReference =
  | {
      kind: "asymptotic";
    }
  | {
      /**
       * Right-tail F critical values in I(0), I(1) order, positive and increasing.
       *
       * @minItems 2
       * @maxItems 2
       */
      f: [number, number];
      kind: "critical";
      /**
       * Left-tail t values in I(0), I(1) order, negative and decreasing.
       * Required for cases I, III, V and forbidden for cases II and IV.
       *
       * @minItems 2
       * @maxItems 2
       */
      t?: [number, number] | null;
    }
  | {
      /**
       * Number of replications in each bound, with at least ten expected tail draws.
       */
      draws: number;
      kind: "simulation";
      /**
       * Effective regression rows per draw, defaulting to the estimation sample size.
       */
      periods?: number | null;
      /**
       * Unsigned 32-bit PCG seed. Both bounds share the same independent innovations.
       */
      seed: number;
    };
/**
 * History assumption for fractional differencing and prediction.
 */
export type ArfimaMethod = "conditional" | "durbin_levinson";
/**
 * Biproportional scaling rule.
 */
export type BalanceMethod = "ras" | "gras";
/**
 * Which links to attenuate when measuring hypothetical extraction losses.
 */
export type ExtractionMode = "complete" | "backward" | "forward" | "partial";
/**
 * Empirical calibration for a conjugate Minnesota prior.
 */
export type BayesianVarCalibration =
  | {
      grid: number[];
    }
  | {
      mode: {
        /**
         * Positive common log standard deviation for independent lognormal
         * hyperpriors with medians equal to the supplied initial settings.
         */
        log_sd: number;
      };
    };
/**
 * Prior for an equation system with k series and m predictors.
 */
export type BayesianVarPrior =
  | "diffuse"
  | {
      normal_inverse_wishart: {
        /**
         * Prior inverse-Wishart degrees of freedom, integer at least k+2.
         * The sum with the training response and predictor counts cannot exceed 100 million.
         */
        df: number;
        /**
         * k by m equation rows, optional intercept first then lag-major slopes.
         */
        mean: number[];
        /**
         * Positive definite k by k row-major inverse-Wishart scale in cross-series units.
         */
        scale: number[];
        /**
         * Positive definite m by m row-major column factor in Sigma ⊗ V.
         */
        term_covariance: number[];
      };
    }
  | {
      minnesota: MinnesotaPrior;
    };
/**
 * Parameter simulation method.
 */
export type BayesianVarSampler = "direct" | "gibbs";
/**
 * Identification strategy for the reduced-form covariance.
 */
export type IdentificationMethod =
  | "cholesky"
  | "long_run"
  | {
      supplied: {
        /**
         * Row-major impact matrix, by response and structural shock.
         */
        impact: number[];
      };
    }
  | {
      system: {
        /**
         * Row-major A. Omit for identity. A null cell is a free coefficient.
         */
        a?: (number | null)[] | null;
        /**
         * Row-major B. Omit for identity. A null cell is a free coefficient.
         */
        b?: (number | null)[] | null;
      };
    }
  | {
      rotations: {
        /**
         * Maximum number of candidate draws. Exhaustion returns a validation error.
         */
        budget: number;
        /**
         * Positive number of admissible rotations to retain.
         */
        draws: number;
        /**
         * Joint linear, inequality and historical conditions, in reporting order.
         */
        restrictions: ShockRestriction[];
        /**
         * PCG64 stream-zero seed.
         */
        seed: number;
        /**
         * Treat signs as soft Uhlig penalties and rank candidates across the full budget.
         * Other constraints remain hard. False enforces strict signs and stops once filled.
         */
        uhlig: boolean;
      };
    }
  | {
      proxy: {
        /**
         * Finite scalar instrument per innovation date, in the same order.
         */
        instrument: number[];
        /**
         * Pointwise coverage in (0,1) for weak-proxy robust confidence sets.
         */
        level: number;
        /**
         * Series whose impact normalizes the proxy and also the identified shock column.
         */
        target: number;
      };
    }
  | {
      horizon_share: {
        /**
         * Last forecast horizon, no greater than the specification horizon.
         */
        end: number;
        /**
         * First forecast horizon, at least one.
         */
        start: number;
        /**
         * Series and identified structural column.
         */
        target: number;
        /**
         * Impose a zero impact on the target before maximizing.
         */
        zero_impact: boolean;
      };
    }
  | {
      frequency_share: {
        /**
         * Number of equal subintervals for trapezoidal quadrature, at least two.
         */
        intervals: number;
        /**
         * Inclusive lower angular frequency in radians per observation, at least zero.
         */
        lower: number;
        /**
         * Series and identified structural column.
         */
        target: number;
        /**
         * Inclusive upper frequency in radians per observation, at most pi.
         */
        upper: number;
        /**
         * Impose a zero impact on the target before maximizing.
         */
        zero_impact: boolean;
      };
    };
/**
 * Conditions on structural paths with zero-based shock, series and horizon indices.
 */
export type ShockRestriction =
  | {
      sign: {
        /**
         * Lag from the impulse, zero for impact.
         */
        horizon: number;
        /**
         * Require a positive response when true and negative otherwise.
         */
        positive: boolean;
        /**
         * Row of the response matrix.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
      };
    }
  | {
      zero: {
        /**
         * Lag from the impulse, zero for impact.
         */
        horizon: number;
        /**
         * Row of the response matrix.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
      };
    }
  | {
      long_run_zero: {
        /**
         * Row of the long-run multiplier.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
      };
    }
  | {
      magnitude: {
        /**
         * Lag from the impulse.
         */
        horizon: number;
        /**
         * Inclusive lower response in series units.
         */
        lower: number;
        /**
         * Response row.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
        /**
         * Inclusive upper response in series units.
         */
        upper: number;
      };
    }
  | {
      elasticity: {
        /**
         * Denominator response row. Zero denominator rejects the draw.
         */
        denominator: number;
        /**
         * Common response lag.
         */
        horizon: number;
        /**
         * Inclusive lower ratio.
         */
        lower: number;
        /**
         * Numerator response row.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
        /**
         * Inclusive upper ratio.
         */
        upper: number;
      };
    }
  | {
      narrative: {
        /**
         * Exact period label, or zero-based innovation row when periods are omitted.
         */
        date: number;
        /**
         * Require positive when true, negative otherwise.
         */
        positive: boolean;
        /**
         * Structural innovation column.
         */
        shock: number;
      };
    }
  | {
      contribution: {
        /**
         * Last included period label, or zero-based innovation row if periods are omitted.
         */
        date: number;
        /**
         * Require absolute dominance over the sum of other absolute contributions
         * when true, or over each individual absolute contribution otherwise.
         */
        dominant: boolean;
        /**
         * Required sign of the selected contribution, omitted for either sign.
         */
        positive?: boolean | null;
        /**
         * Affected series.
         */
        response: number;
        /**
         * Structural column.
         */
        shock: number;
      };
    };
/**
 * Restriction on both feedback matrices.
 */
export type BekkModel = "scalar" | "diagonal";
/**
 * Iteration used to maximize expected discounted rewards.
 */
export type BellmanMethod = "value_iteration" | "policy_iteration" | "anderson";
/**
 * Treatment of initial innovations and likelihood.
 */
export type SarimaMethod = "css" | "exact" | "css_exact";
/**
 * Relationship of the true tail probability to a published table endpoint.
 */
export type KpssBound = "below" | "above";
/**
 * Deterministic component permitted by the stationary null.
 */
export type KpssRegression = "constant" | "trend";
/**
 * Common-sample lag search criterion, minimized over orders zero through lags.
 */
export type RootLagSearch = "aic" | "bic";
/**
 * Choice of statistic, deterministic regressors and null process.
 */
export type RootMethod =
  | "adf"
  | "kpss"
  | "phillips_perron"
  | "df_gls"
  | "ers"
  | "ng_perron"
  | "hegy"
  | "zivot_andrews"
  | "two_break_adf"
  | "minimum_lm"
  | "fourier_adf"
  | "fourier_kpss";
/**
 * Process simulated under the null, using independent standard Gaussian innovations.
 */
export type RootNull = "stationarity" | "unit_root" | "seasonal_unit_roots";
/**
 * Deterministic changes permitted at each break date.
 */
export type RootShift = "level" | "slope" | "both";
/**
 * Direction of stronger evidence against the null hypothesis.
 */
export type RootTail = "left" | "right";
/**
 * Data-dependent stopping rules of Phillips and Shi for boosted HP.
 */
export type HpStopping =
  | "bic"
  | {
      adf: {
        /**
         * Strict upper bound on the asymptotic left-tail probability, in (0, 1).
         */
        alpha: number;
        /**
         * Fixed number of lagged changes and deterministic terms for each test.
         */
        test: AdfSpec;
      };
    };
/**
 * Solver for the closed coefficient box.
 */
export type BoundOptimizer = "lbfgs" | "bfgs" | "active_set" | "simplex" | "scalar";
/**
 * Null path generator used identically for global and endpoint quantiles.
 */
export type BubbleCalibration = "gaussian_walk" | "wild_normal" | "wild_rademacher";
/**
 * Row exclusion or cell-level unavailability in a dated sample.
 */
export type SampleReason =
  | "outside_peers"
  | "after_data_cutoff"
  | "after_origin"
  | "not_released"
  | "superseded"
  | "missing_period"
  | "missing_value"
  | "missing_current";
/**
 * Error distribution and observation scheme for a location-scale regression.
 */
export type CensoredModel = "normal" | "logistic" | "extreme_value" | "truncated_normal";
/**
 * Location for evaluating derivatives of category probabilities.
 */
export type ChoiceEffects =
  | "average"
  | "means"
  | {
      profile: number[];
    };
/**
 * Conditional response distribution and index convention.
 */
export type ChoiceModel = "binary_logit" | "binary_probit" | "ordered_logit" | "ordered_probit" | "multinomial_logit";
/**
 * Policy for an explicitly requested Cholesky factor.
 */
export type CholeskyPolicy =
  | "strict"
  | "pivoted"
  | {
      jitter: number;
    };
/**
 * Presentation for the resolved records.
 */
export type CitationFormat = "aea" | "bibtex" | "html" | "latex";
/**
 * Estimator families with independently curated publication records.
 */
export type CitationMethod =
  "linear" | "adf" | "kpss" | "unit_root" | "engle_granger" | "johansen" | "identify" | "steady_state";
/**
 * Select one real fitted result. No recomputation or statistical validation
 * of the supplied estimates is performed.
 */
export type CitationSource =
  | {
      linear: LinearFit;
    }
  | {
      adf: AdfTest;
    }
  | {
      kpss: KpssTest;
    }
  | {
      unit_root: RootFit;
    }
  | {
      engle_granger: EngleGrangerTest;
    }
  | {
      johansen: JohansenTest;
    }
  | {
      identify: IdentificationFit;
    }
  | {
      steady_state: SteadyStateFit;
    };
/**
 * Economic role of a residual, retained in the compiled equation metadata.
 */
export type ModelRole = "identity" | "process" | "market_clearing" | "calibration" | "agent_law" | "optimality";
/**
 * Nonlinear root strategy.
 */
export type SteadySolver = "analytic" | "newton" | "trust_region";
/**
 * Savings, consumption, cohort weights and equilibrium paths.
 */
export type CohortFit =
  | {
      /**
       * Steady state before the first reform announcement.
       */
      initial: CohortDate;
      /**
       * Number of full backward/forward path sweeps.
       */
      iterations: number;
      kind: "life_cycle";
      /**
       * Announced reform path, starting with predetermined assets.
       */
      path: CohortDate[];
      /**
       * Cross-sectional age probabilities for a constant birth flow.
       */
      population: number[];
      /**
       * Steady state at the permanent payroll tax.
       */
      terminal: CohortDate;
      /**
       * Largest final age-asset discrepancy relative to one plus the terminal level.
       */
      terminal_error: number;
    }
  | {
      /**
       * Continuous-time eigenvalues in stable then unstable order.
       *
       * @minItems 2
       * @maxItems 2
       */
      eigenvalues: [number, number];
      kind: "youth";
      /**
       * Linearized stable path at the requested observation dates.
       */
      path: YouthDate[];
      /**
       * Stationary capital levels in declared bracket order.
       */
      roots: number[];
      /**
       * Zero-based chosen root.
       */
      selected: number;
      /**
       * Consumption loading on a unit initial capital deviation.
       */
      slope: number;
      /**
       * Stationary allocation and policy rates.
       */
      steady: YouthDate;
    };
/**
 * Cohort or perpetual youth preferences, survival, retirement and policy settings.
 */
export type CohortSpec =
  | {
      /**
       * Preferences, survival and policy path in one-period units.
       */
      economy: LifeCycleSpec;
      kind: "life_cycle";
    }
  | {
      /**
       * Continuous-time endowments, debt and nominal policy.
       */
      economy: YouthSpec;
      kind: "youth";
    };
/**
 * Null and test design for the residual relationship.
 */
export type CointDiagnostic =
  | "engle_granger"
  | "phillips_ouliaris"
  | {
      gregory_hansen: {
        /**
         * Deterministic and slope changes allowed at each candidate.
         */
        shift: CointShift;
        /**
         * Fraction excluded at each end, strictly between zero and one half.
         */
        trim: number;
      };
    }
  | "hansen"
  | {
      park: {
        /**
         * Highest time power after augmentation, at most four.
         */
        degree: number;
      };
    };
/**
 * Deterministic and slope changes allowed in a Gregory–Hansen search.
 */
export type CointShift = "level" | "level_trend" | "regime" | "regime_trend";
/**
 * Long-run slope estimator for integrated regressors.
 */
export type CointEstimator = "fmols" | "ccr" | "dols";
/**
 * Polynomial approximation space on a rectangular state domain.
 */
export type ProjectionGrid = "tensor" | "smolyak";
/**
 * Rule frozen before the decision being forecast.
 */
export type CombinationMethod = "equal" | "inverse_mse" | "granger_ramanathan";
/**
 * Distribution used to evaluate a comparison.
 */
export type ComparisonLaw = "student_t" | "fisher_f" | "chi_squared" | "exact" | "normal";
/**
 * Null hypothesis, sampling design and test statistic.
 */
export type ComparisonMethod =
  | "one_sample_t"
  | "paired_t"
  | "pooled_t"
  | "welch_t"
  | "anova"
  | "welch_anova"
  | "mann_whitney"
  | "wilcoxon"
  | "kruskal_wallis"
  | "van_der_waerden"
  | "median"
  | "variance_ratio"
  | "bartlett"
  | "levene"
  | "brown_forsythe"
  | "siegel_tukey"
  | "pearson"
  | "spearman"
  | "kendall";
/**
 * Treatment of values equal to the pooled median in Mood's median test.
 */
export type MedianTies = "below" | "above" | "discard";
/**
 * Mutually exclusive first exit from the risk set.
 */
export type ExitCause = "default" | "maturity" | "prepayment" | "refinancing";
/**
 * Risk set. Never pool issuer and loan records in one sample.
 */
export type RiskPopulation = "borrower" | "facility";
/**
 * Prior at the first date, before conditioning on any measurements.
 */
export type StateInitialization =
  | "explicit"
  | "stationary"
  | {
      large_variance: {
        /**
         * Positive finite variance in squared state units on every coordinate.
         */
        variance: number;
      };
    }
  | {
      diffuse: {
        /**
         * Unique zero-based indices of initial coordinates with improper priors.
         */
        states: number[];
      };
    };
/**
 * Vector or row-major matrix updated by an affine parameter mapping.
 */
export type ComponentMatrix =
  | "initial_mean"
  | "initial_covariance"
  | "transition"
  | "state_offset"
  | "process_covariance"
  | "observation"
  | "observation_path"
  | "observation_offset"
  | "measurement_covariance"
  | "cross";
/**
 * A built-in unobserved-component model or an explicitly parameterized linear system.
 */
export type ComponentModel =
  | {
      /**
       * One state named level in response units.
       */
      data: ComponentData;
      kind: "level";
    }
  | {
      /**
       * State order is level then slope in response units per period.
       */
      data: ComponentData;
      kind: "trend";
    }
  | {
      /**
       * Response and initial coefficient moments in predictor order.
       */
      data: ComponentData;
      kind: "drifting";
      /**
       * Unique coefficient labels. Include a constant explicitly if needed.
       */
      names: string[];
      /**
       * One finite predictor row per date, including missing outcomes and
       * forecast dates. Slopes are response units per unit of the predictor.
       */
      x: number[][];
    }
  | {
      kind: "custom";
      /**
       * Unique labels in state order.
       */
      names: string[];
      /**
       * Base system, observations, mask, initialization and forecasts.
       * The supplied parameter mappings replace the targeted entries.
       */
      spec: LinearStateSpec;
    };
/**
 * Symmetric standardized innovation family. Each density has unit variance.
 */
export type VarianceLaw =
  | {
      kind: "normal";
    }
  | {
      kind: "student_t";
      /**
       * Degrees of freedom above two.
       */
      nu: number;
    }
  | {
      kind: "generalized_error";
      /**
       * Positive exponent, two for Gaussian and one for Laplace.
       */
      shape: number;
    };
/**
 * Conditional variance equation. All arrays begin at lag one.
 */
export type VarianceModel =
  | {
      /**
       * Nonempty nonnegative shock loadings summing to less than one.
       */
      alpha: number[];
      kind: "arch";
    }
  | {
      /**
       * Nonempty squared-residual slopes.
       */
      alpha: number[];
      /**
       * Nonempty lagged conditional variance slopes.
       */
      beta: number[];
      kind: "garch";
    }
  | {
      /**
       * Nonnegative positive-shock slopes.
       */
      alpha: number[];
      /**
       * Nonnegative lagged conditional variance slopes.
       */
      beta: number[];
      /**
       * Extra slopes aligned to alpha, with nonnegative total negative-shock slopes.
       */
      gamma: number[];
      kind: "gjr";
    }
  | {
      /**
       * Slopes on |z| − E|z| by shock lag.
       */
      alpha: number[];
      /**
       * Stable lag polynomial for log conditional variance.
       */
      beta: number[];
      /**
       * Slopes on signed z, aligned to alpha.
       */
      gamma: number[];
      kind: "egarch";
    }
  | {
      /**
       * Nonnegative transformed shock slopes.
       */
      alpha: number[];
      /**
       * Nonnegative lagged powered volatility slopes.
       */
      beta: number[];
      /**
       * Positive power, below Student degrees of freedom when applicable.
       */
      delta: number;
      /**
       * Sign effects in (−1,1), aligned to alpha, in |e| − gamma e.
       */
      gamma: number[];
      kind: "aparch";
    }
  | {
      /**
       * Squared shock slope in (0,1], leaving one minus alpha on lagged variance.
       */
      alpha: number;
      kind: "igarch";
    }
  | {
      /**
       * Nonnegative transitory shock slope.
       */
      alpha: number;
      /**
       * Nonnegative transitory variance slope.
       */
      beta: number;
      /**
       * Fixed first permanent variance in squared return units.
       */
      initial_component: number;
      kind: "component";
      /**
       * Permanent shock slope in `[0, beta]`.
       */
      phi: number;
      /**
       * Permanent persistence above alpha + beta and below one.
       */
      rho: number;
    }
  | {
      /**
       * Lagged variance coefficient in [0,d+phi], strictly below one.
       */
      beta: number;
      /**
       * Fractional integration parameter in (0,1).
       */
      d: number;
      kind: "figarch";
      /**
       * Short-run autoregressive coefficient in [0,(1−d)/2].
       */
      phi: number;
      /**
       * Positive number of retained squared-residual lags.
       */
      truncation: number;
    }
  | {
      /**
       * Slope on |z| − E|z|.
       */
      alpha: number;
      /**
       * Persistence in (−1,1) of centered log variance.
       */
      beta: number;
      /**
       * Fractional integration parameter in (0,0.5).
       */
      d: number;
      /**
       * Signed standardized shock slope.
       */
      gamma: number;
      kind: "fiegarch";
      /**
       * Positive number of fractional shock weights, counting lag one.
       */
      truncation: number;
    };
/**
 * Reference distribution for the reported statistic.
 */
export type DiagnosticLaw = "chi_squared" | "f" | "normal" | "descriptive";
/**
 * Null hypotheses and auxiliary regressions for consecutive innovations.
 */
export type DiagnosticTest =
  | "reset"
  | "bds"
  | "likelihood_ratio"
  | "score"
  | "white"
  | "breusch_pagan"
  | "glejser"
  | "harvey"
  | "arch"
  | "durbin_watson"
  | "breusch_godfrey"
  | "box_pierce"
  | "ljung_box"
  | "sign_bias";
/**
 * Distance metric for spatial covariance.
 */
export type DistanceMetric = "euclidean" | "haversine";
/**
 * Asset price closure in continuous time.
 */
export type ContinuousMarket =
  | {
      kind: "fixed";
      /**
       * Net real asset return per time unit.
       */
      rate: number;
      /**
       * Positive wage per efficiency unit.
       */
      wage: number;
    }
  | {
      /**
       * Positive bracket for stationary per-capita capital demand.
       *
       * @minItems 2
       * @maxItems 2
       */
      capital_bounds: [number, number];
      /**
       * Capital exponent in (0, 1).
       */
      capital_share: number;
      /**
       * Nonnegative capital depreciation intensity.
       */
      depreciation: number;
      kind: "production";
      /**
       * Positive flow productivity.
       */
      productivity: number;
    };
/**
 * Count likelihood with a log link.
 */
export type CountModel = "poisson" | "nb2";
/**
 * Sources of signed unit responses. All fits must be available at the stated vintage.
 */
export type PolicySource =
  | {
      policy: {
        /**
         * Solved graph in deviation units.
         */
        fit: PolicyFit;
        /**
         * Named innovation for each column, repeated for different news tenors.
         */
        shocks: string[];
      };
    }
  | {
      household: {
        /**
         * Solved household model with a Jacobian for each requested input.
         */
        fit: HouseholdFit;
        /**
         * Household inputs in instrument order.
         */
        inputs: HouseholdInput[];
      };
    }
  | {
      identified: {
        /**
         * Zero-based structural shock column for each direction.
         */
        columns: number[];
        /**
         * Structural impulse responses with impact at horizon zero.
         */
        fit: ShockFit;
      };
    }
  | {
      local: {
        /**
         * Effects indexed by horizon and state, including horizon zero.
         */
        fits: ProjectionFit[];
        /**
         * Requested LP state, absent for pooled estimates.
         */
        state?: boolean | null;
      };
    };
/**
 * Solution method for the first-order rational expectations system.
 */
export type PolicyMethod = "klein" | "sims" | "blanchard_kahn";
/**
 * Classification of the bounded equilibrium conditional on arbitrary lagged states.
 */
export type PolicyStatus = "unique" | "marginal" | "indeterminate" | "no_solution" | "singular_pencil";
/**
 * Microeconomic observation rule. The first coefficient is always the intercept.
 */
export type CrossOutcome =
  | {
      kind: "ols";
    }
  | {
      kind: "hc";
    }
  | {
      kind: "cluster";
      /**
       * Error intraclass correlation between zero and one.
       */
      rho: number;
      /**
       * Positive observations per cluster, dividing the sample size.
       */
      size: number;
    }
  | {
      /**
       * Direct outcome effects of those instruments. Nonzero entries violate exclusion.
       */
      direct: number[];
      /**
       * First-stage coefficients on independent standard Gaussian instruments.
       */
      first_stage: number[];
      kind: "iv";
      /**
       * Correlation between first-stage and structural disturbances in [-1,1].
       */
      rho: number;
    }
  | {
      kind: "logit";
    }
  | {
      kind: "probit";
    }
  | {
      /**
       * Strictly increasing finite thresholds in latent outcome units.
       */
      cutpoints: number[];
      kind: "ordered";
    }
  | {
      /**
       * Coefficient rows for alternatives two onward in intercept-first order.
       */
      additional: number[][];
      kind: "multinomial";
    }
  | {
      kind: "poisson";
    }
  | {
      kind: "negative_binomial";
      /**
       * Gamma mixing shape, at least one half.
       */
      size: number;
    }
  | {
      /**
       * Censoring threshold in outcome units.
       */
      floor: number;
      kind: "tobit";
    }
  | {
      /**
       * Minimum observed level.
       */
      floor: number;
      kind: "truncated";
    }
  | {
      kind: "heckman";
      /**
       * Correlation of selection and outcome errors in [-1,1].
       */
      rho: number;
      /**
       * Coefficients for intercept, shared regressors and the additional exclusion.
       */
      selection: number[];
    }
  | {
      kind: "quantile";
      /**
       * Conditional probability strictly between zero and one.
       */
      probability: number;
    }
  | {
      /**
       * Running-variable value at which treatment starts.
       */
      cutoff: number;
      /**
       * Additive change in the conditional mean at the cutoff.
       */
      effect: number;
      kind: "discontinuity";
    };
/**
 * Compact kernels for local cutoff regressions.
 */
export type CutoffKernel = "triangular" | "uniform" | "epanechnikov";
/**
 * Observation calendar or non-temporal row organization.
 */
export type DatasetFrequency = "monthly" | "quarterly" | "annual" | "cross_section" | "input_output";
/**
 * Case-sensitive identifier of an economic example.
 */
export type DatasetKey =
  | "ddcg"
  | "denmark"
  | "fred_md"
  | "fred_qd"
  | "gnp_hamilton"
  | "grunfeld"
  | "mp_shocks"
  | "mpdta"
  | "mroz"
  | "nile"
  | "pwt"
  | "stackloss"
  | "wiot";
/**
 * Unit-variance shock density used for fitting and prediction.
 */
export type VolatilityDistribution = "normal" | "student_t";
/**
 * Location of the conditional return distribution.
 */
export type VolatilityMean = "zero" | "constant";
/**
 * Variance recursion driven by the last standardized shock and variance.
 */
export type GarchModel = "garch" | "gjr_garch" | "egarch";
/**
 * Determinants switched between the two years in the requested sequence.
 */
export type OutputFactor = "technology" | "final_demand" | "level" | "mix" | "destination";
/**
 * Form of the two-period decomposition.
 */
export type OutputDecomposition = "additive" | "multiplicative";
/**
 * Method for integrating the borrower's conditional choice.
 */
export type DefaultMethod =
  | "discrete"
  | "interpolated"
  | {
      chatterjee_eyigungor: {
        /**
         * Positive half-width of the additive shock, below the lowest income.
         */
        width: number;
      };
    }
  | {
      taste_shocks: {
        /**
         * Positive utility scale for conditional borrowing choices.
         */
        debt_scale: number;
        /**
         * Positive utility scale for the default versus repayment decision.
         */
        default_scale: number;
      };
    };
/**
 * Bandwidth rule for kernel densities.
 */
export type DensityBandwidth =
  | {
      fixed: number;
    }
  | "silverman"
  | "sheather_jones";
/**
 * Shape of a nonnegative kernel.
 */
export type DensityKernel = "gaussian" | "epanechnikov" | "triangular" | "uniform";
/**
 * Continuous location-scale families estimated by maximum likelihood.
 */
export type DistributionFamily = "normal" | "student_t";
/**
 * Postfix scalar operations. Binary operators consume the left operand
 * followed by the right. A complete formula leaves exactly one value.
 */
export type ModelOp =
  | {
      constant: number;
    }
  | {
      parameter: string;
    }
  | {
      lag: string;
    }
  | {
      current: string;
    }
  | {
      lead: string;
    }
  | {
      shock: string;
    }
  | {
      point: string;
    }
  | "add"
  | "sub"
  | "mul"
  | "div"
  | "neg"
  | "log"
  | "exp"
  | {
      pow: number;
    }
  | {
      integrate: string;
    }
  | {
      expect: string;
    };
/**
 * How a series measures the monthly common factors, newest month first.
 */
export type FactorAggregation = "monthly" | "stock" | "sum" | "average" | "growth";
/**
 * Proper prior in natural parameter units conditional on the model bounds.
 */
export type StructuralPrior =
  | "uniform"
  | {
      normal: {
        /**
         * Untruncated location.
         */
        mean: number;
        /**
         * Positive untruncated standard deviation.
         */
        sd: number;
      };
    };
/**
 * Point at which to report likelihood, identification and smoothing.
 */
export type EstimationMethod = "evaluate" | "maximum_likelihood" | "posterior_mode";
/**
 * Transition kernel on unconstrained coordinates with identity mass matrix.
 */
export type ModelKernel =
  | "random_walk"
  | {
      hmc: {
        /**
         * Positive leapfrog step count per transition, at most 1024.
         */
        steps: number;
      };
    }
  | {
      nuts: {
        /**
         * Positive cap on binary tree depth, at most 10.
         */
        max_depth: number;
      };
    };
/**
 * Terminal event for a traded security. The issuer may continue to trade other instruments.
 */
export type SignalExitKind = "default" | "delisting";
/**
 * Meaning of supplied endpoints, preserved without recomputation.
 */
export type ExhibitInterval = "confidence" | "credible" | "prediction" | "simultaneous" | "sensitivity";
/**
 * Typed model outputs or already labelled paths for additional estimators.
 *
 * Supply one external tag. Every view copies stored values without
 * inference, coverage changes, percentage conversion or presentation rounding.
 */
export type ExhibitData =
  | {
      series: ExhibitSeries[];
    }
  | {
      transfer: {
        /**
         * Squared output units per cycle per observation.
         */
        density_unit: string;
        /**
         * Transfer result, including the response field of an AR or Burg spectrum.
         */
        fit: TransferFit;
        /**
         * Output units per unit input for gain and both complex components.
         */
        gain_unit: string;
      };
    }
  | {
      filter_response: FilterResponseFit;
    }
  | {
      bayesian_var: {
        /**
         * Draw summaries by lead and variable, including future shocks.
         */
        fit: BayesianVarFit;
        /**
         * Measurement units in model order.
         */
        units: string[];
      };
    }
  | {
      tvp_var: {
        /**
         * Posterior predictive summaries in lead-major order.
         */
        fit: TvpVarFit;
        /**
         * Measurement units in model order.
         */
        units: string[];
      };
    }
  | {
      draw_diagnostics: {
        /**
         * Stored chain summaries, with gaps for unavailable estimates.
         */
        fit: DrawSummary;
        /**
         * Unique labels in summary order.
         */
        names: string[];
      };
    }
  | {
      particle: {
        /**
         * Chronological or tempered filter output.
         */
        fit: ParticleFit;
        /**
         * Observed scalar level unit.
         */
        unit: string;
      };
    }
  | {
      choice: ChoiceFit;
    }
  | {
      censored: {
        /**
         * Stored values in training row order.
         */
        fit: CensoredFit;
        /**
         * Observed outcome unit.
         */
        unit: string;
      };
    }
  | {
      rolling: {
        /**
         * Stored coefficients and confidence limits.
         */
        fit: RollingFit;
        /**
         * Coefficient units in term order, including any intercept.
         */
        units: string[];
      };
    }
  | {
      dynamic_factor: DynamicFactorFit;
    }
  | {
      transition: {
        /**
         * Structural path in solution order.
         */
        fit: TransitionFit;
        /**
         * Level units in variable order.
         */
        units: string[];
      };
    }
  | {
      ardl: {
        /**
         * Stored quarterly estimation residuals.
         */
        fit: ArdlFit;
        /**
         * Outcome measurement unit.
         */
        unit: string;
      };
    }
  | {
      ardl_bounds: {
        /**
         * Distributed lag results including asymmetric driver branches.
         */
        fit: ArdlBoundsFit;
        /**
         * Response units per driver step in expanded driver order.
         */
        units: string[];
      };
    }
  | {
      ardl_prediction: {
        /**
         * Frozen-equation mean forecasts.
         */
        fit: ArdlPrediction;
        /**
         * Target measurement unit.
         */
        unit: string;
        /**
         * Target series name.
         */
        variable: string;
      };
    }
  | {
      ardl_simulation: {
        /**
         * Stored summaries, with gaps for failed replications.
         */
        fit: ArdlSimulation;
        /**
         * Target measurement unit.
         */
        unit: string;
        /**
         * Target series name.
         */
        variable: string;
      };
    }
  | {
      risk_replay: {
        /**
         * Signed tail forecasts including missing or failed submissions.
         */
        fit: RiskReplay;
        /**
         * Decimal return or profit and loss unit shared by all paths.
         */
        unit: string;
      };
    }
  | {
      policy_shifts: CounterfactualFit;
    }
  | {
      decomposition: {
        /**
         * Matched additive or multiplicative decomposition.
         */
        fit: DecompositionFit;
        /**
         * Output table unit for additive changes. Ratios use dimensionless units.
         */
        unit: string;
      };
    }
  | {
      shocks: {
        /**
         * Stored result with variable and shock axes in model order.
         */
        fit: ShockFit;
        /**
         * One original measurement unit per response.
         */
        units: string[];
        /**
         * Result block to expose.
         */
        view: ExhibitShockView;
      };
    }
  | {
      dynamics: {
        /**
         * Structural result with named innovations.
         */
        fit: DynamicsFit;
        /**
         * Measurement units in variable order.
         */
        units: string[];
        /**
         * Result block to expose.
         */
        view: ExhibitDynamicView;
      };
    }
  | {
      var: {
        /**
         * Recursive VAR results.
         */
        fit: VarFit;
        /**
         * Measurement units in response order.
         */
        units: string[];
        /**
         * Result block to expose.
         */
        view: ExhibitDynamicView;
      };
    }
  | {
      bvar: {
        /**
         * Stored horizons and pointwise predictive percentiles.
         */
        fit: BvarFit;
        /**
         * Measurement units in model order.
         */
        units: string[];
      };
    }
  | {
      conditional_var: {
        /**
         * Unrestricted and conditioned scenario paths.
         */
        fit: ConditionalVarFit;
        /**
         * Driver units in the order common to all scenarios.
         */
        units: string[];
      };
    }
  | {
      quantile: {
        /**
         * Fitted conditional quantiles.
         */
        fit: QuantileFit;
        /**
         * One coefficient unit per term, including any intercept.
         */
        units: string[];
      };
    }
  | {
      iv: {
        /**
         * Second stage fit.
         */
        fit: IvFit;
        /**
         * Response or common coefficient unit.
         */
        unit: string;
        /**
         * Selected diagnostic, subject to availability in the fit.
         */
        view: ExhibitLinearView;
      };
    }
  | {
      fixed_effects: {
        /**
         * Fitted panel with absorbed effects.
         */
        fit: FeFit;
        /**
         * Response or common coefficient unit.
         */
        unit: string;
        /**
         * Selected diagnostic, subject to availability in the fit.
         */
        view: ExhibitLinearView;
      };
    }
  | {
      logit: LogitFit;
    }
  | {
      count: CountFit;
    }
  | {
      robust: {
        /**
         * Fitted robust regression.
         */
        fit: RobustFit;
        /**
         * Original outcome unit.
         */
        unit: string;
      };
    }
  | {
      hp: {
        /**
         * Historical HP or boosted HP decomposition.
         */
        fit: HpFit;
        /**
         * Units shared by trend and cycle.
         */
        unit: string;
        /**
         * Original series label.
         */
        variable: string;
      };
    }
  | {
      seasonal: {
        /**
         * Adjustment result with available components.
         */
        fit: SeasonalFit;
        /**
         * Unit for levels and additive effects. Multipliers use ratios.
         */
        unit: string;
      };
    }
  | {
      garch: {
        /**
         * GARCH-family fit including initialization.
         */
        fit: GarchFit;
        /**
         * Squared return unit, without annualization.
         */
        variance_unit: string;
      };
    }
  | {
      volatility_forecast: {
        /**
         * Forecast conditional on fitted coefficients.
         */
        fit: VolatilityForecast;
        /**
         * One-period return unit.
         */
        unit: string;
        /**
         * Corresponding squared return unit.
         */
        variance_unit: string;
      };
    }
  | {
      kalman: {
        /**
         * Stored conditional means by date.
         */
        fit: KalmanFit;
        /**
         * Names in state order, or observation order for forecasts.
         */
        names: string[];
        /**
         * One measurement unit per supplied name.
         */
        units: string[];
        /**
         * Conditional means to expose.
         */
        view: ExhibitStateView;
      };
    }
  | {
      linear_state: {
        /**
         * Fitted state space output including initialization.
         */
        fit: LinearStateFit;
        /**
         * Names in state order, or observation order for forecasts.
         */
        names: string[];
        /**
         * One measurement unit per supplied name.
         */
        units: string[];
        /**
         * Conditional means to expose.
         */
        view: ExhibitStateView;
      };
    }
  | {
      regime: RegimeFit;
    }
  | {
      switching: SwitchingFit;
    }
  | {
      pca: PcaFit;
    }
  | {
      static_factor: {
        /**
         * Original-unit results by row and series.
         */
        fit: StaticFactorFit;
        /**
         * Measurement units in series order.
         */
        units: string[];
      };
    }
  | {
      sarima: {
        /**
         * Fitted seasonal model. Coverage is not stored in this result.
         */
        fit: SarimaFit;
        /**
         * Unit of the reported point forecasts.
         */
        unit: string;
        /**
         * Original observation name.
         */
        variable: string;
      };
    }
  | {
      did: {
        /**
         * Difference-in-differences result.
         */
        fit: DidFit;
        /**
         * Outcome unit.
         */
        unit: string;
        /**
         * Outcome name.
         */
        variable: string;
      };
    }
  | {
      projection: {
        /**
         * Pooled or state-dependent results.
         */
        fit: ProjectionFit;
        /**
         * Intervention label.
         */
        shock: string;
        /**
         * Request joint limits. Defaults to stored pointwise limits.
         */
        simultaneous?: boolean;
        /**
         * Outcome per unit of intervention.
         */
        unit: string;
        /**
         * Outcome name.
         */
        variable: string;
      };
    }
  | {
      linear: {
        /**
         * Fitted linear model.
         */
        fit: LinearFit;
        /**
         * Response or common coefficient unit. Influence measures use dimensionless units.
         */
        unit: string;
        /**
         * Selected diagnostic.
         */
        view: ExhibitLinearView;
      };
    }
  | {
      correlogram: CorrelogramFit;
    }
  | {
      spectrum: {
        /**
         * Unit of cross power, required for a two-series fit.
         */
        cross_unit?: string | null;
        /**
         * Fitted periodogram or averaged spectrum.
         */
        fit: SpectrumFit;
        /**
         * Response unit divided by input unit, required for a two-series fit.
         */
        gain_unit?: string | null;
        /**
         * Unit for input power, required for a two-series fit.
         */
        other_power_unit?: string | null;
        /**
         * Unit for response power, for example squared percent per bin.
         */
        power_unit: string;
      };
    }
  | {
      revision: {
        /**
         * Paired-vintage comparison in original units.
         */
        fit: SeasonalRevision;
        /**
         * Original level unit.
         */
        unit: string;
        /**
         * Income, production or other measured variable.
         */
        variable: string;
      };
    }
  | {
      network: {
        /**
         * Network equilibrium with labelled sectors and factors.
         */
        fit: NetworkFit;
        /**
         * Monetary unit of the input table.
         */
        unit: string;
        /**
         * Result block to expose.
         */
        view: ExhibitNetworkView;
      };
    }
  | {
      policy: {
        /**
         * Stored dated policy scenario.
         */
        fit: CounterfactualFit;
        /**
         * Measurement units in outcome order.
         */
        units: string[];
      };
    }
  | {
      arima: {
        /**
         * ARIMA result in the original series unit.
         */
        fit: ArimaFit;
        /**
         * Original unit of the forecast.
         */
        unit: string;
        /**
         * Series name.
         */
        variable: string;
      };
    };
/**
 * Time-series filter whose theoretical transfer function is evaluated.
 */
export type ResponseFilter =
  | {
      hp_trend: {
        /**
         * Finite nonnegative second-difference penalty.
         */
        lambda: number;
      };
    }
  | {
      hp_cycle: {
        /**
         * Finite nonnegative second-difference penalty.
         */
        lambda: number;
      };
    }
  | {
      baxter_king: {
        /**
         * Longest cycle length in observations, above low.
         */
        high: number;
        /**
         * Shortest cycle length in observations, at least two.
         */
        low: number;
        /**
         * Positive truncation length on each side.
         */
        order: number;
      };
    }
  | {
      hamilton_difference: {
        /**
         * Positive difference lag in observations.
         */
        horizon: number;
      };
    };
/**
 * Screen complete post-training parameter paths using frozen-date companion roots.
 */
export type TvpStability = "all" | "terminal" | "every_date";
/**
 * Dated path equations and treatment of bounds.
 */
export type TransitionMethod = "perfect_foresight" | "occ_bin" | "complementarity";
/**
 * Views of an identified structural impulse model.
 */
export type ExhibitShockView =
  "response" | "fevd" | "generalized_response" | "generalized_fevd" | "normalized_fevd" | "history";
/**
 * Output coordinate blocks shared by VARs and solved structural dynamics.
 */
export type ExhibitDynamicView = "response" | "fevd" | "forecast";
/**
 * Linear estimates and observation diagnostics.
 */
export type ExhibitLinearView = "coefficients" | "residuals" | "leverage" | "cook";
/**
 * Transformation before regression and decomposition.
 */
export type SeasonalTransform = "additive" | "log" | "auto";
/**
 * How observed components combine on the original scale.
 */
export type SeasonalScale = "additive" | "multiplicative";
/**
 * Intervention profile on transformed levels.
 */
export type SeasonalKind = "additive_outlier" | "level_shift" | "temporary_change";
/**
 * Decomposition of regression-adjusted observations.
 */
export type SeasonalMethod = "x11" | "seats";
/**
 * Conditional information set for state estimates or observation forecasts.
 */
export type ExhibitStateView = "predicted" | "filtered" | "smoothed" | "forecast";
/**
 * Network quantities with sector or factor labels.
 */
export type ExhibitNetworkView =
  | "prices"
  | "sales"
  | "profits"
  | "cost_shares"
  | "quantities"
  | "markups"
  | "household_shares"
  | "wages"
  | "factor_payments"
  | "endowments";
/**
 * Choice of panel partition after label selection.
 */
export type ExhibitGrouping = "variable" | "shock" | "group" | "series" | "overlay";
/**
 * Conditional distribution of the forecast coordinates.
 */
export type ForecastLaw =
  | {
      normal: {
        /**
         * Symmetric positive definite covariance in products of those units, by row.
         */
        covariance: number[][];
        /**
         * Conditional mean of each series in input order.
         */
        mean: number[];
      };
    }
  | {
      unit_uniform: {
        /**
         * Number of independent uniform coordinates.
         */
        dimension: number;
      };
    };
/**
 * Retained dimension of one centered block.
 */
export type FactorRank =
  | {
      fixed: {
        /**
         * Number of axes in decreasing singular value order.
         */
        rank: number;
      };
    }
  | "bai_ng1"
  | "bai_ng2"
  | "bai_ng3"
  | "eigen_ratio"
  | "growth_ratio"
  | "onatski";
/**
 * Estimation after extracting the release vintage.
 */
export type FactorMethod = "two_step" | "em";
/**
 * Conditional objective for alternating regressions.
 */
export type FactorQuantileSolver =
  | "exact"
  | {
      smooth: {
        /**
         * Distribution scaled by the residual bandwidth.
         */
        kernel: FactorSmoothingKernel;
      };
    };
/**
 * Unit-scale convolution kernels for smooth check loss.
 */
export type FactorSmoothingKernel = "gaussian" | "logistic" | "epanechnikov";
/**
 * Estimation method for an augmented VAR.
 */
export type FactorVarMethod =
  | "two_step"
  | {
      gibbs: {
        /**
         * Initial discarded sweeps.
         */
        burn: number;
        /**
         * Retained consecutive sweeps, at least two.
         */
        draws: number;
        /**
         * PCG stream seed.
         */
        seed: number;
        /**
         * Positive Minnesota prior lag standard deviation at lag one.
         */
        tightness: number;
      };
    }
  | {
      quantile: {
        /**
         * Maximum alternating sweeps per probability.
         */
        iterations: number;
        /**
         * Strictly increasing probabilities in (0,1).
         */
        quantiles: number[];
        /**
         * Relative objective tolerance in (0,1).
         */
        tolerance: number;
      };
    }
  | {
      variational: {
        /**
         * Maximum mean-field sweeps per probability.
         */
        iterations: number;
        /**
         * Strictly increasing probabilities in (0,1).
         */
        quantiles: number[];
        /**
         * Positive fixed asymmetric Laplace scale in measurement units.
         */
        scale: number;
        /**
         * Relative fitted-component tolerance in (0,1).
         */
        tolerance: number;
      };
    };
/**
 * Switchable determinants of embodied production flows.
 */
export type FootprintFactor = "intensity" | "technology" | "final_demand" | "level" | "mix" | "destination";
/**
 * Source of the lagged variance driver. All releases must precede the target date.
 */
export type VarianceDriver =
  | {
      macro: {
        /**
         * Slow period ordinals, publication days and finite observations.
         */
        releases: MidasRelease[];
      };
    }
  | {
      rolling: {
        /**
         * Optional proxy close prices including an initial price. Use squared
         * log price ratios instead of squared input returns when supplied.
         */
        closes?: number[] | null;
        /**
         * Number of consecutive returns per realized sum, at least one.
         */
        window: number;
      };
    }
  | {
      fixed: {
        /**
         * One nondecreasing block code per return. The final block is
         * complete at forecast time.
         */
        blocks: number[];
        /**
         * Optional positive prices including an initial close, as for rolling.
         */
        closes?: number[] | null;
      };
    };
/**
 * Economic law and the parameters defining its population and latent quantities.
 */
export type GeneratorDesign =
  | {
      family: "cross";
      parameters: {
        /**
         * Intercept then slopes on one or more unit-variance normal predictors.
         */
        beta: number[];
        /**
         * Observation, endogeneity, selection or assignment mechanism.
         */
        outcome: CrossOutcome;
      };
    }
  | {
      family: "propensity";
      parameters: {
        /**
         * Intercept and predictor slopes determining log odds of treatment.
         */
        assignment: number[];
        /**
         * Treated minus untreated outcome in levels.
         */
        effect: number;
        /**
         * Intercept and slopes for the untreated conditional mean.
         */
        outcome: number[];
      };
    }
  | {
      family: "hac";
      parameters: {
        /**
         * Stationary autoregressive slope with unit innovation variance.
         */
        rho: number;
      };
    }
  | {
      family: "panel";
      parameters: {
        /**
         * Intercept and contemporary regressor slope.
         *
         * @minItems 2
         * @maxItems 2
         */
        beta: [number, number];
        /**
         * Standard deviation of a common date shock.
         */
        common_std: number;
        /**
         * Unit-effect loading on the entity's mean regressor.
         */
        mundlak: number;
        /**
         * Observations per entity, dividing the retained row count.
         */
        periods: number;
        /**
         * Lagged dependent-variable coefficient, initial level zero.
         */
        persistence: number;
        /**
         * AR coefficient on idiosyncratic disturbances initialized at zero.
         */
        serial: number;
      };
    }
  | {
      family: "staggered";
      parameters: {
        /**
         * One-based adoption date per entity, zero for never treated.
         */
        cohorts: number[];
        /**
         * Effects by entity then nonnegative event time, empty for never treated.
         */
        effects: number[][];
        /**
         * Slope on negative event times, zero for parallel trends.
         */
        pretrend: number;
        /**
         * Slope on independent observed controls.
         */
        slope: number;
      };
    }
  | {
      family: "time";
      parameters: TimeDesign;
    }
  | {
      family: "vector";
      parameters: VectorDesign;
    }
  | {
      family: "factors";
      parameters: FactorDesign;
    }
  | {
      family: "multivariate_garch";
      parameters: {
        /**
         * Nonnegative coefficient on own lagged squared innovation.
         */
        alpha: number;
        /**
         * Nonnegative coefficient on own lagged variance, with alpha plus beta below one.
         */
        beta: number;
        /**
         * Lower-triangular correlation factor with unit row norms.
         */
        impact: number[][];
        /**
         * Positive variance intercept by series.
         */
        omega: number[];
      };
    }
  | {
      family: "structural";
      parameters: {
        /**
         * Pre-sample deviations in declared variable order.
         */
        initial: number[];
        /**
         * Independent nonnegative observation error standard deviations.
         */
        measurement_std: number[];
        /**
         * Observable variable names in output order.
         */
        observables: string[];
        /**
         * Approximation order one, two or three.
         */
        order: number;
        /**
         * Structural policy equations and equilibrium controls.
         */
        policy: PolicySpec;
        /**
         * Common nonnegative standard deviation of structural innovations.
         */
        scale: number;
        /**
         * Additive trend per step by observable, zero at the first simulated date.
         */
        trends: number[];
      };
    }
  | {
      family: "policy_effects";
      parameters: {
        /**
         * Correlation between adjacent horizons in [-1,1].
         */
        correlation: number;
        /**
         * Mean effect by horizon, starting at impact.
         */
        effects: number[];
        /**
         * Nonnegative standard deviation common to all horizons.
         */
        std: number;
      };
    };
/**
 * Time-series designs. Rows run forward in time, including burn-in.
 * Unless specified otherwise, all presample shocks and levels are zero.
 * Innovation columns are independent standard normals in the documented order.
 */
export type TimeDesign =
  | {
      /**
       * Stationary ordinary feedback slopes starting at lag one.
       */
      ar: number[];
      /**
       * Number of ordinary integrations, zero through two.
       */
      d: number;
      /**
       * Intercept in the stationary equation.
       */
      intercept: number;
      kind: "arima";
      /**
       * Positive-sign ordinary shock slopes starting at lag one.
       */
      ma: number[];
      /**
       * Positive seasonal period, one only when both seasonal factors are empty.
       */
      period: number;
      /**
       * Stationary seasonal feedback starting at lag period.
       */
      seasonal_ar?: number[];
      /**
       * Positive-sign seasonal shock slopes starting at lag period.
       */
      seasonal_ma?: number[];
      /**
       * Positive innovation standard deviation.
       */
      sigma: number;
    }
  | {
      /**
       * Cycle specification.
       */
      cycle: TimeCycle;
      /**
       * Drift per date.
       */
      drift: number;
      kind: "trend_cycle";
      /**
       * Nonnegative measurement shock scale.
       */
      noise_sigma: number;
      /**
       * Nonnegative trend shock scale, zero for deterministic trend.
       */
      trend_sigma: number;
    }
  | {
      /**
       * Root angle, modulus and shock dispersion.
       */
      cycle: TimeCycle;
      kind: "ar2_peak";
    }
  | {
      /**
       * Response per unit of lagged driver.
       */
      gain: number;
      kind: "lagged_pair";
      /**
       * Nonnegative delay in observations, shorter than the simulated history.
       */
      lag: number;
      /**
       * Nonnegative response noise scale.
       */
      sigma: number;
    }
  | {
      /**
       * k state intercepts.
       */
      drift: number[];
      /**
       * Presample state vector of length k.
       */
      initial: number[];
      kind: "state_space";
      /**
       * m by k measurement loadings.
       */
      measurement: number[][];
      /**
       * m by r measurement innovation loadings.
       */
      noise: number[][];
      /**
       * m measurement intercepts.
       */
      offset: number[];
      /**
       * k by q process innovation loadings.
       */
      process: number[][];
      /**
       * k by k state transition, in rows.
       */
      transition: number[][];
    }
  | {
      kind: "unit_root_pair";
      /**
       * Select the null and alternative paths.
       */
      pair: TimePair;
    }
  | {
      /**
       * Stationary feedback slopes starting at lag one.
       */
      ar: number[];
      /**
       * Response intercept.
       */
      intercept: number;
      kind: "ardl";
      /**
       * Negative partial-sum slopes, starting at impact. Omit for linear ARDL.
       */
      negative?: number[] | null;
      /**
       * Driver persistence in (−1,1]. One gives a random walk.
       */
      rho: number;
      /**
       * Positive response innovation scale.
       */
      sigma: number;
      /**
       * Current and lagged driver slopes, or positive partial-sum slopes in NARDL.
       */
      weights: number[];
    }
  | {
      /**
       * One adjustment speed per group in (−2,0), at least two groups.
       */
      adjustment: number[];
      /**
       * Group slopes on current driver differences.
       */
      impact: number[];
      kind: "pmg";
      /**
       * Positive response shock scales by group.
       */
      sigma: number[];
      /**
       * Common long-run slope.
       */
      slope: number;
    }
  | {
      /**
       * Unit-variance law. Generalized error with shape one gives Laplace.
       */
      distribution: VarianceLaw;
      /**
       * Positive variance at the first simulated row.
       */
      initial_variance: number;
      kind: "garch";
      /**
       * Return mean.
       */
      mean: number;
      /**
       * ARCH, GARCH, threshold, exponential, power, integrated, component or fractional dynamics.
       */
      model: VarianceModel;
      /**
       * Intercept as in the selected variance equation.
       */
      omega: number;
    }
  | {
      /**
       * Standardized return law applied after the leverage coupling.
       */
      distribution: VarianceLaw;
      kind: "sv";
      /**
       * Correlation of today's normal return driver with tomorrow's log-variance shock.
       */
      leverage: number;
      /**
       * Long-run mean log variance.
       */
      mean: number;
      /**
       * Log-variance persistence in (−1,1).
       */
      rho: number;
      /**
       * Positive log-variance innovation scale.
       */
      sigma: number;
    }
  | {
      /**
       * Regime feedback slopes in (−1,1).
       *
       * @minItems 2
       * @maxItems 2
       */
      ar: [number, number];
      /**
       * Lower and upper regime intercepts.
       *
       * @minItems 2
       * @maxItems 2
       */
      intercept: [number, number];
      kind: "switching";
      /**
       * Positive regime innovation scales. Smooth transitions mix these linearly.
       *
       * @minItems 2
       * @maxItems 2
       */
      sigma: [number, number];
      /**
       * Upper-regime membership rule.
       */
      transition: TimeTransition;
    }
  | {
      kind: "midas";
      /**
       * High-frequency observations per low-frequency row, at least two.
       */
      ratio: number;
      /**
       * High-frequency persistence in (−1,1).
       */
      rho: number;
      /**
       * Nonnegative low-frequency response innovation scale.
       */
      sigma: number;
      /**
       * Loading on the weighted driver.
       */
      slope: number;
      /**
       * Weights starting at the current period's last high-frequency value.
       */
      weights: TimeWeights;
    };
/**
 * Paired test designs. Scalar pairs use one innovation and return h0,h1.
 * Dated changes use zero-based indices including burn-in.
 */
export type TimePair =
  | {
      /**
       * Constant in both levels.
       */
      constant: number;
      kind: "root";
      /**
       * Stable AR slope.
       */
      rho: number;
      /**
       * Reverse the order for a stationarity null.
       */
      stationary_null: boolean;
      /**
       * Deterministic trend per date starting at date one.
       */
      trend: number;
    }
  | {
      /**
       * First affected date.
       */
      at: number;
      kind: "break";
      /**
       * Level change.
       */
      level: number;
      /**
       * Stable AR slope.
       */
      rho: number;
      /**
       * Slope change beginning after the first affected date.
       */
      trend: number;
    }
  | {
      kind: "seasonal";
      /**
       * Seasonal period greater than one.
       */
      period: number;
      /**
       * Stable seasonal slope.
       */
      rho: number;
    }
  | {
      /**
       * Nonzero sine amplitude.
       */
      amplitude: number;
      kind: "fourier";
      /**
       * Period in dates above two.
       */
      period: number;
    }
  | {
      /**
       * First explosive date after the initial observation.
       */
      at: number;
      kind: "explosive";
      /**
       * Slope above one.
       */
      rho: number;
    }
  | {
      kind: "cointegrated";
      /**
       * Stationary residual slope.
       */
      rho: number;
      /**
       * Nonzero cointegrating loading.
       */
      slope: number;
    }
  | {
      kind: "granger";
      /**
       * Stationary own-lag feedback.
       */
      rho: number;
      /**
       * Nonzero loading on lagged x under the alternative.
       */
      slope: number;
    }
  | {
      /**
       * Pairwise innovation correlation in [0,1).
       */
      correlation: number;
      /**
       * Number of groups, at least two.
       */
      groups: number;
      kind: "panel";
      /**
       * Stationary alternative slope.
       */
      rho: number;
    }
  | {
      kind: "non_gaussian";
      /**
       * Degrees of freedom above two.
       */
      nu: number;
    }
  | {
      /**
       * First affected date.
       */
      at: number;
      kind: "heteroskedastic";
      /**
       * Positive post-split scale different from one.
       */
      scale: number;
    };
/**
 * Dated regime rules applied before generating each return.
 */
export type TimeTransition =
  | {
      kind: "markov";
      /**
       * Probability of staying in the same regime, by current state.
       *
       * @minItems 2
       * @maxItems 2
       */
      stay: [number, number];
      /**
       * Whether the presample state is upper.
       */
      upper: boolean;
    }
  | {
      kind: "threshold";
      /**
       * Strict lower bound for upper membership.
       */
      threshold: number;
    }
  | {
      /**
       * Center of the transition.
       */
      center: number;
      /**
       * Use one minus a Gaussian kernel instead of the logistic link.
       */
      exponential: boolean;
      kind: "smooth";
      /**
       * Positive slope in inverse response units, or inverse squared units for exponential.
       */
      speed: number;
    };
/**
 * Temporal aggregation and mixed-frequency lag shapes.
 */
export type TimeWeights =
  | {
      kind: "sum";
    }
  | {
      kind: "average";
    }
  | {
      kind: "fixed";
      /**
       * Nonempty values in newest-to-oldest order.
       */
      values: number[];
    }
  | {
      /**
       * Coefficients on integer lag powers starting at one.
       */
      coefficients: number[];
      kind: "exp_almon";
      /**
       * Number of high-frequency lags including impact.
       */
      length: number;
    };
/**
 * Multivariate designs. Observations are chronological with variables
 * x1, x2, … in equation order unless otherwise indicated. Latent series
 * in truth include burn-in. All stochastic recursions start from zero
 * unless explicitly specified.
 */
export type VectorDesign =
  | {
      kind: "var";
      /**
       * Coefficients and population response horizon.
       */
      law: VectorLaw;
    }
  | {
      kind: "independent";
      /**
       * Structural coefficients.
       */
      law: VectorLaw;
      /**
       * One marginal per shock.
       */
      margins: VectorInnovation[];
    }
  | {
      kind: "heteroskedastic";
      /**
       * Structural coefficients.
       */
      law: VectorLaw;
      /**
       * Within-date shock variance process.
       */
      path: VariancePath;
    }
  | {
      kind: "svarma";
      /**
       * Structural coefficients.
       */
      law: VectorLaw;
      /**
       * Theta1 through Thetaq acting on previous reduced-form shocks B e.
       */
      ma: number[][][];
      /**
       * One marginal per structural shock.
       */
      margins: VectorInnovation[];
    }
  | {
      /**
       * Loading matrix alpha with variables in rows and relations in columns.
       */
      adjustment: number[][];
      /**
       * Matrix beta with the same shape. Errors are beta transpose times levels.
       */
      cointegrating: number[][];
      /**
       * Short-run lag matrices on first differences in ascending lag order.
       */
      differences: number[][][];
      /**
       * Final included impulse horizon.
       */
      horizon: number;
      /**
       * Square structural loading matrix.
       */
      impact: number[][];
      /**
       * Unrestricted constant in differences, zero if absent.
       */
      intercept?: number[] | null;
      kind: "vecm";
    }
  | {
      /**
       * Nonempty vector of long-run regression slopes.
       */
      beta: number[];
      /**
       * Correlation of the disturbance with the first increment in [-1,1].
       */
      correlation: number;
      kind: "cointegrated";
      /**
       * Positive disturbance standard deviation.
       */
      scale: number;
      /**
       * Generate an independent random walk for y instead.
       */
      spurious: boolean;
    }
  | {
      kind: "panel_var";
      /**
       * Common law applied to deviations from unit offsets.
       */
      law: VectorLaw;
      /**
       * Nonnegative standard deviation of each offset.
       */
      spread: number;
      /**
       * Positive number of units.
       */
      units: number;
    }
  | {
      /**
       * Outcome effect on impact.
       */
      effect: number;
      /**
       * Last horizon of the outcome response with persistence 0.5.
       */
      horizon: number;
      kind: "projection_iv";
      /**
       * Instrument loading in the first stage, including zero for weak designs.
       */
      relevance: number;
    }
  | {
      /**
       * Expansion lag matrices, matching the recession lag count.
       */
      expansion: number[][][];
      kind: "state_dependent";
      /**
       * Recession law and common intercept and impact.
       */
      law: VectorLaw;
      /**
       * Positive logistic transition steepness.
       */
      speed: number;
    };
/**
 * Independent, centered, variance-one structural innovation marginal.
 * Each coordinate uses one standard normal driver, followed after the
 * primary block by one auxiliary driver per mixture or skew-normal margin.
 */
export type VectorInnovation =
  | {
      kind: "gaussian";
    }
  | {
      /**
       * Finite degrees of freedom above two.
       */
      df: number;
      kind: "student";
    }
  | {
      kind: "laplace";
    }
  | {
      kind: "mixture";
      /**
       * Probability of the upper mode in (0, 1).
       */
      probability: number;
      /**
       * Positive separation in component standard deviations.
       */
      separation: number;
    }
  | {
      kind: "skew";
    }
  | {
      kind: "skew_normal";
      /**
       * Finite direct shape parameter. Zero gives a Gaussian.
       */
      shape: number;
    }
  | {
      kind: "ged";
      /**
       * Power exponent in [0.25, 10]. Two gives a Gaussian.
       */
      shape: number;
    };
/**
 * Conditional variances by shock. Each regime interpolates from unit
 * variances to the declared alternative. Markov and smooth switches read
 * an additional standard normal driver after the structural shocks.
 */
export type VariancePath =
  | {
      kind: "markov";
      /**
       * Probability of remaining in state one.
       */
      stay_high: number;
      /**
       * Probability of remaining in state zero.
       */
      stay_low: number;
      /**
       * Positive variances in state one.
       */
      variances: number[];
    }
  | {
      kind: "smooth";
      /**
       * Positive steepness multiplying the latent state.
       */
      speed: number;
      /**
       * Positive variances at weight one.
       */
      variances: number[];
    }
  | {
      /**
       * First high-regime date, zero-based including burn-in.
       */
      at: number;
      kind: "external";
      /**
       * Positive variances on and after the break.
       */
      variances: number[];
    }
  | {
      /**
       * Nonnegative weight on the previous scaled structural shock squared.
       */
      alpha: number;
      /**
       * Nonnegative persistence with alpha plus beta below one.
       */
      beta: number;
      kind: "garch";
    };
/**
 * Reproducible primitive randomness, independent of the economic model's shock transformation.
 */
export type GeneratorSource =
  | {
      /**
       * Rectangular finite matrix in the selected design's draw order.
       */
      innovations: number[][];
      kind: "fixed";
    }
  | {
      kind: "seeded";
      /**
       * Zero-based replicate passed to Core's path stream mixer.
       */
      replicate: number;
      /**
       * Unsigned 64-bit seed in decimal digits, preserving every bit across hosts.
       */
      seed: string;
    };
/**
 * Weight on the vector of sample mean moments.
 */
export type GmmWeighting = "identity" | "two_stage" | "two_step";
/**
 * Continuous reference family with a specified parameter order.
 */
export type GoodnessDistribution =
  "normal" | "exponential" | "logistic" | "gumbel" | "gamma" | "weibull" | "chi_squared";
/**
 * Discrepancy between empirical and null distribution functions.
 */
export type GoodnessTest = "anderson_darling" | "kolmogorov_smirnov" | "lilliefors" | "cramer_von_mises" | "watson";
/**
 * Estimation rule for the bivariate normal sample-selection model.
 */
export type HeckmanMethod = "two_step" | "joint";
/**
 * How to split benchmark primary costs after removing profits.
 */
export type NetworkFactors =
  | {
      categories: {
        /**
         * Unique labels for the primary factors.
         */
        names: string[];
        /**
         * Nonnegative fractions in factor order summing to one.
         */
        shares: number[];
      };
    }
  | {
      payments: {
        /**
         * Unique labels in column order.
         */
        names: string[];
        /**
         * One row per industry, one payment per factor, excluding profits.
         */
        values: number[][];
      };
    };
/**
 * Method for solving the inner system of log unit costs.
 */
export type NetworkSolver = "newton" | "fixed_point";
/**
 * Information constraint on one Gaussian signal experiment.
 */
export type InformationBudget =
  | {
      bits: number;
    }
  | {
      price: number;
    }
  | "full";
/**
 * Posterior risk, optimal attention and method-specific forecast diagnostics.
 */
export type InformationFit =
  | {
      /**
       * Realized information in bits. Absent for exact revelation of a random state.
       */
      bits?: number | null;
      /**
       * Consensus response to the true state innovation in original coordinates.
       */
      gain: number[][];
      /**
       * Covariance of individual forecast revisions, equal to prior minus posterior.
       */
      innovation: number[][];
      /**
       * Number of fixed point sweeps.
       */
      iterations: number;
      method: "gaussian";
      /**
       * Individual posterior error covariance.
       */
      posterior: number[][];
      /**
       * Marginal loss saved per nat. At zero capacity this is the entry threshold.
       */
      price: number;
      /**
       * Pre-signal error covariance.
       */
      prior: number[][];
      /**
       * Covariance in a revision due to private noise alone.
       */
      private_noise: number[][];
      /**
       * Number of informative signal directions.
       */
      rank: number;
      /**
       * Maximum scaled covariance or marginal value discrepancy.
       */
      residual: number;
      /**
       * Marginal continuation loss per unit of prior uncertainty.
       */
      shadow: number[][];
      /**
       * Population error-on-revision slope for the requested stationary target.
       * Absent on transition paths or when consensus revisions have zero variance.
       */
      slope?: number | null;
      /**
       * State and individual conditional mean stacked in that order, measuring the mean.
       * Supplied for steady-state allocations only.
       */
      system?: KalmanSpec | null;
    }
  | {
      method: "dynamic";
      /**
       * Allocations in chronological order.
       */
      path: InformationAllocation[];
      /**
       * Stationary allocation under the last regime.
       */
      terminal: InformationAllocation;
    }
  | {
      /**
       * Bits per block. Absent for unbounded revelation.
       */
      bits: (number | null)[];
      /**
       * Best-response sweeps.
       */
      iterations: number;
      method: "strategic";
      /**
       * Common price per nat.
       */
      price: number;
      /**
       * Maximum scaled exposure residual.
       */
      residual: number;
      /**
       * Consensus exposure to fundamentals by block.
       */
      responses: number[][];
    }
  | {
      /**
       * Log likelihood of every system, in request order.
       */
      log_likelihoods: number[];
      method: "estimate";
      /**
       * Zero-based index of the first maximal likelihood.
       */
      selected: number;
    }
  | {
      /**
       * Regression diagnostics and coefficients in intercept, revision order.
       */
      fit: LinearFit;
      method: "revisions";
    }
  | {
      /**
       * Solved discrete menus when supplied, in household order.
       */
      choices: (AttentionFit | null)[];
      /**
       * Endogenous updating gains in household order.
       */
      gains: number[];
      /**
       * Population-weighted news-adjusted sequence Jacobian.
       */
      jacobian: number[][];
      method: "household";
    }
  | {
      /**
       * E[y(t) y(t-k)'] of the reported finite filter starting at lag zero.
       */
      autocovariance: number[][][];
      /**
       * Impact through the last requested lag. Response rows, innovation columns.
       * Dispersed systems place common signal errors after fundamental shocks.
       */
      coefficients: number[][][];
      /**
       * Iterations in the tail or consensus fixed point.
       */
      iterations: number;
      method: "sticky";
      /**
       * Largest scaled equilibrium discrepancy.
       */
      residual: number;
      /**
       * Mean-zero shift-register representation of the reported finite filter.
       */
      system: KalmanSpec;
      /**
       * True if the boundary diagnostic exceeds 1e-8.
       */
      truncated: boolean;
      /**
       * Largest remaining cohort mass or boundary response relative to path scale.
       */
      truncation: number;
      /**
       * Cumulative information weights by cohort and lag for sticky systems.
       */
      weights: number[][];
      /**
       * Gaussian frequency-domain log likelihood, excluding the estimated mean.
       */
      whittle?: number | null;
    }
  | {
      /**
       * E[y(t) y(t-k)'] of the reported finite filter starting at lag zero.
       */
      autocovariance: number[][][];
      /**
       * Impact through the last requested lag. Response rows, innovation columns.
       * Dispersed systems place common signal errors after fundamental shocks.
       */
      coefficients: number[][][];
      /**
       * Iterations in the tail or consensus fixed point.
       */
      iterations: number;
      method: "dispersed";
      /**
       * Largest scaled equilibrium discrepancy.
       */
      residual: number;
      /**
       * Mean-zero shift-register representation of the reported finite filter.
       */
      system: KalmanSpec;
      /**
       * True if the boundary diagnostic exceeds 1e-8.
       */
      truncated: boolean;
      /**
       * Largest remaining cohort mass or boundary response relative to path scale.
       */
      truncation: number;
      /**
       * Cumulative information weights by cohort and lag for sticky systems.
       */
      weights: number[][];
      /**
       * Gaussian frequency-domain log likelihood, excluding the estimated mean.
       */
      whittle?: number | null;
    };
/**
 * Information costs or capacity, signals, loss function and updating convention.
 */
export type InformationSpec =
  | {
      /**
       * Capacity, information price or exact information.
       */
      budget: InformationBudget;
      /**
       * Discount on future error costs in [0,1), default zero.
       */
      discount?: number | null;
      /**
       * Positive semidefinite quadratic loss on tracking errors.
       */
      loss: number[][];
      method: "gaussian";
      /**
       * Prior covariance for one decision, or innovation covariance under a transition.
       */
      prior: number[][];
      /**
       * Loadings of a target forecast on the current state, default first coordinate.
       */
      target?: number[] | null;
      /**
       * Stable state transition. Omit for a single independent decision.
       */
      transition?: number[][] | null;
    }
  | {
      /**
       * Intertemporal discount in [0,1).
       */
      discount: number;
      /**
       * Positive semidefinite covariance immediately before the first update.
       */
      initial: number[][];
      /**
       * Current quadratic tracking loss.
       */
      loss: number[][];
      method: "dynamic";
      /**
       * Chronological regimes. The last one persists beyond the path.
       */
      regimes: InformationRegime[];
      /**
       * Stable physical transition in state order.
       */
      transition: number[][];
    }
  | {
      /**
       * Shared bits or common price across the independent signal experiments.
       */
      budget: InformationBudget;
      /**
       * Square strategic coefficients, responding block by source block.
       */
      coupling: number[][];
      /**
       * Direct target exposures, one row per decision block, columns in state order.
       */
      exposures: number[][];
      method: "strategic";
      /**
       * Common prior state covariance.
       */
      prior: number[][];
      /**
       * Positive quadratic loss weight for each block.
       */
      weights: number[];
    }
  | {
      method: "estimate";
      /**
       * Chronological observation rows, with missing cells represented by null.
       */
      observations: (number | null)[][];
      /**
       * Candidate systems returned by Gaussian, sticky or dispersed solutions.
       * Each must measure the same ordered variables in identical units.
       */
      systems: KalmanSpec[];
    }
  | {
      /**
       * Nonnegative Bartlett HAC truncation lag in target periods.
       */
      bandwidth: number;
      /**
       * Consensus forecasts made at the later origin.
       */
      current: number[];
      method: "revisions";
      /**
       * Previous consensus forecasts for the same targets.
       */
      previous: number[];
      /**
       * Realized outcomes in consecutive target-date order.
       */
      realized: number[];
    }
  | {
      /**
       * One or more household types sharing a common date grid.
       */
      households: InformationHousehold[];
      method: "household";
      /**
       * Predictability of news one period ahead, in `[0, 1]`.
       */
      persistence: number;
    }
  | {
      /**
       * Cohort-specific refresh probabilities and equilibrium coefficients.
       */
      cohorts: InformationCohort[];
      /**
       * Same-date structural innovation covariance.
       */
      covariance: number[][];
      /**
       * Number of moving-average coefficients including impact.
       */
      horizon: number;
      /**
       * Square coefficient on the last realization.
       */
      lag: number[][];
      /**
       * Square coefficient on the full-information one-period-ahead expectation.
       */
      lead: number[][];
      method: "sticky";
      /**
       * Optional complete chronological observations by variable for Whittle inference.
       */
      observations?: number[][] | null;
    }
  | {
      /**
       * Covariance of white signal noise shared across observers.
       */
      common: number[][];
      /**
       * Covariance of the fundamental innovations.
       */
      covariance: number[][];
      /**
       * Square loading on consensus, with identity less this loading on fundamentals.
       */
      feedback: number[][];
      /**
       * Number of signal dates retained including today and number of response lags.
       */
      horizon: number;
      method: "dispersed";
      /**
       * Optional complete chronological consensus observations for Whittle inference.
       */
      observations?: number[][] | null;
      /**
       * Covariance of independent white signal noise averaged out of consensus.
       */
      private: number[][];
      /**
       * Stable state transition.
       */
      transition: number[][];
    };
/**
 * Policy for an explicitly requested inverse.
 */
export type InversePolicy =
  | "strict"
  | "pseudo"
  | {
      ridge: number;
    };
/**
 * Publisher and product system for input-output acquisition.
 */
export type IoProvider = "oecd_icio" | "wiod" | "exiobase_pxp" | "exiobase_ixi" | "gloria";
/**
 * Position relative to the mean backward and forward linkage among active sectors.
 */
export type Linkage = "key" | "backward" | "forward" | "independent" | "inactive";
/**
 * The selected document format after optional archive extraction.
 */
export type IoFormat = "csv" | "tsv" | "text" | "xlsx" | "xls";
/**
 * Interpretation of decoded workbook or delimited rows.
 */
export type IoLayout =
  | "generic"
  | {
      oecd_icio: {
        /**
         * Combine Chinese and Mexican subdivisions across all three axes.
         */
        merge_subdivisions: boolean;
        /**
         * Release year 2016, 2018, 2021 or 2023.
         */
        release: number;
      };
    }
  | "wiod2013";
/**
 * Explicit worksheet choice within a workbook.
 */
export type IoSheet =
  | {
      kind: "name";
      value: string;
    }
  | {
      kind: "index";
      value: number;
    };
/**
 * Position of deterministic terms in a Gaussian error-correction system.
 */
export type JohansenCase = "none" | "restricted_constant" | "constant" | "restricted_trend" | "trend";
/**
 * Error control across a prespecified family of hypotheses.
 */
export type PValueAdjustment = "romano_wolf" | "holm" | "bonferroni" | "benjamini_hochberg" | "benjamini_yekutieli";
/**
 * Weight applied to the structural regressors' full-instrument residuals.
 */
export type KClassMethod =
  | {
      fixed: {
        /**
         * Finite weight, zero for OLS and one for two-stage least squares.
         */
        kappa: number;
      };
    }
  | "liml"
  | {
      fuller: {
        /**
         * Positive numerator of the correction, divided by first-stage residual degrees of freedom.
         */
        alpha: number;
      };
    };
/**
 * Neighborhood and polynomial selection.
 */
export type LocalMethod =
  | {
      polynomial: {
        /**
         * Positive radii in x units (standard deviations for Gaussian).
         * Supply several for leave-one-out mean squared error selection.
         */
        bandwidths: number[];
        /**
         * Degree from zero through three.
         */
        degree: number;
        /**
         * Compact shape on the unit radius, or a standard Gaussian.
         */
        kernel: DensityKernel;
      };
    }
  | {
      lowess: {
        /**
         * Number of additional reweighting rounds after the initial fit.
         */
        iterations: number;
        /**
         * Neighborhood fraction in (0, 1]. Uses floor(span times n) nearest rows, at least four.
         */
        span: number;
      };
    };
/**
 * Divisor applied to the complete weighted sum of lag products.
 */
export type LongRunDivisor = "rows" | "rows_minus_one" | "sum";
/**
 * One coefficient to match in the original units of the target series.
 */
export type MatchTarget =
  | {
      /**
       * Periods since impact, starting at zero.
       */
      horizon: number;
      kind: "impulse";
      /**
       * Positive size of the empirical impulse in model innovation standard deviations.
       */
      scale: number;
      /**
       * Model innovation corresponding to the identified shock.
       */
      shock: string;
      /**
       * Observed response in level deviations for this shock size.
       */
      value: number;
      /**
       * Responding endogenous variable.
       */
      variable: string;
    }
  | {
      kind: "autocovariance";
      /**
       * Nonnegative number of periods separating the two observations.
       */
      lag: number;
      /**
       * Label of the lagged series.
       */
      other: string;
      /**
       * Empirical covariance in product units.
       */
      value: number;
      /**
       * Current series label.
       */
      variable: string;
    }
  | {
      kind: "simulated_moment";
      /**
       * Integer exponent from one through four.
       */
      power: number;
      /**
       * Empirical mean of the specified power.
       */
      value: number;
      /**
       * Model series label.
       */
      variable: string;
    }
  | {
      kind: "simulated_covariance";
      /**
       * Lag in periods leaving at least two overlapping observations.
       */
      lag: number;
      /**
       * Lagged model series.
       */
      other: string;
      /**
       * Empirical covariance in product units.
       */
      value: number;
      /**
       * Current model series.
       */
      variable: string;
    };
/**
 * Low-frequency estimate of the fractional order.
 */
export type MemoryMethod = "gph" | "local_whittle";
/**
 * Lag-weight restrictions, applied independently to each driver.
 */
export type MidasWeight = "unrestricted" | "almon" | "exponential_almon" | "beta" | "beta3";
/**
 * Conditioning information for a monthly mixed-frequency VAR.
 */
export type MixedVarParameters =
  | {
      fixed: {
        /**
         * Equation-major, each row beginning with the optional intercept
         * then series in order at lags one through p.
         */
        coefficients: number[];
        /**
         * Positive definite monthly innovation covariance, row-major.
         */
        covariance: number[];
      };
    }
  | {
      minnesota: MinnesotaPrior;
    };
/**
 * Bivariate copula families. Rotation reflects the root at 90 degrees,
 * both margins at 180 and the child at 270. Rotated strengths are positive.
 */
export type VineFamily =
  | "independence"
  | "gaussian"
  | "student_t"
  | "clayton"
  | "clayton90"
  | "clayton180"
  | "clayton270"
  | "gumbel"
  | "gumbel90"
  | "gumbel180"
  | "gumbel270"
  | "frank";
/**
 * Gaussian information score using n log(RSS/n) plus a penalty for k fitted
 * coefficients including the intercept. Common likelihood terms are omitted.
 */
export type SearchCriterion =
  | "aic"
  | "bic"
  | "hqic"
  | {
      ebic: {
        /**
         * Weight between zero (ordinary BIC) and one, inclusive.
         */
        gamma: number;
      };
    };
/**
 * Search on a common sample. Break tied moves in original column order.
 */
export type SearchMethod =
  | "fixed"
  | "forward"
  | "backward"
  | "bidirectional"
  | "best_subset"
  | {
      general_to_specific: {
        /**
         * Stop when all removable terms have two-sided p-values at or below this probability.
         */
        cutoff: number;
      };
    };
/**
 * Weight applied to the mean discrepancy vector.
 */
export type MomentWeighting = "identity" | "supplied" | "optimal" | "two_step" | "iterated" | "cue";
/**
 * Outcome of one historical attempt to measure joint forecast errors.
 */
export type NowcastStatus =
  "accepted" | "cutoff" | "outcome" | "mask" | "lag" | "insufficient_history" | "convergence" | "numerical";
/**
 * Optional single feasible Prais–Winsten transformation of a pooled equation.
 */
export type PanelAr = "none" | "common" | "individual";
/**
 * Restrictions imposed across entities.
 */
export type PanelArdlMethod = "mg" | "pmg" | "dfe";
/**
 * Deterministic terms in the first-difference equation, outside the long-run relation.
 */
export type PanelArdlTrend = "none" | "constant" | "linear";
/**
 * Treatment of persistent heterogeneity in binary panels.
 */
export type PanelChoiceModel = "pooled" | "random" | "correlated" | "conditional";
/**
 * Distribution function for binary response probabilities.
 */
export type PanelLink = "logit" | "probit";
/**
 * Estimator or null test applied to the full panel.
 */
export type PanelCointMethod =
  | {
      mean_group: CointEstimator;
    }
  | {
      pooled: CointEstimator;
    }
  | "pedroni"
  | "kao"
  | "westerlund"
  | "fisher_johansen";
/**
 * Contemporaneous or serial covariance for a panel estimator.
 */
export type PanelCovariance =
  | {
      driscoll_kraay: {
        /**
         * HAC bandwidth below the date count. Positive b sets scale b + 1.
         */
        bandwidth: number;
        /**
         * Quadratic spectral includes all pairs at positive bandwidth. Other windows stop at b.
         */
        kernel: HacKernel;
      };
    }
  | "pairwise"
  | "casewise";
/**
 * Null hypothesis and reference distribution for a static panel.
 */
export type PanelDiagnostic = "fixed_f" | "random_lm" | "hausman" | "wooldridge_ar" | "modified_wald";
/**
 * Identification and transformation used by panel two-stage least squares.
 */
export type PanelIvMethod = "first_difference" | "error_components" | "hausman_taylor";
/**
 * Innovation law used to obtain the finite-sample reference distribution.
 */
export type PanelRootReference = "independent_levels" | "independent_walks" | "correlated_walks";
/**
 * Test used to pool evidence across a balanced panel.
 */
export type PanelRootMethod = "llc" | "ips" | "breitung" | "fisher" | "hadri" | "cips" | "moon_perron" | "panic";
/**
 * Hypothesis being tested. Rejection need not establish a common alternative for every unit.
 */
export type PanelRootNull = "unit_roots" | "stationarity" | "idiosyncratic_unit_roots";
/**
 * Direction of the rejection region.
 */
export type PanelRootTail = "lower" | "upper";
/**
 * Andrews–Lu moment and model selection rule, minimized across candidates.
 */
export type PanelVarCriterion = "aic" | "bic" | "hq";
/**
 * Transformation removing time-invariant entity effects.
 */
export type PanelVarTransform = "fd" | "fod";
/**
 * Nullable data in original row order. Masks cannot hide invalid floating-point values.
 */
export type PreparationValues =
  | {
      float: (number | null)[];
    }
  | {
      integer: (number | null)[];
    }
  | {
      boolean: (boolean | null)[];
    };
/**
 * Missing cells in the selected vintage. Absent periods never become observed rows.
 */
export type PreparationMissing =
  | "keep"
  | "interpolate"
  | "group_mean"
  | {
      factors: {
        /**
         * Positive number of common factors, below the number of selected variables.
         */
        rank: number;
      };
    };
/**
 * Dependence allowed between shock-date observations.
 */
export type ProjectionInference =
  | "white"
  | {
      hac: {
        /**
         * Maximum included lag in calendar periods, including zero.
         */
        bandwidth: number;
      };
    }
  | {
      driscoll_kraay: {
        /**
         * Maximum included lag in calendar periods, including zero.
         */
        bandwidth: number;
      };
    };
/**
 * Shock identification, smoothing or adjustment for horizon regressions.
 */
export type ProjectionMethod =
  | "linear"
  | {
      iv: {
        /**
         * Strictly increasing candidate effects in outcome units per shock unit.
         */
        grid: number[];
      };
    }
  | {
      joint_gmm: {
        /**
         * Excluded instruments in original observation order. Exclude controls and constant.
         */
        instruments: number[][];
      };
    }
  | {
      smooth: {
        /**
         * Strictly increasing knots strictly inside the horizon range.
         */
        knots: number[];
        /**
         * Positive multiplier on summed squared second differences of basis coefficients.
         */
        penalty: number;
      };
    }
  | {
      logistic: {
        /**
         * State where each regime has half weight.
         */
        midpoint: number;
        /**
         * Positive transition steepness in reciprocal state units.
         */
        slope: number;
        /**
         * Finite state observations in original row order. The fit lags these by one calendar period.
         */
        states: number[];
      };
    }
  | {
      propensity: {
        /**
         * Include separate linear outcome models in the two arms for doubly robust adjustment.
         */
        augmented: boolean;
        /**
         * Known treatment probabilities in original row order. Omit to estimate binary logit.
         */
        probabilities?: number[] | null;
      };
    };
/**
 * Inference for each requested probability.
 */
export type QuantileInference =
  | {
      kind: "hall_sheather";
    }
  | {
      /**
       * Positive kernel standard deviation in response units.
       */
      bandwidth: number;
      kind: "powell";
    }
  | {
      kind: "pairs";
      /**
       * Seed, replication count, coverage and optional cluster assignments.
       */
      settings: BootstrapSpec;
    };
/**
 * Check-loss minimization method.
 */
export type QuantileSolver =
  | {
      kind: "interior_point";
    }
  | {
      kind: "irls";
      /**
       * Maximum updates per quantile, including smoothed steps.
       */
      max_iterations: number;
      /**
       * Positive relative update and objective tolerance below one.
       */
      tolerance: number;
    };
/**
 * Causal responses to a single innovation at date zero.
 */
export type RealizationSource =
  | {
      responses: {
        /**
         * Nonempty unique shock names in column order.
         */
        inputs: string[];
        /**
         * Nonempty unique measured quantities in row order.
         */
        outputs: string[];
        /**
         * Each date from impact has one flat row-major outputs-by-inputs matrix.
         */
        responses: number[][];
      };
    }
  | {
      household: {
        /**
         * One square pair of date-by-news Jacobians per input, with a common horizon.
         * Only column zero is causal for an unanticipated innovation at date zero.
         */
        jacobians: HouseholdJacobian[];
      };
    };
/**
 * Statistical interpretation of a bound pair.
 */
export type ReportBand = "confidence" | "percentile" | "credible" | "prediction" | "unavailable";
/**
 * Fitted model and original inputs needed to reconstruct the estimation sample.
 */
export type ReportModel =
  | {
      /**
       * Original fit including covariance, interval level and reference degrees of freedom.
       */
      fit: LinearFit;
      kind: "linear";
      /**
       * New flat predictor rows in fitted order for conditional mean inference.
       */
      predict?: number[] | null;
      /**
       * Label for the response equation.
       */
      response: string;
      /**
       * Original positive analytic weights, required exactly for weighted fits.
       */
      weights?: number[] | null;
      /**
       * Flat retained observations by slope, without any implicit intercept.
       */
      x: number[];
      /**
       * Original outcomes in retained row order.
       */
      y: number[];
    }
  | {
      /**
       * Original row-major exogenous controls, omitting the constant. Empty for none.
       */
      controls: number[];
      /**
       * Original excluded instruments, flattened by observation then instrument.
       */
      instruments: number[];
      kind: "iv";
      /**
       * Label for the structural response equation.
       */
      response: string;
      /**
       * Control, treatment and excluded instrument labels, inference and optional panel index.
       */
      spec: IvSpec;
      /**
       * Observed endogenous regressor in outcome row order.
       */
      treatment: number[];
      /**
       * Original outcomes before any singleton pruning.
       */
      y: number[];
    }
  | {
      kind: "fixed_effects";
      /**
       * Label for the response equation.
       */
      response: string;
      /**
       * Predictor labels, panel index, absorption and inference settings.
       */
      spec: FeSpec;
      /**
       * Original row-major predictors before demeaning, excluding absorbed effects.
       */
      x: number[];
      /**
       * Original outcomes before any singleton pruning.
       */
      y: number[];
    }
  | {
      /**
       * Fitted binary model, including estimated probabilities and any ridge penalty.
       */
      fit: LogitFit;
      kind: "logit";
      /**
       * New flat predictor rows for probability predictions, without a constant.
       */
      predict?: number[] | null;
      /**
       * Label for the response equation.
       */
      response: string;
      /**
       * Flat observations by predictor, excluding implicit constant.
       */
      x: number[];
      /**
       * Original outcomes, zero or one in estimation order.
       */
      y: number[];
    }
  | {
      kind: "count";
      /**
       * Original response label.
       */
      response: string;
      /**
       * Select independent-row HC0 covariance over model-based inference. Defaults to false.
       */
      robust?: boolean;
      /**
       * Original counts, regressors, likelihood family and exposure settings.
       */
      spec: CountSpec;
    }
  | {
      kind: "censored";
      /**
       * Original response label.
       */
      response: string;
      /**
       * Original sample, latent distribution and observation limits.
       */
      spec: CensoredSpec;
    }
  | {
      kind: "choice";
      /**
       * Original response label.
       */
      response: string;
      /**
       * Category codes, predictor labels and original choice design.
       */
      spec: ChoiceSpec;
    }
  | {
      /**
       * Stored Huber estimates, diagnostics and any bootstrap summary.
       */
      fit: RobustFit;
      kind: "robust";
      /**
       * Optional new predictor rows in fitted order, omitting implicit constants.
       */
      predict?: number[] | null;
      /**
       * Original response label.
       */
      response: string;
    }
  | {
      /**
       * Stored estimates and bootstrap summaries in increasing quantile order.
       */
      fit: QuantileFit;
      kind: "quantile";
      /**
       * Optional new predictor rows in fitted order, omitting implicit constants.
       */
      predict?: number[] | null;
      /**
       * Original response label.
       */
      response: string;
    }
  | {
      kind: "ardl";
      /**
       * Distinct fiscal quarter ordinals aligned with the outcomes.
       */
      periods: number[];
      /**
       * Optional future periods and predictors for recursive prediction.
       */
      predict?: ArdlPredictionSpec | null;
      /**
       * Label for the response equation.
       */
      response: string;
      /**
       * Candidate lag orders, predictor labels, seasonality and sample start.
       */
      spec: ArdlSpec;
      /**
       * Original row-major predictors, excluding the implicit constant.
       */
      x: number[];
      /**
       * Outcomes aligned with the training dates, with missing values explicit.
       */
      y: (number | null)[];
    }
  | {
      kind: "sarima";
      /**
       * Label for the response equation.
       */
      response: string;
      /**
       * Training series, seasonal orders, parameter settings and forecast controls.
       */
      spec: SarimaSpec;
    }
  | {
      kind: "kalman";
      /**
       * Response labels in observation order.
       */
      names: string[];
      /**
       * System matrices, initial distribution and forecast controls.
       */
      spec: KalmanSpec;
      /**
       * State labels in measurement-column order.
       */
      states: string[];
      /**
       * Observations flattened by time then series, with missing entries explicit.
       */
      y: (number | null)[];
    }
  | {
      kind: "linear_state";
      /**
       * Response labels in observation order.
       */
      names: string[];
      /**
       * Training sample, system matrices, initial distribution and forecast controls.
       */
      spec: LinearStateSpec;
      /**
       * State labels in measurement-column order.
       */
      states: string[];
    }
  | {
      /**
       * Estimated state-specific parameters and probability paths.
       */
      fit: RegimeFit;
      kind: "regime";
      /**
       * Label for the observed series.
       */
      response: string;
    }
  | {
      /**
       * Stored decomposition with original series labels.
       */
      fit: PcaFit;
      kind: "pca";
    }
  | {
      /**
       * Differenced equation, scored innovations and original-level forecasts.
       */
      fit: ArimaFit;
      kind: "arima";
      /**
       * Original response label.
       */
      response: string;
    }
  | {
      /**
       * Return model and observed-information errors when available.
       */
      fit: GarchFit;
      /**
       * Horizon in periods, seed and simulation controls.
       */
      forecast: VolatilitySpec;
      kind: "garch";
      /**
       * Label for variances in squared return units.
       */
      response: string;
    }
  | {
      /**
       * Fitted equations and forecast error covariance matrices.
       */
      fit: VarFit;
      /**
       * Optional replacement forecast origin, exactly p rows by series oldest first.
       */
      history?: number[] | null;
      kind: "var";
      /**
       * Original time by series values, including the conditioning lags, flattened by date.
       */
      x: number[];
    }
  | {
      /**
       * Fit including optional posterior draws for changing predictive coverage.
       */
      fit: BvarFit;
      kind: "bvar";
    };
/**
 * Gaussian criteria minimized on common response rows.
 */
export type SarimaCriterion = "aic" | "aicc" | "bic" | "hq";
/**
 * Search strategy on the explicit candidate list.
 */
export type SarimaSearch = "grid" | "stepwise";
/**
 * Constant convention after differencing and regressor removal.
 */
export type SarimaTerm = "none" | "intercept" | "drift";
/**
 * Resistant regression criterion and initialization.
 */
export type ResistantMethod =
  | {
      kind: "huber";
    }
  | {
      kind: "bisquare";
    }
  | {
      kind: "fast_s";
      /**
       * PCG64 subsampling seed on stream zero.
       */
      seed: number;
      /**
       * Positive number of elemental subsets to try.
       */
      starts: number;
    }
  | {
      kind: "mm";
      /**
       * PCG64 subsampling seed on stream zero.
       */
      seed: number;
      /**
       * Positive number of elemental subsets to try.
       */
      starts: number;
    };
/**
 * Joint interpretation of the ADF unit-root and KPSS stationarity nulls.
 */
export type StationarityEvidence =
  "level_stationary" | "trend_stationary" | "nonstationary" | "conflicting" | "inconclusive";
/**
 * Estimator or frozen forecasts for a replay.
 */
export type RiskModel =
  | "historical"
  | {
      garch: GarchSpec;
    }
  | {
      external: RiskForecast[];
    };
/**
 * Sampling covariance for the likelihood parameters in optimizer coordinates.
 */
export type SeparationCovariance = "hessian" | "outer_product" | "sandwich";
/**
 * Identification objective for independent or temporally distinct structural components.
 */
export type SeparationMethod =
  | "fast_ica"
  | "jade"
  | {
      sobi: {
        /**
         * Distinct positive lags in observation periods.
         */
        lags: number[];
      };
    }
  | "distance_covariance"
  | "hsic"
  | "cramer_von_mises"
  | {
      student: {
        /**
         * Degrees of freedom strictly greater than two in shock order.
         */
        degrees: number[];
        /**
         * Treat the degrees as starting values and estimate them jointly, default false.
         */
        estimate?: boolean;
      };
    }
  | {
      skew_normal: {
        /**
         * Estimate shapes jointly from the supplied starting values, default false.
         */
        estimate?: boolean;
        /**
         * Finite shape per shock, zero denotes a Gaussian.
         */
        shapes: number[];
      };
    }
  | {
      normal_mixture: {
        /**
         * Estimate weights and ratios jointly from starting values, default false.
         */
        estimate?: boolean;
        /**
         * First component weight strictly between zero and one for each shock.
         */
        probabilities: number[];
        /**
         * Second-to-first component standard deviation ratio above one for each shock.
         */
        ratios: number[];
      };
    }
  | "pseudo_likelihood"
  | {
      higher_moments: {
        /**
         * Highest included moment order, three or four.
         */
        order: number;
        /**
         * Identity or efficient two-step weighting.
         */
        weighting: MomentWeighting;
      };
    }
  | {
      lanne_luoto: {
        /**
         * Identity or efficient two-step weighting.
         */
        weighting: MomentWeighting;
      };
    };
/**
 * Pointwise sampling intervals for structural shocks in an estimated system.
 */
export type ShockInference =
  | {
      theoretical: {
        /**
         * Central pointwise coverage probability strictly between zero and one.
         */
        level: number;
      };
    }
  | {
      bootstrap: {
        /**
         * Number of bootstrap refits. At least two are required.
         */
        draws: number;
        /**
         * Optional residual pilot count for Kilian bias adjustment before resampling.
         */
        kilian?: number | null;
        /**
         * Central pointwise coverage probability strictly between zero and one.
         */
        level: number;
        /**
         * Policy for drawing aligned date vectors.
         */
        resampling: ShockResampling;
        /**
         * Unsigned 32-bit seed for repeatable PCG streams.
         */
        seed: number;
      };
    };
/**
 * Resample full, centered innovation vectors across dates.
 */
export type ShockResampling =
  | "iid"
  | {
      block: {
        /**
         * Consecutive observations per block, at least two and smaller than sample size.
         */
        length: number;
      };
    }
  | "wild";
/**
 * Reduced-form VAR to identify and propagate.
 */
export type ShockSource =
  | {
      estimated: {
        /**
         * Consecutive integer ordinals for all rows, defaulting to zero-based positions.
         */
        periods?: number[] | null;
        /**
         * Flat chronological rows including the initial lag window, in series order.
         */
        values: number[];
      };
    }
  | {
      fixed: {
        /**
         * Equation rows, optional intercept first, then lag one through p in series order.
         */
        coefficients: number[];
        /**
         * Positive definite innovation covariance in row-major series order.
         */
        covariance: number[];
        /**
         * Optional past inputs for reconstruction and dated identification restrictions.
         */
        history?: ShockHistory | null;
      };
    };
/**
 * Smooth weight assigned to equation two on a standardized transition variable.
 */
export type TransitionFamily = "auto" | "lstr1" | "lstr2" | "estr";
/**
 * Subset search for continuously weighted baskets.
 */
export type SparseSearch = "exhaustive" | "forward";
/**
 * Penalty added to the residual sum of squares on original response units.
 */
export type SplinePenalty =
  | "none"
  | {
      ridge: number;
    }
  | {
      roughness: number;
    };
/**
 * Transformation applied before ordinary least squares.
 */
export type StaticPanelMethod = "between" | "first_difference" | "random" | "mundlak" | "absorb";
/**
 * Production operation associated with one payload.
 */
export type StudyMethod =
  | "regression"
  | "logit"
  | "robust"
  | "quantile"
  | "pca"
  | "arima"
  | "ardl"
  | "kalman"
  | "garch"
  | "data"
  | "series"
  | "posterior"
  | "structural"
  | "generator"
  | "report";
/**
 * A reproducible, closed request. No variant contains executable code.
 */
export type StudyInput =
  | {
      regression: {
        /**
         * Optional additional predictor rows in the same units and column order.
         */
        predict?: number[] | null;
        /**
         * Estimation options and labels in predictor order.
         */
        spec: LinearSpec;
        /**
         * Training predictors flattened by row, excluding the implicit constant.
         */
        x: number[];
        /**
         * Response in original training order.
         */
        y: number[];
      };
    }
  | {
      logit: {
        /**
         * Additional rows in the same units and column order, or omit for fit only.
         */
        predict?: number[] | null;
        /**
         * Estimator settings and ordered predictor labels.
         */
        spec: LogitSpec;
        /**
         * Training predictors by row, excluding the implicit constant.
         */
        x: number[];
        /**
         * Binary responses, zero or one, in training order.
         */
        y: number[];
      };
    }
  | {
      robust: {
        /**
         * Additional rows in the same units and column order, or omit for fit only.
         */
        predict?: number[] | null;
        /**
         * Estimator settings and ordered predictor labels.
         */
        spec: RobustSpec;
        /**
         * Training predictors by row, excluding the implicit constant.
         */
        x: number[];
        /**
         * Responses in their original units in training order.
         */
        y: number[];
      };
    }
  | {
      quantile: {
        /**
         * Additional rows in the same units and column order, or omit for fit only.
         */
        predict?: number[] | null;
        /**
         * Estimator settings and ordered predictor labels.
         */
        spec: QuantileSpec;
        /**
         * Training predictors by row, excluding the implicit constant.
         */
        x: number[];
        /**
         * Responses in their original units in training order.
         */
        y: number[];
      };
    }
  | {
      pca: {
        /**
         * New rows to score in the original units and column order.
         */
        project?: number[] | null;
        /**
         * Ordered variable names, scaling and component selection.
         */
        spec: PcaSpec;
        /**
         * Complete training observations flattened by row.
         */
        x: number[];
      };
    }
  | {
      arima: {
        /**
         * Orders, selection policy and horizon in periods.
         */
        spec: ArimaSpec;
        /**
         * Observed levels in chronological order before differencing.
         */
        y: number[];
      };
    }
  | {
      ardl: {
        /**
         * Fiscal quarter ordinal for each training row.
         */
        periods: number[];
        /**
         * Released history, driver scenario and forecast end, or omit for fit only.
         */
        predict?: ArdlPredictionSpec | null;
        /**
         * Candidate lag orders, deterministic terms and driver labels.
         */
        spec: ArdlSpec;
        /**
         * Training drivers flattened by quarter in label order.
         */
        x: number[];
        /**
         * Quarterly outcomes with unobserved entries left missing.
         */
        y: (number | null)[];
      };
    }
  | {
      kalman: {
        /**
         * Initial state, system matrices and horizon in observation periods.
         */
        spec: KalmanSpec;
        /**
         * Chronological measurements in observation equation order, including null cells.
         */
        y: (number | null)[];
      };
    }
  | {
      garch: {
        /**
         * Horizon, seed and simulation budget, or omit for fit only.
         */
        forecast?: VolatilitySpec | null;
        /**
         * Variance process, mean and innovation law.
         */
        spec: GarchSpec;
        /**
         * Chronological returns in consistent units.
         */
        y: number[];
      };
    }
  | {
      data: PreparationSpec;
    }
  | {
      series: {
        /**
         * Series labels, lag and forecast horizon.
         */
        spec: VarSpec;
        /**
         * Complete date-major training observations.
         */
        x: number[];
      };
    }
  | {
      posterior: BvarSpec;
    }
  | {
      structural: DynamicsSpec;
    }
  | {
      generator: GeneratorSpec;
    }
  | {
      report: ReportSpec;
    };
/**
 * Typed results reconstructed by the corresponding production operations.
 */
export type StudyResult =
  | {
      regression: {
        /**
         * Reconstructed coefficient estimates and inference.
         */
        fit: LinearFit;
        /**
         * Prediction in original outcome units if requested.
         */
        prediction?: Prediction | null;
      };
    }
  | {
      logit: {
        /**
         * Fitted coefficients and inference under the original settings.
         */
        fit: LogitFit;
        /**
         * Conditional probabilities in prediction row order.
         */
        prediction?: number[] | null;
      };
    }
  | {
      robust: {
        /**
         * Fitted coefficients and inference under the original settings.
         */
        fit: RobustFit;
        /**
         * Fitted conditional locations in prediction row order.
         */
        prediction?: number[] | null;
      };
    }
  | {
      quantile: {
        /**
         * Fitted coefficients and inference under the original settings.
         */
        fit: QuantileFit;
        /**
         * Conditional quantile paths and crossing count.
         */
        prediction?: QuantilePrediction | null;
      };
    }
  | {
      pca: {
        /**
         * Reconstructed training scores, loadings and diagnostics.
         */
        fit: PcaFit;
        /**
         * Projected scores by new observation and retained component.
         */
        projection?: number[][] | null;
      };
    }
  | {
      arima: ArimaFit;
    }
  | {
      ardl: {
        /**
         * Coefficients and candidate diagnostics in the estimation sample.
         */
        fit: ArdlFit;
        /**
         * Projected outcomes indexed by fiscal quarter.
         */
        prediction?: ArdlPrediction | null;
      };
    }
  | {
      kalman: KalmanFit;
    }
  | {
      garch: {
        /**
         * Parameters, residual diagnostics and one-step variance.
         */
        fit: GarchFit;
        /**
         * Future one-period variances and volatilities by horizon.
         */
        forecast?: VolatilityForecast | null;
      };
    }
  | {
      data: PreparationFit;
    }
  | {
      series: VarFit;
    }
  | {
      posterior: BvarFit;
    }
  | {
      structural: DynamicsFit;
    }
  | {
      generator: GeneratorFit;
    }
  | {
      report: ReportFit;
    };
/**
 * Named study inputs, a host-owned archive or a pair of archives for verification.
 */
export type StudyArchiveSpec =
  | {
      pack: {
        /**
         * Optional independent zlib stream per record. Defaults to false.
         */
        compress?: boolean;
        /**
         * External package and function records in declaration order.
         */
        dependencies?: StudyDependency[];
        /**
         * Ordered study members, one to 256.
         */
        entries: StudyEntry[];
        /**
         * Short nonempty study name.
         */
        name: string;
        /**
         * Optional source bytes to fingerprint.
         */
        sources?: StudySource[];
        /**
         * Caller timestamp, omitted for byte-reproducible studies.
         */
        timestamp?: string | null;
      };
    }
  | {
      read: {
        /**
         * Complete Quant archive, maximum 16 MiB.
         */
        bytes: number[];
        /**
         * Unique keys in requested order. Omit for all, supply an empty list for inspection.
         */
        keys?: string[] | null;
      };
    }
  | {
      compare: {
        /**
         * Reference archive.
         */
        bytes: number[];
        /**
         * Second archive. Compression settings do not affect the comparison.
         */
        other: number[];
        /**
         * Include timestamp differences. Defaults to false.
         */
        timestamps?: boolean;
      };
    }
  | {
      verify: {
        /**
         * Archive to check.
         */
        bytes: number[];
        /**
         * Inputs available to the verifier. Omitted keys are reported separately.
         */
        entries?: StudyEntry[];
        /**
         * External sources available to the verifier.
         */
        sources?: StudySource[];
      };
    };
/**
 * Invertibility category in terms of MA inverse-filter companion eigenvalues.
 */
export type SvarmaClass = "fundamental" | "mixed" | "non_fundamental";
/**
 * Strong structural vector ARMA estimation method.
 */
export type SvarmaMethod =
  | {
      kind: "filter";
    }
  | {
      /**
       * Positive pilot lag order at least as large as the sum of the AR and MA orders.
       */
      first_stage_lags: number;
      kind: "two_stage_gmm";
    }
  | {
      kind: "maximum_likelihood";
    }
  | {
      kind: "pseudo_likelihood";
    };
/**
 * Identification inside the permanent and transitory shock spaces.
 */
export type SvecMethod =
  | "kpsw"
  | "gonzalo_ng"
  | {
      custom: {
        /**
         * Unsigned seed for drawing otherwise unidentified directions.
         */
        seed: number;
        /**
         * Nonempty list of simultaneous short-run and long-run exclusions.
         */
        zeros: SvecZero[];
      };
    };
/**
 * Number of cointegrating relations used for conditional estimation.
 */
export type VecmRank =
  | {
      fixed: {
        /**
         * Number of relations, from zero through the series count.
         */
        rank: number;
      };
    }
  | "trace"
  | "max_eigen";
/**
 * Estimation procedure for an aligned equation system.
 */
export type SystemMethod = "sur" | "iterated_sur" | "three_stage";
/**
 * Wright score transformation and its null randomization.
 */
export type WrightScore = "r1" | "r2" | "s1" | "s2";
/**
 * Observable or externally filtered drivers of structural variance shifts.
 */
export type VarianceShiftMethod =
  | {
      markov: {
        /**
         * Finite date-aligned proxy for the variance regime, ordered by increasing conditional mean.
         */
        indicator: number[];
      };
    }
  | {
      garch: {
        /**
         * Finite aligned proxy observations, in one consistent unit.
         */
        indicator: number[];
        /**
         * Variance recursion, conditional density and mean model.
         */
        model: GarchSpec;
      };
    }
  | {
      stochastic: {
        /**
         * Aligned nonzero observations from a zero-mean proxy in fixed units.
         */
        indicator: number[];
        /**
         * Positive variance of each one-period log variance innovation.
         */
        innovation_variance: number;
        /**
         * Stationary AR coefficient strictly inside (−1,1), with long-run log variance zero.
         */
        persistence: number;
      };
    }
  | {
      external: {
        /**
         * One zero-based code per date, contiguous from zero across the sample.
         */
        regimes: number[];
      };
    }
  | {
      smooth: {
        /**
         * Location where both states have weight one half.
         */
        center: number;
        /**
         * Positive slope in reciprocal transition units.
         */
        slope: number;
        /**
         * One finite transition value per innovation date.
         */
        transition: number[];
      };
    }
  | {
      profiles: {
        /**
         * Nonnegative probabilities, dates by regime, each row summing to one.
         */
        weights: number[][];
      };
    }
  | {
      volatility: {
        /**
         * Finite date-by-instrument paths, such as smoothed log volatility.
         */
        paths: number[][];
      };
    }
  | {
      lewis: {
        /**
         * Distinct positive integer lags in observation periods.
         */
        lags: number[];
      };
    };
/**
 * Independent Kim wild-bootstrap multiplier for each demeaned increment.
 */
export type VarianceWild = "normal" | "rademacher";
/**
 * Choice of family at each conditional pair.
 */
export type VineSelection =
  | {
      /**
       * Triangular rows of lengths k−1 down to one. Row i links root i
       * to each subsequent column conditional on all preceding columns.
       */
      families: VineFamily[][];
      mode: "per_edge";
    }
  | {
      /**
       * Nonempty distinct families. Exact AIC ties favor the first listed.
       */
      families: VineFamily[];
      mode: "automatic";
    };
/**
 * Cluster multiplier schedule for the wild bootstrap.
 */
export type WildWeights = "exact" | "rademacher" | "webb";

/**
 * Evaluation audit and group-order MAPE and sMAPE in percent, MASE, Theil U1 and U2 relative to unchanged issue-time base, error fractions and one-sided adjusted tests. Undefined ratios and unsupported tests are absent.
 */
export interface AccuracyFit {
  /**
   * All source rows, exclusions, mean errors, MAE, RMSE, calibration and paired tests.
   */
  evaluation: ForecastEvaluation;
  /**
   * One entry per evaluation summary, including excluded groups.
   */
  groups: AccuracyGroup[];
  /**
   * Fiscal spacing used in the fixed training sample.
   */
  season: number;
}
/**
 * Dated evaluation with common support and traceable exclusions.
 */
export interface ForecastEvaluation {
  /**
   * Inclusive evaluation cutoff supplied by the caller.
   */
  as_of: number;
  /**
   * Seed, replications and fiscal block length requested for cohort intervals.
   */
  bootstrap?: ForecastBootstrap | null;
  /**
   * Comparable issuer groups with paired distribution and point comparisons.
   */
  cohorts: ForecastCohort[];
  /**
   * Accounting of all expected individual model attempts.
   */
  counts: ForecastCounts;
  /**
   * Total omitted candidate sets among origins known by the cutoff.
   */
  excluded: number;
  /**
   * Loss used in every pairwise comparison.
   */
  loss: ForecastLoss;
  /**
   * Total scored comparisons across targets and horizons.
   */
  matched: number;
  /**
   * Model names in the order used for source row vectors and pairwise comparisons.
   */
  models: string[];
  /**
   * Actual revision rule applied to every comparison.
   */
  policy: ReleasePolicy;
  /**
   * All known candidate sets including superseded decisions and failed attempts.
   */
  rows: ForecastMatch[];
  /**
   * Comparisons in issuer, target, horizon, scenario and slot order.
   */
  summaries: ForecastSummary[];
}
/**
 * Moving-block uncertainty for common-date cohort loss differences.
 */
export interface ForecastBootstrap {
  /**
   * Positive number of consecutive fiscal periods in one block.
   */
  block_length: number;
  /**
   * Number of replication draws, at least two.
   */
  replications: number;
  /**
   * Seed for deterministic resampling of aligned issuer panels.
   */
  seed: number;
}
/**
 * Descriptive distribution checks and equal-issuer accuracy on one comparable cohort.
 */
export interface ForecastCohort {
  /**
   * Comparable issuer group supplied on the schedule.
   */
  cohort: string;
  /**
   * Point comparisons followed by quantile comparisons on shared support at each level.
   */
  comparisons: ForecastBlockComparison[];
  /**
   * Number of crossed predictions per model, excluded from interval scoring.
   */
  crossings: {
    [k: string]: number;
  };
  /**
   * Distinct physical origin closing dates on the matched point sample.
   */
  dates: number;
  /**
   * Target fiscal period minus decision period.
   */
  horizon: number;
  /**
   * Per-model central interval checks pooled over valid intervals.
   */
  intervals: {
    [k: string]: ForecastIntervalScore;
  };
  /**
   * Distinct issuers on the matched point sample.
   */
  issuers: number;
  /**
   * Number of matched issuer-period observations.
   */
  matched: number;
  /**
   * Whether the estimate followed period close and preceded publication.
   */
  post_close: boolean;
  /**
   * Per-model quantile checks pooled over observations where supplied.
   */
  quantiles: {
    [k: string]: ForecastQuantileScore[];
  };
  /**
   * Path label keeping scenario and baseline results separate.
   */
  scenario: string;
  /**
   * Recurring update slot on the fiscal calendar.
   */
  slot: string;
  /**
   * Measure shared by the matched issuers.
   */
  target: string;
  /**
   * Target units on the shared reporting basis.
   */
  unit: string;
}
/**
 * Equal-issuer mean losses and a paired 95% moving-block percentile interval.
 */
export interface ForecastBlockComparison {
  /**
   * Issuer-period observations common to the models supplying this level.
   */
  count: number;
  /**
   * Number of distinct physical origin closing dates contributing to this comparison.
   */
  dates: number;
  /**
   * Earlier model in the evaluation order.
   */
  first: string;
  /**
   * Mean of the first model's issuer-specific mean losses, in loss units.
   */
  first_loss: number;
  /**
   * Distinct issuers scored at this level.
   */
  issuers: number;
  /**
   * Quantile probability for pinball loss, absent for the selected point loss.
   */
  level?: number | null;
  /**
   * Lower 2.5th percentile of resampled differences when supported.
   */
  lower?: number | null;
  /**
   * Equal-issuer average paired loss difference, negative when the first model wins.
   */
  mean_difference: number;
  /**
   * Later model in the evaluation order.
   */
  second: string;
  /**
   * Mean of the second model's issuer-specific mean losses, in loss units.
   */
  second_loss: number;
  /**
   * Reason a requested interval is unavailable, absent on success or without a request.
   */
  unavailable?: string | null;
  /**
   * Upper 97.5th percentile of resampled differences when supported.
   */
  upper?: number | null;
}
/**
 * Central 80% predictive interval accuracy, excluding crossed intervals.
 */
export interface ForecastIntervalScore {
  /**
   * Number of noncrossing intervals from P10 to P90.
   */
  count: number;
  /**
   * Fraction of outcomes between the inclusive bounds.
   */
  coverage: number;
  /**
   * Mean width plus ten times each distance outside the interval.
   */
  score: number;
  /**
   * Mean width in target units.
   */
  width: number;
}
/**
 * Marginal quantile accuracy among forecasts carrying this level.
 */
export interface ForecastQuantileScore {
  /**
   * Realizations strictly below the predicted quantile.
   */
  below: number;
  /**
   * Number of scored forecasts at this level.
   */
  count: number;
  /**
   * Fraction of outcomes at or below the quantile, including ties.
   */
  coverage: number;
  /**
   * Quantile probability as a fraction.
   */
  level: number;
  /**
   * Mean asymmetric absolute loss in target units.
   */
  pinball: number;
  /**
   * Realizations exactly at the predicted quantile.
   */
  ties: number;
}
/**
 * Scheduled model counts. Planned equals missing plus attempted. Attempted equals
 * failed plus pending plus matched plus excluded.
 */
export interface ForecastCounts {
  /**
   * Supplied forecasts or explicit failures.
   */
  attempted: number;
  /**
   * Usable predictions excluded for incomplete, failed or superseded comparison sets.
   */
  excluded: number;
  /**
   * Attempted predictions without usable values.
   */
  failed: number;
  /**
   * Predictions used in common-sample comparisons.
   */
  matched: number;
  /**
   * Expected attempts with no corresponding row.
   */
  missing: number;
  /**
   * Complete predictions awaiting maturity or first publication.
   */
  pending: number;
  /**
   * Expected model attempts on decisions through the scoring day.
   */
  planned: number;
}
/**
 * Source rows for one scheduled comparison. All indices are zero-based.
 */
export interface ForecastMatch {
  /**
   * Publication day of the selected actual, in whole days since 1970-01-01.
   */
  actual_available?: number | null;
  /**
   * Stable identifier of the scored version.
   */
  actual_id?: string | null;
  /**
   * Input actual row selected by the release policy.
   */
  actual_row?: number | null;
  /**
   * Prediction minus realized outcome in target units for each available matched model.
   */
  errors: (number | null)[];
  /**
   * Reason for exclusion. An absent reason marks a scored comparison.
   */
  exclusion?: ForecastExclusion | null;
  /**
   * Identifier of the first publication known at the scoring cutoff.
   */
  first_actual_id?: string | null;
  /**
   * First actual input row, absent before publication.
   */
  first_actual_row?: number | null;
  /**
   * Input prediction indices in model order, absent for missing attempts.
   */
  forecast_rows: (number | null)[];
  /**
   * Target ordinal less decision ordinal, zero for current and post-close estimates.
   */
  horizon: number;
  /**
   * Original issue days by model in whole days since 1970-01-01.
   */
  issued: (number | null)[];
  /**
   * Whether the decision was made after the target period closed.
   */
  post_close: boolean;
  /**
   * Missing or failed attempt reasons by model.
   */
  reasons: (string | null)[];
  /**
   * Original scheduled comparison item.
   */
  schedule: ForecastSchedule;
  /**
   * Input schedule row before sorting.
   */
  schedule_row: number;
}
/**
 * One expected comparison across all requested models, including missing attempts.
 */
export interface ForecastSchedule {
  /**
   * Comparable group for equal-issuer aggregation.
   */
  cohort: string;
  /**
   * Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
   */
  cutoff: number;
  /**
   * Decision day since 1970-01-01. Must precede the first release for a proposed forecast.
   */
  decision: number;
  /**
   * Stable, unique identifier shared by the forecasts at this information cutoff.
   */
  id: string;
  /**
   * Entity identifier used to match forecasts with released actuals.
   */
  issuer: string;
  /**
   * Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
   */
  origin: number;
  /**
   * Last day of the origin period, in whole days since 1970-01-01.
   */
  origin_end: number;
  /**
   * Target fiscal ordinal on the issuer's consecutive integer calendar.
   */
  period: number;
  /**
   * Last day of the target fiscal period, in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Scenario name. Conditional paths are scored separately from baseline forecasts.
   */
  scenario: string;
  /**
   * Recurring update label distinguishing successive estimates of a realization.
   */
  slot: string;
  /**
   * Nonblank series key including reporting basis.
   */
  target: string;
  /**
   * Unit of forecasts, actuals and signed errors for this series.
   */
  unit: string;
}
/**
 * Accuracy and paired losses for a single series at one horizon.
 */
export interface ForecastSummary {
  /**
   * Comparable group used for equal-issuer aggregation.
   */
  cohort: string;
  /**
   * Every unordered pair in model-list order, empty without matched observations.
   */
  comparisons: ForecastComparison[];
  /**
   * Candidate origin-vintage sets excluded from the common sample.
   */
  excluded: number;
  /**
   * Number of calendar periods ahead.
   */
  horizon: number;
  /**
   * Reason fiscal-grid inference is suppressed, when applicable.
   */
  inference_unavailable?: string | null;
  /**
   * Entity for this group of forecast errors.
   */
  issuer: string;
  /**
   * Exact pair counts from lag zero through tested depth minus one, empty without eligible tests.
   */
  lag_pairs: number[];
  /**
   * Origins with all named predictions and an available actual.
   */
  matched: number;
  /**
   * Actual revision rule applied to this group.
   */
  policy: ReleasePolicy;
  /**
   * Whether the group consists of post-close estimates.
   */
  post_close: boolean;
  /**
   * Scenario name, separating conditional paths from baseline forecasts.
   */
  scenario: string;
  /**
   * Accuracy and calibration keyed by model name, empty without matched observations.
   */
  scores: {
    [k: string]: ForecastScore;
  };
  /**
   * Recurring update label.
   */
  slot: string;
  /**
   * Series identifier. Scores never pool dissimilar targets or units.
   */
  target: string;
  /**
   * Verified common reporting depth used for testing, absent when unsupported.
   */
  tested_depth?: number | null;
  /**
   * Unit of forecast and actual on this reporting basis.
   */
  unit: string;
}
/**
 * Paired accuracy and two-sided Diebold–Mariano test of equal expected losses.
 */
export interface ForecastComparison {
  /**
   * Adjustment selected according to the spacing of the matched origins.
   */
  adjustment: ForecastAdjustment;
  /**
   * Earlier model in the requested order.
   */
  first: string;
  /**
   * Mean loss of the first minus that of the second. Negative favors the first.
   */
  mean_difference: number;
  /**
   * Two-sided probability for equal expected loss, absent when inference is unavailable.
   */
  p_value?: number | null;
  /**
   * Fraction of the second model's mean loss saved by the first, absent for zero baseline loss or overflow.
   */
  relative_improvement?: number | null;
  /**
   * Later model in the requested order, the reference for relative improvement.
   */
  second: string;
  /**
   * Signed statistic under the indicated adjustment, absent when inference is unavailable.
   */
  statistic?: number | null;
  /**
   * Reason the paired test is undefined, absent on success.
   */
  unavailable?: string | null;
}
/**
 * Point and interval accuracy on a model's matched sample.
 */
export interface ForecastScore {
  /**
   * Mean forecast minus actual. Positive bias indicates overprediction.
   */
  bias: number;
  /**
   * Regression of realized outcomes on this model's point forecasts.
   */
  calibration: ForecastCalibration;
  /**
   * Fraction of those intervals containing the actual, absent for zero intervals.
   */
  coverage?: number | null;
  /**
   * Number of observations with any quantile inversion.
   */
  crossings: number;
  /**
   * Predictive 80% interval accuracy, absent without valid quantile pairs.
   */
  interval?: ForecastIntervalScore | null;
  /**
   * Matched predictions with explicit bounds or a valid central decile interval.
   */
  intervals: number;
  /**
   * Mean absolute error in the same units as the target.
   */
  mae: number;
  /**
   * Marginal P10, P50 and P90 scores on supplied observations.
   */
  quantiles: ForecastQuantileScore[];
  /**
   * Root mean squared error in the same units as the target.
   */
  rmse: number;
}
/**
 * Mincer–Zarnowitz calibration on the common sample with Bartlett HAC inference.
 */
export interface ForecastCalibration {
  /**
   * Estimated constant in target units, absent if the regression cannot be fit.
   */
  intercept?: number | null;
  /**
   * Upper-tail probability under a chi-square distribution with two degrees of freedom.
   */
  p_value?: number | null;
  /**
   * Estimated forecast coefficient, absent if the regression cannot be fit.
   */
  slope?: number | null;
  /**
   * Joint Wald statistic for zero intercept and unit slope, when estimable.
   */
  statistic?: number | null;
  /**
   * Reason the joint test is undefined, absent on success.
   */
  unavailable?: string | null;
}
/**
 * Additional scores for one of the ordered evaluation summaries.
 */
export interface AccuracyGroup {
  /**
   * Model-order scores, empty without matches.
   */
  metrics: AccuracyMetrics[];
  /**
   * Nested comparisons in caller order, empty without matches.
   */
  nested: ClarkWest[];
  /**
   * Mean absolute seasonal difference in target units, absent with no exact pair.
   */
  scale?: number | null;
  /**
   * First scheduled information cutoff in days since the Unix epoch.
   */
  training_cutoff: number;
  /**
   * Earlier and later actual release IDs in every exact seasonal training pair.
   */
  training_pairs: [string, string][];
}
/**
 * Losses on the matched rows for one model.
 */
export interface AccuracyMetrics {
  /**
   * Mean absolute percentage error in percent. Absent if any actual is zero.
   */
  mape?: number | null;
  /**
   * Mean absolute scaled error. Absent without a positive seasonal scale.
   */
  mase?: number | null;
  /**
   * Matched model name.
   */
  model: string;
  /**
   * Mean squared error fractions due to bias, dispersion and imperfect correlation.
   * Absent for a perfect fit. Uses population moments.
   *
   * @minItems 3
   * @maxItems 3
   */
  proportions?: [number, number, number] | null;
  /**
   * Symmetric percentage error in percent using absolute levels. A double zero contributes zero.
   */
  smape: number;
  /**
   * RMSE divided by the sum of forecast and actual RMS. Absent for two zero paths.
   */
  theil_u1?: number | null;
  /**
   * Relative RMSE against the unchanged verified base release for each forecast.
   * Absent for missing release identifiers or a zero benchmark error.
   */
  theil_u2?: number | null;
}
/**
 * Clark–West test of a nested enlargement with a one-sided normal reference.
 */
export interface ClarkWest {
  /**
   * Mean adjusted squared-error improvement in squared target units.
   */
  improvement: number;
  /**
   * Restricted model then enclosing model.
   *
   * @minItems 2
   * @maxItems 2
   */
  models: [string, string];
  /**
   * Upper-tail probability under equal predictive accuracy.
   */
  p_value?: number | null;
  /**
   * HAC statistic. Positive values favor the enclosing model.
   */
  statistic?: number | null;
  /**
   * Reason for withheld inference, absent for a valid test.
   */
  unavailable?: string | null;
}
/**
 * Compare point forecasts on matched vintages with seasonal scaling and nested tests.
 */
export interface AccuracySpec {
  /**
   * Frozen attempts, vintage policy, release calendar and comparison loss.
   */
  evaluation: ForecastEvaluationSpec;
  /**
   * Ordered pairs of model names, restricted model then enclosing model.
   */
  nested?: [string, string][];
  /**
   * Positive integer distance in fiscal periods for the MASE training differences.
   */
  season: number;
}
/**
 * Inputs for one reproducible as-of comparison over rolling origins.
 */
export interface ForecastEvaluationSpec {
  /**
   * Dated outcomes and revisions. May be empty before the first publication.
   */
  actuals: ForecastActual[];
  /**
   * Inclusive scoring day in whole days since 1970-01-01.
   */
  as_of: number;
  /**
   * Optional common-date block bootstrap for cohort comparisons.
   */
  bootstrap?: ForecastBootstrap | null;
  /**
   * Frozen attempts, possibly empty. Missing models remain visible as exclusions.
   */
  forecasts: ForecastPoint[];
  /**
   * Loss function for paired comparisons. Defaults to absolute error.
   */
  loss?: ForecastLoss;
  /**
   * Ordered list of at least two unique nonblank names. Every comparison requires all named models.
   * The key `__proto__` is reserved for JavaScript object transport.
   */
  models: string[];
  /**
   * Actual revision rule, latest available by default.
   */
  policy?: ReleasePolicy;
  /**
   * Required schedule. Each row expects every named model at one common cutoff.
   */
  schedule: ForecastSchedule[];
}
/**
 * A dated release or revision of one realized target.
 */
export interface ForecastActual {
  /**
   * Publication day since 1970-01-01, at or after the target period end.
   */
  available: number;
  /**
   * Stable identifier unique to this actual release.
   */
  id: string;
  /**
   * Entity identifier from the schedule.
   */
  issuer: string;
  /**
   * Fiscal period measured by this release.
   */
  period: number;
  /**
   * Measure identifier from the schedule.
   */
  target: string;
  /**
   * Finite observed outcome in target units, including legitimate zeros.
   */
  value: number;
}
/**
 * One frozen point prediction or an explicit failed attempt.
 */
export interface ForecastPoint {
  /**
   * ID of the issuer and target release already available at issue.
   */
  base_id?: string | null;
  /**
   * Fiscal ordinal of that base. Supply together with `base_id` and `steps`.
   */
  base_period?: number | null;
  /**
   * True if the submitted quantiles crossed, including when the endpoints were
   * suppressed. Defaults to false. Raw inverted levels are also counted.
   */
  crossed?: boolean;
  /**
   * Issue day since 1970-01-01, at or before the common cutoff.
   */
  issued: number;
  /**
   * Inclusive lower endpoint. Supply both bounds or neither. A valid P10/P90 pair supplies coverage when omitted.
   */
  lower?: number | null;
  /**
   * Model name from the evaluation specification, unique within each scheduled comparison.
   */
  model: string;
  /**
   * Optional predictive 10th percentile in target units.
   */
  p10?: number | null;
  /**
   * Optional predictive median in target units.
   */
  p50?: number | null;
  /**
   * Optional predictive 90th percentile in target units.
   */
  p90?: number | null;
  /**
   * Nonblank reason for a failed fit. Must be absent when a forecast was supplied.
   */
  reason?: string | null;
  /**
   * Stable identifier of the comparison this prediction belongs to.
   */
  schedule_id: string;
  /**
   * Fiscal steps from the observable reporting base at issue to the target.
   * A count alone does not establish eligibility for inference.
   */
  steps?: number | null;
  /**
   * Inclusive finite upper interval endpoint, at least as large as the lower endpoint.
   */
  upper?: number | null;
  /**
   * Finite point forecast in the target units. Absent only for a failed attempt.
   */
  value?: number | null;
}
/**
 * Adaptive L1 weights from a separately estimated within-training-sample ridge model.
 */
export interface AdaptivePenalty {
  /**
   * Positive lower bound on absolute pilot slopes in response units per predictor deviation.
   */
  floor: number;
  /**
   * Positive exponent on inverse absolute pilot slopes.
   */
  gamma: number;
  /**
   * Positive ridge strength under the same half-mean-squared-error convention.
   */
  lambda: number;
}
/**
 * Lagged differences and deterministic terms for a Dickey–Fuller test.
 */
export interface AdfSpec {
  /**
   * Number of lagged first differences. Zero gives ordinary Dickey–Fuller.
   */
  lags: number;
  /**
   * Deterministic terms to include alongside the lagged level.
   */
  regression: AdfRegression;
}
/**
 * Unit-root statistic, asymptotic probability and finite-sample critical values.
 */
export interface AdfTest {
  /**
   * MacKinnon finite-sample 10% critical value. Reject below this value.
   */
  critical_10pct: number;
  /**
   * MacKinnon finite-sample 1% critical value. Reject below this value.
   */
  critical_1pct: number;
  /**
   * MacKinnon finite-sample 5% critical value. Reject below this value.
   */
  critical_5pct: number;
  /**
   * Number of lagged first differences fitted.
   */
  lags: number;
  /**
   * Regression observations after losing one level and the requested lags.
   */
  n_obs: number;
  /**
   * Approximate MacKinnon asymptotic left-tail probability under the unit root.
   */
  p_value: number;
  /**
   * Deterministic terms used in the fit and both distribution approximations.
   */
  regression: AdfRegression;
  /**
   * Lagged-level coefficient divided by its classical OLS standard error.
   */
  statistic: number;
}
/**
 * Input support and estimate for one origin and horizon.
 */
export interface AdoptionCell {
  /**
   * Last clean calendar date required of controls, if in bounds.
   */
  clean_end?: number | null;
  /**
   * Earliest clean calendar date required for a projection, if in bounds.
   */
  clean_start?: number | null;
  /**
   * Original origin-row indices of clean controls.
   */
  control_rows: number[];
  /**
   * Direction-adjusted cohort estimate when fitted separately.
   */
  effect?: number | null;
  /**
   * True for exits in a switching comparison.
   */
  exit: boolean;
  /**
   * Signed target offset.
   */
  horizon: number;
  /**
   * Calendar period of the transition.
   */
  origin: number;
  /**
   * Fixed or fitted entry probabilities in switch-row then control-row order.
   */
  propensity?: number[] | null;
  /**
   * Original row indices of eligible switchers at the origin.
   */
  switch_rows: number[];
  /**
   * Reason an origin could not contribute, including missing clean controls.
   */
  unavailable?: string | null;
}
/**
 * Event-time contrast with cluster uncertainty and support.
 */
export interface AdoptionEvent {
  /**
   * Number of distinct contributing unit clusters.
   */
  clusters: number;
  /**
   * Estimated effect in original outcome units, absent without support.
   */
  effect?: number | null;
  /**
   * Signed calendar offset from the transition.
   */
  horizon: number;
  /**
   * Normal pointwise interval in outcome units.
   */
  pointwise?: ProjectionBand | null;
  /**
   * Conservative interval allowing the requested relative trend deviations.
   */
  relative?: ProjectionBand | null;
  /**
   * Common multiplier maximum-statistic band in outcome units.
   */
  simultaneous?: ProjectionBand | null;
  /**
   * Conservative interval allowing the requested changes of slope.
   */
  smooth?: ProjectionBand | null;
  /**
   * Unit-clustered standard error, absent with inadequate independent support.
   */
  std_error?: number | null;
  /**
   * Retained transitions at this horizon.
   */
  switches: number;
  /**
   * Reason the estimate or its uncertainty was withheld.
   */
  unavailable?: string | null;
}
/**
 * Two-sided interval in outcome units per unit of shock.
 */
export interface ProjectionBand {
  /**
   * Lower bound.
   */
  lower: number;
  /**
   * Upper bound.
   */
  upper: number;
}
/**
 * Effects, retained input rows for local contrasts, cluster counts and covariance, equal-horizon pooled post effect, pretrend test, optional bands and conservative sensitivity intervals in outcome units. Missing support or insufficient clusters can withhold inference.
 */
export interface AdoptionFit {
  /**
   * Cohort or transition support by horizon. Empty for global TWFE and imputation.
   */
  cells: AdoptionCell[];
  /**
   * Entity-clustered influence covariance for estimable events, in squared units.
   */
  covariance: number[][];
  /**
   * Common multiplier critical value, absent without supported simultaneous inference.
   */
  critical_value?: number | null;
  /**
   * Requested event times in order, retaining unsupported horizons.
   */
  events: AdoptionEvent[];
  /**
   * Estimator used for this path.
   */
  method: AdoptionMethod;
  /**
   * Equal-horizon average over estimable post-entry events.
   */
  pooled?: number | null;
  /**
   * Standard error of the equal-horizon average, accounting for dependence.
   */
  pooled_std_error?: number | null;
  /**
   * Wald chi-square statistic for zero supported pre-treatment effects.
   */
  pretrend?: number | null;
  /**
   * Number of estimable leads in the joint pretrend test.
   */
  pretrend_df: number;
  /**
   * Chi-square upper tail, absent for a singular or empty pretrend test.
   */
  pretrend_p_value?: number | null;
  /**
   * Signed event times indexing both axes of the joint covariance.
   */
  supported: number[];
  /**
   * Inference and support limitations affecting the path.
   */
  warnings: string[];
}
/**
 * Estimate an event-time path for staggered adoption or reversible exposure.
 */
export interface AdoptionSpec {
  /**
   * Optional rectangular predetermined covariates by input row. Group-time fits the
   * change on controls at the earlier endpoint, LP adjusts for pre-entry predictors,
   * and TWFE and imputation use current rows.
   */
  covariates?: number[][] | null;
  /**
   * Number of common draws. Defaults to 999 when a seed is supplied.
   */
  draws?: number | null;
  /**
   * Increasing signed offsets from entry. Omit −1, the reference.
   */
  horizons: number[];
  /**
   * Estimator and comparison population.
   */
  method: AdoptionMethod;
  /**
   * Group-time only. Compare with units untreated through both endpoints.
   */
  not_yet?: boolean;
  /**
   * Finite outcomes, one per key, all in the same units.
   */
  outcomes: number[];
  /**
   * Unit and period keys plus confidence level. Supply a common consecutive grid.
   */
  panel: DidSpec;
  /**
   * Required only for LP-DiD.
   */
  projection?: CleanProjection | null;
  /**
   * Request a Rademacher multiplier band using this unsigned PCG seed.
   */
  seed?: number | null;
  /**
   * Optional conservative post-treatment sensitivity intervals on a complete event grid.
   */
  sensitivity?: TrendBounds | null;
  /**
   * Binary exposure in input row order.
   */
  treated: boolean[];
  /**
   * Group-time only. Compare pre-treatment dates to their immediate predecessors.
   */
  varying_base?: boolean;
}
/**
 * Observation keys and interval coverage for an unadjusted adoption study.
 */
export interface DidSpec {
  /**
   * Entity codes in outcome row order. Each entity must have the same dates.
   */
  entities: number[];
  /**
   * Two-sided pointwise confidence level, strictly between zero and one.
   */
  level: number;
  /**
   * Integer calendar periods. A difference of one denotes one time step.
   */
  periods: number[];
}
/**
 * Clean-control projection choices, in calendar periods.
 */
export interface CleanProjection {
  /**
   * Freeze the origins and control rows at common support across all requested horizons.
   */
  balanced: boolean;
  /**
   * Number of pre-origin outcomes to average for the reference, at least one.
   */
  baseline: number;
  /**
   * Number of first differences ending before the origin to include as controls.
   */
  difference_lags: number;
  /**
   * Optional rectangular predictors for a separate binary logit in each clean risk
   * set. Uses the prior row per unit and adds first-stage score uncertainty.
   * Mutually exclusive with supplied probabilities.
   */
  entry_covariates?: number[][] | null;
  /**
   * Restrict treated observations to the first observed onset per unit.
   */
  first_only: boolean;
  /**
   * Number of levels immediately before the origin to include as controls.
   */
  outcome_lags: number;
  /**
   * Fixed externally supplied probabilities of entry, one per panel row in (0,1).
   * The odds weight clean controls. Uncertainty conditions on these probabilities.
   */
  propensity?: number[] | null;
  /**
   * Restriction on the entire treatment history.
   */
  rule: ExposureRule;
  /**
   * Minimum consecutive untreated periods before the origin, at least one.
   */
  stabilization: number;
}
/**
 * Sensitivity to departures from parallel trends in calendar time.
 */
export interface TrendBounds {
  /**
   * Nonnegative multiple of the largest absolute pre-treatment change.
   */
  relative: number;
  /**
   * Maximum absolute change in trend per period, in outcome units.
   */
  smoothness: number;
}
/**
 * Smooth density in standardized asset powers on the declared support.
 */
export interface WealthDensity {
  /**
   * Multipliers of centered standardized powers in increasing order.
   */
  coefficients: number[];
  /**
   * Accepted Newton steps.
   */
  iterations: number;
  /**
   * Log integral of the unnormalized centered exponential in level units.
   */
  log_normalizer: number;
  /**
   * Ordered asset quadrature nodes.
   */
  nodes: number[];
  /**
   * Probability mass per node, including the quadrature weight.
   */
  probabilities: number[];
  /**
   * Recovered mean and centered moments in original asset units.
   */
  recovered: number[];
  /**
   * Largest absolute standardized moment error.
   */
  residual: number;
}
/**
 * Out-of-sample recursive log-capital forecast errors.
 */
export interface ForecastAudit {
  /**
   * Absolute log error times 100, by date.
   */
  errors: number[];
  /**
   * Capital predicted from the previous forecast at each step.
   */
  forecast: number[];
  /**
   * Largest absolute log error times 100.
   */
  maximum: number;
  /**
   * Average absolute log error times 100.
   */
  mean: number;
  /**
   * Reference capital path after the starting date.
   */
  reference: number[];
}
/**
 * One liquid asset and a finite Markov income process. Quantities are real levels per person.
 */
export interface HouseholdSpec {
  /**
   * Discount factor in (0,1).
   */
  beta: number;
  /**
   * If present, use this positive amplitude for a second-order expansion along the shock path.
   */
  curvature_step?: number | null;
  /**
   * Strictly increasing asset nodes. The endpoints are hard borrowing and saving limits.
   */
  grid: number[];
  /**
   * Number of dates for the square sequence Jacobians, zero disables them.
   */
  horizon?: number;
  /**
   * Positive endowments by state, or efficiency units with a firm.
   * With matching, supply unemployment income and baseline match productivity in that order.
   */
  income: number[];
  /**
   * Unit mass by state and grid point, selecting an invariant mixture if needed.
   */
  initial?: number[][] | null;
  /**
   * Unique requested partial-equilibrium inputs, in return order.
   */
  inputs?: HouseholdInput[];
  /**
   * Endogenous returns clearing saving against bonds and optionally productive capital.
   */
  market?: HouseholdMarket | null;
  /**
   * Net real return on inherited assets as a decimal, or initial trial within the market bracket.
   */
  rate: number;
  /**
   * Number of adaptive midpoint insertion passes, default zero.
   */
  refinements?: number;
  /**
   * Positive relative risk aversion. One gives log utility.
   */
  risk_aversion: number;
  /**
   * Endogenous job transitions and wages for a two-state process.
   */
  search?: HouseholdSearch | null;
  /**
   * Additive deterministic news, revealed together before date zero. Omit for no path.
   */
  shocks?: HouseholdShock[];
  /**
   * Central difference step for derivatives in level units, default 0.00001.
   */
  step?: number | null;
  /**
   * Current-by-next state probabilities. Search uses unemployed then employed.
   */
  transition: number[][];
}
/**
 * Bracket for a stationary asset market, with a fixed per-capita stock of public bonds.
 */
export interface HouseholdMarket {
  /**
   * Fixed bond supply in goods, positive for net assets.
   */
  bonds: number;
  /**
   * Cobb–Douglas production with one unit of inelastic effective labour.
   */
  firm?: HouseholdFirm | null;
  /**
   * Lower bound on the net real return, strictly above -1.
   */
  lower_rate: number;
  /**
   * Upper bound on the net real return.
   */
  upper_rate: number;
}
/**
 * Competitive constant returns technology with unit aggregate labour.
 */
export interface HouseholdFirm {
  /**
   * Per-period capital depreciation fraction in `[0, 1]`.
   */
  depreciation: number;
  /**
   * Positive total factor productivity.
   */
  productivity: number;
  /**
   * Capital exponent in (0,1).
   */
  share: number;
}
/**
 * Search market calibrated to the supplied baseline transition probabilities.
 */
export interface HouseholdSearch {
  /**
   * Worker's Nash surplus share in (0,1).
   */
  bargaining: number;
  /**
   * Matching technology for one unemployed worker and a variable number of vacancies.
   */
  matching: HouseholdMatching;
  /**
   * Fraction of the wage fixed at the stationary Nash norm. Zero is Nash, one is rigid.
   */
  rigidity: number;
  /**
   * Nonnegative semi-elasticity of separation to a decline in productivity.
   */
  separation_elasticity?: number;
}
/**
 * Date-specific shifts relative to the stationary inputs. All fields default to zero.
 */
export interface HouseholdShock {
  /**
   * Increment to unemployed-to-employed transition probability.
   */
  finding?: number;
  /**
   * Match productivity increment, passed through wages and hiring.
   */
  productivity?: number;
  /**
   * Additive decimal return on current assets. Unavailable with endogenous rates.
   */
  rate?: number;
  /**
   * Increment to employed-to-unemployed transition probability.
   */
  separation?: number;
  /**
   * Common nonasset transfer in goods.
   */
  transfer?: number;
  /**
   * Pay increment per efficiency unit, or increment to employed earnings in search.
   */
  wage?: number;
}
/**
 * Closed interval for classical inversion or a consecutive run on a supplied grid.
 */
export interface AndersonRubinComponent {
  /**
   * First accepted value, absent for a proven negative infinite tail.
   */
  lower?: number | null;
  /**
   * Lower value equals the first candidate on a finite grid.
   */
  lower_truncated: boolean;
  /**
   * Last accepted value, absent for a proven positive infinite tail.
   */
  upper?: number | null;
  /**
   * Upper value equals the final candidate on a finite grid.
   */
  upper_truncated: boolean;
}
/**
 * Accepted components in outcome units per treatment unit, retained row numbers and candidate tests. Missing endpoints denote proven infinite tails. Truncated components stop at a grid boundary. Grid runs describe only the tested points.
 */
export interface AndersonRubinSetFit {
  /**
   * Nonrejection mask in candidate order. Empty for analytic inversion.
   */
  accepted: boolean[];
  /**
   * Accepted components in ascending order. Empty means every candidate was rejected.
   */
  components: AndersonRubinComponent[];
  /**
   * Sampling covariance used for every candidate.
   */
  covariance: Covariance;
  /**
   * Nominal coverage probability.
   */
  level: number;
  /**
   * Fixed-effect absorption and singleton diagnostics for panels.
   */
  panel?: PanelSummary | null;
  /**
   * Retained zero-based original row indices.
   */
  rows: number[];
  /**
   * Individual nulls and test results on the grid. Empty for analytic inversion.
   */
  tests: InstrumentTest[];
}
/**
 * Sample and convergence information for the common within transformation.
 */
export interface PanelSummary {
  /**
   * Rank of the retained dummy design, including the constant.
   */
  absorbed_rank: number;
  /**
   * Connected components of the retained two-way design, or one per entity
   * when absorbing entities alone.
   */
  components: number;
  /**
   * Number of retained entities.
   */
  entities: number;
  /**
   * Largest number of full demeaning sweeps required by any input column.
   */
  iterations: number;
  /**
   * Largest absolute remaining group mean divided by the maximum absolute
   * transformed entry in its column. A zero column contributes zero.
   */
  max_relative_mean: number;
  /**
   * Number of distinct retained dates, including when only entities are absorbed.
   */
  periods: number;
  /**
   * Retained zero-based input indices in original order.
   */
  rows: number[];
  /**
   * Zero-based input indices removed by recursive singleton pruning, in input order.
   */
  singleton_rows: number[];
  /**
   * Whether date indicators were absorbed.
   */
  time_effects: boolean;
}
/**
 * Joint test on the excluded instruments in a reduced-form regression.
 */
export interface InstrumentTest {
  /**
   * Reduced-form residual degrees of freedom for a classical F test only.
   */
  denominator_df?: number | null;
  /**
   * Number of excluded instruments, also the F numerator or chi-square degrees of freedom.
   */
  df: number;
  /**
   * Reference law for the reported statistic.
   */
  law: TestLaw;
  /**
   * Retained observations after any singleton pruning.
   */
  n_obs: number;
  /**
   * Hypothesized outcome change per treatment unit. Absent for first-stage relevance.
   */
  null?: number | null;
  /**
   * Upper-tail probability under the stated law, absent when the test is unavailable.
   */
  p_value?: number | null;
  /**
   * F or Wald statistic, absent when its covariance cannot support the restrictions.
   */
  statistic?: number | null;
  /**
   * Reason a valid design has no estimable test statistic or p-value.
   */
  unavailable?: string | null;
}
/**
 * Invert a scalar Anderson–Rubin test on a finite grid or analytically under classical covariance.
 */
export interface AndersonRubinSetSpec {
  /**
   * Flat observation-major exogenous predictors in control-label order.
   */
  controls: number[];
  /**
   * Strictly increasing finite candidate effects in outcome units per treatment unit.
   * Omit for analytic inversion of the classical F test.
   */
  grid?: number[] | null;
  /**
   * Flat observation-major excluded instruments in instrument-label order.
   */
  instruments: number[];
  /**
   * Reduced-form design, covariance, coverage probability and optional fixed effects.
   */
  model: IvSpec;
  /**
   * One endogenous regressor in outcome row order.
   */
  treatment: number[];
  /**
   * Original outcomes, one per observation.
   */
  y: number[];
}
/**
 * Common design for a single endogenous treatment and one or more instruments.
 */
export interface IvSpec {
  /**
   * Exogenous columns included in both stages, in input order. May be empty.
   */
  controls: string[];
  /**
   * Classical or HC1 for cross sections, entity-clustered CR0 or CR1 for panels.
   */
  covariance: Covariance;
  /**
   * Excluded instrument names in input order, disjoint from controls and treatment.
   */
  instruments: string[];
  /**
   * Include a constant in both stages. Fixed effects require `false`.
   */
  intercept: boolean;
  /**
   * Two-sided coefficient interval coverage as a fraction strictly between zero and one.
   */
  level: number;
  /**
   * Unit and period identifiers for fixed effects. Omit for cross sections.
   */
  panel?: PanelIndex | null;
  /**
   * Name of the single endogenous regressor, reported last in the structural fit.
   */
  treatment: string;
}
/**
 * Aligned unit and date codes for an unweighted panel.
 */
export interface PanelIndex {
  /**
   * Entity codes, one per input row. Codes may be nonconsecutive.
   */
  entities: number[];
  /**
   * Ordered integer periods in the original row order. Gaps are allowed,
   * and each entity-period pair must be unique.
   */
  periods: number[];
  /**
   * Absorb date effects as well as entity effects when true.
   */
  time_effects: boolean;
}
/**
 * Market-adjusted results for one announcement, including unsupported events.
 */
export interface AnnouncementEffect {
  /**
   * Daily decimal return less fitted market-model return in event-window order.
   */
  abnormal: number[];
  /**
   * Sum of daily abnormal returns in decimal units, absent for incomplete windows.
   */
  car?: number | null;
  /**
   * Estimated daily intercept and market beta, absent if the window failed.
   *
   * @minItems 2
   * @maxItems 2
   */
  coefficients?: [number, number] | null;
  /**
   * First and last session IDs of the pre-event regression when fitted.
   *
   * @minItems 2
   * @maxItems 2
   */
  estimation_sessions?: [number, number] | null;
  /**
   * Issuer supplied with the announcement.
   */
  issuer: string;
  /**
   * True if another announcement window for this issuer intersects this one.
   */
  overlaps: boolean;
  /**
   * First trading session affected by the news.
   */
  session: number;
  /**
   * Reason the event was excluded from the mean.
   */
  unavailable?: string | null;
}
/**
 * Estimated autoregressive coefficients in lag order, optional constant, conditional maximum likelihood innovation variance, number of fitted rows and the transfer response including two-sided spectral density per cycle per observation. The constant affects the level only.
 */
export interface ArSpectrumFit {
  /**
   * Estimated feedback coefficients in lag order, excluding any intercept.
   */
  ar: number[];
  /**
   * Estimated constant in response units. Absent if constrained to zero.
   */
  intercept?: number | null;
  /**
   * Number of equations after conditioning on the first order observations.
   */
  n_obs: number;
  /**
   * Transfer from innovations to the stationary centered process.
   */
  response: TransferFit;
  /**
   * Conditional sum of squared innovations divided by n_obs.
   */
  variance: number;
}
/**
 * Complex frequency response and implied power density, in frequency order.
 */
export interface TransferFit {
  /**
   * Two-sided density in squared output units per cycle per observation, evaluated on the nonnegative grid.
   */
  density: number[];
  /**
   * Supplied cycles per observation.
   */
  frequency: number[];
  /**
   * Amplitude response in output units per input unit.
   */
  gain: number[];
  /**
   * Quadrature part under the negative Fourier exponent, in output units per input unit.
   */
  imaginary: number[];
  /**
   * Signed response angle in radians from −π through π. Absent at unresolved transfer zeros.
   */
  phase: (number | null)[];
  /**
   * In-phase part of the transfer function, in output units per input unit.
   */
  real: number[];
  /**
   * Largest modulus of a feedback companion root, zero without feedback.
   */
  spectral_radius: number;
}
/**
 * Estimate the stationary spectrum of an autoregression by conditional least squares.
 */
export interface ArSpectrumSpec {
  /**
   * Strictly increasing frequencies from zero to 0.5 cycles per observation.
   */
  frequency: number[];
  /**
   * Estimate a level equation constant if true. Otherwise constrain it to zero.
   */
  intercept: boolean;
  /**
   * Positive fixed autoregressive order in observation periods.
   */
  order: number;
  /**
   * Consecutive integer periods in input order. Omit for equally spaced observations.
   */
  periods?: number[] | null;
  /**
   * Finite levels in increasing time order. Leave positive residual degrees of freedom.
   */
  y: number[];
}
/**
 * Lag count and fitted degrees of freedom for the ARCH diagnostic.
 */
export interface ArchLmSpec {
  /**
   * Parameters fitted in the model that generated the residuals. Defaults to zero.
   */
  fit_df?: number;
  /**
   * Number of consecutive squared residual lags, at least one.
   */
  lags: number;
}
/**
 * Test for predictable conditional variance using lagged squared residuals.
 */
export interface ArchLmTest {
  /**
   * First-stage parameter count subtracted from the LM multiplier.
   */
  fit_df: number;
  /**
   * Lag count and chi-squared reference degrees of freedom.
   */
  lags: number;
  /**
   * Auxiliary regression rows after removing the lagged prefix.
   */
  n_obs: number;
  /**
   * Upper-tail chi-squared probability under no ARCH effects.
   */
  p_value: number;
  /**
   * Fraction of variation in squared residuals explained by their lags.
   */
  r_squared: number;
  /**
   * Auxiliary R² times the adjusted observation count.
   */
  statistic: number;
}
/**
 * Nonstandard reference for a joint F or signed t statistic.
 */
export interface ArdlBoundTest {
  /**
   * Tail size used for both critical points.
   */
  alpha: number;
  /**
   * Critical values in I(0), I(1) order. For t the second is more negative.
   *
   * @minItems 2
   * @maxItems 2
   */
  critical: [number, number];
  /**
   * Three-way decision allowing ties and the intermediate region.
   */
  decision: ArdlDecision;
  /**
   * Add-one simulated tail probabilities in the same order, absent for tabulated values.
   *
   * @minItems 2
   * @maxItems 2
   */
  p_values?: [number, number] | null;
  /**
   * Number of restrictions defining the statistic.
   */
  restrictions: number;
  /**
   * Conditional F statistic or signed lagged-outcome t ratio.
   */
  statistic: number;
}
/**
 * Selected order, common-sample scores, error correction terms, level coefficients and aligned predictions, long-run slopes, standard errors, step multipliers, symmetry and bounds decisions. A restricted constant or trend precludes t bounds. An unresolved adjustment fails the fit.
 */
export interface ArdlBoundsFit {
  /**
   * Coefficients on lagged outcomes in levels, beginning at lag one.
   */
  autoregressive: number[];
  /**
   * Deterministic terms governing the F and t nulls.
   */
  case: ArdlCase;
  /**
   * Level coefficients by expanded driver from lag zero through its last lag.
   */
  distributed: number[][];
  /**
   * Unrestricted change equation on lagged levels, changes and deterministic terms.
   */
  ecm: LinearFit;
  /**
   * One-step conditional levels reconstructed from the fitted first differences.
   */
  ecm_predictions: number[];
  /**
   * Joint PSS levels test including any restricted deterministic term.
   */
  f_test: ArdlBoundTest;
  /**
   * One-step conditional predictions in levels, evaluated using level lags.
   */
  level_predictions: number[];
  /**
   * Outcome units per unit driver increase, including the slope on each signed decrease series.
   */
  long_run: number[];
  /**
   * Permanent-step responses by expanded driver from impact through horizon.
   * Minus branches use a negative unit change and include its sign.
   */
  multipliers: number[][];
  /**
   * Common observation count, excluding the longest requested lag.
   */
  n_obs: number;
  /**
   * Driver labels after expansion. The minus branch accumulates nonpositive changes.
   */
  names: string[];
  /**
   * Selected order before the partial-sum expansion.
   */
  order: DistributedOrder;
  /**
   * Largest autoregressive companion root modulus.
   */
  radius: number;
  /**
   * All common-sample candidate scores in input order.
   */
  scores: ArdlCandidate[];
  /**
   * Classical delta-method standard errors of long-run slopes, conditional on selected lags.
   */
  std_errors: number[];
  /**
   * Symmetry restrictions per asymmetric original driver.
   */
  symmetry: ArdlSymmetry[];
  /**
   * Left-tail test on the lagged outcome for cases I, III and V.
   */
  t_test?: ArdlBoundTest | null;
  /**
   * Unstable dynamics and conditional-inference qualifications.
   */
  warnings: string[];
}
/**
 * Coefficients and two-sided Student-t inference, ordered by `names`.
 *
 * For zero or numerically unresolved variance the test, p-value and interval
 * are absent and a warning identifies the coefficient.
 */
export interface LinearFit {
  /**
   * Number of distinct groups along the first clustering dimension.
   */
  cluster_count?: number | null;
  /**
   * Original-unit coefficients, with an estimated intercept first.
   */
  coefficients: number[];
  /**
   * Cook's distances for linear fits, absent for a unit leverage or zero residual scale.
   */
  cooks_distance?: (number | null)[] | null;
  /**
   * Symmetric sampling covariance in the order of `names` on both axes.
   */
  covariance: number[][];
  /**
   * Numerical singular-value threshold on the scaled non-absorbed design.
   */
  cutoff: number;
  /**
   * Model design governing which out-of-sample operations are defined.
   */
  design: LinearDesign;
  /**
   * Number of occupied joint cells, for two-way clustering.
   */
  intersection_count?: number | null;
  /**
   * Coverage probability for the reported intervals.
   */
  level: number;
  /**
   * Full diagonal of the whitened projection, available for ordinary linear fits.
   */
  leverage?: number[] | null;
  /**
   * Lower pointwise bounds in coefficient units, absent for unsupported inference.
   */
  lower: (number | null)[];
  /**
   * Covariance estimator and small-sample correction used.
   */
  method: Covariance;
  /**
   * Number of retained observations.
   */
  n_obs: number;
  /**
   * Labels for coefficients, both covariance axes and all coefficient summaries.
   */
  names: string[];
  /**
   * Whether all residuals are indistinguishable from zero at the fitted response scale.
   */
  negligible_residuals: boolean;
  /**
   * Number of distinct groups along the second dimension, for two-way clustering.
   */
  other_cluster_count?: number | null;
  /**
   * Two-sided Student-t probabilities, absent for undefined tests.
   */
  p_values: (number | null)[];
  /**
   * Full design rank including the constant and any absorbed effects.
   */
  rank: number;
  /**
   * Reference t degrees of freedom. For clustering, the smaller marginal count minus one.
   */
  reference_df: number;
  /**
   * Retained sample size less full design rank.
   */
  residual_df: number;
  /**
   * Unwhitened residuals in the retained response order.
   */
  residuals: number[];
  /**
   * Original zero-based row indices corresponding to the residuals.
   */
  rows: number[];
  /**
   * Raw sum of squared residuals in outcome units squared, before weighting.
   */
  rss: number;
  /**
   * Signed t statistics for the null of a zero coefficient, when defined.
   */
  statistics: (number | null)[];
  /**
   * Nonnegative square roots of covariance diagonal entries.
   */
  std_errors: number[];
  /**
   * Upper pointwise bounds in coefficient units, absent with the lower bound.
   */
  upper: (number | null)[];
  /**
   * Inference limitations, such as few clusters or undefined coefficient tests.
   */
  warnings: string[];
  /**
   * Whether analytic weights were supplied.
   */
  weighted: boolean;
}
/**
 * A candidate autoregressive order and potentially distinct distributed lags.
 */
export interface DistributedOrder {
  /**
   * Number of lagged outcomes, at least one.
   */
  p: number;
  /**
   * Last included lag of each driver, zero for current levels only.
   */
  q: number[];
}
/**
 * Model search diagnostics in the supplied candidate order.
 */
export interface ArdlCandidate {
  /**
   * Original undoubled lag specification.
   */
  order: DistributedOrder;
  /**
   * Penalized negative twice Gaussian log likelihood.
   */
  score: number;
}
/**
 * Equality restrictions for one partial-sum pair, conditional on the chosen order.
 */
export interface ArdlSymmetry {
  /**
   * Joint equality of both level and difference effects.
   */
  joint: WaldTest;
  /**
   * Equal long-run slopes, testing the two level coefficients at their common denominator.
   */
  long_run: WaldTest;
  /**
   * Original driver label.
   */
  name: string;
  /**
   * Equal coefficients at all included difference lags, absent for a levels-only driver.
   */
  short_run?: WaldTest | null;
}
/**
 * Joint test of linear coefficient restrictions.
 */
export interface WaldTest {
  /**
   * Residual degrees of freedom for an F test, otherwise absent.
   */
  denominator_df?: number | null;
  /**
   * F numerator or chi-squared degrees of freedom.
   */
  df: number;
  /**
   * Fitted linear combinations minus the supplied targets in restriction order.
   */
  differences: number[];
  /**
   * Classical F or asymptotic chi-squared reference.
   */
  law: TestLaw;
  /**
   * Upper-tail probability under the joint null.
   */
  p_value: number;
  /**
   * Wald quadratic form divided by the number of restrictions for an F test.
   */
  statistic: number;
}
/**
 * Select a linear or asymmetric ARDL and test for a conditional levels relationship.
 */
export interface ArdlBoundsSpec {
  /**
   * Tail size strictly between zero and 0.5, matching the requested critical values.
   */
  alpha: number;
  /**
   * Driver names to split into cumulative increases and signed decreases, default empty.
   */
  asymmetric?: string[];
  /**
   * Deterministic specification and associated null restrictions.
   */
  case: ArdlCase;
  /**
   * Criterion to minimize, including one variance parameter in the penalty.
   */
  criterion: ArdlCriterion;
  /**
   * Last reported horizon for a permanent unit step. Zero returns only impact.
   */
  horizon: number;
  /**
   * True if any input is known to be integrated of order two. Such a fit is rejected.
   */
  known_i2?: boolean;
  /**
   * Distinct driver labels in column order before splitting.
   */
  names: string[];
  /**
   * Nonempty grid in tie-breaking order. Both signs inherit the original driver's lag.
   */
  orders: DistributedOrder[];
  /**
   * Matched critical values or a seeded null simulation.
   */
  reference: ArdlReference;
  /**
   * Finite driver levels in the same row order, one column per name.
   */
  x: number[][];
  /**
   * Consecutive, equally spaced outcome levels in chronological order.
   */
  y: number[];
}
/**
 * Selected stationary ARDL equation, common-sample scores and residual history.
 */
export interface ArdlFit {
  /**
   * Slopes in original outcome units per unit of each term.
   */
  coefficients: number[];
  /**
   * Quarters in the training window missing an outcome, driver or required lag.
   */
  excluded: number[];
  /**
   * First stable candidate attaining the lowest BIC.
   */
  order: ArdlOrder;
  /**
   * Full design rank including intercept and season indicators.
   */
  rank: number;
  /**
   * Chronological fiscal ordinals and one-step observed-minus-fitted innovations.
   */
  residuals: [number, number][];
  /**
   * Diagnostics in the requested order on the same retained quarters.
   */
  scores: ArdlScore[];
  /**
   * Requested drivers, seasonality and candidate order grid.
   */
  spec: ArdlSpec;
  /**
   * Companion spectral radius of the selected outcome dynamics.
   */
  spectral_radius: number;
  /**
   * Intercept, outcome lags, drivers by lag then column and optional season indicators.
   */
  terms: string[];
}
/**
 * Autoregressive and distributed lag counts in calendar periods.
 */
export interface ArdlOrder {
  /**
   * Previous outcomes. Forecast ARDL permits zero while panel ARDL requires at least one.
   */
  p: number;
  /**
   * Last lag of each driver, zero for contemporaneous inputs only.
   */
  q: number;
}
/**
 * Common-sample fit diagnostics, including unstable candidates.
 */
export interface ArdlScore {
  /**
   * Gaussian BIC, including the estimated innovation variance in the penalty.
   */
  bic: number;
  /**
   * Outcome and driver lag counts.
   */
  order: ArdlOrder;
  /**
   * Largest inverse root modulus of the autoregressive polynomial.
   */
  spectral_radius: number;
  /**
   * Whether the autoregressive terms permit a stationary recursion.
   */
  stable: boolean;
}
/**
 * A common set of drivers and a predeclared grid of lag orders.
 */
export interface ArdlSpec {
  /**
   * Distinct driver names in column order at each lag. Include at least one.
   */
  names: string[];
  /**
   * Unique candidates in tie-breaking order. At least one stable fit is required.
   */
  orders: ArdlOrder[];
  /**
   * Include Q2, Q3 and Q4 indicators. Periods divisible by four are fiscal Q1.
   */
  seasonal?: boolean;
  /**
   * Earliest inclusive fiscal quarter ordinal for estimation. Omit to include all rows.
   */
  start?: number | null;
}
/**
 * Deterministic conditional mean path from a frozen ARDL equation.
 */
export interface ArdlPrediction {
  /**
   * Conditional mean forecasts in target units aligned with `periods`.
   */
  mean: number[];
  /**
   * Chronological projected fiscal quarter ordinals after the last released outcome through `end`.
   */
  periods: number[];
}
/**
 * Outcome history, projected driver rows and terminal fiscal quarter for ARDL recursion.
 */
export interface ArdlPredictionSpec {
  /**
   * Historical and projected driver rows paired as `(period, values)` in fitted `spec.names` order.
   */
  drivers: [number, number[]][];
  /**
   * Inclusive final fiscal quarter ordinal strictly after the last released outcome.
   */
  end: number;
  /**
   * Released outcomes paired as `(period, value)` in target units. The last quarter anchors the recursion.
   */
  history: [number, number][];
}
/**
 * Simulated ARDL quantile summaries, failure diagnostics and residual dependence.
 */
export interface ArdlSimulation {
  /**
   * Contemporaneous residual dependence between fitted ARDL residuals and supplied macro innovations.
   */
  residual_dependence?: ResidualDependence | null;
  /**
   * Simulated summaries for each forecast quarter after the last released outcome through `end`.
   */
  steps: ArdlSimulationStep[];
}
/**
 * Sample diagnostic for the assumed independence of future macro and borrower shocks.
 * A small historical correlation does not establish independence.
 */
export interface ResidualDependence {
  /**
   * Largest absolute contemporaneous correlation, absent when all pairs are undefined.
   */
  max_absolute_correlation?: number | null;
  /**
   * Number of common training quarters used for every correlation.
   */
  n_obs: number;
  /**
   * Number of borrower and macro column pairs with defined Pearson correlation.
   */
  pairs: number;
}
/**
 * Simulated quantile summary and draw diagnostics for one forecast quarter.
 */
export interface ArdlSimulationStep {
  /**
   * Sampling failure tallies, negative outcome share, seed and optional retained draws.
   */
  distribution: PredictiveDistribution;
  /**
   * Simulated 10th percentile in target units, absent if any replication failed.
   */
  p10?: number | null;
  /**
   * Simulated 50th percentile in target units, absent if any replication failed.
   */
  p50?: number | null;
  /**
   * Simulated 90th percentile in target units, absent if any replication failed.
   */
  p90?: number | null;
  /**
   * Simulated fiscal quarter ordinal.
   */
  period: number;
}
/**
 * Draw diagnostics. Predictive levels live on the forecast point.
 */
export interface PredictiveDistribution {
  /**
   * Count of available four-quarter aligned residual blocks before sampling.
   */
  blocks: number;
  /**
   * Optional simulated target values, unsorted for paired scenario comparisons.
   */
  draws?: number[] | null;
  /**
   * Failed draws by cause. Any failure suppresses all simulated summaries.
   */
  failures: {
    [k: string]: number;
  };
  /**
   * Fraction of simulated outcomes strictly below zero, absent on a failed draw.
   */
  negative_frequency?: number | null;
  /**
   * Number of attempted simulation paths.
   */
  replications: number;
  /**
   * Seed of the joint simulation, absent for a weighted mixture.
   */
  seed?: number | null;
  /**
   * Number of paths with finite target values.
   */
  successful: number;
}
/**
 * Frozen ARDL equation, joint macro path, historical drivers and Monte Carlo settings.
 */
export interface ArdlSimulationSpec {
  /**
   * Historical driver rows paired as `(period, values)` in `fit.spec.names` order strictly before `path.first`.
   */
  drivers?: [number, number[]][];
  /**
   * Inclusive final simulated fiscal quarter ordinal strictly after the last observed outcome.
   */
  end: number;
  /**
   * Frozen ARDL equation providing outcome/driver lag structure, coefficients and residual history.
   */
  fit: ArdlFit;
  /**
   * Released outcome history paired as `(period, value)` through the last known quarter.
   */
  history: [number, number][];
  /**
   * Optional historical VAR macro innovations paired as `(period, values)` for dependence diagnostics.
   */
  macro_innovations?: [number, number[]][] | null;
  /**
   * Joint Gaussian macro driver path covering pending and future quarters through `end`.
   */
  path: MacroPath;
  /**
   * RNG seed, replication count and draw retention options.
   */
  simulation: SimulationSpec;
}
/**
 * Joint quarterly moments at fixed fitted parameters for a base or scenario path.
 */
export interface MacroPath {
  /**
   * Equation rows, each with an intercept then driver slopes from lag one onward.
   */
  coefficients: number[];
  /**
   * Joint row-major covariance on the two stacked mean axes, in products of driver units.
   */
  covariance: number[];
  /**
   * First fiscal quarter ordinal. Includes all pending quarters through the decision quarter.
   */
  first: number;
  /**
   * True because forecast uncertainty excludes parameter estimation error.
   */
  fixed_parameters: boolean;
  /**
   * Row-major covariance of one quarterly innovation, using the ML divisor.
   */
  innovation_covariance: number[];
  /**
   * Fitted innovations, oldest quarter first then driver, through the last common release.
   */
  innovations: number[];
  /**
   * Lag order selected by common-window Schwarz BIC.
   */
  lags: number;
  /**
   * Driver means in original units, by ascending quarter and then driver,
   * through the last requested forecast quarter. Later restrictions affect
   * the joint moments but only their diagnostics extend past this axis.
   */
  mean: number[];
  /**
   * Number of fitted innovation rows after losing the initial lags.
   */
  n_obs: number;
  /**
   * Scenario key, with "base" identifying the unrestricted moments.
   */
  name: string;
  /**
   * Driver labels in the same order within each quarter.
   */
  names: string[];
  /**
   * Jointly applied restrictions in input order. Empty for the base case.
   */
  restrictions: RestrictionResult[];
  /**
   * Largest absolute companion root, strictly less than one.
   */
  spectral_radius: number;
}
/**
 * Realized restriction, including the absolute target and the remaining discrepancy.
 */
export interface RestrictionResult {
  /**
   * Original unrestricted driver mean.
   */
  base: number;
  /**
   * Conditional driver mean after applying all restrictions jointly.
   */
  conditioned: number;
  /**
   * Restricted fiscal quarter ordinal.
   */
  period: number;
  /**
   * Conditional mean minus the absolute target in driver units.
   */
  residual: number;
  /**
   * Input assumption with its unit, horizon, interpretation and uncertainty.
   */
  restriction: Restriction;
  /**
   * Absolute restricted value after resolving any additive change.
   */
  target: number;
}
/**
 * Hard or noisy guidance for one driver and fiscal quarter.
 */
export interface Restriction {
  /**
   * Exact driver label in the quarterly system.
   */
  driver: string;
  /**
   * Number of fiscal quarters from the decision quarter, zero for the current quarter.
   */
  horizon: number;
  /**
   * If true, add the value to the unrestricted mean at this coordinate.
   */
  relative: boolean;
  /**
   * Same unit as the underlying series, such as decimal annual rate.
   */
  unit: string;
  /**
   * Absolute level or additive change in driver units. For a decimal rate, 200 bp is 0.02.
   */
  value: number;
  /**
   * Independent guidance noise variance in squared driver units. Zero fixes the coordinate.
   */
  variance: number;
}
/**
 * Fixed-parameter forecast simulation with independent macro and borrower streams.
 */
export interface SimulationSpec {
  /**
   * Requested number of joint paths, at least two. No failed draws are replaced.
   */
  replications: number;
  /**
   * Include complete simulated values in replication order for each reported target.
   * Defaults to false. Summaries do not depend on this choice.
   */
  retain_draws?: boolean;
  /**
   * Unsigned seed shared across paired scenarios with the same axes and training sample.
   */
  seed: number;
}
/**
 * AR and MA coefficients by increasing lag, fractional order, mean, innovation variance, Gaussian likelihood and criteria, sample innovations and fitted levels from start, and forecasts and error variances from horizon one.
 */
export interface ArfimaFit {
  /**
   * Akaike criterion counting AR, MA, mean if included, scale and estimated d.
   */
  aic: number;
  /**
   * AR slopes in increasing lag order.
   */
  ar: number[];
  /**
   * Bayesian criterion on the same sample and parameter count.
   */
  bic: number;
  /**
   * Fractional integration order.
   */
  d: number;
  /**
   * True when the fractional order was optimized.
   */
  estimated_d: boolean;
  /**
   * One-step conditional mean levels from the first scored observation.
   */
  fitted: number[];
  /**
   * Forecast error variances in squared level units excluding parameter uncertainty.
   */
  forecast_variance: number[];
  /**
   * Predicted levels from one observation ahead onward.
   */
  forecasts: number[];
  /**
   * Conditional one-step error variances from the first scored observation.
   */
  innovation_variance: number[];
  /**
   * One-step errors from the first scored observation onward.
   */
  innovations: number[];
  /**
   * Accepted optimizer iterations, zero for fixed or analytic solutions.
   */
  iterations: number;
  /**
   * Gaussian log likelihood on the scored observations.
   */
  log_likelihood: number;
  /**
   * Positive-sign MA slopes in increasing lag order.
   */
  ma: number[];
  /**
   * Level mean before fractional differencing.
   */
  mean: number;
  /**
   * History convention used for the likelihood.
   */
  method: ArfimaMethod;
  /**
   * Number of scored observations.
   */
  n_obs: number;
  /**
   * Zero-based position of the first scored observation.
   */
  start: number;
  /**
   * Requested lag cutoff. Ignored for a supplied zero order.
   */
  truncation: number;
  /**
   * Innovation variance in squared input units.
   */
  variance: number;
}
/**
 * Known ARFIMA parameters for evaluating a likelihood without fitting.
 */
export interface ArfimaFixed {
  /**
   * Stationary AR coefficients starting at lag one.
   */
  ar: number[];
  /**
   * Invertible MA coefficients starting at lag one with positive signs.
   */
  ma: number[];
  /**
   * Unconditional level mean, zero when mean estimation is disabled.
   */
  mean: number;
  /**
   * Strictly positive innovation variance in squared level units.
   */
  variance: number;
}
/**
 * Fit a stationary fractional ARIMA and forecast in level units.
 */
export interface ArfimaSpec {
  /**
   * Fractional order strictly between -0.5 and 0.5. Omit to estimate.
   */
  d?: number | null;
  /**
   * Optional parameter point, requiring an explicit d.
   */
  fixed?: ArfimaFixed | null;
  /**
   * Number of future observations to predict, at least one.
   */
  horizon: number;
  /**
   * Include an unconditional level mean. Otherwise assume zero.
   */
  mean: boolean;
  /**
   * Initialization and likelihood convention.
   */
  method: ArfimaMethod;
  /**
   * Number of autoregressive coefficients.
   */
  p: number;
  /**
   * Optional consecutive integer dates in observation order.
   */
  periods?: number[] | null;
  /**
   * Number of moving-average coefficients.
   */
  q: number;
  /**
   * Positive maximum difference lag for conditional estimation, or maximum
   * short-memory impulse lag for stationary prediction. Must cover q and,
   * for stationary prediction, p. Fixed d zero bypasses both approximations.
   */
  truncation: number;
  /**
   * Finite observations in chronological order.
   */
  y: number[];
}
/**
 * Conditional estimates, root diagnostics and forecasts in original units.
 */
export interface ArimaFit {
  /**
   * Conditional Gaussian AIC, counting the variance as a fitted parameter.
   */
  aic: number;
  /**
   * Largest inverse root modulus of the stationary AR polynomial, zero for p = 0.
   */
  ar_radius: number;
  /**
   * Conditional Gaussian BIC on the same sample and parameter count as AIC.
   */
  bic: number;
  /**
   * Unrestricted BIC by candidate AR order, including unstable candidates.
   * Empty when selection is disabled. An unidentified candidate fails the search.
   */
  bic_by_order: number[];
  /**
   * Optional constant in differenced units, followed by dimensionless AR
   * and positive-sign MA coefficients, each block in increasing lag order.
   */
  coefficients: number[];
  /**
   * Forecast error variances in squared original units, conditional on fixed
   * coefficients and past innovations. Parameter uncertainty is excluded.
   */
  forecast_variance: number[];
  /**
   * Conditional means for steps one through horizon in original series units.
   */
  forecasts: number[];
  /**
   * One-step residuals from zero-based input row d + requested p onward.
   */
  innovations: number[];
  /**
   * Attempted damped steps of the retained nonlinear fit, zero for linear fits.
   */
  iterations: number;
  /**
   * Largest inverse root modulus of the invertible MA polynomial, zero for q = 0.
   */
  ma_radius: number;
  /**
   * Number of innovations scored, equal to input length minus d and requested p.
   */
  n_obs: number;
  /**
   * Selected AR order. Equal to the requested order for a fixed fit.
   */
  p: number;
  /**
   * Requested orders, deterministic term, selection policy and horizon.
   */
  spec: ArimaSpec;
  /**
   * Conditional innovation sum of squares divided by n_obs, in squared units.
   */
  variance: number;
}
/**
 * Non-seasonal model for x, the series after d ordinary differences.
 * The equation is `x[t] = c + Σ φ[j] x[t−j] + e[t] + Σ θ[j] e[t−j]`.
 */
export interface ArimaSpec {
  /**
   * Ordinary differencing order, zero, one or two.
   */
  d: number;
  /**
   * Positive number of future periods to forecast in original levels.
   */
  horizon: number;
  /**
   * Estimate an additive constant c in the differenced equation. With
   * one difference the long-run drift per period is c divided by 1 − Σ φ.
   */
  intercept: boolean;
  /**
   * AR order, or the largest candidate AR order when selecting by BIC.
   */
  p: number;
  /**
   * Moving-average order. Zero uses linear least squares.
   */
  q: number;
  /**
   * Compare orders zero through p on identical response rows, choosing the
   * stationary AR fit with lowest BIC. Requires q equal to zero.
   */
  select_p: boolean;
}
/**
 * One independent decision problem and its observed conditional frequencies.
 */
export interface AttentionEnvironment {
  /**
   * Distinct labels in local menu order.
   */
  choices: string[];
  /**
   * Observed nonnegative frequencies by state and choice, conditional on realized states.
   */
  counts: number[][];
  /**
   * Strictly positive, normalized subjective probabilities in state order.
   */
  prior: number[];
  /**
   * State-by-choice-by-coefficient characteristics for linear utility.
   */
  x: number[][][];
}
/**
 * Baseline policy with state probabilities, marginal shares, active choices, fixed-point diagnostics, price, information in nats and expected utility. Optional changed policy and largest absolute log-odds shift for jointly active alternatives quantify departures from IIA.
 */
export interface AttentionFit {
  /**
   * Reoptimized policy after deletion, when requested.
   */
  changed?: AttentionPolicy | null;
  /**
   * Largest absolute change in conditional log odds over states and shared active pairs.
   * Absent without at least two common active choices.
   */
  max_log_odds_change?: number | null;
  /**
   * Solution on the original menu.
   */
  policy: AttentionPolicy;
}
/**
 * Information allocation, induced policy and optimality checks for one menu.
 */
export interface AttentionPolicy {
  /**
   * Choices with marginal share at least 1e−15 at the certified solution, in input order.
   */
  active: string[];
  /**
   * Column labels, including choices with zero marginal probability.
   */
  choices: string[];
  /**
   * Average utility before information cost in input units.
   */
  expected_value: number;
  /**
   * Shannon mutual information between state and action, in nats.
   */
  information: number;
  /**
   * Fixed-point sweeps at the final price.
   */
  iterations: number;
  /**
   * Largest violation of the active equalities or inactive inequalities on marginal utility ratios.
   */
  optimality_gap: number;
  /**
   * Positive information price in utility per nat, inferred for a capacity constraint.
   */
  price: number;
  /**
   * Conditional choice probabilities with states in rows and choices in columns.
   */
  probabilities: number[][];
  /**
   * Maximum absolute difference between supplied and induced marginal shares.
   */
  residual: number;
  /**
   * Marginal choice probabilities integrated over the state prior.
   */
  unconditional: number[];
}
/**
 * Maximum-likelihood coefficients, local observed-information standard errors, log likelihood, iterations and one policy per environment in input order. Price fixes the utility scale.
 */
export interface AttentionLogitFit {
  /**
   * Estimated utility per characteristic unit, in label order.
   */
  coefficients: number[];
  /**
   * Number of outer optimization steps.
   */
  iterations: number;
  /**
   * Sum of count-weighted log conditional probabilities, excluding multinomial constants.
   */
  log_likelihood: number;
  /**
   * Shared utility characteristic labels.
   */
  names: string[];
  /**
   * Policies in environment order at the fitted slopes.
   */
  policies: AttentionPolicy[];
  /**
   * Local observed-information standard errors in coefficient order.
   */
  std_errors: number[];
}
/**
 * Estimate common linear utility slopes for rational inattention across environments.
 */
export interface AttentionLogitSpec {
  /**
   * Decision problems, each with its own prior, menu and endogenous marginal shares.
   */
  environments: AttentionEnvironment[];
  /**
   * Starting slopes in label order, with every observed choice active.
   */
  initial: number[];
  /**
   * Nonempty distinct characteristic labels, shared across environments.
   */
  names: string[];
  /**
   * Fixed positive information cost per nat, in utility units.
   */
  price: number;
}
/**
 * Solve finite rational inattention with Shannon costs and optional menu deletion.
 */
export interface AttentionSpec {
  /**
   * Interior information budget in nats, exclusive of price.
   */
  capacity?: number | null;
  /**
   * Ordered nonempty distinct choice labels.
   */
  choices: string[];
  /**
   * Optionally remove this label and solve again at the same price or capacity.
   */
  omit?: string | null;
  /**
   * Utility paid per nat of mutual information, positive and exclusive of capacity.
   */
  price?: number | null;
  /**
   * Strictly positive state probabilities summing to one.
   */
  prior: number[];
  /**
   * Utility by state (rows) and choice (columns), before information costs.
   */
  values: number[][];
}
/**
 * Mean in input units, values from lag zero through max_lag using the full sample divisor, and an observation-by-lag influence matrix. Values and influences are in squared input units for raw estimates or unitless for standardized estimates.
 */
export interface AutocovarianceFit {
  /**
   * Centered influence terms by observation and lag, before division by n.
   */
  influence: number[][];
  /**
   * Full sample mean in the original units.
   */
  mean: number;
  /**
   * Raw or variance-standardized values at lags zero through the maximum.
   */
  values: number[];
}
/**
 * Estimate consecutive autocovariances and their observation-level influence contributions.
 */
export interface AutocovarianceSpec {
  /**
   * Largest lag included, from zero to sample size minus one.
   */
  max_lag: number;
  /**
   * Divide by the lag-zero covariance to estimate autocorrelations.
   */
  standardized: boolean;
  /**
   * Finite observations in chronological order.
   */
  values: number[];
}
/**
 * Static effect in outcome units, pair contrasts and shares and signed observation weights for treated rows, including total negative weight.
 */
export interface BaconFit {
  /**
   * Static two-way fixed-effects coefficient in outcome units.
   */
  effect: number;
  /**
   * Sum of all strictly negative weights, zero if none.
   */
  negative_weight: number;
  /**
   * Comparisons ordered by earlier then later adoption date.
   */
  pairs: BaconPair[];
  /**
   * Signed weights in entity and calendar order.
   */
  weights: BaconWeight[];
}
/**
 * One two-by-two comparison in the static coefficient.
 */
export interface BaconPair {
  /**
   * True for a late entrant compared with already exposed units.
   */
  already_treated: boolean;
  /**
   * Entry period of comparison units, absent for never-treated.
   */
  control?: number | null;
  /**
   * Difference in differences in outcome units.
   */
  effect: number;
  /**
   * Normalized nonnegative comparison share.
   */
  share: number;
  /**
   * Calendar period in which the focal units first enter.
   */
  treated: number;
}
/**
 * Contribution weight on the treatment effect of one exposed row.
 */
export interface BaconWeight {
  /**
   * Zero-based original input row.
   */
  row: number;
  /**
   * Signed residualized exposure divided by the total over exposed rows.
   */
  weight: number;
}
/**
 * Decompose the static two-way fixed effect into weighted two-by-two differences.
 */
export interface BaconSpec {
  /**
   * Finite outcomes in common units in input row order.
   */
  outcomes: number[];
  /**
   * Consecutive balanced panel keys. The level is validated but no intervals are fitted.
   */
  panel: DidSpec;
  /**
   * Exposure status by row, absorbing after onset.
   */
  treated: boolean[];
}
/**
 * Fixed margins of a square industry table in a common monetary unit.
 */
export interface BalanceAccounts {
  /**
   * Final uses, subtracted from gross output to set intermediate sales.
   * Negative entries require GRAS.
   */
  final_demand: number[];
  /**
   * Nonnegative gross output per sector.
   */
  output: number[];
  /**
   * Primary inputs, subtracted from gross output to set intermediate purchases.
   * Negative entries require GRAS.
   */
  value_added: number[];
}
/**
 * Balanced flows, scaling and convergence diagnostics.
 */
export interface BalanceFit {
  /**
   * Difference between balanced and prior flow in each cell.
   */
  adjustments: number[][];
  /**
   * Cumulative column factors, inverted on negative flows under GRAS.
   */
  column_factors: number[];
  /**
   * Achieved purchases less targeted purchases in table units.
   */
  column_residuals: number[];
  /**
   * Required purchases, including those derived from accounts.
   */
  column_targets: number[];
  /**
   * Purchaser labels.
   */
  columns: string[];
  /**
   * Completed sweeps. Zero indicates the prior already satisfied both margins.
   */
  iterations: number;
  /**
   * Largest absolute residual scaled by the larger of gross flows and absolute target.
   */
  max_error: number;
  /**
   * Scaling rule used.
   */
  method: BalanceMethod;
  /**
   * Cumulative row factors, inverted on negative flows under GRAS.
   */
  row_factors: number[];
  /**
   * Achieved sales less targeted sales in table units.
   */
  row_residuals: number[];
  /**
   * Required sales totals, including those derived from accounts.
   */
  row_targets: number[];
  /**
   * Supplier labels.
   */
  sectors: string[];
  /**
   * Repaired national table when fixed accounts were supplied. Uses the
   * original margins and no scenario or provenance fields. Signed GRAS
   * tables are available for audit. Leontief requires nonnegative flows
   * and independently checks account and solved-output precision.
   */
  table?: IoSpec | null;
  /**
   * Balanced matrix with unchanged structural zeros.
   */
  transactions: number[][];
}
/**
 * National table, exogenous changes and optional household and extraction scenarios.
 */
export interface IoSpec {
  /**
   * Change in primary cost per unit output, in decimals relative to unit prices.
   * Combined `cost_shock + tax_shock < -1.0` is permitted and implies negative
   * unit prices (net subsidy exceeding 100%).
   */
  cost_shock?: number[] | null;
  /**
   * Final sale changes in table units. Omit for zero or when using named changes.
   */
  demand_shock?: number[] | null;
  /**
   * Job counts by sector. Required for jobs per unit of final demand.
   */
  employment?: number[] | null;
  /**
   * Optional experiment on baseline industry connections.
   */
  extraction?: Extraction | null;
  /**
   * Nonnegative final sales by supplier in the same units as intermediate flows.
   */
  final_demand: number[];
  /**
   * Fixed gross output changes by sector in table units. These replace the
   * corresponding demand equations. Supply no demand shock for fixed sectors.
   * Must be at least `-output[i]` (fractional change `< -1.0` is rejected).
   */
  fixed_output_change?: {
    [k: string]: number;
  } | null;
  /**
   * Household purchases out of labor income by supplier, included in final demand.
   * Supply together with income to request household-closed multipliers.
   */
  household_consumption?: number[] | null;
  /**
   * Labor payments by sector in table units. Required for income multipliers.
   */
  income?: number[] | null;
  /**
   * Provenance and units when available. All text fields must contain
   * a non-whitespace character when metadata is supplied.
   */
  metadata?: IoMetadata | null;
  /**
   * Final sale changes keyed by sector, with omitted sectors unchanged.
   */
  named_demand_shock?: {
    [k: string]: number;
  } | null;
  /**
   * Reported gross output by sector. Defaults to intermediate plus final sales.
   */
  output?: number[] | null;
  /**
   * Unique, nonempty labels in the order of every sector vector and both matrix axes.
   */
  sectors: string[];
  /**
   * Additive tax wedge per unit output, in decimals. Omission means zero.
   * Combined `cost_shock + tax_shock < -1.0` is permitted and implies negative
   * unit prices (net subsidy exceeding 100%).
   */
  tax_shock?: number[] | null;
  /**
   * Square nonnegative intermediate flows. Row i supplies column j, in table units.
   */
  transactions: number[][];
  /**
   * Reported primary inputs. Defaults to output less intermediate purchases.
   */
  value_added?: number[] | null;
}
/**
 * Counterfactual applied to the baseline, independently of demand and price shocks.
 */
export interface Extraction {
  /**
   * Directed links and final sales affected.
   */
  mode: ExtractionMode;
  /**
   * Unique labels of one or more sectors in the table.
   */
  sectors: string[];
  /**
   * Fraction removed in (0, 1]. Complete extraction requires one.
   */
  share: number;
}
/**
 * Descriptive information about one national table.
 */
export interface IoMetadata {
  /**
   * Name of the final-use aggregate.
   */
  final_demand_label: string;
  /**
   * Name of the value-added aggregate.
   */
  primary_input_label: string;
  /**
   * Economy or geographical area covered.
   */
  region: string;
  /**
   * Provider and vintage identifier.
   */
  source: string;
  /**
   * Unit of all monetary flows, for example "million CAD".
   */
  unit: string;
  /**
   * Valuation convention, for example "basic prices".
   */
  valuation: string;
  /**
   * Reference calendar year.
   */
  year: number;
}
/**
 * Labelled transaction table, target margins and balancing method.
 */
export interface BalanceSpec {
  /**
   * Optional fixed accounts in sector order, mutually exclusive with direct margins.
   */
  accounts?: BalanceAccounts | null;
  /**
   * Intermediate purchase totals in column order. Omit when supplying accounts.
   */
  column_targets?: number[];
  /**
   * Distinct purchaser labels. Omit to reuse the supplier order.
   */
  columns?: string[] | null;
  /**
   * Positive limit on complete row and column sweeps, default 1,000.
   * Cumulative work cannot exceed one billion matrix cells across sweeps.
   */
  max_iterations?: number | null;
  /**
   * Scaling rule. Defaults to nonnegative RAS.
   */
  method?: BalanceMethod;
  /**
   * Intermediate sales totals in row order. Omit when supplying accounts.
   */
  row_targets?: number[];
  /**
   * Distinct supplier labels in matrix row order.
   */
  sectors: string[];
  /**
   * Relative margin tolerance in (0, 1), default 1e-10.
   */
  tolerance?: number | null;
  /**
   * Prior flows with supplier rows and purchaser columns. All zeros are structural.
   */
  transactions: number[][];
}
/**
 * Quasi-posterior integration and replay diagnostics.
 */
export interface BankFit {
  /**
   * Tapered and regularized target covariance.
   */
  covariance: number[][];
  /**
   * Model probabilities, loadings and evidence.
   */
  models: BankWeight[];
  /**
   * Applied diagonal regularization.
   */
  ridge: number;
  /**
   * Sampled zero-based (model,parameter) pairs.
   */
  samples: [number, number][];
}
/**
 * Marginal and conditional probabilities of one model.
 */
export interface BankWeight {
  /**
   * Restricted GLS shock loadings per support point, in loading-column order.
   */
  loadings: number[][];
  /**
   * Integrated log likelihood including optional independent evidence.
   */
  log_evidence: number;
  /**
   * Name of the candidate economy.
   */
  name: string;
  /**
   * Conditional posterior probabilities of the supplied parameter points.
   */
  probabilities: number[];
  /**
   * Posterior probability across economies.
   */
  probability: number;
}
/**
 * Finite parameter support for one labelled economy.
 */
export interface BankModel {
  /**
   * Dated row blocks, identical to the reference decision.
   */
  dates: number[];
  /**
   * Weighted conditional response support for this economy.
   */
  draws: PolicyDraw[];
  /**
   * Policy column labels shared with other models.
   */
  instruments: string[];
  /**
   * Log marginal likelihood from an independent estimation sample, e.g. bridge evidence.
   */
  log_evidence?: number | null;
  /**
   * Unique model identifier.
   */
  name: string;
  /**
   * Outcome order shared with other models.
   */
  outcomes: string[];
  /**
   * Strictly positive prior mass.
   */
  prior: number;
  /**
   * Unit per policy column.
   */
  units: string[];
}
/**
 * One joint response and forecast observation, with positive probability mass.
 */
export interface PolicyDraw {
  /**
   * Paired baseline in the original outcome units or the common fixed baseline.
   */
  baseline?: number[] | null;
  /**
   * Response matrix with the common dated outcome and instrument axes.
   */
  responses: number[][];
  /**
   * Probability before normalization within a model.
   */
  weight: number;
}
/**
 * Inclusive linear exposure limits on the signed, unit-gross weights.
 */
export interface BasketExposure {
  /**
   * Finite exposure per unit weight in security order, such as market betas.
   */
  loadings: number[];
  /**
   * Lowest permitted weighted exposure in the loadings' units.
   */
  lower: number;
  /**
   * Highest permitted weighted exposure in the same units.
   */
  upper: number;
}
/**
 * Best feasible unit-gross grid basket with attained limits, predictability and unrestricted lower bound.
 */
export interface BasketFit {
  /**
   * Weighted factor exposures in specification order.
   */
  exposures: number[];
  /**
   * Number of feasible signed assignments, counting opposite directions separately.
   */
  feasible: number;
  /**
   * Number of nonzero legs selected.
   */
  legs: number;
  /**
   * Minimum continuous R² with all constraints removed, including the grid.
   */
  lower_bound: number;
  /**
   * Number of consecutive one-step regression responses.
   */
  n_obs: number;
  /**
   * Security order for all holdings and weights.
   */
  names: string[];
  /**
   * Signed sum of holdings in grid units.
   */
  net_units: number;
  /**
   * Fraction of response variance explained by all lagged legs.
   */
  predictability: number;
  /**
   * Population standard deviation of the response spread in level units.
   */
  spread_std: number;
  /**
   * Sum of absolute changes in units, present when turnover was constrained.
   */
  turnover_units?: number | null;
  /**
   * Signed integer holdings chosen from the grid.
   */
  units: number[];
  /**
   * Signed unit-gross multipliers ready for basket_spread.
   */
  weights: number[];
}
/**
 * Ordered legs, signed integer weight grid, gross, net, cardinality, dispersion, exposure and turnover limits.
 */
export interface BasketSpec {
  /**
   * Additional factor or leg bounds. Omission imposes no extra exposures.
   */
  exposures?: BasketExposure[];
  /**
   * Distinct allowed signed integer holdings for each leg, including zero.
   * Both positive and negative holdings must be available.
   */
  grid: number[];
  /**
   * Required sum of absolute holdings. Divide each holding by this positive
   * count to obtain a signed weight with unit gross exposure.
   */
  gross_units: number;
  /**
   * Maximum number of nonzero positions, between two and the column count.
   */
  max_legs: number;
  /**
   * Maximum absolute sum of signed holdings, from zero through gross_units.
   * Zero enforces neutrality in the chosen weight convention.
   */
  max_net_units: number;
  /**
   * Optional inclusive upper limit on the same dispersion.
   */
  max_std?: number | null;
  /**
   * Minimum population standard deviation of response spread levels,
   * in spread units, nonnegative and unannualized.
   */
  min_std: number;
  /**
   * Unique, nonempty security labels in matrix column order.
   */
  names: string[];
  /**
   * Optional two-sided turnover budget relative to a supplied portfolio.
   */
  turnover?: BasketTurnover | null;
}
/**
 * Rebalancing budget in integer units of the current grid.
 */
export interface BasketTurnover {
  /**
   * Inclusive sum of absolute changes across all legs, counting both sides.
   */
  max_units: number;
  /**
   * Signed previous holdings by security, including zeros for new positions.
   * Holdings need not belong to the new grid.
   */
  previous_units: number[];
}
/**
 * Zero-sum weights ordered from earliest to latest, interior periods, cycle and remaining trend in level units, and endpoint losses. This is a two-sided historical decomposition.
 */
export interface BaxterKingFit {
  /**
   * Filtered band-pass component in observation units.
   */
  cycle: number[];
  /**
   * Number of omitted dates at the end of the history.
   */
  lost_end: number;
  /**
   * Number of omitted dates at the beginning of the history.
   */
  lost_start: number;
  /**
   * Interior dates with complete windows.
   */
  periods: number[];
  /**
   * Remaining levels, including frequencies above and below the passband.
   */
  trend: number[];
  /**
   * Zero-sum symmetric weights ordered from earliest to latest observation.
   */
  weights: number[];
}
/**
 * Extract a symmetric Baxter–King band-pass cycle.
 */
export interface BaxterKingSpec {
  /**
   * Longest retained cycle length in samples, strictly larger than low.
   */
  high: number;
  /**
   * Shortest retained cycle length in samples, at least two.
   */
  low: number;
  /**
   * Positive number of past and future observations used around each date.
   */
  order: number;
  /**
   * Consecutive integer dates, or zero-based positions when omitted.
   */
  periods?: number[] | null;
  /**
   * Finite levels in increasing time order.
   */
  y: number[];
}
/**
 * Parameter and path draw conditional on the selected prior hyperparameters.
 */
export interface BayesianVarDraw {
  /**
   * Zero-based chain identifier.
   */
  chain: number;
  /**
   * Coefficients by equation then optional intercept and lag blocks.
   */
  coefficients: number[];
  /**
   * Row-major innovation covariance.
   */
  covariance: number[];
  /**
   * Zero-shock fixed-coefficient forecasts by step then series.
   */
  forecasts: number[];
  /**
   * Future innovations in model units by step then series.
   */
  innovations: number[];
  /**
   * One-based iteration including burn-in and skipped iterations.
   */
  iteration: number;
  /**
   * Forecast path including those innovations by step then series.
   */
  predictive: number[];
  /**
   * Maximum absolute eigenvalue of the companion matrix.
   */
  spectral_radius: number;
  /**
   * Optional identification and historical reconstruction at this draw.
   */
  structural?: ShockFit | null;
}
/**
 * Structural impulse paths, generalized shares, frequency and historical decompositions.
 */
export interface ShockFit {
  /**
   * Whether reported impulse responses are running sums.
   */
  cumulative: boolean;
  /**
   * Structural variance shares for horizons 1 through H by response by shock.
   */
  fevd: number[];
  /**
   * Exact H-step finite-spectrum shares, in requested band order.
   */
  frequency: ShockFrequency[];
  /**
   * Raw generalized FEVD for horizons 1 through H by response by innovation.
   */
  generalized: number[];
  /**
   * Generalized one-standard-deviation responses, horizon 0 through H by response by innovation.
   */
  generalized_responses: number[];
  /**
   * Historical accounting in original units for the selected identification.
   */
  history?: ShockAccounting | null;
  /**
   * Standard-deviation impact matrix, response by shock before normalization.
   */
  impact: number[];
  /**
   * Optional structural confidence bands.
   */
  intervals?: ShockIntervals | null;
  /**
   * Applied structural shock sizes in standard-deviation units.
   */
  multipliers: number[];
  /**
   * Generalized FEVD rescaled to unit row sums for each horizon and response.
   */
  normalized: number[];
  /**
   * Proxy relevance and conditional response-ratio sets, when an instrument identifies a column.
   */
  proxy?: ProxyDiagnostics | null;
  /**
   * Structural responses, horizon 0 through H by response by shock.
   */
  responses: number[];
  /**
   * Series order, lag count, constant flag and horizon.
   */
  spec: VarSpec;
}
/**
 * Structural and generalized finite-horizon variance shares for one frequency range.
 */
export interface ShockFrequency {
  /**
   * Lower and upper angular frequencies in radians per period.
   *
   * @minItems 2
   * @maxItems 2
   */
  band: [number, number];
  /**
   * Generalized contributions relative to full H-step variance, without normalization.
   */
  generalized: number[];
  /**
   * Band contributions divided by each response's full-spectrum generalized sum.
   */
  normalized: number[];
  /**
   * Band contributions divided by full-spectrum H-step variance, response by shock.
   */
  structural: number[];
  /**
   * Structural shares renormalized within each response and band.
   */
  within: number[];
  /**
   * Generalized shares renormalized within this band.
   */
  within_generalized: number[];
}
/**
 * Historical paths after conditioning on the initial lag window.
 */
export interface ShockAccounting {
  /**
   * Contributions of all past and current shocks, date by response by shock.
   */
  contributions: number[];
  /**
   * Contribution of the constant and deterministic increments, date by response.
   */
  deterministic: number[];
  /**
   * Requested dated contributions in request order.
   */
  events: ShockEvent[];
  /**
   * Propagation of the initial lag window alone, date by response.
   */
  initial: number[];
  /**
   * Observed or implied date-by-series levels in original units.
   */
  observations: number[];
  /**
   * Response dates in chronological order.
   */
  periods: number[];
  /**
   * Sum of the initial, deterministic and shock paths, date by response.
   */
  reconstructed: number[];
  /**
   * Recovered date-by-shock innovations in standard deviation units.
   */
  shocks: number[];
}
/**
 * Contributions at all response dates from one date's structural innovations.
 */
export interface ShockEvent {
  /**
   * Date by response by shock, zero before the event.
   */
  contributions: number[];
  /**
   * Integer ordinal of the innovation, in the historical period convention.
   */
  period: number;
}
/**
 * Pointwise structural IRF and variance share confidence bounds.
 */
export interface ShockIntervals {
  /**
   * Number of synthetic samples attempted, including rejected fits.
   */
  attempts: number;
  /**
   * Lower FEVD bounds. Gaussian bands are not clipped to the unit interval.
   */
  fevd_lower: number[];
  /**
   * Upper FEVD bounds in horizon by response by shock order.
   */
  fevd_upper: number[];
  /**
   * Central coverage requested, not simultaneous across horizons.
   */
  level: number;
  /**
   * Number of identified paths entering the empirical quantiles.
   */
  paths: number;
  /**
   * Number of identified bootstrap refits, zero for theoretical bounds.
   */
  refits: number;
  /**
   * Number of rank-deficient or singular bootstrap refits.
   */
  rejected_fits: number;
  /**
   * Number of refits rejected by identification restrictions.
   */
  rejected_identifications: number;
  /**
   * Lower structural bounds in the reported response order and units.
   */
  response_lower: number[];
  /**
   * Upper structural bounds in the reported response order and units.
   */
  response_upper: number[];
}
/**
 * External-instrument relevance and weak-identification robust inference conditional on VAR lags.
 */
export interface ProxyDiagnostics {
  /**
   * Pointwise coverage used for inversion.
   */
  level: number;
  /**
   * Upper chi-square probability with one degree of freedom. Absent for zero sampling variance.
   */
  p_value?: number | null;
  /**
   * Squared heteroskedasticity-robust t statistic of the target proxy covariance. Absent for zero sampling variance.
   */
  relevance?: number | null;
  /**
   * Fieller sets per unit target impact, horizon then response, in ascending interval order.
   * Missing endpoints denote infinite tails. Other structural columns remain unidentified.
   */
  sets: AndersonRubinComponent[][];
  /**
   * Identified impact column and normalizing response row.
   */
  target: number;
  /**
   * True if zero relevance cannot be rejected at the supplied confidence level.
   */
  weak: boolean;
}
/**
 * Specification of an unrestricted VAR with a common lag order.
 */
export interface VarSpec {
  /**
   * Positive number H of future periods for forecasts and variance shares.
   * Responses include impact (period zero) and continue through H.
   */
  horizon: number;
  /**
   * Include a separate unrestricted constant in each equation when true.
   */
  intercept: boolean;
  /**
   * Positive number of consecutive past periods used by every equation.
   */
  lags: number;
  /**
   * Nonempty, unique series labels in observation and Cholesky shock order.
   */
  names: string[];
}
/**
 * Posterior moments when conjugate, calibration results, chain settings, stability counts and pointwise median and tenth and ninetieth percentiles for parameters, predictive paths and requested structural responses, variance shares and historical contributions. Arrays use equation-major coefficients, row-major covariance, horizon then series for forecasts and time then response then shock for decompositions. Invalid or singular inputs, failed identification, excessive work or fewer than two accepted draws fail.
 */
export interface BayesianVarFit {
  /**
   * Total number selected.
   */
  accepted: number;
  /**
   * Number of warm-up iterations per chain.
   */
  burn_in: number;
  /**
   * Candidates per chain.
   */
  candidates: number;
  /**
   * Number selected in each zero-based chain.
   */
  chain_counts: number[];
  /**
   * Parameters in equation-major order, intercept first when present.
   */
  coefficients: BayesianVarSummary;
  /**
   * Innovation covariance by row then column.
   */
  covariance: BayesianVarSummary;
  /**
   * Chain diagnostics on coefficient candidates before any stability filtering.
   */
  diagnostics: DrawSummary;
  /**
   * Selected draws in chain order or empty under summary-only retention.
   */
  draws: BayesianVarDraw[];
  /**
   * Log training evidence by grid candidate, empty without a grid.
   */
  grid_evidence: number[];
  /**
   * BFGS iterations when fitting the joint hyperparameter mode.
   */
  mode_iterations?: number | null;
  /**
   * Fitted series, lag order, constant flag and horizon.
   */
  model: VarSpec;
  /**
   * Number of actual fitted dates excluding initial lags and dummy observations.
   */
  nobs: number;
  /**
   * Unrestricted analytic moments. Absent with independent Minnesota coefficients.
   */
  posterior?: BayesianVarMoments | null;
  /**
   * Paths including future shocks, step then series.
   */
  predictive: BayesianVarSummary;
  /**
   * Prior after any hyperparameter fitting.
   */
  prior: BayesianVarPrior;
  /**
   * Method used for parameter simulation.
   */
  sampler: BayesianVarSampler;
  /**
   * Reproducibility seed.
   */
  seed: number;
  /**
   * Whether unstable draws were excluded from the empirical summaries.
   */
  stable_only: boolean;
  /**
   * Draw-wise structural results, when identification was requested.
   */
  structural?: BayesianVarStructural | null;
  /**
   * Iteration spacing between candidates.
   */
  thin: number;
  /**
   * Number of candidates at or outside the stability boundary.
   */
  unstable: number;
}
/**
 * Empirical, coordinatewise posterior summaries in original units.
 */
export interface BayesianVarSummary {
  /**
   * Monte Carlo average across selected draws.
   */
  mean: number[];
  /**
   * Tenth percentile with linear order-statistic interpolation.
   */
  p10: number[];
  /**
   * Median with linear interpolation.
   */
  p50: number[];
  /**
   * Ninetieth percentile with linear interpolation.
   */
  p90: number[];
  /**
   * Sample standard deviation with divisor accepted minus one.
   */
  sd: number[];
}
/**
 * Coordinatewise summaries pooled over chains using equal draw weights.
 */
export interface DrawSummary {
  /**
   * Full batch length, floor square root of retained draws per chain.
   */
  batch_size: number;
  /**
   * Effective sample sizes from nonoverlapping batch means, capped at the sample count.
   * Absent for constant coordinates or fewer than two full batches per chain.
   */
  ess: (number | null)[];
  /**
   * Monte Carlo errors of means using the positive batch variance with an iid variance floor.
   * Unavailable when effective sample sizes cannot be estimated.
   */
  mcse: (number | null)[];
  /**
   * Arithmetic means over retained draws.
   */
  mean: number[];
  /**
   * Classical unsplit Gelman–Rubin scale reduction, absent for one chain,
   * one draw per chain, or zero within-chain variation.
   */
  r_hat: (number | null)[];
  /**
   * Sample variances with divisor N − 1, absent with one draw.
   */
  variance?: number[] | null;
}
/**
 * Exact conjugate posterior moments before stability selection.
 */
export interface BayesianVarMoments {
  /**
   * Posterior coefficient mean by equation then predictor.
   */
  coefficients: number[];
  /**
   * Row-major posterior mean innovation covariance.
   */
  covariance: number[];
  /**
   * Posterior inverse-Wishart degrees of freedom.
   */
  df: number;
  /**
   * Recursive path at the posterior mean coefficients with zero future innovations, step by series.
   */
  forecasts: number[];
  /**
   * Log training evidence conditional on any dummy observations. Absent for the diffuse prior.
   */
  log_evidence?: number | null;
  /**
   * Row-major term factor V for the conditional covariance Sigma ⊗ V.
   */
  term_covariance: number[];
}
/**
 * Minnesota shrinkage with fixed training scales and optional dummy observations.
 */
export interface MinnesotaPrior {
  /**
   * Optional positive divisor on a joint initial-level observation, including the constant.
   */
  co_persistence?: number | null;
  /**
   * Omit for a conjugate prior. Supply a positive off-equation SD multiplier
   * for independent Gaussian coefficients with separate inverse-Wishart covariance.
   */
  cross?: number | null;
  /**
   * Nonnegative exponent on lag number in the prior standard deviation denominator.
   */
  decay: number;
  /**
   * Prior mean for each first own lag. Other coefficients are centered at zero.
   */
  own_lag: number[];
  /**
   * Positive innovation standard deviations by series in original units.
   */
  scales: number[];
  /**
   * Optional positive divisor on k sum-of-coefficients observations. Smaller means tighter.
   */
  sum_of_coefficients?: number | null;
  /**
   * Positive overall lag standard deviation multiplier.
   */
  tightness: number;
}
/**
 * Structural decompositions summarized across parameter draws.
 */
export interface BayesianVarStructural {
  /**
   * Historical contributions by fitted date, response and shock.
   */
  contributions: BayesianVarSummary;
  /**
   * Forecast error variance shares at steps one through H by response then shock.
   */
  fevd: BayesianVarSummary;
  /**
   * Responses from impact through H by response then shock.
   */
  responses: BayesianVarSummary;
}
/**
 * Sample a Bayesian VAR, predict future paths and optionally identify and decompose each draw.
 */
export interface BayesianVarSpec {
  /**
   * Discard this many initial iterations per chain, default zero.
   */
  burn_in?: number;
  /**
   * Optional conjugate Minnesota calibration on the training sample.
   */
  calibration?: BayesianVarCalibration | null;
  /**
   * Independent chains, default one.
   */
  chains?: number;
  /**
   * Candidate draws per chain after burn-in and thinning, at least two.
   */
  draws: number;
  /**
   * Optional structural restrictions evaluated at each selected draw.
   * Historical dates start at zero for the first fitted observation.
   */
  identification?: IdentificationMethod | null;
  /**
   * Series names, positive lag and forecast counts and intercept convention.
   */
  model: VarSpec;
  /**
   * Coefficient and innovation covariance prior.
   */
  prior: BayesianVarPrior;
  /**
   * Return individual parameters and paths in chain then iteration order, default false.
   */
  retain_draws?: boolean;
  /**
   * Draw method. Independent Minnesota coefficients require Gibbs.
   */
  sampler: BayesianVarSampler;
  /**
   * Unsigned PCG64 seed shared across independent parameter and future-shock streams.
   */
  seed: number;
  /**
   * Discard unstable candidates from summaries without changing chain transitions, default false.
   */
  stable_only?: boolean;
  /**
   * Keep every thin-th iteration after burn-in, default one.
   */
  thin?: number;
  /**
   * Finite, evenly spaced chronological training rows in model series order.
   */
  x: number[];
}
/**
 * Dated conditional covariance and correlation matrices, Cholesky-standardized innovations, initial variance matrix, fitted parameters, maximum persistence, Gaussian log likelihood, iterations and forecast covariances. Matrix axes follow name order and covariance uses squared decimal returns per period.
 */
export interface BekkFit {
  /**
   * Implied correlation in observation order.
   */
  correlation: number[][][];
  /**
   * Conditional covariance before each observation, squared decimal units per period.
   */
  covariance: number[][][];
  /**
   * Consecutive periods immediately following the observations.
   */
  forecast_periods: number[];
  /**
   * Expected future one-period covariance in squared decimal return units.
   */
  forecasts: number[][][];
  /**
   * Covariance before the first observation.
   */
  initial: number[][];
  /**
   * BFGS iterations for the selected optimum, zero for fixed coefficients.
   */
  iterations: number;
  /**
   * Full Gaussian log likelihood including the first period.
   */
  log_likelihood: number;
  /**
   * Feedback restriction.
   */
  model: BekkModel;
  /**
   * Series labels.
   */
  names: string[];
  /**
   * Fitted or supplied coefficients.
   */
  parameters: BekkParameters;
  /**
   * Dates of observed innovations.
   */
  periods: number[];
  /**
   * Maximum of squared shock plus squared lag across assets.
   */
  persistence: number;
  /**
   * Innovations whitened by solving with each lower Cholesky factor.
   */
  standardized: number[][];
}
/**
 * Coefficients of the BEKK(1,1) recursion.
 */
export interface BekkParameters {
  /**
   * Square lower triangular factor C of the intercept CC', positive diagonal.
   */
  factor: number[][];
  /**
   * Signed diagonal entries of B on lagged covariance, one entry for scalar.
   */
  lag: number[];
  /**
   * Signed diagonal entries of A on lagged innovations, one entry for scalar.
   */
  shock: number[];
}
/**
 * Filter or estimate scalar or diagonal BEKK conditional covariance for dated innovations.
 */
export interface BekkSpec {
  /**
   * Number of future periods, at least one.
   */
  horizon: number;
  /**
   * Positive definite initial covariance. Defaults to uncentered second moments.
   */
  initial?: number[][] | null;
  /**
   * One row of zero-mean decimal return innovations per period.
   */
  innovations: number[][];
  /**
   * Restriction on the two feedback matrices.
   */
  model: BekkModel;
  /**
   * Two to five distinct nonempty names in column order.
   */
  names: string[];
  /**
   * Fixed coefficients for filtering. Omit for Gaussian quasi-maximum likelihood.
   */
  parameters?: BekkParameters | null;
  /**
   * Consecutive increasing period labels.
   */
  periods: number[];
}
/**
 * Discounted values, optimal decisions and a Bellman residual.
 */
export interface BellmanFit {
  /**
   * Action names indexed by the policy.
   */
  actions: string[];
  /**
   * Completed value updates or policy evaluations, excluding the final residual check.
   */
  iterations: number;
  /**
   * Iteration used to compute the values and policy.
   */
  method: BellmanMethod;
  /**
   * Zero-based greedy action index per state. Exact ties favor the first available action.
   */
  policy: number[];
  /**
   * Maximum absolute difference between a value and its optimal one-step update.
   */
  residual: number;
  /**
   * State names in value, policy and transition order.
   */
  states: string[];
  /**
   * Flat row-major n × n transition probabilities under the selected actions.
   */
  transition: number[];
  /**
   * Estimated maximal discounted sum of rewards for each initial state.
   */
  values: number[];
}
/**
 * State and action labels, transition probabilities, rewards and discount factor.
 */
export interface BellmanSpec {
  /**
   * Nonempty, unique labels for the k actions in tie-breaking order.
   */
  actions: string[];
  /**
   * One-period discount factor in [0, 1).
   */
  discount: number;
  /**
   * Boolean n × k mask, true when the action is available in the current state.
   */
  feasible: boolean[];
  /**
   * Positive limit on value updates or policy evaluations.
   */
  max_iterations: number;
  /**
   * Choose simultaneous value updates, Howard policy iteration or safeguarded Anderson mixing.
   */
  method: BellmanMethod;
  /**
   * Finite n × k one-period rewards in common units. Infeasible entries are ignored.
   */
  rewards: number[];
  /**
   * Nonempty, unique labels for the n states in current and next-state order.
   */
  states: string[];
  /**
   * Positive finite upper bound on the absolute Bellman residual in reward units.
   */
  tolerance: number;
  /**
   * Probabilities in n × k × n order by current state, action and next state.
   * Feasible rows must sum to one within 1e−12 and remain contractive after
   * discounting. Infeasible rows must contain only zeros.
   */
  transitions: number[];
}
/**
 * Long-horizon trend and transitory cycle in level units from the first scored innovation, periods, leading loss, drift per period, ARIMA estimates and long-run innovation loading. Each projection uses the filtered growth state through that date.
 */
export interface BeveridgeNelsonFit {
  /**
   * Observed levels less the permanent component.
   */
  cycle: number[];
  /**
   * Long-run expected level increment per period.
   */
  drift: number;
  /**
   * Eventual permanent level response to one unit of innovation.
   */
  loading: number;
  /**
   * Number of levels consumed by differencing and AR conditioning.
   */
  lost_start: number;
  /**
   * Full-sample growth model, including its one-step level forecast.
   */
  model: SarimaFit;
  /**
   * Dates beginning at the first scored innovation.
   */
  periods: number[];
  /**
   * Long-horizon conditional levels after removing future drift.
   */
  trend: number[];
}
/**
 * Gaussian conditional or exact fit, including forecasts with known future regressors.
 */
export interface SarimaFit {
  /**
   * Akaike information criterion counting the structural parameters and scale.
   */
  aic: number;
  /**
   * Corrected Akaike criterion when its denominator is positive.
   */
  aicc?: number | null;
  /**
   * Ordinary AR coefficients starting at lag one.
   */
  ar: number[];
  /**
   * Largest stationary inverse AR root modulus, excluding differencing.
   */
  ar_radius: number;
  /**
   * Sum of future expected changes net of drift for each scored date
   * when d=1 and D=0, excluding level regressor effects. Empty otherwise.
   */
  beveridge_nelson: number[];
  /**
   * Bayesian information criterion.
   */
  bic: number;
  /**
   * Visited candidates in evaluation order.
   */
  candidates: SarimaCandidate[];
  /**
   * Constant in the requested term convention.
   */
  constant: number;
  /**
   * Stationary AR recursion including multiplicative cross-lags.
   */
  expanded_ar: number[];
  /**
   * MA recursion including multiplicative cross-lags.
   */
  expanded_ma: number[];
  /**
   * One-step level predictions from start.
   */
  fitted: number[];
  /**
   * Conditional error variances including filtered state and future shocks.
   */
  forecast_variance: number[];
  /**
   * Forecast conditional means restored to original levels.
   */
  forecasts: number[];
  /**
   * Hannan–Quinn information criterion.
   */
  hq: number;
  /**
   * One-step prediction error variances including initial uncertainty.
   */
  innovation_variance: number[];
  /**
   * Unstandardized one-step prediction errors from start.
   */
  innovations: number[];
  /**
   * Additive constant in the expanded stationary equation.
   */
  intercept: number;
  /**
   * Accepted nonlinear iterations across estimation phases for this order.
   */
  iterations: number;
  /**
   * Gaussian log likelihood of the scored rows.
   */
  log_likelihood: number;
  /**
   * Pointwise lower Gaussian limits excluding parameter uncertainty.
   */
  lower: number[];
  /**
   * Ordinary MA coefficients with positive signs.
   */
  ma: number[];
  /**
   * Largest inverse MA root modulus.
   */
  ma_radius: number;
  /**
   * Unconditional mean of differenced, regression-adjusted levels.
   */
  mean: number;
  /**
   * Requested likelihood convention.
   */
  method: SarimaMethod;
  /**
   * Number of scored innovations.
   */
  n_obs: number;
  /**
   * Winning multiplicative order.
   */
  order: SarimaOrder;
  /**
   * KPSS results starting after seasonal differencing, in increasing d order.
   * Stop at the first non-rejection or once the maximum d is reached.
   */
  ordinary_tests: KpssTest[];
  /**
   * Observations per season.
   */
  period: number;
  /**
   * Estimated or fixed slopes multiplying original level regressors.
   */
  regression: number[];
  /**
   * Conditional Gaussian slope covariance holding dynamics fixed, empty at fixed parameters.
   */
  regression_covariance: number[][];
  /**
   * Square roots of conditional slope variances.
   */
  regression_std_errors: number[];
  /**
   * Seasonal AR factor coefficients.
   */
  seasonal_ar: number[];
  /**
   * Seasonal MA factor coefficients with positive signs.
   */
  seasonal_ma: number[];
  /**
   * HEGY diagnostics before ordinary differencing. The seasonal difference
   * is used when the joint f_seasonal test does not reject seasonal roots.
   */
  seasonal_test?: RootFit | null;
  /**
   * Zero-based input row of the first scored observation.
   */
  start: number;
  /**
   * Pointwise upper Gaussian limits excluding parameter uncertainty.
   */
  upper: number[];
  /**
   * Innovation variance in squared series units.
   */
  variance: number;
}
/**
 * Scoring trace for a visited candidate, including rejected models.
 */
export interface SarimaCandidate {
  /**
   * Reason for rejection, absent for successful candidates.
   */
  failure?: string | null;
  /**
   * Position in the supplied orders, starting at zero.
   */
  index: number;
  /**
   * Fitted or attempted lag structure.
   */
  order: SarimaOrder;
  /**
   * Requested criterion if successfully scored.
   */
  score?: number | null;
}
/**
 * Multiplicative (p,d,q) × (P,D,Q) orders.
 */
export interface SarimaOrder {
  /**
   * Ordinary differences, zero through two.
   */
  d: number;
  /**
   * Ordinary AR factor degree.
   */
  p: number;
  /**
   * Ordinary MA factor degree.
   */
  q: number;
  /**
   * Seasonal differences, zero or one.
   */
  seasonal_d: number;
  /**
   * AR factor degree in seasonal lags.
   */
  seasonal_p: number;
  /**
   * MA factor degree in seasonal lags.
   */
  seasonal_q: number;
}
/**
 * KPSS right-tailed test. Reject stationarity above the selected critical value.
 */
export interface KpssTest {
  /**
   * Largest included Bartlett lag.
   */
  bandwidth: number;
  /**
   * Critical value at 10% significance.
   */
  critical_10pct: number;
  /**
   * Critical value at 1% significance.
   */
  critical_1pct: number;
  /**
   * Critical value at 2.5% significance.
   */
  critical_2_5pct: number;
  /**
   * Critical value at 5% significance.
   */
  critical_5pct: number;
  /**
   * Number of levels in the series.
   */
  n_obs: number;
  /**
   * Direction beyond the table, absent for an in-range statistic.
   */
  p_bound?: KpssBound | null;
  /**
   * Interpolated asymptotic probability, clipped to the published 1–10% range.
   */
  p_value: number;
  /**
   * Fitted deterministic component under the null hypothesis.
   */
  regression: KpssRegression;
  /**
   * Sum of squared partial sums divided by N² and the long-run variance.
   */
  statistic: number;
}
/**
 * Finite-sample inference, row alignment and selection history.
 */
export interface RootFit {
  /**
   * Bartlett lag limit, absent where no HAC calculation is used.
   */
  bandwidth?: number | null;
  /**
   * First affected period of each selected shift in chronological order.
   */
  break_periods: number[];
  /**
   * Simulation law, initialization and search convention.
   */
  calibration: string;
  /**
   * First period of the final estimating regression, after differencing and lags.
   */
  first_period: number;
  /**
   * Selected or fixed Fourier frequency in cycles per sample.
   */
  frequency?: number | null;
  /**
   * Common-sample information scores minus their minimum in order zero through
   * maximum. Empty for fixed lags.
   */
  lag_scores: number[];
  /**
   * Information criterion, absent for fixed lags.
   */
  lag_search?: RootLagSearch | null;
  /**
   * Selected or fixed lag count in periods.
   */
  lags: number;
  /**
   * Final period in the sample, inclusive.
   */
  last_period: number;
  /**
   * Marginal significance level as a fraction.
   */
  level: number;
  /**
   * Largest Fourier candidate, absent for a fixed frequency.
   */
  max_frequency?: number | null;
  /**
   * Selected test family.
   */
  method: RootMethod;
  /**
   * Number of effective rows in the final estimating regression.
   */
  n_obs: number;
  /**
   * Joint reference process, including all seasonal roots for HEGY calibration.
   */
  null: RootNull;
  /**
   * Deterministic specification before shift, seasonal or Fourier augmentation.
   */
  regression: AdfRegression;
  /**
   * Seasonal period in observations, present only for HEGY.
   */
  season?: number | null;
  /**
   * Whether the fitted regression includes seasonal dummies.
   */
  seasonal_dummies: boolean;
  /**
   * PCG seed, stream zero.
   */
  seed: number;
  /**
   * Permitted change at each break date, absent with no breaks.
   */
  shift?: RootShift | null;
  /**
   * Independent null replicates used for every statistic.
   */
  simulations: number;
  /**
   * Ordered marginal statistics. Decisions have no multiplicity correction.
   */
  tests: RootStatistic[];
  /**
   * Effective trimming fraction, absent without a break search.
   */
  trim?: number | null;
}
/**
 * A single marginal decision and finite-sample critical value.
 */
export interface RootStatistic {
  /**
   * Strict rejection threshold from the corresponding simulated order statistic.
   */
  critical_value: number;
  /**
   * Simulated statistics at least as extreme as observed, counting ties.
   */
  exceedances: number;
  /**
   * Statistic label. HEGY harmonics count cycles within one seasonal period.
   */
  name: string;
  /**
   * Plus-one Monte Carlo probability, with minimum 1 / (simulations + 1).
   */
  p_value: number;
  /**
   * Whether the simulated marginal probability is at most the supplied level.
   */
  reject: boolean;
  /**
   * Dimensionless statistic in the original test's normalization.
   */
  statistic: number;
  /**
   * Rejection direction.
   */
  tail: RootTail;
}
/**
 * Compute a Beveridge–Nelson trend from an ARIMA growth model.
 */
export interface BeveridgeNelsonSpec {
  /**
   * Optional ordinary ARMA coefficients, equation intercept and positive variance.
   * Seasonal and regression vectors must be empty.
   */
  fixed?: SarimaFixed | null;
  /**
   * Estimate an intercept in the first-difference equation when true.
   */
  intercept: boolean;
  /**
   * Conditional, stationary exact, or conditionally initialized exact estimation.
   */
  method: SarimaMethod;
  /**
   * Number of lagged first differences in the growth equation.
   */
  p: number;
  /**
   * Consecutive integer dates, or zero-based positions when omitted.
   */
  periods?: number[] | null;
  /**
   * Number of lagged innovations entering with positive-sign coefficients.
   */
  q: number;
  /**
   * Finite levels in chronological order, before differencing.
   */
  y: number[];
}
/**
 * Fully specified parameter point for filtering without optimization.
 */
export interface SarimaFixed {
  /**
   * Ordinary AR coefficients in increasing lag order.
   */
  ar: number[];
  /**
   * Deterministic coefficient under the requested term convention, zero for none.
   */
  constant: number;
  /**
   * Ordinary MA coefficients in increasing lag order, positive shock convention.
   */
  ma: number[];
  /**
   * Level regressor slopes in supplied column order.
   */
  regression: number[];
  /**
   * Seasonal AR coefficients starting at one period.
   */
  seasonal_ar: number[];
  /**
   * Seasonal MA coefficients starting at one period, positive shock convention.
   */
  seasonal_ma: number[];
  /**
   * Positive one-step shock variance in squared series units.
   */
  variance: number;
}
/**
 * Mean x and y per occupied bin in increasing adjusted x order, observations per bin and zero-based bin membership in original row order.
 */
export interface BinscatterFit {
  /**
   * Number of observations per bin.
   */
  counts: number[];
  /**
   * Zero-based occupied-bin index for each input row.
   */
  membership: number[];
  /**
   * Bin means in original horizontal units.
   */
  x: number[];
  /**
   * Bin means in original vertical units.
   */
  y: number[];
}
/**
 * Bin two series after optional controls and one-way fixed-effect adjustment.
 */
export interface BinscatterSpec {
  /**
   * Requested number of equal-count bins, from one through sample size.
   */
  bins: number;
  /**
   * Optional linear controls, one row per observation without a constant.
   */
  controls?: number[][] | null;
  /**
   * Optional one-way fixed-effect codes, one per observation.
   */
  groups?: number[] | null;
  /**
   * Finite horizontal coordinates.
   */
  x: number[];
  /**
   * Finite vertical coordinates aligned with x.
   */
  y: number[];
}
/**
 * Chosen two-sided HP decomposition, selection rule and scores by pass. BIC searches the entire grid, preferring earlier ties. ADF stops at the first MacKinnon p-value below alpha, or retains the final pass if none qualifies. These probabilities are stopping diagnostics.
 */
export interface BoostedHpFit {
  /**
   * Exact smoother traces by pass for BIC, empty for ADF.
   */
  effective_df: number[];
  /**
   * Selected components, penalty and one-based pass count.
   */
  fit: HpFit;
  /**
   * True for an ADF rejection, false when the cap binds, absent for BIC.
   */
  rejected?: boolean | null;
  /**
   * Modified BIC values or ADF p-values, starting at one HP pass.
   */
  scores: number[];
  /**
   * Criterion and its tuning choices.
   */
  stopping: HpStopping;
  /**
   * Residual ADF tests by pass through first rejection, empty for BIC.
   */
  tests: AdfTest[];
}
/**
 * Full-sample two-sided decomposition, including both endpoints.
 */
export interface HpFit {
  /**
   * Residual levels after the last smoothing pass, in input units.
   */
  cycle: number[];
  /**
   * Number of smoothing passes used, including the initial fit.
   */
  iterations: number;
  /**
   * Weight applied to squared second differences in every pass.
   */
  lambda: number;
  /**
   * Consecutive integer dates shared by both components, in input order.
   */
  periods: number[];
  /**
   * Smoothed levels after accumulating all passes, in input units.
   */
  trend: number[];
}
/**
 * Select a boosted HP pass count by modified BIC or a residual ADF rule.
 */
export interface BoostedHpSpec {
  /**
   * Positive finite penalty on squared second differences in each smoothing pass.
   */
  lambda: number;
  /**
   * Maximum pass count including the initial HP fit, at least one.
   */
  max_iterations: number;
  /**
   * Consecutive integer dates, or zero-based positions when omitted.
   */
  periods?: number[] | null;
  /**
   * Full-grid BIC minimization or sequential ADF-based stopping.
   */
  stopping: HpStopping;
  /**
   * At least three finite levels ordered from oldest to newest.
   */
  y: number[];
}
/**
 * Bootstrap inference for every coefficient, flattened in quantile then coefficient order.
 *
 * Uncertainty is absent if fewer than two draws succeed or more than 5% fail.
 * Intervals are pointwise. They do not provide simultaneous coverage across terms.
 */
export interface BootstrapFit {
  /**
   * Distinct resampling groups, absent for independent rows.
   */
  cluster_count?: number | null;
  /**
   * Number of failed fits omitted from every coefficient's distribution.
   */
  failed: number;
  /**
   * Requested central coverage probability.
   */
  level: number;
  /**
   * Lower interpolated percentiles in coefficient units.
   */
  lower?: number[] | null;
  /**
   * Number of attempted draws, including failures.
   */
  replications: number;
  /**
   * Initial seed used for all requested terms.
   */
  seed: number;
  /**
   * Sample deviations of successful estimates, in coefficient units.
   */
  std_errors?: number[] | null;
  /**
   * Per-replicate status in draw order, true for a finite fit of every term.
   * Failed replicates remain here even when inference is suppressed.
   */
  successful: boolean[];
  /**
   * Upper interpolated percentiles in coefficient units.
   */
  upper?: number[] | null;
  /**
   * Limitations from small group counts, failed draws or suppressed inference.
   */
  warnings: string[];
}
/**
 * Pointwise percentile intervals from resampling observations or independent groups.
 */
export interface BootstrapSpec {
  /**
   * One group code per input row. Draw whole groups with replacement, or omit for independent rows.
   */
  clusters?: number[] | null;
  /**
   * Central interval coverage as a fraction in (0, 1), default 0.95.
   */
  level?: number;
  /**
   * Attempted resamples, at least two. Defaults to 999. Failed draws are never replaced.
   */
  replications?: number;
  /**
   * Explicit unsigned seed for a reproducible stream of resampling indices.
   */
  seed: number;
}
/**
 * Estimated exposures, transforms, projected gradients and numerical convergence.
 */
export interface BoundedRegressionFit {
  /**
   * Least squares coefficients in natural units.
   */
  coefficients: number[];
  /**
   * Initial natural coefficients recovered by the inverse transformation.
   */
  decoded: number[];
  /**
   * Signed derivatives of the inverse transformation at the initial point.
   */
  derivatives: number[];
  /**
   * Response predictions in row order.
   */
  fitted: number[];
  /**
   * Objective derivatives with respect to the coefficients.
   */
  gradient: number[];
  /**
   * Completed optimizer updates, or Brent interior evaluations for scalar minimization.
   */
  iterations: number;
  /**
   * Log absolute determinant of the inverse transformation at the initial point.
   */
  log_jacobian: number;
  /**
   * Nonnegative floor multipliers in coefficient order. These are subtracted
   * from the objective gradient in the stationarity equation.
   */
  lower_multipliers: number[];
  /**
   * Solver selected by the caller.
   */
  method: BoundOptimizer;
  /**
   * Coefficient axis in original order.
   */
  names: string[];
  /**
   * Half the sum of squared residuals.
   */
  objective: number;
  /**
   * Derivatives after removing outward descent at active limits.
   */
  projected_gradient: number[];
  /**
   * Observed responses less predictions.
   */
  residuals: number[];
  /**
   * Initial coefficients transformed by identity, log distance to one
   * endpoint or log odds between two finite endpoints.
   */
  unconstrained: number[];
  /**
   * Nonnegative cap multipliers in coefficient order. These are added
   * to the objective gradient in the stationarity equation.
   */
  upper_multipliers: number[];
}
/**
 * Named exposure observations, coefficient limits, initial values and optimizer.
 */
export interface BoundedRegressionSpec {
  /**
   * One pair per coefficient. Missing limits are unbounded. Initial transforms
   * use the open interior, and minimization permits either endpoint.
   */
  bounds?: ParameterBound[] | null;
  /**
   * Starting coefficients strictly inside all supplied limits, in model units.
   */
  initial: number[];
  /**
   * Positive iteration budget, default 500.
   */
  max_iterations?: number;
  /**
   * Solver, defaulting to projected limited-memory BFGS.
   */
  method?: BoundOptimizer;
  /**
   * Unique nonempty coefficient names in column order.
   */
  names: string[];
  /**
   * Finite observations by named regressor, including any constant explicitly.
   */
  x: number[][];
  /**
   * Finite response in observation order.
   */
  y: number[];
}
/**
 * Open interval for one parameter, in model units.
 */
export interface ParameterBound {
  /**
   * Strict lower limit, omitted for no lower limit.
   */
  lower?: number | null;
  /**
   * Strict upper limit, omitted for no upper limit.
   */
  upper?: number | null;
}
/**
 * First significant change found by monitoring expanding prefixes.
 */
export interface BreakAlarm {
  /**
   * Conservative upper bound on a sequential, search-adjusted p-value.
   */
  adjusted_p_value: number;
  /**
   * Publication day when the prefix first became available.
   */
  detected_on: number;
  /**
   * First period assigned to the new regime as estimated on this prefix.
   */
  estimated_period: number;
  /**
   * Number of chronological observations in this prefix.
   */
  observations: number;
}
/**
 * Projection of a simultaneous confidence set onto one break date.
 */
export interface BreakDateSet {
  /**
   * Admissible first periods for this ordered change.
   */
  candidates: number[];
  /**
   * Estimated first period after this change at the chosen count.
   */
  estimate: number;
  /**
   * Included periods, preserving any holes rather than reporting only endpoints.
   */
  periods: number[];
  /**
   * Minimum RSS over every admissible partition constrained to each candidate.
   */
  profile_rss: number[];
}
/**
 * Globally optimal partition for a fixed number of changes.
 */
export interface BreakPartition {
  /**
   * F statistic relative to a stable model, absent at zero changes.
   * Dates were optimized, so the fixed-date F law does not apply.
   */
  f_statistic?: number | null;
  /**
   * Bonferroni upper bound on the null tail over all partitions at this
   * count. Absent for zero changes.
   */
  p_upper_bound?: number | null;
  /**
   * First period after each change, in increasing order.
   */
  periods: number[];
  /**
   * Sum of squared residuals in squared response units.
   */
  rss: number;
}
/**
 * Estimated change locations, segment fits and search-adjusted evidence.
 */
export interface BreaksFit {
  /**
   * First alert, or null when no prefix clears the repeated-testing threshold.
   */
  alarm?: BreakAlarm | null;
  /**
   * BIC of the best partition with zero through max_breaks changes.
   */
  bic: number[];
  /**
   * First period of each new segment in the minimum-BIC partition, in chronological order.
   */
  break_periods: number[];
  /**
   * Segment coefficients in chronological order, constant then slopes in the supplied units.
   */
  coefficients: number[][];
  /**
   * OLS residual CUSUM for the full dated sample.
   */
  cusum: CusumTest;
  /**
   * Observations visible by the cutoff.
   */
  n_obs: number;
  /**
   * Bootstrap upper-tail probability accounting for the search over splits at this cutoff.
   */
  p_value: number;
  /**
   * First period after the best single split, irrespective of significance.
   */
  split_period: number;
  /**
   * Largest Chow statistic over all admissible single splits.
   */
  sup_f: number;
}
/**
 * OLS residual CUSUM test of parameter stability.
 */
export interface CusumTest {
  /**
   * Number of observations in the fitted regression.
   */
  n_obs: number;
  /**
   * Asymptotic upper-tail probability for a two-sided Brownian bridge.
   */
  p_value: number;
  /**
   * Maximum absolute cumulative residual divided by the residual
   * standard error times the square root of the sample size.
   */
  statistic: number;
}
/**
 * Chronological responses and design rows, minimum segment support and bootstrap settings for the trimmed scan.
 */
export interface BreaksSpec {
  /**
   * Family-wise false alarm probability for the sequential monitor, strictly between 0 and 1.
   */
  alpha: number;
  /**
   * Last publication day admissible at this decision, inclusive.
   */
  as_of: number;
  /**
   * Day each row first became complete, measured from 1970-01-01 in nondecreasing order.
   */
  available: number[];
  /**
   * Highest positive break count compared by BIC. All segments must fit.
   */
  max_breaks: number;
  /**
   * Minimum observations on each side, strictly more than the coefficient count.
   */
  min_segment: number;
  /**
   * Names of regressors excluding the constant. Empty for a change in mean.
   */
  names: string[];
  /**
   * Consecutive period ordinals from oldest to newest.
   */
  periods: number[];
  /**
   * Number of Gaussian bootstrap paths for the single-look supremum F test.
   */
  replications: number;
  /**
   * Deterministic PCG seed for the simulated null distribution.
   */
  seed: number;
  /**
   * One row per consecutive period, with columns in name order. Use empty rows for means.
   */
  x: number[][];
  /**
   * Outcomes observed at first publication in one consistent unit.
   */
  y: number[];
}
/**
 * Evidence for one slot-specific bridge, including unsupported equations.
 */
export interface BridgeEquation {
  /**
   * Intercept, lag slope and, if present, monthly predictor slope in that order.
   */
  coefficients: number[];
  /**
   * Monthly series supplying the predictor.
   */
  indicator: string;
  /**
   * Released target lag in quarters, absent if neither of the prior two is known.
   */
  lag?: number | null;
  /**
   * Visibility of months one through three of the target quarter.
   */
  mask: boolean[];
  /**
   * Explanation of an unavailable estimate.
   */
  reason?: string | null;
  /**
   * Predictor in aggregate units or decimal growth. No visible month gives a lag-only fit.
   */
  signal?: number | null;
  /**
   * Release IDs of the lagged target and contributing monthly observations.
   */
  source_ids: string[];
  /**
   * IDs of historical labels, lagged targets and contributing monthly observations.
   */
  training_ids: string[];
  /**
   * Retained historical response quarters, in chronological order.
   */
  training_periods: number[];
  /**
   * Point estimate in quarterly target units, absent for unavailable equations.
   */
  value?: number | null;
}
/**
 * A released component or the median of its eligible bridge equations.
 */
export interface BridgeEstimate {
  /**
   * Individual bridge results, empty when the outcome is known.
   */
  equations: BridgeEquation[];
  /**
   * ID of the released quarterly outcome, absent for estimates.
   */
  observed_id?: string | null;
  /**
   * Target quarter ordinal.
   */
  period: number;
  /**
   * Diagnostic when the quarterly series could not be estimated.
   */
  reason?: string | null;
  /**
   * Name of the quarterly economic series.
   */
  target: string;
  /**
   * Update when both cutoffs and all intermediate estimates are supported.
   */
  update?: BridgeUpdate | null;
  /**
   * Diagnostic when a requested update could not be reconciled.
   */
  update_reason?: string | null;
  /**
   * Latest visible outcome or median estimate in quarterly series units.
   */
  value?: number | null;
}
/**
 * Sequential decomposition of a change in the same quarterly target.
 * The old training cutoff is held through the news step. A change of
 * visible months uses the corresponding historical slot under that cutoff.
 */
export interface BridgeUpdate {
  /**
   * New slot with newly released predictors and the prior training cutoff.
   */
  after_news: number;
  /**
   * Old slot with only revisions of already visible predictor releases.
   */
  after_revisions: number;
  /**
   * New estimate after allowing newly matured or revised training labels.
   */
  current: number;
  /**
   * Change due to new observations and moving to the new release slot.
   */
  news: number;
  /**
   * Estimate at the previous information cutoff.
   */
  prior: number;
  /**
   * Remaining change from refreshing the training sample.
   */
  refit: number;
  /**
   * Change due to predictor revisions in target units.
   */
  revision: number;
}
/**
 * A quarterly equation using one indicator and a released lag of its target.
 */
export interface BridgeRule {
  /**
   * Level aggregation over the visible months in each vintage.
   */
  aggregation: Aggregation;
  /**
   * Compute decimal growth after aggregating the same months of both quarters.
   * Requires a positive prior aggregate. Leave false for an indicator in rates.
   */
  growth: boolean;
  /**
   * Monthly level series supplying the additional predictor.
   */
  indicator: string;
  /**
   * Quarterly macro series in the release archive, in its original units.
   */
  target: string;
  /**
   * Three positive relative monthly weights for an average, equal when absent.
   */
  weights?: number[] | null;
}
/**
 * Expanding and backward-supremum ADF statistics for a common endpoint.
 */
export interface BubbleEndpoint {
  /**
   * ADF statistic for the window beginning at the first supplied level.
   */
  adf: number;
  /**
   * Upper-tail test for this expanding-window statistic.
   */
  adf_test: SimulatedTail;
  /**
   * Largest ADF statistic among admissible starts at this endpoint.
   */
  bsadf: number;
  /**
   * Upper-tail test of the backward supremum at this endpoint.
   */
  bsadf_test: SimulatedTail;
  /**
   * Date of the final included level and response.
   */
  end: number;
  /**
   * First response date of that maximizing window after lagging.
   */
  first_response: number;
  /**
   * Date of the first level in the maximizing window, earliest on exact ties.
   */
  start: number;
}
/**
 * A simulated upper-tail test on the signed statistic or its absolute value.
 */
export interface SimulatedTail {
  /**
   * Upper order statistic at ceil(level × (replications + 1)).
   */
  critical: number;
  /**
   * Number of draws at least as extreme as the observed statistic.
   */
  exceedances: number;
  /**
   * Inclusive add-one probability, with resolution 1 / (replications + 1).
   */
  p_value: number;
  /**
   * The statistic exceeds the critical value, counting numerical ties against rejection.
   */
  reject: boolean;
}
/**
 * A sustained run of pointwise rejections, including both boundary dates.
 */
export interface BubbleEpisode {
  /**
   * Last consecutive above-critical date, including the final sample date if still active.
   */
  end: number;
  /**
   * Date of the first above-critical endpoint.
   */
  start: number;
}
/**
 * Right-tail unit-root tests with simulated critical values and inclusive add-one p-values, the dated expanding and backward-supremum paths and pointwise critical sequences. Episodes are inclusive intervals on each path meeting duration, without conditioning on the global decision. Singular windows and excessive scans fail the request.
 */
export interface BubbleFit {
  /**
   * Null path generator for all critical values.
   */
  calibration: BubbleCalibration;
  /**
   * Minimum episode length in periods.
   */
  duration: number;
  /**
   * Runs above the backward-supremum pointwise critical sequence.
   */
  episodes: BubbleEpisode[];
  /**
   * Starting period of the levels.
   */
  first: number;
  /**
   * Maximum statistic over both start and end dates.
   */
  gsadf: number;
  /**
   * Global upper-tail test of the varying-start maximum.
   */
  gsadf_test: SimulatedTail;
  /**
   * Fixed lag order used on every actual and simulated window.
   */
  lags: number;
  /**
   * Ending period of the levels.
   */
  last: number;
  /**
   * Probability of the simulated upper critical quantile.
   */
  level: number;
  /**
   * Minimum regression sample size in usable differences.
   */
  min_window: number;
  /**
   * Number of original levels.
   */
  n_obs: number;
  /**
   * Unit-root null tested against an explosive alternative.
   */
  null: string;
  /**
   * Ordered by endpoint from the first admissible window through the final level.
   */
  path: BubbleEndpoint[];
  /**
   * Deterministic specification, always an intercept.
   */
  regression: AdfRegression;
  /**
   * Number of independent simulated paths.
   */
  replications: number;
  /**
   * Maximum expanding-window statistic.
   */
  sadf: number;
  /**
   * Runs above the expanding-window pointwise critical sequence.
   */
  sadf_episodes: BubbleEpisode[];
  /**
   * Global upper-tail test of the fixed-start maximum.
   */
  sadf_test: SimulatedTail;
  /**
   * Simulation seed, with PCG64 stream zero.
   */
  seed: number;
  /**
   * Rejection direction, always right.
   */
  tail: string;
}
/**
 * Test for explosive episodes with fixed-start SADF and moving-start GSADF and date sustained exceedances.
 */
export interface BubbleSpec {
  /**
   * Random walk or wild bootstrap. Defaults to an independent Gaussian walk.
   */
  calibration?: BubbleCalibration;
  /**
   * Minimum consecutive significant endpoints for a dated episode, default one.
   */
  duration?: number;
  /**
   * Integer date of the first level. Each observation advances one period.
   */
  first?: number;
  /**
   * Fixed number of lagged differences, default zero. Every regression has an intercept.
   */
  lags?: number;
  /**
   * Upper quantile in (0, B/(B+1)], default 0.95.
   */
  level?: number;
  /**
   * Minimum usable regression rows after differencing and lagging, greater than lags + 2.
   */
  min_window: number;
  /**
   * Number B of simulated null paths, at least two.
   */
  replications: number;
  /**
   * PCG64 seed from zero through 2^53 − 1.
   */
  seed: number;
  /**
   * Complete, equally spaced levels from oldest to newest, in consistent units.
   */
  y: number[];
}
/**
 * Selected lag order, autoregressive coefficients, innovation variance, AIC differences and the innovation response with two-sided spectral density per cycle per observation.
 */
export interface BurgSpectrumFit {
  /**
   * AIC less the smallest AIC across all orders starting at zero.
   */
  aic_difference: number[];
  /**
   * Feedback coefficients starting at lag one.
   */
  ar: number[];
  /**
   * Selected lag count.
   */
  order: number;
  /**
   * Innovation response and two-sided spectral density.
   */
  response: TransferFit;
  /**
   * Recursively updated innovation variance in squared observation units.
   */
  variance: number;
}
/**
 * Estimate a stationary autoregressive spectrum by Burg recursion with optional AIC order selection.
 */
export interface BurgSpectrumSpec {
  /**
   * Select minimum AIC among orders zero through order. False fits the fixed order.
   */
  aic: boolean;
  /**
   * Increasing cycles per observation between zero and 0.5 inclusive.
   */
  frequency: number[];
  /**
   * Positive fixed order or maximum candidate order, below sample size.
   */
  order: number;
  /**
   * Optional consecutive increasing integer observation dates.
   */
  periods?: number[] | null;
  /**
   * Finite, nonconstant observations in chronological order.
   */
  y: number[];
}
/**
 * One independent posterior parameter draw and a trajectory conditional on it.
 */
export interface BvarDraw {
  /**
   * Coefficients by equation, then optional intercept and lag blocks in series order.
   */
  coefficients: number[];
  /**
   * Innovation covariance in squared and cross-series units, row-major.
   */
  covariance: number[];
  /**
   * Simulated path including parameter uncertainty and future shocks, by date then series.
   */
  forecasts: number[];
  /**
   * Future shocks in series units, by date then series.
   */
  innovations: number[];
  /**
   * Maximum absolute companion eigenvalue. Draws at or above the stability boundary remain included.
   */
  spectral_radius: number;
}
/**
 * Posterior estimates, predictive draws and quantiles in series units, stability counts and optional holdout scores.
 */
export interface BvarFit {
  /**
   * Posterior mean coefficients in the equation-major order used by VAR.
   */
  coefficients: number[];
  /**
   * Posterior mean innovation covariance in row-major series order.
   */
  covariance: number[];
  /**
   * Fraction of supplied future cells inside their inclusive simulated P10 to P90 interval.
   */
  coverage?: number | null;
  /**
   * Posterior degrees of freedom for the inverse-Wishart distribution.
   */
  df: number;
  /**
   * Independent posterior draws in generation order, empty unless requested.
   */
  draws: BvarDraw[];
  /**
   * One reason per horizon, in chronological order. Null when every series has a supported mean.
   */
  forecast_unavailable: (string | null)[];
  /**
   * Simulated predictive means by horizon then series. Null cells have no supported mean.
   */
  forecasts: (number | null)[];
  /**
   * Conditional training log marginal likelihoods in input grid order.
   */
  log_evidence: number[];
  /**
   * Joint log predictive density of the entire supplied holdout conditional on training. Higher is better.
   */
  log_score?: number | null;
  /**
   * Series order, lag count, intercept and forecast horizon.
   */
  model: VarSpec;
  /**
   * Training dates after conditioning on the initial lag observations.
   */
  nobs: number;
  /**
   * Pointwise simulated predictive tenth percentiles, flattened by horizon then series.
   */
  p10: number[];
  /**
   * Pointwise simulated predictive medians, flattened by horizon then series.
   */
  p50: number[];
  /**
   * Pointwise simulated predictive ninetieth percentiles, flattened by horizon then series.
   */
  p90: number[];
  /**
   * Prior standard deviations used, in series order.
   */
  scales: number[];
  /**
   * Maximum absolute companion eigenvalue of the posterior mean coefficients.
   */
  spectral_radius: number;
  /**
   * Row-major term covariance factor V. Conditional coefficient covariance is Sigma ⊗ V in equation-major order.
   */
  term_covariance: number[];
  /**
   * Maximizing prior tightness, conditional on the chosen training scales.
   */
  tightness: number;
  /**
   * Number of draws at or above the VAR stability boundary, including numerically unresolved unit roots.
   */
  unstable_draws: number;
}
/**
 * Observation-major series, lag and prior settings, training scales, predictive horizon, seed and draw count.
 */
export interface BvarSpec {
  /**
   * Optional H subsequent rows in training column order, for scoring only.
   */
  actuals?: number[] | null;
  /**
   * Nonnegative exponent on lag number in prior standard deviation decay.
   */
  decay: number;
  /**
   * Number of posterior predictive paths, at least two.
   */
  draws: number;
  /**
   * Names in column order, positive lag count, optional intercept and positive horizon H.
   */
  model: VarSpec;
  /**
   * First own-lag prior coefficient per series, commonly one for levels or zero for growth. Other means are zero.
   */
  own_lag: number[];
  /**
   * Include parameters, shocks and forecasts for each draw. Defaults to false.
   */
  retain_draws?: boolean;
  /**
   * Positive prior innovation standard deviations in series units. Omit to estimate training AR(1) residual RMS with intercept.
   */
  scales?: number[] | null;
  /**
   * Seed for independent parameter and future innovation streams.
   */
  seed: number;
  /**
   * Positive shrinkage scales. Maximize training log evidence, selecting the first maximizer.
   */
  tightness: number[];
  /**
   * Finite training rows, oldest first, flattened by date then series. Resolve missing periods before fitting.
   */
  x: number[];
}
/**
 * Selected rows, input positions and cell masks with original units plus separate counts for endpoints, interior gaps, missing values and retained cells per shift and column.
 */
export interface CalendarFit {
  /**
   * Difference losses by column, with missing current values taking precedence.
   */
  difference: ShiftLoss[];
  /**
   * Observations per fiscal year.
   */
  frequency: number;
  /**
   * Lag losses by column in source order.
   */
  lag: ShiftLoss[];
  /**
   * Lead losses by column in source order.
   */
  lead: ShiftLoss[];
  /**
   * Last eligible fiscal period.
   */
  origin: number;
  /**
   * Selected vintages with original input positions, present mask and shifted values.
   */
  sample: Sample;
}
/**
 * Per-column loss accounting for one shift on the selected calendar.
 */
export interface ShiftLoss {
  /**
   * Shifts falling outside the observed period range for the entity.
   */
  endpoints: number;
  /**
   * Missing interior calendar rows, even if adjacent stored rows exist.
   */
  gaps: number;
  /**
   * Null source or current cells, counted once for each affected result.
   */
  missing: number;
  /**
   * Usable observations.
   */
  retained: number;
}
/**
 * Selected vintage, audit trail and exact-period transformations.
 * All matrices are indexed by selected row, then by column.
 */
export interface Sample {
  /**
   * Inclusive release cutoff, in whole days since 1970-01-01.
   */
  as_of: number;
  /**
   * Inclusive data cutoff, in whole days since 1970-01-01.
   */
  data_cutoff: number;
  /**
   * Missing current value takes precedence over the missing lag reason.
   */
  difference_reasons: (SampleReason | null)[][];
  /**
   * Current minus lagged value in the original column units.
   */
  differences: (number | null)[][];
  /**
   * Input releases left out of the sample, in input order, each with its
   * source identifier and reason.
   */
  exclusions: SampleExclusion[];
  /**
   * Periods back for lags and changes.
   */
  lag: number;
  /**
   * Null where the lag is present, otherwise the reason it is unavailable.
   */
  lag_reasons: (SampleReason | null)[][];
  /**
   * Values at the exact period t − lag, within the same entity.
   */
  lags: (number | null)[][];
  /**
   * Periods ahead for leads.
   */
  lead: number;
  /**
   * Null where the lead is present, otherwise the reason it is unavailable.
   */
  lead_reasons: (SampleReason | null)[][];
  /**
   * Values at the exact period t + lead, within the same entity.
   */
  leads: (number | null)[][];
  /**
   * Column labels in the order supplied.
   */
  names: string[];
  /**
   * Frozen cohort in caller order, including entities with no eligible row.
   */
  peers: string[];
  /**
   * Zero-based selected position of each input row, or null for exclusions.
   */
  positions: (number | null)[];
  /**
   * True for observed primary cells, including genuine zero values.
   */
  present: boolean[][];
  /**
   * Latest eligible releases sorted by entity string then numeric period.
   */
  rows: SampleRow[];
  /**
   * Zero-based input index of each selected row.
   */
  source_rows: number[];
  /**
   * Units of the primary cells, lags, leads and differences.
   */
  units: string[];
}
/**
 * One input release left out of a dated sample.
 */
export interface SampleExclusion {
  /**
   * Source identifier of the release.
   */
  id: string;
  /**
   * Why the release is not in the sample.
   */
  reason: SampleReason;
  /**
   * Zero-based index of the release in the input rows.
   */
  source_row: number;
}
/**
 * One complete release of all columns for a single entity and period.
 * A null in a revision explicitly replaces the previous value.
 */
export interface SampleRow {
  /**
   * First day on which this release is observable, in whole days since 1970-01-01.
   */
  available: number;
  /**
   * Entity identifier matched exactly against the frozen peer list.
   */
  entity: string;
  /**
   * Stable source identifier unique across the supplied releases.
   */
  id: string;
  /**
   * Signed period ordinal. Adjacent periods differ by one, including across years.
   */
  period: number;
  /**
   * Last day covered by this period, in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Revision number, strictly increasing by release day for this entity-period.
   */
  revision: number;
  /**
   * One finite observation or explicit null per named column, in declared units.
   */
  values: (number | null)[];
}
/**
 * Freeze fiscal vintages and separate edge losses from gaps on each entity calendar.
 */
export interface CalendarSpec {
  /**
   * Positive observations per year on the supplied fiscal grid, e.g. four for quarterly.
   */
  frequency: number;
  /**
   * Inclusive last period observable for this study. Leads stop at this ordinal.
   */
  origin: number;
  /**
   * Input vintages, column units, membership and exact shifts in fiscal periods.
   */
  sample: SampleSpec;
}
/**
 * Point-in-time data window, fixed membership and transformations.
 */
export interface SampleSpec {
  /**
   * Latest admissible release date in whole days since 1970-01-01, inclusive.
   */
  as_of: number;
  /**
   * Latest admissible period end in whole days since 1970-01-01, inclusive.
   */
  data_cutoff: number;
  /**
   * Positive number of periods back for both lags and differences.
   */
  lag: number;
  /**
   * Positive number of periods ahead for leads within the frozen sample.
   */
  lead: number;
  /**
   * Unique, nonblank names in input and output column order.
   */
  names: string[];
  /**
   * Explicit nonempty, duplicate-free membership, including any focal entity.
   */
  peers: string[];
  /**
   * Unsorted releases. At least one is required. Every row is validated.
   */
  rows: SampleRow[];
  /**
   * One nonblank unit label per column, such as USD, shares or decimal.
   */
  units: string[];
}
/**
 * One indicator's month availability and target lag at forecast issue.
 */
export interface CalibrationFeed {
  /**
   * Positive quarterly lag of the target release used alongside this indicator.
   */
  lag: number;
  /**
   * Visible indicator months in fiscal quarter order. All false means lag only.
   *
   * @minItems 3
   * @maxItems 3
   */
  months: [boolean, boolean, boolean];
  /**
   * Distinct series label, including its aggregation convention.
   */
  name: string;
}
/**
 * Information available to a frozen forecast.
 */
export interface CalibrationVintage {
  /**
   * Unordered indicators, empty for a model without monthly inputs.
   */
  feeds: CalibrationFeed[];
  /**
   * Exact scheduled comparison to which this evidence belongs.
   */
  schedule_id: string;
}
/**
 * Rank, support and precision of the joint dummy projection.
 */
export interface CategoricalAbsorption {
  /**
   * False for the direct thin-SVD projection, which needs no iterative acceleration.
   */
  accelerated: boolean;
  /**
   * Number of retained indicators before rank reduction, including redundant levels.
   */
  dummy_columns: number;
  /**
   * Maximum absolute residual group mean relative to its projected column magnitude.
   */
  max_relative_mean: number;
  /**
   * Numerical rank of the retained dummy matrix, including the common constant.
   */
  rank: number;
  /**
   * Original zero-based indices removed by recursively peeling singleton levels.
   */
  singleton_rows: number[];
}
/**
 * Sample averages of continuous derivatives for one slope, holding other regressors fixed.
 */
export interface CensoredEffect {
  /**
   * Change in conditional interior mean per unit.
   */
  conditional: number;
  /**
   * Change in clipped mean from movements across either limit.
   */
  extensive: number;
  /**
   * Interior-probability-weighted change in conditional mean for a clipped outcome.
   */
  intensive: number;
  /**
   * Regressor name.
   */
  name: string;
  /**
   * Change in observed mean, conditional for truncation and intensive plus extensive for censoring.
   */
  observed: number;
  /**
   * Change in probability of an interior observation per regressor unit.
   */
  probability: number;
}
/**
 * Latent coefficients, error scale, observed-information coefficient covariance, log likelihood, fitted means and average McDonald–Moffitt derivatives in slope order. Truncated means condition on inclusion.
 */
export interface CensoredFit {
  /**
   * Latent location coefficients in input units.
   */
  coefficients: number[];
  /**
   * Observed-information covariance in coefficient order.
   */
  covariance: number[][];
  /**
   * McDonald–Moffitt effects averaged over input rows in slope order.
   */
  effects: CensoredEffect[];
  /**
   * Expected observed outcomes in input row order.
   */
  fitted: number[];
  /**
   * Accepted quasi-Newton steps.
   */
  iterations: number;
  /**
   * Number of outcomes at the lower limit.
   */
  left_censored: number;
  /**
   * Total maximized log likelihood in input units.
   */
  log_likelihood: number;
  /**
   * Fitted observation rule.
   */
  model: CensoredModel;
  /**
   * Intercept followed by slope names.
   */
  names: string[];
  /**
   * Number of outcomes at the upper limit.
   */
  right_censored: number;
  /**
   * Error scale in outcome units, equal to standard deviation for Gaussian errors.
   */
  scale: number;
}
/**
 * Fit a censored location-scale model or a truncated normal regression.
 */
export interface CensoredSpec {
  /**
   * Lower limit in outcome units, absent for an unbounded left tail.
   */
  lower?: number | null;
  /**
   * Distribution and observation rule.
   */
  model: CensoredModel;
  /**
   * Unique slope labels in column order.
   */
  names: string[];
  /**
   * Upper limit in outcome units, absent for an unbounded right tail.
   */
  upper?: number | null;
  /**
   * Rows of finite regressors, excluding the automatic intercept.
   */
  x: number[][];
  /**
   * Observed outcomes in original units, including any censored endpoints.
   */
  y: number[];
}
/**
 * Joint chi-square test of the requested specification restriction.
 */
export interface ChoiceDiagnostic {
  /**
   * Number of slope contrasts or shared coefficients.
   */
  df: number;
  /**
   * Upper chi-square probability if the statistic is supported.
   */
  p_value?: number | null;
  /**
   * Wald statistic when the covariance of the differences is positive definite.
   */
  statistic?: number | null;
  /**
   * Either brant or hausman_mcfadden.
   */
  test: string;
  /**
   * Reason for suppressed inference, absent on success.
   */
  unavailable?: string | null;
}
/**
 * Original-unit coefficients and inverse Fisher covariance for independent choices, row probabilities and index scores, classification and confusion counts, slope odds ratios for binary or ordered logit, and category-by-predictor probability derivatives per predictor unit with conditional delta standard errors. Requested diagnostics report unavailable inference for indefinite or singular covariance differences.
 */
export interface ChoiceFit {
  /**
   * Probability and classification axis in original code order.
   */
  categories: string[];
  /**
   * Predicted code by row. Multiclass ties take the first maximum.
   */
  classification: number[];
  /**
   * Binary intercept and slopes, ordered slopes then cuts, or nonbase intercept and slopes by alternative.
   */
  coefficients: number[];
  /**
   * Counts indexed by observed code then predicted code.
   */
  confusion: number[][];
  /**
   * Inverse summed expected Fisher information in original parameter units.
   */
  covariance: number[][];
  /**
   * Requested proportionality or substitution diagnostic.
   */
  diagnostic?: ChoiceDiagnostic | null;
  /**
   * Delta-method standard errors conditional on the evaluation rows.
   */
  effect_std_errors: number[][];
  /**
   * Evaluation convention for continuous partial derivatives.
   */
  effects: ChoiceEffects;
  /**
   * Score with respect to each linear index, one row per observation.
   */
  generalized_residuals: number[][];
  /**
   * Number of scoring updates at convergence.
   */
  iterations: number;
  /**
   * Summed conditional log likelihood.
   */
  log_likelihood: number;
  /**
   * Probability change per predictor unit, category by predictor.
   */
  marginal_effects: number[][];
  /**
   * Fitted link and parameter convention.
   */
  model: ChoiceModel;
  /**
   * Predictor order for the effect columns.
   */
  names: string[];
  /**
   * One-unit slope odds ratios for binary and ordered logit, absent otherwise.
   */
  odds_ratios?: number[] | null;
  /**
   * Training row by category probabilities.
   */
  probabilities: number[][];
  /**
   * Model-based standard errors in coefficient order.
   */
  std_errors: number[];
  /**
   * Parameter labels on both covariance axes.
   */
  terms: string[];
}
/**
 * Fit a pooled binary, ordered or multinomial response and calculate continuous marginal effects.
 */
export interface ChoiceSpec {
  /**
   * Request the joint Brant test of proportional slopes for ordered logit only.
   */
  brant?: boolean;
  /**
   * Distinct labels in category order, two for binary and at least three otherwise.
   */
  categories: string[];
  /**
   * Derivative evaluation point, defaulting to the sample average of effects.
   */
  effects?: ChoiceEffects;
  /**
   * Binary, ordered or unordered categorical model.
   */
  model: ChoiceModel;
  /**
   * Unique labels of continuous predictors, excluding a constant.
   */
  names: string[];
  /**
   * Zero-based alternative to drop for the multinomial Hausman–McFadden IIA test.
   */
  omit?: number | null;
  /**
   * Optional binary event probability cutoff in (0,1), default 0.5 with ties positive.
   */
  threshold?: number | null;
  /**
   * One finite row per choice in name order. Use empty rows with no slopes.
   */
  x: number[][];
  /**
   * Zero-based category codes. Each category must occur.
   */
  y: number[];
}
/**
 * Classical test of regression stability across a specified split.
 */
export interface ChowTest {
  /**
   * Residual degrees of freedom across both separate fits.
   */
  denominator_df: number;
  /**
   * Number of tested coefficients, including the intercept if fitted.
   */
  df: number;
  /**
   * Number of observations in the pooled fit.
   */
  n_obs: number;
  /**
   * Upper-tail probability under coefficient stability.
   */
  p_value: number;
  /**
   * First zero-based row in the second segment.
   */
  split: number;
  /**
   * Classical F statistic comparing the pooled and separate regressions.
   */
  statistic: number;
}
/**
 * Personal name in publication order, preserving initials and spelling.
 */
export interface CitationAuthor {
  /**
   * Family name used for alphabetization.
   */
  family: string;
  /**
   * Given names or published initials.
   */
  given: string;
}
/**
 * One publication in canonical, unescaped form.
 */
export interface CitationEntry {
  /**
   * Ordered authors with given and family names.
   */
  authors: CitationAuthor[];
  /**
   * Identifier for the cited edition, absent without a verified DOI.
   */
  doi?: string | null;
  /**
   * Stable bibliography key.
   */
  key: string;
  /**
   * Journal issue or working paper number when applicable.
   */
  number?: string | null;
  /**
   * Full page range with an ASCII hyphen where available.
   */
  pages?: string | null;
  /**
   * Work title without formatting escapes.
   */
  title: string;
  /**
   * Resolver link or source URL for a publication lacking a verified DOI.
   */
  url: string;
  /**
   * Journal, book publisher or working paper series.
   */
  venue: string;
  /**
   * Journal volume when applicable.
   */
  volume?: string | null;
  /**
   * Publication or working paper revision year.
   */
  year: number;
}
/**
 * Publication records, unresolved keys, statistical calibration and rendered references.
 */
export interface CitationFit {
  /**
   * Recorded estimator, covariance, identification and numerical choices.
   */
  choices: string[];
  /**
   * Applicable statistical calibration descriptions.
   */
  critical: CriticalReference[];
  /**
   * Distinct data credits in input order.
   */
  data: string[];
  /**
   * Publications in the same order as keys.
   */
  entries: CitationEntry[];
  /**
   * Selected output format.
   */
  format: CitationFormat;
  /**
   * Resolved publication keys in first-use order.
   */
  keys: string[];
  /**
   * Rendered references and data credits. Inspect unknown before publishing.
   */
  text: string;
  /**
   * Unresolved publication keys in first-use order.
   */
  unknown: string[];
}
/**
 * Applicability of one published or simulated calibration.
 */
export interface CriticalReference {
  /**
   * Numerical resolution and limits of statistical accuracy.
   */
  accuracy: string;
  /**
   * Endpoint behavior and unavailable ranges.
   */
  boundary: string;
  /**
   * Applicable deterministic terms.
   */
  deterministic: string;
  /**
   * Published design or Monte Carlo sample rule.
   */
  grid: string;
  /**
   * Evaluation and interpolation rule.
   */
  interpolation: string;
  /**
   * Rejection direction or statistic-specific directions.
   */
  tail: string;
  /**
   * Test and reference statistic.
   */
  variant: string;
}
/**
 * Left-tailed Engle–Granger test of the null of no cointegration.
 */
export interface EngleGrangerTest {
  /**
   * Reject below this value at 10%.
   */
  critical_10pct: number;
  /**
   * Reject below this value at 1%, using the first-step sample size minus one.
   */
  critical_1pct: number;
  /**
   * Reject below this value at 5%.
   */
  critical_5pct: number;
  /**
   * Slope on the second series in units of the first per unit of the second.
   */
  hedge_ratio: number;
  /**
   * Fitted intercept in dependent-series units.
   */
  intercept: number;
  /**
   * Number of lagged changes included in the residual regression.
   */
  lags: number;
  /**
   * Second-step observations after differencing and lagging the residuals.
   */
  n_obs: number;
  /**
   * MacKinnon asymptotic left-tail probability for two integrated series.
   */
  p_value: number;
  /**
   * Deterministic terms of the first step and the reference distribution.
   */
  regression: AdfRegression;
  /**
   * Full sample of y minus the fitted intercept, time term and hedged x.
   */
  residuals: number[];
  /**
   * Lagged-residual coefficient divided by its classical standard error.
   */
  statistic: number;
  /**
   * Slope on one-based time in dependent units per period, zero without a trend.
   */
  trend: number;
}
/**
 * Estimated hedge directions and sequential Johansen rank tests.
 */
export interface JohansenTest {
  /**
   * Squared canonical correlations in descending order.
   */
  eigenvalues: number[];
  /**
   * First rank retained by the sequential 5% maximum eigenvalue tests, or full rank.
   */
  max_eigen_rank: number;
  /**
   * Common rows after excluding the first p observations.
   */
  n_obs: number;
  /**
   * Series order, level lags and deterministic specification.
   */
  spec: JohansenSpec;
  /**
   * Tests in increasing order of the null rank.
   */
  tests: JohansenRank[];
  /**
   * First rank retained by the sequential 5% trace tests, or full rank.
   */
  trace_rank: number;
  /**
   * One vector per eigenvalue, in original column order. The largest
   * absolute entry is scaled to +1. Use the leading r rows for rank r.
   */
  vectors: number[][];
}
/**
 * Gaussian vector error-correction system with a common levels order.
 */
export interface JohansenSpec {
  /**
   * Positive order p of the levels VAR. The test partials out p − 1 lagged changes.
   */
  lags: number;
  /**
   * Two to twelve unique labels, in input column and hedge order.
   */
  names: string[];
  /**
   * Unrestricted terms in the change equations. None, a constant alone or
   * a constant and time trend correspond to Johansen cases I, III and V.
   */
  regression: AdfRegression;
}
/**
 * Rank tests using the upper tails of the asymptotic null distributions.
 */
export interface JohansenRank {
  /**
   * Largest remaining eigenvalue statistic comparing r with r + 1.
   */
  max_eigen: number;
  /**
   * Maximum eigenvalue 10% critical value.
   */
  max_eigen_critical_10pct: number;
  /**
   * Maximum eigenvalue 1% critical value.
   */
  max_eigen_critical_1pct: number;
  /**
   * Maximum eigenvalue 5% critical value.
   */
  max_eigen_critical_5pct: number;
  /**
   * Null rank r, from zero through the number of series minus one.
   */
  rank: number;
  /**
   * Trace statistic testing rank at most r against higher ranks.
   */
  trace: number;
  /**
   * Trace 10% critical value.
   */
  trace_critical_10pct: number;
  /**
   * Trace 1% critical value.
   */
  trace_critical_1pct: number;
  /**
   * Trace 5% critical value.
   */
  trace_critical_5pct: number;
}
/**
 * Structural impact estimates. Square arrays are row-major, response by shock.
 */
export interface IdentificationFit {
  /**
   * Solved contemporaneous equation matrix when a structural system was requested.
   */
  a?: number[] | null;
  /**
   * Total proposals considered, including unsuccessful restrictions.
   */
  attempts: number;
  /**
   * Solved shock loading matrix when a structural system was requested.
   */
  b?: number[] | null;
  /**
   * Selected impact for unit standard deviation structural innovations.
   */
  impact: number[];
  /**
   * All retained impact factors in candidate order or ascending penalty order.
   */
  impacts: number[][];
  /**
   * Coordinatewise minimum response over retained rotations.
   */
  lower: number[];
  /**
   * Exact identification settings, including restrictions and seed.
   */
  method: IdentificationMethod;
  /**
   * Ordered response and shock labels.
   */
  names: string[];
  /**
   * Uhlig penalty per retained candidate when requested.
   */
  penalties: number[];
  /**
   * Instrument relevance and identification-robust sets for a proxy fit.
   */
  proxy?: ProxyDiagnostics | null;
  /**
   * Counts by first failed restriction, in caller order.
   */
  rejections: number[];
  /**
   * Selected impulse path, horizon zero through H, then response and shock.
   */
  responses: number[];
  /**
   * Orthogonal matrices multiplying the ordered Cholesky factor on the right.
   */
  rotations: number[][];
  /**
   * One structural standard deviation per impulse, before any rescaling.
   */
  scales: number[];
  /**
   * Maximized fraction of forecast or spectral variance, otherwise absent.
   */
  share?: number | null;
  /**
   * Coordinatewise maximum response over retained rotations.
   */
  upper: number[];
}
/**
 * Residual-checked equilibrium and unscaled local derivatives.
 */
export interface SteadyStateFit {
  /**
   * Derivatives with respect to current levels, row-major.
   */
  current: number[];
  /**
   * Equation labels in execution order.
   */
  equations: string[];
  /**
   * Derivatives with respect to contemporaneous innovations, row-major.
   */
  innovation: number[];
  /**
   * Number of accepted Newton or attempted dogleg steps.
   */
  iterations: number;
  /**
   * Derivative of the static system with all dates at the same level.
   */
  jacobian: number[];
  /**
   * Derivatives with respect to lagged levels, row-major.
   */
  lag: number[];
  /**
   * Derivatives with respect to next-period levels, row-major.
   */
  lead: number[];
  /**
   * Solved levels in variable order.
   */
  levels: number[];
  /**
   * Largest absolute residual divided by its equation scale.
   */
  max_residual: number;
  /**
   * Raw equation residuals.
   */
  residuals: number[];
  /**
   * Provenance and sparsity in equation order.
   */
  rows: ModelRow[];
  /**
   * Shock axis in declaration order.
   */
  shocks: string[];
  /**
   * Method used to verify this solution.
   */
  solver: SteadySolver;
  /**
   * Variable axis in declaration order.
   */
  variables: string[];
  /**
   * Conservative reserved bytes for compilation, derivatives and host copies.
   */
  workspace_bytes: number;
}
/**
 * A compiled equation's provenance and structural derivative pattern.
 */
export interface ModelRow {
  /**
   * Sorted zero-based columns in lag, current, lead, innovation order.
   */
  inputs: number[];
  /**
   * Number of scalar instructions after lowering.
   */
  operations: number;
  /**
   * Economic purpose of the equation.
   */
  role: ModelRole;
  /**
   * Original source reference or deterministic declaration path.
   */
  source: string;
}
/**
 * Method or fitted result, publication keys, data credits and reference format.
 */
export interface CitationSpec {
  /**
   * Plain-text dataset credits from the caller, including provider, vintage and link.
   */
  data?: string[];
  /**
   * Fitted result tagged by method. Mutually exclusive with method.
   */
  fit?: CitationSource | null;
  /**
   * Bibliographic presentation, default AEA.
   */
  format?: CitationFormat;
  /**
   * Additional case-sensitive publication keys, in first-use order.
   */
  keys?: string[];
  /**
   * Base method with no assumptions about unreported options. Omit for a fit.
   */
  method?: CitationMethod | null;
}
/**
 * Formation distance correlations and single-linkage group labels.
 */
export interface ClusterFit {
  /**
   * Symmetric biased sample distance correlations in input column order.
   */
  dependence: number[][];
  /**
   * Zero-based group IDs by input column, assigned in order of first appearance.
   */
  labels: number[];
}
/**
 * Per-capita accounts and age-specific household policies for one date.
 */
export interface CohortDate {
  /**
   * Asset holdings entering the date after annuity credits.
   */
  assets: number[];
  /**
   * Total pension disbursements per capita.
   */
  benefits: number;
  /**
   * Per-capita capital used to set prices.
   */
  capital: number;
  /**
   * Capital supplied at the start of the date minus production demand.
   */
  clearing_error: number;
  /**
   * Consumption at each age.
   */
  consumption: number[];
  /**
   * Total payroll contributions per capita.
   */
  contributions: number;
  /**
   * Gross one-period capital return before annuity credits.
   */
  gross_return: number;
  /**
   * Disposable labor income or pension at each age.
   */
  income: number[];
  /**
   * Pension per retiree.
   */
  pension: number;
  /**
   * Undepreciated capital plus output minus consumption and saving.
   */
  resource_error: number;
  /**
   * Gross wealth plus disposable income at each age.
   */
  resources: number[];
  /**
   * End-of-period assets before mortality redistribution.
   */
  saving: number[];
  /**
   * Payroll tax fraction.
   */
  tax: number;
  /**
   * Wage per efficiency unit.
   */
  wage: number;
}
/**
 * A perpetual-youth observation in levels or instantaneous rates.
 */
export interface YouthDate {
  /**
   * Return to surviving households inclusive of the mortality credit.
   */
  annuity_rate: number;
  /**
   * Physical capital per capita.
   */
  capital: number;
  /**
   * Exact nonlinear capital drift evaluated at the reported allocation.
   */
  capital_drift: number;
  /**
   * Consumption rate per capita.
   */
  consumption: number;
  /**
   * Exact nonlinear consumption drift evaluated at the reported allocation.
   */
  consumption_drift: number;
  /**
   * Inflation consistent with the nominal rule and Fisher relation.
   */
  inflation: number;
  /**
   * Nominal interest rate in continuous time.
   */
  nominal_rate: number;
  /**
   * Real net interest rate before annuitization.
   */
  rate: number;
  /**
   * Taxes covering government absorption and real debt interest.
   */
  taxes: number;
  /**
   * Elapsed time in the units of the death hazard.
   */
  time: number;
}
/**
 * Deterministic finite-age CRRA economy with no borrowing or bequests.
 */
export interface LifeCycleSpec {
  /**
   * Positive lower and upper per-capita capital bracket for both steady states.
   *
   * @minItems 2
   * @maxItems 2
   */
  capital_bounds: [number, number];
  /**
   * Cobb-Douglas capital exponent in (0, 1).
   */
  capital_share: number;
  /**
   * Per-period physical depreciation fraction in [0, 1].
   */
  depreciation: number;
  /**
   * One-period subjective discount factor in (0, 1].
   */
  discount: number;
  /**
   * Positive labor efficiencies before retirement. Length is the first retired age index.
   */
  efficiency: number[];
  /**
   * Payroll tax before reform in [0, 1).
   */
  initial_tax: number;
  /**
   * Evaluation limit per stationary root and per reform path.
   */
  max_iterations: number;
  /**
   * Positive output productivity in units of the consumption good.
   */
  productivity: number;
  /**
   * Positive coefficient of relative risk aversion.
   */
  risk_aversion: number;
  /**
   * Conditional survival to next age, positive through the penultimate age and zero at death.
   */
  survival: number[];
  /**
   * Announced tax fractions in [0, 1), starting now. The last persists permanently.
   */
  taxes: number[];
  /**
   * Positive upper bound on relative final cohort asset errors, at most 0.1.
   */
  terminal_tolerance: number;
  /**
   * Bound on absolute and relative capital gaps and relative aggregate
   * resource errors, in [1e-14, 1e-4].
   */
  tolerance: number;
}
/**
 * Log-utility perpetual youth, unit aggregate labor and Cobb-Douglas output.
 */
export interface YouthSpec {
  /**
   * Ordered disjoint positive capital brackets with positive available
   * consumption, one sign change or exact endpoint per candidate.
   */
  brackets: [number, number][];
  /**
   * Capital income fraction strictly between zero and one.
   */
  capital_share: number;
  /**
   * Nonnegative real public debt per capita, rolled at the riskless rate.
   */
  debt: number;
  /**
   * Nonnegative instantaneous physical depreciation rate.
   */
  depreciation: number;
  /**
   * Positive instantaneous subjective discount rate.
   */
  discount: number;
  /**
   * Active Taylor response to inflation deviations, strictly above one.
   */
  feedback: number;
  /**
   * Target instantaneous log inflation rate.
   */
  inflation_target: number;
  /**
   * Positive predetermined capital at time zero.
   */
  initial_capital: number;
  /**
   * Positive evaluation limit for each bracket.
   */
  max_iterations: number;
  /**
   * Nonnegative constant death hazard paid to survivors as an annuity premium.
   */
  mortality: number;
  /**
   * Additive nominal policy shifts at observation times, in rate units.
   */
  policy: number[];
  /**
   * Positive total factor productivity.
   */
  productivity: number;
  /**
   * Zero-based bracket to use. Required when more than one is provided.
   */
  root?: number | null;
  /**
   * Nonnegative government consumption per unit time, financed by lump-sum taxes.
   */
  spending: number;
  /**
   * Strictly increasing nonnegative times to sample the stable mode.
   */
  times: number[];
  /**
   * Absolute stationary Euler residual bound per unit of consumption in [1e-14, 1e-4].
   */
  tolerance: number;
}
/**
 * Circular moving-block bootstrap of innovations under the null.
 */
export interface CointBootstrap {
  /**
   * Number of consecutive differences per draw block, shorter than the differenced sample.
   */
  block_length: number;
  /**
   * Positive count of null replications. No failed draws are replaced.
   */
  replications: number;
  /**
   * PCG64 stream-zero seed.
   */
  seed: number;
}
/**
 * One candidate shift and all three residual statistics at that split.
 */
export interface CointBreak {
  /**
   * Zero-based first row in the new regime.
   */
  row: number;
  /**
   * ADF, Z-alpha and Z-t in order.
   */
  statistics: number[];
}
/**
 * One complete, regular time series of aligned levels.
 */
export interface CointData {
  /**
   * Finite integrated regressor rows, excluding deterministic terms.
   */
  x: number[][];
  /**
   * Integrated response in level units, oldest observation first.
   */
  y: number[];
}
/**
 * Original-row indices, deterministic coefficients, slopes in input order, structural residuals in y units, long-run covariance corrections and slope covariance. The DOLS sample drops boundary rows without every requested change.
 */
export interface CointegratingFit {
  /**
   * Per-observation FMOLS score correction in regressor order. Empty otherwise.
   */
  correction: number[];
  /**
   * Asymptotic covariance matrix of slopes, indexed by original regressor.
   */
  covariance: number[][];
  /**
   * Intercept and one-based time slope when present.
   */
  deterministic: number[];
  /**
   * DOLS difference coefficients from furthest lag to furthest lead, in regressor order.
   */
  dynamics: number[];
  /**
   * Symmetric long-run covariance on pilot error then regressor innovations, or DOLS error alone.
   */
  long_run: number[][];
  /**
   * Estimator applied after aligning the sample.
   */
  method: CointEstimator;
  /**
   * Number of response rows retained.
   */
  n_obs: number;
  /**
   * One-sided covariance including lag zero, current by past innovation. Empty for DOLS.
   */
  one_sided: number[][];
  /**
   * Response less deterministic and levels components in original units.
   */
  residuals: number[];
  /**
   * Original zero-based time indices retained for the final regression.
   */
  rows: number[];
  /**
   * Coefficients on original level regressors in input order.
   */
  slopes: number[];
  /**
   * Long-run variance conditional on regressor innovations or of DOLS residuals.
   */
  variance: number;
}
/**
 * Estimate a long-run relationship among integrated series with FMOLS, CCR or DOLS.
 */
export interface CointegratingSpec {
  /**
   * Lag window in periods, strictly below the retained sample size.
   */
  bandwidth: number;
  /**
   * Aligned level series in their original units.
   */
  data: CointData;
  /**
   * Long-run covariance kernel. Bandwidth zero uses lag zero alone.
   */
  kernel: HacKernel;
  /**
   * Number of lagged regressor differences in DOLS. Zero otherwise.
   */
  lags: number;
  /**
   * Number of future regressor differences in DOLS. Zero otherwise.
   */
  leads: number;
  /**
   * Correction or augmented design used in the final regression.
   */
  method: CointEstimator;
  /**
   * None, a constant, or a constant and one-based linear time.
   */
  regression: AdfRegression;
}
/**
 * Approximating policy, values, domain checks and solution residuals.
 */
export interface CollocationFit {
  /**
   * Whether both validation residuals satisfy the requested tolerance.
   */
  accurate: boolean;
  /**
   * Maximum absolute Bellman residual on the validation sample.
   */
  bellman_error: number;
  /**
   * Physical support used to map each state to the unit Chebyshev interval.
   */
  bounds: [number, number][];
  /**
   * Policy variable name.
   */
  control: string;
  /**
   * Final-grid and probe quadrature transitions outside the approximation domain.
   * The next-state value polynomial was extrapolated at these points.
   */
  domain_escapes: number;
  /**
   * Maximum projected first-order residual on the validation sample.
   */
  euler_error: number;
  /**
   * Per-grid refinement and convergence history.
   */
  history: Refinement[];
  /**
   * Common-path impulse averages if requested.
   */
  impulse?: CollocationResponse | null;
  /**
   * Physical collocation nodes in evaluation order.
   */
  nodes: number[][];
  /**
   * Control interpolant coefficients in the same order.
   */
  policy_coefficients: number[];
  /**
   * Chebyshev multi-indices in coefficient order.
   */
  powers: number[][];
  /**
   * Raw interpolated controls at the probes, before any clipping.
   */
  probe_policy: number[];
  /**
   * Interpolated values at caller-supplied probes.
   */
  probe_values: number[];
  /**
   * Number of joint normal nodes per state.
   */
  quadrature_nodes: number;
  /**
   * Variance of a one-dimensional standard normal under the selected rule.
   */
  quadrature_variance: number;
  /**
   * Maximum absolute Bellman residual on the final grid.
   */
  residual: number;
  /**
   * Independent innovation labels.
   */
  shocks: string[];
  /**
   * State labels shared by nodes and polynomial powers.
   */
  states: string[];
  /**
   * Value function coefficients on the tensor-product Chebyshev basis.
   */
  value_coefficients: number[];
}
/**
 * Residuals and cost of one solved grid, including the initial grid.
 */
export interface Refinement {
  /**
   * Smolyak index admitted this round. Absent on the initial grid.
   */
  added?: number[] | null;
  /**
   * Largest absolute off-grid Bellman residual across the probes.
   */
  bellman_error: number;
  /**
   * Largest projected control first-order residual on the probes.
   */
  euler_error: number;
  /**
   * Accepted damped Newton steps.
   */
  iterations: number;
  /**
   * Total number of basis functions.
   */
  nodes: number;
  /**
   * Maximum nodal Bellman equation error.
   */
  residual: number;
}
/**
 * Mean paired response at each date immediately after the transition.
 */
export interface CollocationResponse {
  /**
   * Shocked minus baseline control means in action units.
   */
  control: number[];
  /**
   * Number of simulated states outside bounds, counting both branches.
   */
  escapes: number;
  /**
   * Shocked minus baseline state means, by transition date then state.
   */
  states: number[][];
}
/**
 * Paired generalized impulses using identical future standard normal innovations.
 */
export interface CollocationImpulse {
  /**
   * Initial state within the approximation domain.
   */
  initial: number[];
  /**
   * Common innovations by path, transition date and shock, with equal horizons.
   */
  paths: number[][][];
  /**
   * Additive shock increment at the first transition, one entry per innovation.
   */
  shock: number[];
}
/**
 * Controlled state law, bounded control, approximation grid and quadrature settings.
 */
export interface CollocationSpec {
  /**
   * Maximum extra Smolyak index blocks, zero by default. At most sixteen.
   */
  adaptive_refinements?: number;
  /**
   * Finite increasing lower and upper state levels, one pair per state.
   */
  bounds: [number, number][];
  /**
   * Bounded scalar control chosen before the new innovations arrive.
   */
  control: string;
  /**
   * Finite increasing lower and upper control levels.
   *
   * @minItems 2
   * @maxItems 2
   */
  control_bounds: [number, number];
  /**
   * Discount factor in [0,1).
   */
  discount: number;
  /**
   * Chebyshev extrema or a downward-closed anisotropic Smolyak grid.
   */
  grid: ProjectionGrid;
  /**
   * Optional common-path responses to a specified innovation.
   */
  impulse?: CollocationImpulse | null;
  /**
   * Positive maximum number of damped Newton steps per grid.
   */
  max_iterations: number;
  /**
   * Tensor degrees (1–12) or Smolyak directional levels (1–5).
   */
  orders: number[];
  /**
   * Nonempty validation sample in physical state order, one point per row.
   */
  probes: number[][];
  /**
   * Normal quadrature order per shock, one of 5, 7, 10, 15 or 20.
   */
  quadrature: number;
  /**
   * Terms summed into the one-period reward before taking expectations.
   */
  reward: ProjectionTerm[];
  /**
   * Independent standard normal innovation labels, empty for deterministic laws.
   */
  shocks: string[];
  /**
   * Unique state labels shared by bounds, transition laws and query points.
   */
  states: string[];
  /**
   * Positive absolute nodal Bellman tolerance and off-grid refinement target.
   */
  tolerance: number;
  /**
   * One list of polynomial terms for each next state, in label order.
   */
  transition: ProjectionTerm[][];
}
/**
 * One term of a polynomial reward or transition law in physical coordinates.
 */
export interface ProjectionTerm {
  /**
   * Finite multiplier of the monomial.
   */
  coefficient: number;
  /**
   * Integer powers in state, scalar control, then standard normal shock order.
   * Each entry is between zero and twelve inclusive.
   */
  powers: number[];
}
/**
 * Models combined on the same target, horizon, update slot and outcome convention.
 */
export interface Combination {
  /**
   * Rule for the point estimate and, when requested, the empirical mixture.
   */
  method: CombinationMethod;
  /**
   * At least two distinct component names in the desired reporting order.
   */
  models: string[];
  /**
   * Positive number of latest complete matched decisions. Defaults to eight.
   */
  window?: number;
}
/**
 * Evidence available when the combination weights were frozen.
 */
export interface CombinationFit {
  /**
   * Matched decision days since 1970-01-01 retained in ascending order.
   */
  decisions: number[];
  /**
   * Incomplete, immature or older decision days excluded from the window.
   */
  excluded: number[];
  /**
   * Component order shared by the weights and the historical losses.
   */
  models: string[];
  /**
   * Mean squared errors in squared target units, empty without paired history.
   */
  mse: number[];
  /**
   * Explanation when the matched window is too short for the requested rule.
   */
  reason?: string | null;
  /**
   * Nonnegative weights summing to one, empty for an unavailable fit.
   */
  weights: number[];
}
/**
 * One historical forecast decision paired with its realized outcome and candidate forecasts.
 */
export interface CombinationHistory {
  /**
   * Realized outcome in target units, absent when immature or unreported.
   */
  actual?: number | null;
  /**
   * Decision day in whole days since 1970-01-01.
   */
  decision: number;
  /**
   * Candidate component forecasts in `combination.models` order, null where unavailable.
   */
  forecasts: (number | null)[];
}
/**
 * Estimated model weights together with combined point and mixture forecasts.
 */
export interface CombinationResult {
  /**
   * Weight estimation evidence, MSEs and matched history window.
   */
  fit: CombinationFit;
  /**
   * Weighted mixture probability strictly below zero when `draws` and weights exist.
   */
  negative_frequency?: number | null;
  /**
   * Combined point forecast in target units when `current` and fitted weights exist.
   */
  point?: number | null;
  /**
   * Evaluated probability levels in `(0, 1)`, empty without a mixture calculation.
   */
  probabilities: number[];
  /**
   * Empirical mixture quantiles aligned with `probabilities`, when `draws` and weights exist.
   */
  quantiles?: number[] | null;
}
/**
 * Combination weighting rule, matured history, current point predictions and draws.
 */
export interface CombinationSpec {
  /**
   * Component model names, weighting rule and matched window length.
   */
  combination: Combination;
  /**
   * Optional current point forecasts in `combination.models` order, in target units.
   */
  current?: (number | null)[] | null;
  /**
   * Optional predictive sample draws per component in `combination.models` order.
   */
  draws?: number[][] | null;
  /**
   * Unsorted historical decisions with realized outcomes and model predictions.
   */
  history?: CombinationHistory[];
  /**
   * Optional strictly increasing probabilities in `(0, 1)`. Defaults to `[0.1, 0.5, 0.9]` when `draws` is given.
   */
  probabilities?: number[] | null;
}
/**
 * Test statistic, reference law, applicable degrees of freedom, p-value and original group sizes. Mean tests and Pearson (n > 3) give central confidence bounds. Rank tests report tied block sizes and discarded zeros. Exact tails apply to untied rank sums and nonzero signed ranks up to 50 observations and untied Kendall up to 30 pairs. Larger or tied samples use normal approximations with a half-unit correction for rank sums and signed ranks. Spearman uses a t approximation.
 */
export interface ComparisonFit {
  /**
   * Requested direction. Omnibus tests use the upper tail.
   */
  alternative: Alternative;
  /**
   * Whether the normal approximation uses a half-unit continuity correction.
   */
  continuity_correction: boolean;
  /**
   * Denominator degrees of freedom for F tests.
   */
  denominator_df?: number | null;
  /**
   * t, numerator F or chi-square degrees of freedom.
   */
  df?: number | null;
  /**
   * Sample mean or mean difference, variance ratio or correlation, when applicable.
   */
  estimate?: number | null;
  /**
   * Zero differences removed before ranking, or median observations discarded.
   */
  excluded: number;
  /**
   * Original sample counts before any zero or median exclusions.
   */
  group_sizes: number[];
  /**
   * Central t bounds, or Fisher z bounds transformed back to Pearson r for n > 3.
   *
   * @minItems 2
   * @maxItems 2
   */
  interval?: [number, number] | null;
  /**
   * Reference distribution for inference.
   */
  law: ComparisonLaw;
  /**
   * Selected comparison.
   */
  method: ComparisonMethod;
  /**
   * Null probability of an outcome at least as extreme.
   */
  p_value: number;
  /**
   * Standard error in sample units for a mean or mean difference.
   */
  standard_error?: number | null;
  /**
   * t, F, chi-square, U, positive rank sum or correlation coefficient.
   */
  statistic: number;
  /**
   * Sizes of nonsingleton tie runs in sorted order for pooled or absolute
   * ranks. For rank correlations, one vector per margin. For Mood, the
   * count at the median. Empty for methods without tie adjustments.
   */
  ties: number[][];
}
/**
 * Matched fiscal sample for one issuer, target, horizon, scenario and update slot.
 */
export interface ComparisonSample {
  /**
   * Count excluded by the common forecast evaluation, including pending outcomes.
   */
  excluded: number;
  /**
   * First zero-based schedule index in this group, even when no dates match.
   */
  first_row: number;
  /**
   * Zero-based schedule indices on common support in chronological order.
   */
  rows: number[];
  /**
   * Verified common reporting span in fiscal periods, absent without support.
   */
  tested_depth?: number | null;
}
/**
 * Test differences in location or scale, or association between paired observations.
 */
export interface ComparisonSpec {
  /**
   * Direction for differences, U, signed ranks, ratios or associations.
   * Defaults to two-sided, required for omnibus tests.
   */
  alternative?: Alternative;
  /**
   * One finite vector per sample. Pair by position, without dropping rows.
   */
  groups: number[][];
  /**
   * Central confidence probability in (0,1), default 0.95, for t and Pearson.
   */
  level?: number;
  /**
   * Classification in the median test. Defaults to below.
   */
  median_ties?: MedianTies;
  /**
   * Test and sample design.
   */
  method: ComparisonMethod;
  /**
   * Hypothesized location in sample units for t and signed-rank tests.
   * Defaults to zero. Leave zero for all other tests.
   */
  null?: number;
}
/**
 * Multinomial hazard coefficients and estimation diagnostics relative to continued exposure.
 */
export interface CompetingRisksFit {
  /**
   * Training cutoff in calendar quarters.
   */
  as_of: number;
  /**
   * Outcome order excluding continued exposure.
   */
  causes: ExitCause[];
  /**
   * Rows in cause order excluding deterministic maturity. Each row holds
   * the intercept, named slopes and optional log age slope.
   */
  coefficients: number[][];
  /**
   * Counts in training, starting with continued exposure, then each cause.
   */
  counts: number[];
  /**
   * Whether the final slope multiplies log age.
   */
  duration: boolean;
  /**
   * Number of optimizer iterations.
   */
  iterations: number;
  /**
   * Sum of unpenalized log probabilities over resolved intervals.
   */
  log_likelihood: number;
  /**
   * Fixed facility term in quarters when scheduled payoff is deterministic.
   */
  maturity_age?: number | null;
  /**
   * Raw predictor labels, excluding the intercept and optional log age.
   */
  names: string[];
  /**
   * Population of the training sample.
   */
  population: RiskPopulation;
  /**
   * Nonnegative slope penalty used in training.
   */
  ridge: number;
}
/**
 * At-risk observations, outcome causes and predictors available at the start of each period. Keep borrower and facility histories separate.
 */
export interface CompetingRisksSpec {
  /**
   * Include natural log age in quarters as the last predictor.
   */
  duration: boolean;
  /**
   * Common contractual age in quarters. Require a maturity cause and
   * settle survivors then. Omit to estimate all hazards from the data.
   */
  maturity_age?: number | null;
  /**
   * Ordered names of the raw predictors supplied in each quarter.
   */
  names: string[];
  /**
   * Nonnegative multiplier of half the squared raw slope norm on summed loss.
   */
  ridge: number;
  /**
   * Training histories and outcome cutoff.
   */
  sample: SurvivalSpec;
}
/**
 * Histories to reconstruct at one cutoff for a Kaplan–Meier or competing-exit curve.
 */
export interface SurvivalSpec {
  /**
   * Inclusive calendar quarter when training outcomes must already be known.
   */
  as_of: number;
  /**
   * Unique cause labels in output order. Borrowers admit default only.
   */
  causes: ExitCause[];
  /**
   * One record per entity at risk, including censored entities.
   */
  histories: SurvivalHistory[];
  /**
   * Unit at risk for all histories.
   */
  population: RiskPopulation;
}
/**
 * One contiguous spell observed until its first exit or last completed quarter.
 */
export interface SurvivalHistory {
  /**
   * One-based age in quarters at the first observed risk interval. Allows delayed entry.
   */
  entry: number;
  /**
   * Required loan identifier within issuer for facility records, absent for borrowers.
   */
  facility?: string | null;
  /**
   * Nonblank issuer identifier, shared across that issuer's loans.
   */
  issuer: string;
  /**
   * Consecutive intervals, oldest first. A final non-exit is right censored at the close.
   */
  quarters: SurvivalQuarter[];
}
/**
 * One resolved quarter of exposure, with the information available at its start.
 */
export interface SurvivalQuarter {
  /**
   * First calendar quarter when the outcome was known, at or after period.
   */
  available: number;
  /**
   * Exit at quarter end. Null denotes survival through this quarter.
   */
  event?: ExitCause | null;
  /**
   * Last release quarter of the predictors, strictly before period.
   */
  known: number;
  /**
   * Integer calendar quarter ordinal, increasing by one per quarter.
   */
  period: number;
  /**
   * Finite predictor levels in model order. Empty for baseline curves.
   */
  x: number[];
}
/**
 * Univariate measurements and independent process variances for a built-in state model.
 */
export interface ComponentData {
  /**
   * Future observation periods to predict after the sample, default zero.
   */
  horizon?: number;
  /**
   * Row-major covariance of the first predicted state, in squared state units.
   */
  initial_covariance: number[];
  /**
   * First predicted state mean, in state order.
   */
  initial_mean: number[];
  /**
   * Prior policy. Defaults to the explicit moments supplied above.
   */
  initialization?: StateInitialization | null;
  /**
   * Positive observation noise variance in squared response units.
   */
  measurement_variance: number;
  /**
   * Nonnegative innovation variances per period, one per state. Automatic
   * estimation optimizes positive entries and keeps zero entries fixed.
   */
  process_variance: number[];
  /**
   * Equally spaced scalar responses in chronological order. A null skips
   * measurement updating but keeps the state transition for that date.
   */
  y: (number | null)[];
}
/**
 * Linear state system with separate availability and correlated noises.
 */
export interface LinearStateSpec {
  /**
   * Row-major k × m covariance of w and v on the same date. Omit for zero.
   */
  cross?: number[] | null;
  /**
   * Initial moments or flat initial effects before the first measurement update.
   */
  initialization: StateInitialization;
  /**
   * Optional date-major m × k row-major loadings replacing the fixed observation
   * matrix on all in-sample and forecast dates. Offsets remain fixed.
   */
  observation_path?: number[] | null;
  /**
   * True to observe a cell, false to ignore it. Same order and length as y.
   */
  observed: boolean[];
  /**
   * Nonnegative variance added to each measurement diagonal after validating inputs.
   */
  regularization: number;
  /**
   * Row-major equations with k state and m measurement coordinates. At date t,
   * process shock w enters the transition to t+1 and measurement v enters y at t.
   */
  system: KalmanSpec;
  /**
   * Finite measurements in complete date-major blocks of m, including finite placeholders.
   */
  y: number[];
}
/**
 * A time-invariant Gaussian system with independent process and measurement
 * shocks, uncorrelated across dates. The state evolves as `x[t+1] = c + T x[t] + w[t]`.
 * Observations follow `y[t] = d + Z x[t] + v[t]`. All matrices are row-major.
 * A covariance must be symmetric positive semidefinite, in the products of
 * the units of its two coordinates.
 */
export interface KalmanSpec {
  /**
   * Number of future periods to predict. Zero returns empty forecast arrays.
   */
  horizon: number;
  /**
   * Prior k × k covariance at the first observation date, before conditioning.
   */
  initial_covariance: number[];
  /**
   * Prior state mean at the first observation date. Its positive length defines k.
   */
  initial_mean: number[];
  /**
   * m × m covariance of measurement error v, including same-date correlations.
   */
  measurement_covariance: number[];
  /**
   * m × k matrix Z, one row of state loadings per observed series.
   */
  observation: number[];
  /**
   * Intercepts d in observation units. The positive length defines m.
   */
  observation_offset: number[];
  /**
   * k × k covariance of one period's state shock w.
   */
  process_covariance: number[];
  /**
   * k entries of the per-period drift c, in state units.
   */
  state_offset: number[];
  /**
   * k × k matrix T mapping today's state to the next period.
   */
  transition: number[];
}
/**
 * One scalar likelihood parameter, optionally shared by multiple system entries.
 */
export interface ComponentParameter {
  /**
   * Inclusive finite minimum in parameter units. Omit for no lower bound.
   */
  lower?: number | null;
  /**
   * Unique nonempty parameter label in the reported order.
   */
  name: string;
  /**
   * Finite starting value strictly inside all supplied bounds.
   */
  start: number;
  /**
   * Distinct affine assignments. Every parameter must affect the likelihood.
   */
  targets: ComponentTarget[];
  /**
   * Inclusive finite maximum in parameter units. Omit for no upper bound.
   */
  upper?: number | null;
}
/**
 * A system entry set to offset plus scale times its parameter.
 */
export interface ComponentTarget {
  /**
   * Zero-based flat row-major index. For a symmetric covariance the
   * transposed entry is also set. Supply only one of the pair.
   */
  index: number;
  /**
   * Which vector, matrix or sequence of matrices receives the value.
   */
  matrix: ComponentMatrix;
  /**
   * Constant in entry units added after scaling, default zero.
   */
  offset?: number;
  /**
   * Finite nonzero multiplier converting parameter to entry units. Default one.
   */
  scale?: number;
}
/**
 * State names, estimates and scores in parameter order, fitted state specification, Gaussian likelihood, iteration and evaluation diagnostics, and conditional state and forecast paths. Likelihood omits missing cells and honors the requested initialization. Inference conditions on the fitted parameters.
 */
export interface ComponentsFit {
  /**
   * Names of parameters estimated exactly at finite bounds.
   */
  at_bound: string[];
  /**
   * Estimated parameter values in the units of their starting values.
   */
  estimates: number[];
  /**
   * Likelihood evaluations for optimization and independent optimality checks.
   */
  evaluations: number;
  /**
   * Conditional predicted, filtered, smoothed and forecast moments.
   */
  fit: LinearStateFit;
  /**
   * Complete fitted system, ready to replay with linear_states.
   */
  fitted: LinearStateSpec;
  /**
   * Number of completed BFGS updates, with a maximum of 300.
   */
  iterations: number;
  /**
   * Observed scalar contributions after initialization losses.
   */
  likelihood_terms: number;
  /**
   * Total Gaussian log likelihood including its normalization constants.
   */
  log_likelihood: number;
  /**
   * Largest absolute bound-projected score after scaling by parameter units.
   */
  max_projected_score: number;
  /**
   * Parameter order shared by estimates and scores.
   */
  parameter_names: string[];
  /**
   * Derivatives of the average log likelihood per counted observation in
   * original parameter units. At a bound this is an inward finite difference.
   */
  scores: number[];
  /**
   * Labels for state coordinates in every reported moment.
   */
  state_names: string[];
}
/**
 * Conditional state paths, Gaussian likelihood and initialization diagnostics.
 */
export interface LinearStateFit {
  /**
   * Rank of the remaining unidentified initial effects after each update.
   */
  diffuse_rank: number[];
  /**
   * Date-major k × k coefficients of infinite variance after each observation.
   * Empty when initialized with a proper distribution.
   */
  filtered_diffuse: number[];
  /**
   * State update gain per date, row-major k × observed count in input order.
   * Empty on fully absent dates or when the prior still has diffuse directions.
   */
  gain: number[][];
  /**
   * Row-major finite part of the initial covariance, in state product units.
   */
  initial_covariance: number[];
  /**
   * First-date predicted mean before seeing the data, in state units.
   */
  initial_mean: number[];
  /**
   * Initialization policy used for the first predicted state.
   */
  initialization: StateInitialization;
  /**
   * Spectral condition number of the observed innovation correlation at each
   * proper update. Absent on unobserved dates or under a diffuse prior.
   */
  innovation_condition: (number | null)[];
  /**
   * Count of observed scalar cells less the number of integrated initial effects.
   */
  likelihood_terms: number;
  /**
   * Increment to the likelihood by date. Flat-prior integration includes the
   * determinant term as each new initial direction becomes identified.
   */
  log_likelihood_by_date: number[];
  /**
   * Number of observed measurement coordinates on each in-sample date.
   */
  observed_per_date: number[];
  /**
   * Date-major k × k coefficients of infinite variance before each observation.
   * Empty when initialized with a proper distribution.
   */
  predicted_diffuse: number[];
  /**
   * Added variance on each measurement diagonal. Zero means no regularization.
   */
  regularization: number;
  /**
   * Date-major full-history means of the observation offset plus state signal
   * on all in-sample dates, including unobserved cells. Excludes measurement shocks.
   */
  smoothed_signal: number[];
  /**
   * Predicted, filtered and full-sample state paths and observation forecasts.
   * During diffuse initialization covariance fields give only the finite part.
   */
  states: KalmanFit;
}
/**
 * Conditional moments in chronological order. Means use the original units
 * and covariance entries the product of their coordinates' units. Every
 * covariance block is row-major and describes a single date.
 */
export interface KalmanFit {
  /**
   * k × k state covariance per date after the measurement update.
   */
  filtered_covariance: number[];
  /**
   * k state means per date including measurements at that date.
   */
  filtered_mean: number[];
  /**
   * m × m observation covariance per horizon, including measurement noise.
   */
  forecast_covariance: number[];
  /**
   * m observation means per horizon, starting one period past the sample.
   */
  forecast_mean: number[];
  /**
   * Gaussian log likelihood of the observed cells, including normalizing constants.
   */
  log_likelihood: number;
  /**
   * Total number of observed scalar measurements in the likelihood.
   */
  observed: number;
  /**
   * In-sample period count, including completely missing dates.
   */
  periods: number;
  /**
   * k × k state covariance per date before the measurement update.
   */
  predicted_covariance: number[];
  /**
   * k state means per date given all strictly earlier observations.
   */
  predicted_mean: number[];
  /**
   * Number m of series per date.
   */
  series: number;
  /**
   * k × k state covariance per date given the entire sample.
   */
  smoothed_covariance: number[];
  /**
   * k state means per date given the entire sample.
   */
  smoothed_mean: number[];
  /**
   * State dimension k.
   */
  states: number;
}
/**
 * Fit local levels, local linear trends, drifting regressions or custom linear systems by Gaussian prediction-error likelihood.
 */
export interface ComponentsSpec {
  /**
   * Observation data, state structure, priors and forecast horizon.
   */
  model: ComponentModel;
  /**
   * Up to 32 named parameters. If omitted or empty for a built-in model,
   * estimate measurement variance then the positive process variances.
   * Custom systems require explicit parameters. Untargeted entries stay fixed.
   */
  parameters?: ComponentParameter[];
}
/**
 * Baseline and scenario-conditioned joint quarterly VAR moment paths.
 */
export interface ConditionalVarFit {
  /**
   * Baseline `"base"` path followed by successfully conditioned scenario paths.
   */
  paths: MacroPath[];
  /**
   * Diagnostic messages for scenario restriction sets that could not be conditioned.
   */
  warnings: string[];
}
/**
 * Released macro history, optional bridge moments and driver scenario restrictions.
 */
export interface ConditionalVarSpec {
  /**
   * Decision quarter ordinal anchoring horizon zero of scenario restrictions.
   */
  current: number;
  /**
   * Inclusive final fiscal quarter ordinal (`end >= current`).
   */
  end: number;
  /**
   * Consecutive released quarterly driver rows paired as `(period, values)`.
   */
  history: [number, number[]][];
  /**
   * Optional joint bridge mean and covariance covering pending quarters through `current`.
   */
  initial?: InitialMoments | null;
  /**
   * Positive upper bound for common-window Schwarz BIC lag selection. Defaults to one.
   */
  max_lags?: number;
  /**
   * Distinct nonblank driver series labels in row order.
   */
  names: string[];
  /**
   * Named scenario restriction sets conditioned jointly on the fitted baseline VAR.
   */
  scenarios?: Scenario[];
}
/**
 * Joint Gaussian prior moments for pending quarterly driver coordinates.
 */
export interface InitialMoments {
  /**
   * Row-major joint covariance matrix in squared driver units, matching `mean.len()` per side.
   */
  covariance: number[];
  /**
   * Joint mean vector in `(quarter, driver)` order from the first pending quarter through `current`.
   */
  mean: number[];
}
/**
 * A named set of simultaneous restrictions on quarterly driver coordinates.
 */
export interface Scenario {
  /**
   * Nonblank unique scenario key. The unrestricted path reserves "base".
   */
  name: string;
  /**
   * Nonempty restrictions with independent guidance errors.
   */
  restrictions: Restriction[];
}
/**
 * Dated in-sample variances, standardized residuals, fitted parameters, persistence or fractional integration index, conditional likelihood, variance forecasts by horizon and next-step news impact in squared return units. Divergent exponential forecasts are null. Hessian and robust standard errors, score stability statistics and joint sign bias are reported when identifiable, with warnings for unavailable diagnostics.
 */
export interface ConditionalVarianceFit {
  /**
   * Permanent variances by date for component GARCH, otherwise absent.
   */
  component?: number[] | null;
  /**
   * Estimated or fixed innovation density.
   */
  distribution: VarianceLaw;
  /**
   * Expected variance at each future step, absent for divergent exponential moments.
   */
  forecasts: (number | null)[];
  /**
   * Joint likelihood inference when estimated with usable curvature.
   */
  inference?: VarianceInference | null;
  /**
   * First conditional variance in squared return units.
   */
  initial_variance: number;
  /**
   * Number of BFGS updates, zero when filtering.
   */
  iterations: number;
  /**
   * Total conditional log likelihood including the fixed initial state.
   */
  log_likelihood: number;
  /**
   * Mean return in input units.
   */
  mean: number;
  /**
   * Estimated or fixed variance dynamics.
   */
  model: VarianceModel;
  /**
   * One-step variance for each replacement residual, in supplied news order.
   */
  news_impact: number[];
  /**
   * Conditional intercept or log level in the model's natural units.
   */
  omega: number;
  /**
   * Ordered input labels. A gap in labels never inserts missing observations.
   */
  periods: number[];
  /**
   * Expected persistence, sum of log-variance slopes for EGARCH,
   * permanent rho for component GARCH or fractional index d.
   */
  persistence: number;
  /**
   * Joint sign and size bias diagnostic on standardized residuals when estimable.
   */
  sign_bias?: DiagnosticFit | null;
  /**
   * Number of simulated paths, zero for analytic forecasts.
   */
  simulated_paths: number;
  /**
   * Mean-adjusted returns in conditional standard deviation units.
   */
  standardized_residuals: number[];
  /**
   * Filtered conditional variances in squared return units, including initialization.
   */
  variance: number[];
  /**
   * Unavailable diagnostics, divergent moments and finite truncation details.
   */
  warnings: string[];
}
/**
 * Observed-information and robust covariance in the original parameterization.
 */
export interface VarianceInference {
  /**
   * Inverse observed negative log likelihood Hessian.
   */
  hessian_covariance: number[][];
  /**
   * Observed-information standard errors in parameter units.
   */
  hessian_errors: number[];
  /**
   * Joint Nyblom statistic, absent for singular score information.
   */
  joint_stability?: number | null;
  /**
   * Free parameters in matrix and score order, lags numbered from one.
   */
  names: string[];
  /**
   * Independent-score sandwich covariance without a finite-sample correction.
   */
  robust_covariance: number[][];
  /**
   * Sandwich standard errors in parameter units.
   */
  robust_errors: number[];
  /**
   * Individual Nyblom cumulative-score stability statistics.
   */
  stability: number[];
}
/**
 * One regression or innovation test with its effective row and parameter counts.
 */
export interface DiagnosticFit {
  /**
   * Residual degrees of freedom for RESET.
   */
  denominator_df?: number | null;
  /**
   * Chi-squared or numerator F degrees of freedom when applicable.
   */
  df?: number | null;
  /**
   * Reference law and tail convention.
   */
  law: DiagnosticLaw;
  /**
   * Effective rows after dropping any incomplete lag or embedding prefix.
   */
  n_obs: number;
  /**
   * Nominal probability, omitted for descriptive statistics.
   */
  p_value?: number | null;
  /**
   * Dimensionless test statistic.
   */
  statistic: number;
  /**
   * Test applied to the original or fitted innovations.
   */
  test: DiagnosticTest;
}
/**
 * Filter or estimate univariate conditional variance models and diagnose standardized shocks.
 */
export interface ConditionalVarianceSpec {
  /**
   * Symmetric standardized shock law.
   */
  distribution: VarianceLaw;
  /**
   * Omit to filter at supplied parameters. Otherwise estimate all dynamics jointly.
   */
  estimation?: VarianceEstimation | null;
  /**
   * Positive forecast count, starting with the first unobserved step.
   */
  horizon: number;
  /**
   * First conditional variance, strictly positive in squared return units.
   */
  initial_variance: number;
  /**
   * Constant conditional mean in return units.
   */
  mean: number;
  /**
   * Lag equation and fixed parameters or estimation start.
   */
  model: VarianceModel;
  /**
   * Residuals in return units replacing the final residual in the news curve.
   */
  news: number[];
  /**
   * Intercept in variance units, powered volatility for APARCH, log variance
   * for EGARCH, or the level around which FIEGARCH log variance evolves.
   */
  omega: number;
  /**
   * Positive simulation count when needed. Defaults to 4096.
   */
  paths?: number;
  /**
   * Optional strictly increasing labels, defaulting to zero-based row numbers.
   */
  periods?: number[] | null;
  /**
   * Seed for nonlinear forecast paths. Defaults to zero.
   */
  seed?: number;
  /**
   * Finite returns, one observation per consecutive model step.
   */
  y: number[];
}
/**
 * Joint likelihood estimation controls. The initial states remain fixed.
 */
export interface VarianceEstimation {
  /**
   * Estimate the common mean from its supplied starting value.
   */
  estimate_mean: boolean;
  /**
   * Estimate the Student degrees of freedom or generalized-error shape.
   */
  estimate_shape: boolean;
}
/**
 * Surviving candidates at the requested level for one forecast series.
 */
export interface ConfidenceGroup {
  /**
   * Surviving names in input order. Empty if inference is unsupported.
   */
  retained: string[];
  /**
   * Shared observation dates indexed into the input schedule.
   */
  sample: ComparisonSample;
  /**
   * Sequential joint tests up to the first nonrejection or one remaining model.
   */
  tests: RangeTest[];
  /**
   * Reason a confidence set could not be constructed.
   */
  unavailable?: string | null;
}
/**
 * One range test before eliminating the candidate with greatest standardized loss.
 */
export interface RangeTest {
  /**
   * Running maximum of the test probabilities through this step.
   */
  adjusted_p_value: number;
  /**
   * Eliminated name, absent if the test stopped without rejection.
   */
  eliminated?: string | null;
  /**
   * Resampled upper-tail probability including a plus-one correction.
   */
  p_value: number;
  /**
   * Maximum absolute studentized paired loss difference.
   */
  statistic: number;
}
/**
 * Spatial and optional time taper. Self pairs always receive unit weight.
 */
export interface Conley {
  /**
   * Linear taper to zero at the cutoff. False uses an inclusive rectangular window.
   */
  bartlett: boolean;
  /**
   * One location per observation, in regression order.
   */
  coordinates: [number, number][];
  /**
   * Finite positive radius. Use kilometres with latitude and longitude.
   */
  cutoff: number;
  /**
   * Maximum lag L, with time weight 1 - lag/(L+1) inside the window.
   */
  max_lag?: number | null;
  /**
   * Distance convention and coordinate units.
   */
  metric: DistanceMetric;
  /**
   * Integer observation periods. Omit both time fields for purely spatial dependence.
   */
  periods?: number[] | null;
}
/**
 * Policy at the beginning of an interval and population entering that interval.
 */
export interface ContinuousDate {
  /**
   * Outward probability flow per unit time across all asset boundaries.
   */
  boundary_flux: number;
  /**
   * Aggregate net liquid plus illiquid wealth.
   */
  capital: number;
  /**
   * Probability on either upper truncation boundary.
   */
  ceiling_mass: number;
  /**
   * Wealth supplied less producer capital demand, absent at fixed prices.
   */
  clearing_error?: number | null;
  /**
   * Consumption flow by node.
   */
  consumption: number[];
  /**
   * Mean consumption flow.
   */
  consumption_mean: number;
  /**
   * Probability density with respect to the reported grid weights.
   */
  density: number[];
  /**
   * Liquid saving rates net of transfers and costs.
   */
  drift: number[];
  /**
   * Fraction at the liquid borrowing constraint.
   */
  hand_to_mouth: number;
  /**
   * Maximum absolute discrete Hamilton-Jacobi-Bellman residual.
   */
  hjb_error: number;
  /**
   * Marginal probabilities by income state.
   */
  income_mass: number[];
  /**
   * Number of policy evaluations.
   */
  iterations: number;
  /**
   * Maximum absolute forward equation residual on cell probabilities.
   */
  kfe_error: number;
  /**
   * Probability per node, distinct from density on irregular grids.
   */
  mass: number[];
  /**
   * Net real return before liquid holding costs.
   */
  rate: number;
  /**
   * Signed illiquid deposits by node, zero without a second asset.
   */
  transfers: number[];
  /**
   * Expected discounted lifetime utility by node.
   */
  value: number[];
  /**
   * Wage per labor efficiency unit.
   */
  wage: number;
}
/**
 * Upwind policies, invariant masses and flow diagnostics.
 */
export interface ContinuousFit {
  /**
   * Liquid holdings in ascending order.
   */
  assets: number[];
  /**
   * Illiquid holdings, a single zero for a one-asset problem.
   */
  illiquid_assets: number[];
  /**
   * Labor efficiencies in generator order.
   */
  income: number[];
  /**
   * Number of complete transition sweeps, zero for a stationary request.
   */
  iterations: number;
  /**
   * Response in chronological order, one record per requested interval.
   */
  path: ContinuousDate[];
  /**
   * Invariant allocation at baseline productivity.
   */
  stationary: ContinuousDate;
  /**
   * L1 distance of terminal mass from the baseline invariant law.
   */
  terminal_error: number;
  /**
   * Population immediately after the last interval.
   */
  terminal_mass: number[];
  /**
   * Product of finite-volume cell widths at each state.
   */
  weights: number[];
}
/**
 * Continuous-time preferences, asset grids, transition intensities and prices.
 */
export interface ContinuousSpec {
  /**
   * Increasing liquid grid in consumption units, first node is the borrowing limit.
   */
  assets: number[];
  /**
   * Maximum ceiling probability and terminal L1 mass discrepancy in (0, 0.1].
   */
  boundary_tolerance: number;
  /**
   * Positive instantaneous subjective discount rate.
   */
  discount: number;
  /**
   * Row generator with nonnegative off-diagonal intensities and zero row sums.
   */
  generator: number[][];
  /**
   * Optional second asset and costly transfer menu.
   */
  illiquid?: IlliquidGrid | null;
  /**
   * Positive labor efficiencies in generator order.
   */
  income: number[];
  /**
   * Fixed prices or endogenous wage and return.
   */
  market: ContinuousMarket;
  /**
   * Positive limit per policy iteration, root and transition solve.
   */
  max_iterations: number;
  /**
   * Temporary positive productivity multipliers by interval under production.
   * Beyond the last interval productivity returns to its stationary level.
   */
  shocks?: number[];
  /**
   * Positive interval length in time units.
   */
  step: number;
  /**
   * Absolute equation and market tolerance in [1e-14, 1e-4].
   */
  tolerance: number;
}
/**
 * Illiquid holdings pay their return as liquid dividends.
 */
export interface IlliquidGrid {
  /**
   * Increasing holdings starting at zero with at least two nodes.
   */
  assets: number[];
  /**
   * Nonnegative coefficient on half the squared transfer rate in liquid costs.
   */
  cost: number;
  /**
   * Nonnegative liquid holding cost per unit of positive assets per time unit.
   */
  liquidity_fee: number;
  /**
   * Increasing menu of transfer rates from liquid to illiquid wealth,
   * including withdrawal, inaction and deposit.
   */
  transfers: number[];
}
/**
 * Filtered and full-sample smoothed trend and cycle in level units for every period, with Gaussian log likelihood conditional on the supplied prior and parameters. Observations are the exact sum of the two states.
 */
export interface CorrelatedComponentsFit {
  /**
   * Cycle in level units conditional on observations through the same date.
   */
  filtered_cycle: number[];
  /**
   * Trend in level units conditional on observations through the same date.
   */
  filtered_trend: number[];
  /**
   * Conditional Gaussian log likelihood, including the first observation.
   */
  log_likelihood: number;
  /**
   * All observation dates in chronological order.
   */
  periods: number[];
  /**
   * Full-sample smoothed cycle in level units.
   */
  smoothed_cycle: number[];
  /**
   * Full-sample smoothed trend in level units.
   */
  smoothed_trend: number[];
}
/**
 * Filter and smooth correlated permanent and transitory components of a level series.
 */
export interface CorrelatedComponentsSpec {
  /**
   * Stable cycle coefficients on the previous one and two periods, in that order.
   *
   * @minItems 2
   * @maxItems 2
   */
  ar: [number, number];
  /**
   * Contemporaneous shock correlation strictly between −1 and 1.
   */
  correlation: number;
  /**
   * Positive per-period standard deviation of cycle shocks in level units.
   */
  cycle_sd: number;
  /**
   * Expected per-period change of the permanent level.
   */
  drift: number;
  /**
   * Prior covariance in the same order, row-major 3 × 3 in squared level units.
   *
   * @minItems 9
   * @maxItems 9
   */
  initial_covariance: [number, number, number, number, number, number, number, number, number];
  /**
   * Prior means of trend, cycle and lagged cycle at the first date in level units.
   *
   * @minItems 3
   * @maxItems 3
   */
  initial_mean: [number, number, number];
  /**
   * Consecutive integer dates, or zero-based positions when omitted.
   */
  periods?: number[] | null;
  /**
   * Positive per-period standard deviation of trend shocks in level units.
   */
  trend_sd: number;
  /**
   * Observed sum of trend and cycle in chronological order, without measurement error.
   */
  y: number[];
}
/**
 * Pair counts, autocorrelations, serial-dependence test and long-run covariance.
 */
export interface CorrelogramFit {
  /**
   * Primary autocovariances divided by the lag-zero value.
   */
  acf: number[];
  /**
   * Primary series lag products divided by N, starting at lag zero.
   */
  autocovariance: number[];
  /**
   * HAC bandwidth in periods. Zero uses only contemporaneous products.
   */
  bandwidth: number;
  /**
   * Correlation of `y[t]` with `other[t − h]` for h from −max_lag to
   * +max_lag, absent when no second series was supplied.
   */
  cross_correlation?: number[] | null;
  /**
   * Whether sample means were removed before computing lag products.
   */
  demean: boolean;
  /**
   * Nominal chi-squared degrees of freedom, equal to max_lag minus fit_df.
   */
  df: number;
  /**
   * Weight function used for the long-run covariance.
   */
  kernel: HacKernel;
  /**
   * Ljung–Box statistic for zero autocorrelation through the requested lag.
   * Unavailable for a series with calendar gaps.
   */
  ljung_box?: number | null;
  /**
   * Symmetric HAC matrix in series order (primary, then optional second).
   * Uses divisor N, no prewhitening and no small-sample correction.
   */
  long_run_covariance: number[][];
  /**
   * Number N of observed dates, the common divisor of all lag moments.
   */
  n_obs: number;
  /**
   * Upper-tail chi-squared probability, absent when the test is unavailable.
   */
  p_value?: number | null;
  /**
   * Yule–Walker partial correlations, starting with one at lag zero.
   */
  pacf: number[];
  /**
   * Exact calendar pairs at lags zero through the requested order.
   */
  pair_counts: number[];
  /**
   * Reason for an unavailable test, absent for consecutive observations.
   */
  unavailable?: string | null;
}
/**
 * Period alignment, dependence lags and long-run covariance options.
 */
export interface CorrelogramSpec {
  /**
   * HAC bandwidth from zero through N − 1, independent of `max_lag`.
   * Positive b sets scale b + 1, with unbounded support for quadratic spectral only.
   */
  bandwidth: number;
  /**
   * Subtract each series' full-sample mean. False assumes known zero means.
   */
  demean: boolean;
  /**
   * Number of fitted parameters subtracted from the Ljung–Box order.
   * Must be strictly smaller than `max_lag`.
   */
  fit_df: number;
  /**
   * Symmetric lag window for the long-run covariance estimate.
   */
  kernel: HacKernel;
  /**
   * Largest reported positive lag and Ljung–Box order, from one through N − 1.
   */
  max_lag: number;
  /**
   * Optional finite second series aligned row for row with the primary one.
   */
  other?: number[] | null;
  /**
   * Unique signed integer dates in input order. Omit for consecutive rows.
   */
  periods?: number[] | null;
}
/**
 * Coefficients, rate ratios and average count derivatives in slope order, fitted counts, robust and model covariance, log likelihood and a one-sided overdispersion test. NB2 reports quadratic variance coefficient alpha.
 */
export interface CountFit {
  /**
   * NB2 quadratic variance coefficient, absent for Poisson.
   */
  alpha?: number | null;
  /**
   * Log-rate coefficients in name order.
   */
  coefficients: number[];
  /**
   * Model-based covariance for the coefficients.
   */
  covariance: number[][];
  /**
   * Overdispersion test, absent if the Poisson auxiliary variance is zero.
   */
  dispersion?: DispersionTest | null;
  /**
   * Mean derivative of fitted counts in slope order.
   */
  effects: number[];
  /**
   * Expected counts at the supplied exposure and offset, in row order.
   */
  fitted: number[];
  /**
   * Accepted steps including the initial Poisson fit for NB2.
   */
  iterations: number;
  /**
   * Total log likelihood including factorial terms.
   */
  log_likelihood: number;
  /**
   * Fitted count distribution.
   */
  model: CountModel;
  /**
   * Intercept and slope labels.
   */
  names: string[];
  /**
   * Rate multipliers for a one-unit increase in each slope regressor.
   */
  rate_ratios: number[];
  /**
   * Independent-row HC0 sandwich covariance for the coefficients.
   */
  robust_covariance: number[][];
}
/**
 * One-sided test of a Poisson variance against NB2 overdispersion.
 */
export interface DispersionTest {
  /**
   * Upper-tail standard normal probability or boundary mixture probability for NB2.
   */
  p_value: number;
  /**
   * Cameron–Trivedi auxiliary z for Poisson or twice the likelihood gain for NB2.
   */
  statistic: number;
}
/**
 * Estimate a log-link Poisson quasi-likelihood or NB2 count regression.
 */
export interface CountSpec {
  /**
   * Positive exposure times or sizes, default one, entering in logs.
   */
  exposure?: number[] | null;
  /**
   * Working distribution for the count response.
   */
  model: CountModel;
  /**
   * Unique slope labels in design order.
   */
  names: string[];
  /**
   * Known additive log offsets in observation order, default zero.
   */
  offset?: number[] | null;
  /**
   * One row per count, excluding the automatic intercept.
   */
  x: number[][];
  /**
   * Nonnegative integral event counts with at least one positive value.
   */
  y: number[];
}
/**
 * Policy shifts, paths, implementation errors and optional risk and model-bank results.
 */
export interface CounterfactualFit {
  /**
   * Zero-based binding floor indices.
   */
  active_lower: number[];
  /**
   * Zero-based binding cap indices.
   */
  active_upper: number[];
  /**
   * Model-selection diagnostics.
   */
  bank?: BankFit | null;
  /**
   * Expected loss without the intervention.
   */
  baseline_loss: number;
  /**
   * Row block dates in caller order.
   */
  dates: number[];
  /**
   * As-of decision date.
   */
  decision: number;
  /**
   * Signed equation discrepancies, stacked by posterior support point.
   */
  errors: number[];
  /**
   * Whether all requested target equations are attained to numerical tolerance.
   */
  exact: boolean;
  /**
   * Column order.
   */
  instruments: string[];
  /**
   * Expected quadratic loss under the chosen intervention.
   */
  loss: number;
  /**
   * Lower endpoint of the conditional path for the signed response box.
   */
  lower?: number[] | null;
  /**
   * Wold second moments and forecast information diagnostics.
   */
  moments?: PolicyMoments | null;
  /**
   * Outcome order per date.
   */
  outcomes: string[];
  /**
   * Probability-weighted counterfactual path.
   */
  path: number[];
  /**
   * Subsequent policy decisions.
   */
  plans: PolicyPlan[];
  /**
   * Numerical rank of the weighted implementation matrix.
   */
  rank: number;
  /**
   * Reference unit responses after any anticipation transformation.
   */
  responses: number[][];
  /**
   * Optimal, rule-implied or conditionally fixed instrument shifts.
   */
  shifts: number[];
  /**
   * Maximum residual of the supplied direction menu against the reference span.
   */
  spanning_error?: number | null;
  /**
   * Parameter and model uncertainty, if evaluated.
   */
  uncertainty?: ProjectionRisk | null;
  /**
   * Shift units per column.
   */
  units: string[];
  /**
   * Corresponding upper endpoint.
   */
  upper?: number[] | null;
  /**
   * Latest input vintage.
   */
  vintage: number;
}
/**
 * Finite-horizon Wold second moments integrated over paired posterior draws.
 */
export interface PolicyMoments {
  /**
   * Unconditional baseline covariance truncated at the last horizon.
   */
  baseline: number[][];
  /**
   * Counterfactual covariance at the same truncation.
   */
  covariance: number[][];
  /**
   * Posterior-mean historical and conditional deviations, if supplied.
   */
  history?: PolicyHistory | null;
  /**
   * Maximum residual when projecting required shifts on available forecast signals.
   */
  sufficiency_error?: number | null;
}
/**
 * Conditional convolution of recorded innovations with the fitted Wold responses.
 */
export interface PolicyHistory {
  /**
   * Baseline deviations by date then outcome.
   */
  baseline: number[][];
  /**
   * Alternative deviations by date then outcome.
   */
  path: number[][];
}
/**
 * Dated plan update, relative to the previous announced shifts.
 */
export interface PolicyPlan {
  /**
   * Whether no announced choice changed at numerical precision.
   */
  consistent: boolean;
  /**
   * Reoptimization period.
   */
  decision: number;
  /**
   * Updated path including realized outcomes.
   */
  path: number[];
  /**
   * Changes since the last decision, by policy direction.
   */
  revision: number[];
  /**
   * New policy vector, retaining already implemented shifts.
   */
  shifts: number[];
  /**
   * Information vintage at this decision.
   */
  vintage: number;
}
/**
 * Weighted posterior dispersion at the common policy choice.
 */
export interface ProjectionRisk {
  /**
   * Optimal shifts if each posterior support point were known.
   */
  conditional_shifts: number[][];
  /**
   * Between-economy variance of the conditional mean outcome path.
   */
  model_variance: number[];
  /**
   * Expected within-economy variance of outcomes.
   */
  parameter_variance: number[];
  /**
   * Expected squared loss at the common choice minus expected conditional minimum loss.
   */
  regret: number;
}
/**
 * Decision date, information vintage, dated response matrices, constraints and rule losses.
 */
export interface CounterfactualSpec {
  /**
   * Finite-support alternatives in place of ordinary posterior draws.
   */
  bank?: ModelBank | null;
  /**
   * Forecast under the old rule, date by outcome, in levels or deviations.
   */
  baseline: number[];
  /**
   * Comparison policy directions to test against the response span, in path rows.
   */
  comparison?: number[][] | null;
  /**
   * Permutation of the consecutive forecast periods beginning at decision + 1.
   */
  dates: number[];
  /**
   * Last observed period, on an integer grid.
   */
  decision: number;
  /**
   * Optional posterior response draws, paired with forecasts or using the fixed baseline.
   */
  draws?: PolicyDraw[];
  /**
   * Implementation periods in instrument order, default the first forecast date.
   */
  implementation?: number[] | null;
  /**
   * Anticipation operators for a full date-by-date news menu.
   */
  information?: PolicyInformation | null;
  /**
   * Unique labels for the policy directions (including news tenor if applicable).
   */
  instruments: string[];
  /**
   * Response confidence endpoints for sign-aware propagation of the chosen shifts.
   */
  interval?: ShockInterval | null;
  /**
   * Discounted quadratic objective. Default sum of squared outcome levels.
   */
  loss?: PolicyLoss | null;
  /**
   * Instrument floors in the stated units. Omit for no lower bounds.
   */
  lower?: number[] | null;
  /**
   * Outcome labels, in the same order at every date.
   */
  outcomes: string[];
  /**
   * Unit responses, one column per instrument. Omit when supplying a fitted source.
   */
  responses?: number[][];
  /**
   * Later decisions on the original dated menu, in chronological order.
   */
  revisions?: PolicyRevision[];
  /**
   * Alternative rule. Omit to minimize expected loss.
   */
  rule?: PolicyRule | null;
  /**
   * Model or empirical adapter in place of explicit responses.
   */
  source?: PolicySource | null;
  /**
   * Physical unit of a unit shift in each instrument.
   */
  units: string[];
  /**
   * Instrument caps. Identical floors and caps impose fixed choices.
   */
  upper?: number[] | null;
  /**
   * Latest information period, at most the decision date.
   */
  vintage: number;
  /**
   * Innovation histories, second moments and observable forecast information.
   */
  wold?: WoldSpec | null;
}
/**
 * Restricted minimum-distance estimation against stacked empirical responses.
 */
export interface ModelBank {
  /**
   * Positive horizon distance at which triangular tapering reaches zero.
   */
  bandwidth: number;
  /**
   * Empirical covariance of the stacked estimates, before taper and ridge.
   */
  covariance?: number[][];
  /**
   * Permitted instrument columns of the shock loading. Excluded entries are fixed at zero.
   */
  loading_columns: number[];
  /**
   * Candidate economies in reporting order.
   */
  models: BankModel[];
  /**
   * Nonnegative diagonal covariance addition in squared response units.
   */
  ridge: number;
  /**
   * Unique zero-based outcome-path rows in the empirical target.
   */
  rows: number[];
  /**
   * Number of reproducible posterior support samples to return.
   */
  samples: number;
  /**
   * PCG seed. Exact integration of posterior moments is independent of this seed.
   */
  seed: number;
  /**
   * Stacked estimated responses to one identified unit shock.
   */
  target: number[];
  /**
   * Optional paired empirical target draws in place of a supplied covariance.
   */
  target_draws?: number[][] | null;
}
/**
 * Transform anticipation by discounting fake news then delaying information updates.
 */
export interface PolicyInformation {
  /**
   * Weight on an additional period of anticipation in `[0, 1]`.
   */
  cognition: number;
  /**
   * Probability of retaining old expectations in `[0, 1]`.
   */
  sticky: number;
}
/**
 * Rectangular uncertainty set for the unit responses.
 */
export interface ShockInterval {
  /**
   * Lower response endpoints, dated outcome by instrument.
   */
  lower: number[][];
  /**
   * Upper response endpoints in the same units and order.
   */
  upper: number[][];
}
/**
 * Quadratic loss applied to dated deviations from a fixed target.
 */
export interface PolicyLoss {
  /**
   * Per-period discount in (0,1], applied from the first date.
   */
  discount: number;
  /**
   * Date-by-outcome target path. Defaults to zero.
   */
  target?: number[] | null;
  /**
   * Symmetric positive semidefinite weight matrix on dated outcomes. Default identity.
   */
  weights?: number[][] | null;
}
/**
 * Reoptimization on the original calendar, holding implemented choices fixed.
 */
export interface PolicyRevision {
  /**
   * Updated forecast net of these interventions. Elapsed observations are fixed.
   */
  baseline: number[];
  /**
   * Original forecast dates in original order, including elapsed dates.
   */
  dates: number[];
  /**
   * Next decision date before the final forecast.
   */
  decision: number;
  /**
   * Updated causal responses. Elapsed rows are held fixed by the kernel.
   */
  responses: number[][];
  /**
   * Latest admissible input vintage for this revision.
   */
  vintage: number;
}
/**
 * Policy equations A y + D u = b, with optional exact enforcement.
 */
export interface PolicyRule {
  /**
   * Direct effects of choices on equations. Defaults to zero.
   */
  direct?: number[][] | null;
  /**
   * Reject a nonzero residual instead of reporting the nearest attainable path.
   */
  exact: boolean;
  /**
   * Equation rows by dated outcome columns.
   */
  outcomes: number[][];
  /**
   * Equation right-hand sides.
   */
  rhs: number[];
}
/**
 * Policy of all variables in deviations from the reported steady state.
 * The transition multiplies the previous deviation and impact multiplies
 * the current innovation. Neither matrix is emitted for a nonunique graph.
 */
export interface PolicyFit {
  /**
   * n by n propagation of anticipated future deviations, row-major.
   */
  anticipation?: number[] | null;
  /**
   * Numerical normal-rank deficit for a singular pencil, indicating coincident zeros.
   */
  coincident_zero: number;
  /**
   * Whether all lagged states and innovation directions are admissible.
   */
  exists: boolean;
  /**
   * Rank of the forecast-error coefficients in the explosive restrictions.
   */
  expectational_rank: number;
  /**
   * Unique n by k impact on the declared innovations, row-major.
   */
  impact?: number[] | null;
  /**
   * Number of roots at infinity, distinct from zero-over-zero pairs.
   */
  infinite: number;
  /**
   * Steady-state levels in model units.
   */
  levels: number[];
  /**
   * Chosen graph construction.
   */
  method: PolicyMethod;
  /**
   * Number of roots within the requested sensitivity band.
   */
  near_boundary: number;
  /**
   * Numerical rank of the admissible subspace projected onto lagged states.
   */
  rank: number;
  /**
   * Dimension of the solved companion pencil, including lifted lags.
   */
  reduced_order: number;
  /**
   * Maximum normalized transition and innovation equation discrepancy.
   */
  residual?: number | null;
  /**
   * Ordered generalized roots, empty for a singular pencil.
   */
  roots: PolicyRoot[];
  /**
   * Maximum normalized backward error of the generalized Schur pair.
   */
  schur_residual?: number | null;
  /**
   * Innovation axis for impact columns, in declaration order.
   */
  shocks: string[];
  /**
   * Number of finite roots strictly inside the unit disk.
   */
  stable: number;
  /**
   * Real orthogonal projector onto admissible right coordinates, row-major.
   * Axes are the lifted lags followed by current variables. Unreduced
   * systems append unused lags after the requested states.
   */
  stable_projector?: number[] | null;
  /**
   * Zero-based model indices of lagged variables in the requested order.
   */
  states: number[];
  /**
   * Whether a unique policy has all its roots strictly inside the unit disk.
   */
  stationary: boolean;
  /**
   * Classification of the generalized eigenvalue and rank conditions.
   */
  status: PolicyStatus;
  /**
   * Unique n by n transition on deviations, row-major, including zero lag columns.
   */
  transition?: number[] | null;
  /**
   * Whether the equilibrium graph is uniquely pinned down.
   */
  unique: boolean;
  /**
   * Numerically unit-modulus roots retained for marginal solutions.
   */
  unit: number;
  /**
   * Number of finite roots strictly outside the unit disk.
   */
  unstable: number;
  /**
   * Variable axis for levels, transition rows and columns, and impact rows.
   */
  variables: string[];
}
/**
 * Generalized root of the transition pencil, listed in stable-first order.
 */
export interface PolicyRoot {
  /**
   * Signed imaginary part, absent at infinity.
   */
  imaginary?: number | null;
  /**
   * Absolute value per model period, absent at infinity.
   */
  modulus?: number | null;
  /**
   * Real part, absent at infinity.
   */
  real?: number | null;
}
/**
 * Household policies are indexed first by income and then by increasing assets.
 */
export interface HouseholdFit {
  /**
   * Aggregate end-of-period assets.
   */
  assets: number;
  /**
   * Capital in a production economy, otherwise zero.
   */
  capital: number;
  /**
   * Signed stationary asset-market residual if clearing was requested.
   */
  clearing_error?: number | null;
  /**
   * Aggregate consumption.
   */
  consumption: number;
  /**
   * Stationary consumption policy.
   */
  consumption_policy: number[][];
  /**
   * Invariant probability mass by income and asset node.
   */
  distribution: number[][];
  /**
   * L1 distance from one undamped histogram step.
   */
  distribution_error: number;
  /**
   * Histogram iterations on the final grid at the reported rate.
   */
  distribution_iterations: number;
  /**
   * Optional second-order directional expansion.
   */
  expansion?: HouseholdExpansion | null;
  /**
   * Final asset grid.
   */
  grid: number[];
  /**
   * Partial household derivatives in requested order.
   */
  jacobians: HouseholdJacobian[];
  /**
   * Labour market outcomes if search was requested.
   */
  jobs?: HouseholdJobs | null;
  /**
   * Absolute deviation of total probability from one.
   */
  mass_error: number;
  /**
   * Perfect-foresight transition from the stationary distribution.
   */
  path: HouseholdPeriod[];
  /**
   * Supremum consumption-policy update at convergence.
   */
  policy_error: number;
  /**
   * Number of endogenous-grid iterations on the final grid at the reported rate.
   */
  policy_iterations: number;
  /**
   * Net decimal real return.
   */
  rate: number;
  /**
   * Ordered refinement history including the initial grid.
   */
  refinement: HouseholdGrid[];
  /**
   * Stationary asset choices.
   */
  savings: number[][];
  /**
   * Invariant probability mass by income state.
   */
  state_mass: number[];
  /**
   * Current-to-next income probabilities at stationarity.
   */
  transition: number[][];
  /**
   * Real wage or income multiplier.
   */
  wage: number;
}
/**
 * Local directional expansion in multiples of the supplied sequence of news.
 */
export interface HouseholdExpansion {
  /**
   * First derivative of end-of-period assets.
   */
  assets_linear: number[];
  /**
   * Half the second derivative of end-of-period assets.
   */
  assets_quadratic: number[];
  /**
   * First derivative of consumption with respect to path scale.
   */
  consumption_linear: number[];
  /**
   * Half the second derivative of consumption.
   */
  consumption_quadratic: number[];
}
/**
 * Fake-news response matrices in levels, each row an outcome date, each column an input date.
 */
export interface HouseholdJacobian {
  /**
   * Aggregate end-of-period saving derivatives.
   */
  assets: number[][];
  /**
   * Aggregate consumption derivatives.
   */
  consumption: number[][];
  /**
   * Additive perturbation differentiated around the stationary path.
   */
  input: HouseholdInput;
}
/**
 * Job-market quantities. Separations and matches affect next period's employment.
 */
export interface HouseholdJobs {
  /**
   * Real cost per vacancy implied by baseline free entry.
   */
  cost: number;
  /**
   * Absolute free-entry error for active vacancies, or positive profit at a corner.
   */
  entry_error: number;
  /**
   * Probability of filling a vacancy.
   */
  filling: number;
  /**
   * Probability of finding employment.
   */
  finding: number;
  /**
   * Hires per person.
   */
  hires: number;
  /**
   * Separations per person.
   */
  separations: number;
  /**
   * Unemployed population fraction before hiring.
   */
  unemployment: number;
  /**
   * Posted vacancies per person.
   */
  vacancies: number;
  /**
   * Value of a filled job.
   */
  value: number;
  /**
   * Wage at the current match productivity.
   */
  wage: number;
}
/**
 * Aggregate quantities at one date.
 */
export interface HouseholdPeriod {
  /**
   * End-of-period assets.
   */
  assets: number;
  /**
   * Newly installed capital. Zero in an endowment economy.
   */
  capital: number;
  /**
   * End-of-period asset excess, present only in equilibrium mode.
   */
  clearing_error?: number | null;
  /**
   * Current consumption.
   */
  consumption: number;
  /**
   * Search outcomes when enabled.
   */
  jobs?: HouseholdJobs | null;
  /**
   * Net return on newly chosen assets, payable one period later even on the last path date.
   */
  next_rate: number;
  /**
   * Net decimal rate paid on inherited assets.
   */
  rate: number;
  /**
   * Absolute error in the aggregate household budget.
   */
  resource_error: number;
  /**
   * Current mass by employment or income state.
   */
  state_mass: number[];
  /**
   * Current wage or endowment multiplier.
   */
  wage: number;
}
/**
 * One stationary solution before or after midpoint refinement.
 */
export interface HouseholdGrid {
  /**
   * Aggregate asset holdings.
   */
  assets: number;
  /**
   * Aggregate consumption.
   */
  consumption: number;
  /**
   * Maximum relative Euler inequality violation at nodes.
   */
  euler_error: number;
  /**
   * Population at the borrowing constraint.
   */
  lower_mass: number;
  /**
   * Maximum relative Euler inequality violation at interval midpoints.
   */
  midpoint_error: number;
  /**
   * Asset nodes per income state.
   */
  nodes: number;
  /**
   * Absolute error in stationary aggregate resources.
   */
  resource_error: number;
  /**
   * Population at the upper asset bound.
   */
  upper_mass: number;
}
/**
 * Local or issuer fixed-effects responses in requested horizon order, false state before true.
 */
export interface ProjectionFit {
  /**
   * Reason requested simultaneous bands could not be estimated on common origins.
   */
  band_unavailable?: string | null;
  /**
   * Common maximum-statistic critical value, absent without supported joint inference.
   */
  critical_value?: number | null;
  /**
   * True when estimating one endogenous shock with one excluded instrument.
   */
  instrumented: boolean;
  /**
   * Responses with their own dated estimation samples.
   */
  responses: ProjectionResponse[];
  /**
   * Analysis settings, including any external identification assumption.
   */
  spec: ProjectionSpec;
}
/**
 * One response conditional on a horizon and optional pre-shock state.
 */
export interface ProjectionResponse {
  /**
   * Two-sided HAC Anderson–Rubin p-value for a zero response in the IV design.
   */
  ar_p_value?: number | null;
  /**
   * Effective Bartlett lag in periods.
   */
  bandwidth: number;
  /**
   * Distinct retained shock dates.
   */
  dates: number;
  /**
   * Slope in outcome units per shock unit, if the design supports it.
   */
  effect?: number | null;
  /**
   * HAC Wald statistic for a zero first-stage instrument slope in the IV design.
   */
  first_stage_wald?: number | null;
  /**
   * Periods from shock date to end of the response.
   */
  horizon: number;
  /**
   * Asymptotic normal interval for this response.
   */
  pointwise?: ProjectionBand | null;
  /**
   * Zero-based shock-row indices retained after lag, lead and fixed-effect exclusions.
   */
  rows: number[];
  /**
   * Joint band over all requested states and horizons if all are supported.
   */
  simultaneous?: ProjectionBand | null;
  /**
   * State at the previous period, or absent if the model is pooled across states.
   */
  state?: boolean | null;
  /**
   * Date-summed HAC standard error, absent when deleting a date loses identification,
   * influence is unresolved or the first stage is weak.
   */
  std_error?: number | null;
  /**
   * Reason for a missing estimate or suppressed uncertainty.
   */
  unavailable?: string | null;
}
/**
 * Horizon grid, conditioning and uncertainty for a local projection.
 */
export interface ProjectionSpec {
  /**
   * Minimum Bartlett HAC lag. Each horizon h uses at least h to cover possible overlap.
   */
  bandwidth: number;
  /**
   * Circular blocks of calendar dates for simultaneous bands. Use more than the largest
   * horizon and at most half the date range as the block length.
   */
  bootstrap?: ForecastBootstrap | null;
  /**
   * Sum outcomes from the shock through each horizon inclusive. False uses only the endpoint.
   */
  cumulative: boolean;
  /**
   * Unique nonnegative horizons in calendar periods. Zero includes impact.
   */
  horizons: number[];
  /**
   * Caller-supplied justification for external identification. Omit for associations.
   */
  identification?: string | null;
  /**
   * Number of consecutive past periods of the outcome and shock to control for.
   */
  lags: number;
  /**
   * Central coverage of pointwise and optional simultaneous intervals, strictly in (0, 1).
   */
  level: number;
}
/**
 * Linear Wold analysis of deviations, before and after reoptimizing each innovation.
 */
export interface WoldSpec {
  /**
   * Positive-mass draws of impulses, innovation covariances and policy responses.
   */
  draws: WoldDraw[];
  /**
   * Chronological realized innovations, optionally including future conditional shocks.
   */
  history?: number[][] | null;
  /**
   * Shock combinations visible in the forecast, one row per signal.
   */
  signals?: number[][] | null;
}
/**
 * Innovation responses and contemporaneous covariance under one posterior draw.
 */
export interface WoldDraw {
  /**
   * Positive semidefinite innovation covariance in the same shock order.
   */
  covariance: number[][];
  /**
   * Baseline response path per innovation, starting at impact.
   */
  impulses: number[][];
  /**
   * Matched unit policy responses. Omit for the reference matrix.
   */
  responses?: number[][] | null;
  /**
   * Unnormalized positive probability mass.
   */
  weight: number;
}
/**
 * Information passed by reference to a fit-local covariance estimator.
 */
export interface CovarianceInput {
  /**
   * Group labels by dimension then observation, unchanged from the specification.
   */
  groups: string[][];
  /**
   * Number of complete input observations.
   */
  n_obs: number;
  /**
   * Coefficient labels in estimation order, including any intercept first.
   */
  names: string[];
  /**
   * Full design rank and width of each score row.
   */
  rank: number;
  /**
   * Number of observations less fitted rank.
   */
  residual_df: number;
  /**
   * Absolute numerical resolution bounds on the matching score entries.
   */
  score_bounds: number[][];
  /**
   * Observation-by-coefficient influence rows in coefficient units.
   * Each row already includes analytic weights and the inverse normal matrix.
   * Sum outer products directly to recover HC0 without any further scaling.
   */
  scores: number[][];
  /**
   * Original inverse-variance weights, explicitly one per row for OLS.
   */
  weights: number[];
}
/**
 * Sampling covariance returned by a custom estimator.
 */
export interface CovarianceOutput {
  /**
   * Finite, symmetric positive semidefinite matrix in product coefficient units.
   */
  matrix: number[][];
  /**
   * Both axes in exactly the coefficient order supplied to the callback.
   */
  names: string[];
}
/**
 * Coefficients and residuals, callback context, validated named covariance estimate and standard errors in coefficient units.
 */
export interface CustomCovarianceFit {
  /**
   * Coefficients in the order of the callback labels.
   */
  coefficients: number[];
  /**
   * Input to the single callback invocation.
   */
  context: CovarianceInput;
  /**
   * Unmodified covariance supplied by the estimator.
   */
  estimate: CovarianceOutput;
  /**
   * Raw unweighted residuals in original row order and response units.
   */
  residuals: number[];
  /**
   * Square roots of the covariance diagonal in coefficient units.
   */
  std_errors: number[];
}
/**
 * Fit weighted least squares with a synchronous coefficient covariance callback.
 */
export interface CustomCovarianceSpec {
  /**
   * Optional grouping dimensions, each containing one nonblank string ID per observation.
   */
  groups?: string[][];
  /**
   * Estimate a constant before the slopes.
   */
  intercept: boolean;
  /**
   * Unique nonblank slope names in column order.
   */
  names: string[];
  /**
   * Positive finite analytic inverse-variance weights. Omit for unit weights.
   */
  weights?: number[] | null;
  /**
   * One finite row per observation, excluding the constant.
   */
  x: number[][];
  /**
   * Finite outcomes in row order.
   */
  y: number[];
}
/**
 * Validated data and its file-specific provenance.
 */
export interface DatasetData {
  /**
   * Checked national accounts for the two-sector example.
   */
  accounts?: IoSpec | null;
  /**
   * One row of ordered axis labels per observation.
   */
  axes: string[][];
  /**
   * Declared file licence.
   */
  licence: string;
  /**
   * Caller-declared usage rights.
   */
  permitted_uses: string;
  /**
   * True only for non-synthetic files matching an independent catalogue pin.
   */
  reference_match: boolean;
  /**
   * Verified SHA-256 of the exact supplied CSV, including line endings.
   */
  sha256: string;
  /**
   * Number of bytes covered by the digest.
   */
  size: number;
  /**
   * Original source declaration supplied by the caller.
   */
  source: string;
  /**
   * Distinguishes synthetic demonstrations from user-supplied observations.
   */
  synthetic: boolean;
  /**
   * Row-major numerical observations. Blank cells remain absent.
   */
  values: (number | null)[][];
  /**
   * Ordered variable definitions, including caller-supplied selections.
   */
  variables: DatasetVariable[];
}
/**
 * Description of one numeric column in normalized file order.
 */
export interface DatasetVariable {
  /**
   * FRED originating agency identifier. Omit for other sources.
   */
  agency?: string | null;
  /**
   * Exact case-sensitive CSV heading.
   */
  label: string;
  /**
   * Representation in the file. For FRED use the single recommended code 1–7.
   * Codes are retained for later analysis and never applied on load.
   */
  transformation: string;
  /**
   * Measurement unit before any optional stationarity transformation.
   */
  unit: string;
}
/**
 * Source record and normalized extraction contract for one edition.
 */
export interface DatasetEntry {
  /**
   * Independent study citation or attribution.
   */
  attribution: string;
  /**
   * Ordered CSV key fields after key and vintage, before measurements.
   */
  axes: string[];
  /**
   * Whether this release is included with the software.
   */
  bundled: boolean;
  /**
   * Numeric fields per row excluding axes and release identifiers.
   */
  columns: number;
  /**
   * Number of entity blocks for panels, one for a single series, absent otherwise.
   */
  entities?: number | null;
  /**
   * First calendar month or quarter, one for annual data.
   */
  first_subperiod?: number | null;
  /**
   * First calendar year, absent for non-temporal records.
   */
  first_year?: number | null;
  /**
   * Time interval or independent observation layout.
   */
  frequency: DatasetFrequency;
  /**
   * Limitations on matching the reference sample.
   */
  gap: string;
  /**
   * Stable dataset name.
   */
  key: DatasetKey;
  /**
   * Terms or unresolved licence status of the source.
   */
  licence: string;
  /**
   * Use conditions for the underlying material.
   */
  permitted_uses: string;
  /**
   * Original publisher or custodian.
   */
  provider: string;
  /**
   * Acquisition and normalization instructions.
   */
  retrieval: string;
  /**
   * Expected observation count across all entities.
   */
  rows: number;
  /**
   * Population and series selection.
   */
  selection: string;
  /**
   * SHA-256 of the independently normalized reference CSV, when available.
   * This does not imply that the observations are distributed.
   */
  sha256?: string | null;
  /**
   * Provider or codebook page. The loader does not open this URL.
   */
  url: string;
  /**
   * Fixed column descriptions. For FRED and PWT the source-specific
   * selection and codebook must accompany the pinned file.
   */
  variables: DatasetVariable[];
  /**
   * Release, archive vintage or publication year for a historical extract.
   */
  vintage: string;
}
/**
 * Caller-owned CSV and independent pin for one normalized release.
 */
export interface DatasetFile {
  /**
   * Complete unquoted UTF-8 CSV bytes, up to 16 MiB. Each row starts
   * with key and vintage followed by axis labels and numeric fields.
   */
  bytes: number[];
  /**
   * Rights or licence statement applicable to the supplied file.
   */
  licence: string;
  /**
   * Uses the caller is authorized to make of the file.
   */
  permitted_uses: string;
  /**
   * Independently supplied lowercase hexadecimal SHA-256 of those exact bytes.
   */
  sha256: string;
  /**
   * Source identifier, including release and extraction details when applicable.
   */
  source: string;
  /**
   * True for invented observations, including demonstration files.
   */
  synthetic: boolean;
  /**
   * Exact ordered codebook required for FRED and PWT. Omit for fixed layouts.
   */
  variables?: DatasetVariable[];
}
/**
 * Source entries and verified data with ordered axes, measurements and provenance.
 */
export interface DatasetFit {
  /**
   * All requested records, or just the loaded release.
   */
  catalogue: DatasetEntry[];
  /**
   * Present only after verifying and decoding a supplied file.
   */
  data?: DatasetData | null;
}
/**
 * Offline economic data catalogue filter and optional pinned extract.
 */
export interface DatasetSpec {
  /**
   * Supply only with both key and vintage. Omit to browse metadata.
   */
  file?: DatasetFile | null;
  /**
   * Omit to list all thirteen examples in inventory order.
   */
  key?: DatasetKey | null;
  /**
   * Exact release identifier. Requires a key.
   */
  vintage?: string | null;
}
/**
 * Equally weighted mean across valid dates and a pointwise test of zero.
 */
export interface DateMean {
  /**
   * Highest lag in decision periods, regardless of any gaps in the sample.
   */
  bandwidth: number;
  /**
   * Maximum count of mutually nonoverlapping windows on retained dates.
   */
  disjoint_windows: number;
  /**
   * Mean divided by sample deviation without annualization, when resolved.
   */
  information_ratio?: number | null;
  /**
   * Kernel used to weight calendar lag products of date-level summaries.
   */
  kernel: HacKernel;
  /**
   * Lower pointwise confidence bound in mean units.
   */
  lower?: number | null;
  /**
   * Mean in the original units, absent if there were no valid dates.
   */
  mean?: number | null;
  /**
   * Count of decision dates with a valid estimate.
   */
  n_dates: number;
  /**
   * Two-sided probability under the reported reference distribution.
   */
  p_value?: number | null;
  /**
   * Approximate Student degrees of freedom for automatic Parzen inference.
   * Absent for direct Bartlett studies and unsupported date panels.
   */
  reference_df?: number | null;
  /**
   * Mean divided by HAC standard error, when supported.
   */
  statistic?: number | null;
  /**
   * Sample standard deviation over dates, absent with fewer than two.
   */
  std_dev?: number | null;
  /**
   * Calendar HAC standard error, adjusted for demeaning for automatic Parzen studies.
   */
  std_error?: number | null;
  /**
   * Reason for withholding inference, absent when the test is supported.
   */
  unavailable?: string | null;
  /**
   * Upper pointwise confidence bound in mean units.
   */
  upper?: number | null;
}
/**
 * Compare fixed-parameter, updating one-step forecasts on later returns.
 */
export interface DccEvaluationSpec {
  /**
   * Weight of the prior EWMA covariance, strictly between zero and one.
   */
  decay: number;
  /**
   * Positive count of final rows excluded from every fitted parameter and initial state.
   */
  holdout: number;
}
/**
 * Fitted margins, persistence, dated covariance and correlation paths and their forecasts in squared return units and correlations.
 */
export interface DccFit {
  /**
   * Weight on the previous standardized innovation outer product.
   */
  alpha: number;
  /**
   * Weight on the previous unnormalized conditional covariance.
   */
  beta: number;
  /**
   * True for corrected dynamic conditional correlation.
   */
  corrected: boolean;
  /**
   * Gaussian correlation log likelihood relative to independent margins.
   */
  correlation_log_likelihood: number;
  /**
   * One covariance per future period, with no future realizations incorporated.
   */
  forecasts: DccForecast[];
  /**
   * Frequency label of each return.
   */
  frequency: string;
  /**
   * Dated covariances and correlations before each training return, excluding holdout.
   */
  history: DccForecast[];
  /**
   * Iterations for the best converged deterministic start, zero for CCC.
   */
  iterations: number;
  /**
   * Fitted univariate volatility models in asset order.
   */
  margins: GarchFit[];
  /**
   * Asset order in every marginal vector and matrix.
   */
  names: string[];
  /**
   * Final training period, excluding the complete holdout.
   */
  origin: number;
  /**
   * Number of simulated paths beyond the analytic one-step forecast, zero at horizon one.
   */
  paths: number;
  /**
   * Sum of correlation shock and lag loadings, strictly below one.
   */
  persistence: number;
  /**
   * Chronological one-step comparison, empty if no holdout was requested.
   */
  scores: DccScores[];
  /**
   * Initial state and recursion target, row-major. Standardized second moments
   * for CCC and DCC, normalized corrected second moments for corrected DCC.
   */
  target: number[];
}
/**
 * One-period conditional covariance in the filtered history or forecast path.
 */
export interface DccForecast {
  /**
   * Correlation implied by the expected covariance, in the same row-major order.
   */
  correlation: number[];
  /**
   * Row-major asset covariance in squared decimal return units.
   */
  covariance: number[];
  /**
   * Target period ordinal. Forecasts begin after the final training date.
   */
  period: number;
}
/**
 * Fitted conditional return distribution, in original observation units.
 */
export interface GarchFit {
  /**
   * Coefficient on squared residuals or centered absolute standardized shocks.
   */
  alpha: number;
  /**
   * Loading on lagged conditional variance or log variance.
   */
  beta: number;
  /**
   * Extra squared-shock loading for negative residuals in GJR-GARCH,
   * signed standardized shock loading for EGARCH, absent for GARCH.
   */
  gamma?: number | null;
  /**
   * Iterations of the best converged deterministic start.
   */
  iterations: number;
  /**
   * Sum of log densities in original units, conditional on the initial variance.
   */
  log_likelihood: number;
  /**
   * One-period expected return, zero for a fixed mean.
   */
  mean: number;
  /**
   * Number of observations including the initialization row.
   */
  n_obs: number;
  /**
   * Names of estimated parameters in standard-error order.
   */
  names: string[];
  /**
   * One-step conditional variance after the final observation.
   */
  next_variance: number;
  /**
   * Fitted Student-t degrees of freedom, absent for normal draws.
   */
  nu?: number | null;
  /**
   * Intercept in variance units for GARCH, in log variance for EGARCH.
   */
  omega: number;
  /**
   * Alpha plus beta for GARCH, plus gamma/2 in GJR, or beta for EGARCH.
   */
  persistence: number;
  /**
   * Model used in the conditional likelihood.
   */
  spec: GarchSpec;
  /**
   * Mean-adjusted returns divided by conditional standard deviations.
   */
  standardized_residuals: number[];
  /**
   * Model-based standard errors from observed information, absent near a
   * boundary or if curvature is numerically unresolved.
   */
  std_errors?: number[] | null;
  /**
   * Conditional variances at the observations, including the fixed initialization.
   */
  variance: number[];
}
/**
 * Conditional likelihood model. Defaults to zero-mean Gaussian GARCH.
 */
export interface GarchSpec {
  /**
   * Distribution of the independent standardized innovations.
   */
  distribution?: VolatilityDistribution;
  /**
   * Fixed zero or estimated constant mean.
   */
  mean?: VolatilityMean;
  /**
   * Equation for the conditional variance.
   */
  model?: GarchModel;
}
/**
 * Matched one-step losses. Lower is better for both scoring rules.
 */
export interface DccScores {
  /**
   * Frobenius norm of the one-step covariance change divided by the previous
   * forecast's norm. Absent for the first held-out observation.
   */
  covariance_change?: number | null;
  /**
   * Inclusive central 95% interval hits under each fitted marginal, in asset order.
   */
  covered_95: boolean[];
  /**
   * EWMA initialized at the training covariance, then updated on each realized innovation.
   */
  ewma: DccLoss;
  /**
   * Demeaned historical covariance over the preceding training-length window, divisor N.
   */
  historical: DccLoss;
  /**
   * Fitted CCC or DCC losses, computed before updating with this period's return.
   */
  model: DccLoss;
  /**
   * Period of the withheld observation.
   */
  period: number;
  /**
   * Rolling Ledoit–Wolf shrinkage toward a scaled identity, using the historical window.
   */
  shrinkage: DccLoss;
}
/**
 * One-period loss against the same observed, mean-adjusted return vector.
 */
export interface DccLoss {
  /**
   * Joint Gaussian negative log density, including the normalizing constant.
   */
  negative_log_score: number;
  /**
   * Average over assets of log variance plus squared innovation divided by variance.
   */
  qlike: number;
}
/**
 * Aligned decimal returns, marginal volatility models, constant, dynamic or corrected dynamic correlation and forecast horizon in observations.
 */
export interface DccSpec {
  /**
   * Set true for constant correlation (both dynamic coefficients fixed to zero).
   */
  constant?: boolean;
  /**
   * Apply Aielli's corrected innovation and parameter-dependent correlation target.
   * Defaults to false and cannot be combined with constant correlation.
   */
  corrected?: boolean;
  /**
   * Exclude and score a trailing panel. Omit to fit through the last return.
   */
  evaluation?: DccEvaluationSpec | null;
  /**
   * Positive horizon, path count and PCG seed. Use Gaussian margins beyond one period.
   */
  forecast: VolatilitySpec;
  /**
   * Nonempty period label such as monthly. No annualization is applied.
   */
  frequency: string;
  /**
   * Common specification fitted separately to each column.
   */
  marginal: GarchSpec;
  /**
   * Distinct asset labels, in column order. At least two.
   */
  names: string[];
  /**
   * Consecutive increasing period ordinals, including any held-out observations.
   */
  periods: number[];
  /**
   * One row per period, one finite simple decimal return per asset.
   */
  returns: number[][];
}
/**
 * Variance forecast settings. Horizon is always in observation periods.
 */
export interface VolatilitySpec {
  /**
   * Number of future one-period variances, at least one.
   */
  horizon: number;
  /**
   * PCG stream seed for multi-step EGARCH simulation.
   */
  seed: number;
  /**
   * Independent paths for multi-step EGARCH, at least two. Defaults to 999.
   */
  simulations?: number;
}
/**
 * Contribution of technology and demand to the change in output.
 */
export interface DecompositionFit {
  /**
   * Earlier gross output in table units.
   */
  base_output: number[];
  /**
   * Later output less earlier output, or later divided by earlier for ratios.
   */
  change: number[];
  /**
   * Later gross output matched to base labels.
   */
  current_output: number[];
  /**
   * Category mix effect when split, in table units.
   */
  destination?: number[] | null;
  /**
   * Forward switching order, reversed for the second path.
   */
  factors: OutputFactor[];
  /**
   * Combined final-demand contribution, including any split effects.
   */
  final_demand: number[];
  /**
   * Aggregate demand effect when split, in table units.
   */
  level?: number[] | null;
  /**
   * Difference or ratio convention.
   */
  method: OutputDecomposition;
  /**
   * Product mix effect when split, in table units.
   */
  mix?: number[] | null;
  /**
   * Reported change less the sum or product of the two main contributions.
   */
  residual: number[];
  /**
   * Common labels in base-period order.
   */
  sectors: string[];
  /**
   * Effect of changing total requirements.
   */
  technology: number[];
}
/**
 * Matched sector accounts and structural decomposition choices.
 */
export interface DecompositionSpec {
  /**
   * Earlier period in the desired output order. Only baseline accounts enter effects.
   */
  base: IoSpec;
  /**
   * Required exactly when splitting demand by destination.
   */
  breakdown?: DemandBreakdown | null;
  /**
   * Later period, with the same sector set, unit, valuation and region.
   */
  current: IoSpec;
  /**
   * Switching order. Defaults to technology and final demand. For additive
   * effects, replace final demand with level and mix, plus destination if supplied.
   */
  factors?: OutputFactor[] | null;
  /**
   * Defaults to additive changes.
   */
  method?: OutputDecomposition;
}
/**
 * Final demand by use category for splitting destination and product effects.
 */
export interface DemandBreakdown {
  /**
   * Base-period sector rows by destination, summing to base final demand.
   */
  base: number[][];
  /**
   * Current-period sector rows in current order, summing to current final demand.
   */
  current: number[][];
  /**
   * Common ordered list of distinct final-use categories.
   */
  destinations: string[];
}
/**
 * Averages across complete default windows at one relative date.
 */
export interface DefaultEvent {
  /**
   * Consumption including any repayment-endowment shock.
   */
  consumption: number;
  /**
   * Inherited debt divided by contemporaneous output.
   */
  debt_to_output: number;
  /**
   * Periods from default, with zero denoting a new default.
   */
  horizon: number;
  /**
   * Realized output after default losses.
   */
  output: number;
  /**
   * Mean decimal spread on chosen issues with positive prices, absent without quotes.
   */
  spread?: number | null;
  /**
   * Output less consumption divided by output.
   */
  trade_balance_share: number;
}
/**
 * Equilibrium pricing, revenue, spreads, default and issuance policies and event diagnostics.
 */
export interface DefaultFit {
  /**
   * Maximum absolute access and exclusion equation residual.
   */
  bellman_residual: number;
  /**
   * Debt levels labelling columns, inherited for decisions and issued for prices.
   */
  debt: number[];
  /**
   * Current default probability at inherited debt, before transitory shocks.
   */
  default_probability: number[][];
  /**
   * Values under current default or continued exclusion at each income.
   */
  excluded: number[];
  /**
   * Income levels labelling rows.
   */
  income: number[];
  /**
   * Joint iterations including the final equation check.
   */
  iterations: number;
  /**
   * Lowest debt maximizing gross revenue at each income on the issue grid.
   */
  peak_debt: number[];
  /**
   * Conditional mean next debt given repayment. Absent where repayment has no mass.
   */
  policy: (number | null)[][];
  /**
   * Largest change in default probability or repayment policy since the prior update.
   */
  policy_residual: number;
  /**
   * Issue price per unit face for each promised next debt.
   */
  prices: number[][];
  /**
   * Maximum absolute lender zero-profit error in price units.
   */
  pricing_residual: number;
  /**
   * Per-iteration maximum of the undamped pricing and Bellman residuals.
   */
  residual_history: number[];
  /**
   * Gross issuance revenue equal to face times price.
   */
  revenue: number[][];
  /**
   * Per-period decimal yield less the safe rate. Absent for zero prices.
   */
  spread: (number | null)[][];
  /**
   * Optional simulated moments and complete-window event profiles.
   */
  study?: DefaultStudy | null;
  /**
   * Market access values before contemporaneous choices or shocks.
   */
  values: number[][];
}
/**
 * Simulated sovereign moments and averages around new default episodes.
 */
export interface DefaultStudy {
  /**
   * Unconditional new defaults per retained period.
   */
  default_rate: number;
  /**
   * Count of new defaults, excluding periods already in autarky.
   */
  defaults: number;
  /**
   * Number of default dates with complete windows.
   */
  events: number;
  /**
   * Fraction without access, including the date of default.
   */
  exclusion_share: number;
  /**
   * Average inherited debt as a fraction of realized output.
   */
  mean_debt_to_output: number;
  /**
   * Mean decimal issue spread, absent if no positive price was observed during repayment.
   */
  mean_spread?: number | null;
  /**
   * Retained dates after burn-in.
   */
  periods: number;
  /**
   * Relative-date means in ascending order. Empty without complete events.
   */
  profile: DefaultEvent[];
}
/**
 * Reproducible path and symmetric or asymmetric event windows in model periods.
 */
export interface DefaultSimulation {
  /**
   * Number of complete post-default periods required per event.
   */
  after: number;
  /**
   * Number of complete pre-default periods required per event.
   */
  before: number;
  /**
   * Number of initial periods discarded.
   */
  burn_in: number;
  /**
   * Zero-based initial inherited debt node. The borrower starts with access.
   */
  initial_debt: number;
  /**
   * Zero-based starting income state.
   */
  initial_income: number;
  /**
   * Positive retained length after initialization.
   */
  periods: number;
  /**
   * PCG seed, zero through 2^53 minus one.
   */
  seed: number;
}
/**
 * Income states, debt grid, reentry and lender pricing, preferences and default decisions.
 */
export interface DefaultSpec {
  /**
   * Nonnegative per-period coupon per unit of unmatured face.
   */
  coupon: number;
  /**
   * Price update weight in (0,1]. Residuals use the undamped price equation.
   */
  damping: number;
  /**
   * Increasing debt nodes starting at zero, including at least one positive issue.
   */
  debt: number[];
  /**
   * Positive output in default and exclusion, at most each income level.
   * Supply the loss schedule directly to express caps or nonlinear penalties.
   */
  default_output: number[];
  /**
   * Borrower discount factor strictly between zero and one.
   */
  discount: number;
  /**
   * Strictly increasing positive real income levels.
   */
  income: number[];
  /**
   * Nonnegative exponent on inverse next-income in the normalized lender kernel.
   * Zero prices risk neutrally.
   */
  lender_risk: number;
  /**
   * Fraction of face maturing each period, in (0,1]. One gives short debt.
   */
  maturity: number;
  /**
   * Positive joint fixed-point iteration limit.
   */
  max_iterations: number;
  /**
   * Repayment choice and transitory shock model.
   */
  method: DefaultMethod;
  /**
   * Nonnegative decimal risk-free return per period.
   */
  rate: number;
  /**
   * Fraction of scheduled debt service recovered by lenders upon default, in `[0, 1]`.
   */
  recovery: number;
  /**
   * Probability of re-entry next period at zero debt, in (0,1].
   */
  reentry: number;
  /**
   * Positive CRRA coefficient. One gives log utility.
   */
  risk_aversion: number;
  /**
   * Optional reproducible simulation and default event study.
   */
  simulation?: DefaultSimulation | null;
  /**
   * Positive absolute tolerance for price, value and policy changes.
   */
  tolerance: number;
  /**
   * Income probabilities by current row and next column, each row summing to one.
   */
  transition: number[][];
}
/**
 * Selection-adjusted evidence for a strategy’s Sharpe ratio.
 */
export interface DeflatedSharpe {
  /**
   * Standardized fourth central moment using divisor N, with Gaussian reference three.
   */
  kurtosis: number;
  /**
   * Number of consecutive excess returns.
   */
  n_obs: number;
  /**
   * Upper-tail normal probability under the selection-adjusted threshold.
   */
  p_value: number;
  /**
   * Deflated Sharpe ratio, the standard normal CDF at the test statistic.
   */
  probability: number;
  /**
   * Sample mean excess return divided by the sample standard deviation (N − 1).
   */
  sharpe: number;
  /**
   * Standardized third central moment using divisor N.
   */
  skewness: number;
  /**
   * Assumed search size and trial dispersion.
   */
  spec: DeflatedSharpeSpec;
  /**
   * Selected Sharpe less threshold in estimated standard errors.
   */
  statistic: number;
  /**
   * Estimated sampling error of the selected per-period Sharpe ratio.
   */
  std_error: number;
  /**
   * Approximate expected maximum per-period Sharpe under the search null.
   */
  threshold: number;
}
/**
 * Search history used to estimate the Sharpe threshold under the zero-skill null.
 */
export interface DeflatedSharpeSpec {
  /**
   * Positive number of independent trials, accounting for similarity across strategies.
   */
  effective_trials: number;
  /**
   * Nonnegative cross-trial standard deviation of Sharpe ratios in per-period units.
   */
  trial_std_dev: number;
}
/**
 * Density per x unit in grid order, actual bandwidth, kernel and observation count.
 */
export interface DensityFit {
  /**
   * Standard deviation of each component kernel in predictor units.
   */
  bandwidth: number;
  /**
   * Cumulative probability through each point, integrating the same kernel mixture.
   */
  cdf: number[];
  /**
   * Density per unit of the predictor at each grid point.
   */
  density: number[];
  /**
   * Original evaluation points in input order.
   */
  grid: number[];
  /**
   * Kernel shape used in the mixture.
   */
  kernel: DensityKernel;
  /**
   * Number of equally weighted observations.
   */
  n_obs: number;
}
/**
 * One-sided densities and right-minus-left difference per score unit with delete-one jackknife standard error and two-sided normal probability when defined.
 */
export interface DensityJumpFit {
  /**
   * Right minus left density per score unit.
   */
  jump: number;
  /**
   * Left-hand density per score unit.
   */
  left: number;
  /**
   * Two-sided normal tail probability, absent for zero jackknife variation.
   */
  p_value?: number | null;
  /**
   * Right-hand density per score unit.
   */
  right: number;
  /**
   * Delete-one jackknife standard error per score unit.
   */
  std_error: number;
}
/**
 * Screen for a discontinuity in the running-variable density separately from treatment effects.
 */
export interface DensityJumpSpec {
  /**
   * Positive half-width in score units, fixed across jackknife replications.
   */
  bandwidth: number;
  /**
   * Finite cutoff in score units, including ties on the right.
   */
  cutoff: number;
  /**
   * One-sided empirical CDF polynomial degree, one or two.
   */
  degree: number;
  /**
   * Kernel used on both sides.
   */
  kernel: CutoffKernel;
  /**
   * Finite running-variable observations.
   */
  score: number[];
}
/**
 * Estimate a univariate kernel density on a supplied grid.
 */
export interface DensitySpec {
  /**
   * Fixed bandwidth or automatic selection for a nonconstant sample.
   */
  bandwidth: DensityBandwidth;
  /**
   * Nonempty finite evaluation points in observation units.
   */
  grid: number[];
  /**
   * Unit-variance kernel shape before scaling by the bandwidth.
   */
  kernel: DensityKernel;
  /**
   * Finite observations with equal mass, including any repeated values.
   */
  x: number[];
}
/**
 * Test consecutive residuals or fit aligned mean or volatility equations and diagnose their innovations.
 */
export interface DiagnosticSpec {
  /**
   * Extra aligned columns for the unrestricted likelihood ratio or score regression.
   */
  additions?: number[][] | null;
  /**
   * Strictly positive BDS proximity threshold in innovation units.
   */
  epsilon?: number | null;
  /**
   * Optional fitted parameter adjustment for ARCH or portmanteau tests, default zero.
   */
  fit_df?: number | null;
  /**
   * Serial lag count, maximum RESET power or BDS embedding dimension.
   */
  order?: number | null;
  /**
   * One test, with an automatic intercept for every regression.
   */
  test: DiagnosticTest;
  /**
   * Optional GARCH settings for converting returns into standardized innovations.
   */
  volatility?: GarchSpec | null;
  /**
   * Optional aligned OLS design excluding the intercept, one row per response.
   */
  x?: number[][] | null;
  /**
   * Consecutive finite innovations, or responses when x or volatility is present.
   */
  y: number[];
}
/**
 * One cohort's change from its baseline minus the never-treated change.
 */
export interface DidCell {
  /**
   * Calendar period of first exposure.
   */
  cohort: number;
  /**
   * Pre-treatment contrast or post-treatment average effect on the treated.
   */
  effect: DidEstimate;
  /**
   * Signed calendar difference `period - cohort`. The reference is −1.
   */
  event_time: number;
  /**
   * Share of the supported cohort population at this event time.
   */
  event_weight: number;
  /**
   * Calendar period compared with the cohort's baseline.
   */
  period: number;
  /**
   * True before adoption, including the normalized reference period.
   */
  pre: boolean;
  /**
   * Share of all treated observations. Zero before adoption.
   */
  simple_weight: number;
  /**
   * Number of entities in this adoption cohort.
   */
  units: number;
}
/**
 * An outcome contrast and its pointwise normal interval in outcome units.
 */
export interface DidEstimate {
  /**
   * Estimated contrast relative to the last period before adoption.
   */
  estimate: number;
  /**
   * Lower pointwise confidence limit, absent with the standard error.
   */
  lower?: number | null;
  /**
   * Standard error across independent entities, absent for unsupported contrasts.
   */
  std_error?: number | null;
  /**
   * Reason uncertainty is withheld. The normalized reference has known zero bounds.
   */
  unavailable?: string | null;
  /**
   * Upper pointwise confidence limit, absent with the standard error.
   */
  upper?: number | null;
}
/**
 * Cohort-size-weighted contrast for a supported event time.
 */
export interface DidEvent {
  /**
   * Number of contributing adoption cohorts.
   */
  cohorts: number;
  /**
   * Weighted contrast. The reference at −1 is identically zero.
   */
  effect: DidEstimate;
  /**
   * Calendar periods since adoption, negative for pre-treatment contrasts.
   */
  event_time: number;
  /**
   * Total number of entities in cohorts observed at this event time.
   */
  units: number;
}
/**
 * Cohort-time and event-time difference-in-differences estimates with support.
 */
export interface DidFit {
  /**
   * Cohort-date contrasts ordered by adoption date, then observation date.
   */
  cells: DidCell[];
  /**
   * Number of never-treated entities used for every comparison.
   */
  controls: number;
  /**
   * Raw influence covariance in squared outcome units, indexed by `names` on both axes.
   * Retained for diagnostics even when singleton groups preclude inference.
   */
  covariance: number[][];
  /**
   * Supported signed horizons in ascending order. An absent horizon has no
   * support and cannot be estimated. Calendar gaps are preserved.
   */
  events: DidEvent[];
  /**
   * Two-sided coverage of each pointwise normal interval.
   */
  level: number;
  /**
   * Ordered axis names for all cells, followed by events and the simple effect.
   */
  names: string[];
  /**
   * Number of input rows. All observations are retained.
   */
  observations: number;
  /**
   * Average effect across all treated observations, weighted by cohort size.
   */
  simple: DidEstimate;
  /**
   * Number of distinct entities, including controls.
   */
  units: number;
}
/**
 * Conventional and robust bias-corrected effects, HC0 standard errors, intervals, effective rows, bandwidths and pilot settings. Fuzzy results linearize the effect ratio.
 */
export interface DiscontinuityFit {
  /**
   * True when the main width was selected by plug-in MSE.
   */
  automatic_bandwidth: boolean;
  /**
   * True when the pilot width was selected by plug-in MSE.
   */
  automatic_bias_bandwidth: boolean;
  /**
   * Main fit degree.
   */
  degree: number;
  /**
   * Jump, bias correction, normal intervals, actual widths and effective rows.
   */
  fit: RdFit;
  /**
   * Kernel used on both sides.
   */
  kernel: CutoffKernel;
}
/**
 * Right-minus-left discontinuity and pointwise normal intervals with HC0 errors.
 */
export interface RdFit {
  /**
   * Estimation half-width in score units.
   */
  bandwidth: number;
  /**
   * Pilot half-width in score units.
   */
  bias_bandwidth: number;
  /**
   * Estimate with the leading local polynomial bias removed.
   */
  bias_corrected: number;
  /**
   * Score at the discontinuity.
   */
  cutoff: number;
  /**
   * Number of distinct scores on the left in the estimation sample.
   */
  distinct_left: number;
  /**
   * Number of distinct scores on the right in the estimation sample.
   */
  distinct_right: number;
  /**
   * Local polynomial outcome jump, divided by the treatment jump for fuzzy designs.
   */
  estimate: number;
  /**
   * Two-sided coverage probability for both intervals.
   */
  level: number;
  /**
   * Lower endpoint of the conventional interval.
   */
  lower: number;
  /**
   * Estimation observations strictly below the cutoff.
   */
  n_left: number;
  /**
   * Estimation observations at or above the cutoff.
   */
  n_right: number;
  /**
   * Uncorrected outcome discontinuity in outcome units.
   */
  outcome_jump: number;
  /**
   * Number of distinct scores on the left in the pilot sample.
   */
  pilot_distinct_left: number;
  /**
   * Number of distinct scores on the right in the pilot sample.
   */
  pilot_distinct_right: number;
  /**
   * Pilot observations strictly below the cutoff.
   */
  pilot_n_left: number;
  /**
   * Pilot observations at or above the cutoff.
   */
  pilot_n_right: number;
  /**
   * Zero-based original indices with positive pilot kernel weights.
   */
  pilot_rows: number[];
  /**
   * Lower endpoint of the robust bias-corrected interval.
   */
  robust_lower: number;
  /**
   * HC0 standard error accounting for estimation of the bias.
   */
  robust_std_error: number;
  /**
   * Upper endpoint of the robust bias-corrected interval.
   */
  robust_upper: number;
  /**
   * Zero-based original indices with positive estimation kernel weights.
   */
  rows: number[];
  /**
   * Conventional HC0 standard error in effect units.
   */
  std_error: number;
  /**
   * Uncorrected first-stage discontinuity, absent for sharp designs.
   */
  treatment_jump?: number | null;
  /**
   * Conventional HC0 first-stage standard error, absent for sharp designs.
   */
  treatment_std_error?: number | null;
  /**
   * Upper endpoint of the conventional interval.
   */
  upper: number;
  /**
   * True when the fuzzy first-stage normal interval includes zero.
   */
  weak_treatment: boolean;
}
/**
 * Estimate sharp or fuzzy cutoff effects with local linear or quadratic bias correction.
 */
export interface DiscontinuitySpec {
  /**
   * Positive estimation half-width in score units. Omit for plug-in selection.
   */
  bandwidth?: number | null;
  /**
   * Positive pilot half-width in score units. Omit for plug-in selection.
   */
  bias_bandwidth?: number | null;
  /**
   * Finite assignment threshold. Ties enter the right side.
   */
  cutoff: number;
  /**
   * Local degree, one or two. The bias pilot uses one additional power.
   */
  degree: number;
  /**
   * Kernel used in both the estimation and pilot windows.
   */
  kernel: CutoffKernel;
  /**
   * Two-sided normal interval coverage strictly between zero and one.
   */
  level: number;
  /**
   * Finite assignment scores in observation order.
   */
  score: number[];
  /**
   * Optional aligned treatment receipts for a fuzzy design.
   */
  treatment?: number[] | null;
  /**
   * Finite outcomes in score order.
   */
  y: number[];
}
/**
 * Estimated distribution, model selection criteria and fit diagnostics.
 */
export interface DistributionFit {
  /**
   * Anderson–Darling statistic without a small-sample multiplier.
   */
  ad: number;
  /**
   * Refitted-bootstrap upper-tail probability for the AD statistic.
   */
  ad_p_value: number;
  /**
   * Akaike information criterion, counting all estimated parameters.
   */
  aic: number;
  /**
   * Bayesian information criterion using the same likelihood and parameter count.
   */
  bic: number;
  /**
   * Estimated Student-t degrees of freedom. Absent for a Normal fit.
   */
  df?: number | null;
  /**
   * True when the degrees of freedom estimate reached a constraint.
   */
  df_at_boundary: boolean;
  /**
   * Two-sided Kolmogorov–Smirnov distance from the fitted CDF.
   */
  ks: number;
  /**
   * Refitted-bootstrap upper-tail probability for the KS distance.
   */
  ks_p_value: number;
  /**
   * Fitted center in the original observation units.
   */
  location: number;
  /**
   * Sum of fitted log densities in the units supplied.
   */
  log_likelihood: number;
  /**
   * Number of observations in the likelihood and each replicate.
   */
  n_obs: number;
  /**
   * Scale in original units. Student-t standard deviation is scale times sqrt(df/(df−2)).
   */
  scale: number;
  /**
   * Family and parametric resampling controls used in the fit.
   */
  spec: DistributionSpec;
}
/**
 * Distribution to fit and reproducibility settings for goodness-of-fit tests.
 */
export interface DistributionSpec {
  /**
   * Null family. Fit each family on the same sample to compare AIC or BIC.
   */
  family: DistributionFamily;
  /**
   * Number of full parametric refits, at least two. Defaults to 999.
   */
  replications?: number;
  /**
   * PCG seed for independent draws from the estimated null distribution.
   */
  seed: number;
}
/**
 * Released driver rows, one macro path and the last quarter to splice through.
 */
export interface DriverSpliceSpec {
  /**
   * Released driver rows paired as `(period, values)` in `names` order, strictly
   * increasing and strictly before `path.first`. May be empty.
   */
  drivers?: [number, number[]][];
  /**
   * Inclusive last fiscal quarter ordinal, from `path.first` through the path's last quarter.
   */
  end: number;
  /**
   * Driver labels in the output column order, such as a frozen ARDL fit's `spec.names`.
   * Every label must appear in `path.names`.
   */
  names: string[];
  /**
   * Base or scenario path from [`conditional_var`]; its means fill the quarters
   * from `path.first` through `end`.
   */
  path: MacroPath;
}
/**
 * Population projection, data evidence, structural rotations and model weights.
 */
export interface DsgeVarFit {
  /**
   * Posterior mean coefficients in equation-major order.
   */
  coefficients: number[];
  /**
   * Marginal log density integrated over both VAR parameters and the joint prior.
   */
  log_evidence: number;
  /**
   * Index of the highest posterior mass, first in a tie.
   */
  map_index: number;
  /**
   * Number of usable observations after conditioning on initial lags.
   */
  n_obs: number;
  /**
   * Conditional results in prior order.
   */
  points: DsgeVarPosterior[];
  /**
   * Posterior mass average of conditional plug-in responses in horizon, variable and shock order.
   */
  responses: number[];
  /**
   * Shock labels in equation declaration order.
   */
  shocks: string[];
  /**
   * Ordered series labels.
   */
  variables: string[];
}
/**
 * Conditional posterior at one joint calibration and strength.
 */
export interface DsgeVarPosterior {
  /**
   * Stationary covariance blocks E[y(t)y(t−h)ᵀ] from zero through lag order, row-major within lag.
   */
  autocovariances: number[][];
  /**
   * Conditional mean coefficients in population coefficient order.
   */
  coefficients: number[];
  /**
   * Conditional mean innovation covariance in row-major order.
   */
  covariance: number[];
  /**
   * Posterior inverse-Wishart degrees of freedom, absent under exact restrictions.
   */
  df?: number | null;
  /**
   * Log marginal likelihood conditional on the point and presample lags.
   */
  log_evidence: number;
  /**
   * Input support point, including its unnormalized mass.
   */
  point: DsgeVarPoint;
  /**
   * Population coefficients by equation, optional constant then lag-major slopes.
   */
  population_coefficients: number[];
  /**
   * Population prediction-error covariance in row-major order.
   */
  population_covariance: number[];
  /**
   * Normalized posterior mass.
   */
  probability: number;
  /**
   * Responses at conditional mean parameters, flattened by horizon, variable and shock.
   */
  responses: number[];
  /**
   * Orthogonal impact rotation in observed variable by structural shock order, row-major.
   */
  rotation: number[];
  /**
   * Maximum absolute companion root of the conditional mean coefficients.
   */
  spectral_radius: number;
}
/**
 * One point of a discrete joint prior on structural parameters and VAR shrinkage.
 */
export interface DsgeVarPoint {
  /**
   * Positive prior mass, normalized across all points.
   */
  mass: number;
  /**
   * Named changes to declared model coefficients. Omitted parameters keep their values.
   */
  parameters?: {
    [k: string]: number;
  };
  /**
   * Positive weight λ per usable date. Omit for exact DSGE population VAR restrictions.
   */
  strength?: number | null;
}
/**
 * Structural model, observed data, lag order and prior strength grid.
 */
export interface DsgeVarSpec {
  /**
   * Complete equally spaced observations in steady-state deviations by date then variable.
   */
  data: number[][];
  /**
   * Last response horizon, including impact at zero.
   */
  horizons: number;
  /**
   * Include a constant before the lag terms, with prior mean zero.
   */
  intercept?: boolean;
  /**
   * Positive lag order. Initial lag observations condition the likelihood.
   */
  lags: number;
  /**
   * Structural equations with independent unit-variance innovations.
   */
  model: StructuralModelSpec;
  /**
   * Nonempty joint prior over calibrations and shrinkage strengths.
   */
  prior: DsgeVarPoint[];
  /**
   * Observed endogenous variables in VAR order, one per structural shock.
   */
  variables: string[];
}
/**
 * A closed system of structural equations. Variable and shock order
 * fixes every derivative column. Observations and priors are separate.
 */
export interface StructuralModelSpec {
  /**
   * Optimizing agents in declaration order, default empty.
   */
  agents?: ModelAgent[];
  /**
   * Additional equations in stable dependency order, default empty.
   */
  blocks?: ModelBlock[];
  /**
   * Top-level restrictions in residual row order, default empty.
   */
  equations?: ModelEquation[];
  /**
   * Custom quadrature declarations, default empty.
   */
  grids?: ModelGrid[];
  /**
   * Conditional information sets beyond public, default empty.
   */
  information?: ModelInformation[];
  /**
   * Positive maximum numerical iterations, default 100.
   */
  max_iterations?: number;
  /**
   * Fixed coefficients, default empty.
   */
  parameters?: ModelParameter[];
  /**
   * Contemporaneous innovations in model units, default empty.
   */
  shocks?: string[];
  /**
   * Solution method, default scaled Newton.
   */
  solver?: SteadySolver;
  /**
   * Positive maximum absolute scaled residual, default 1e−10.
   */
  tolerance?: number;
  /**
   * Endogenous axis, including calibrated unknowns.
   */
  variables: ModelVariable[];
}
/**
 * Discounted flow objective or Lagrangian. Include multipliers in the
 * objective explicitly when constraints affect marginal incentives.
 */
export interface ModelAgent {
  /**
   * Endogenous symbols optimized by this agent.
   */
  controls: string[];
  /**
   * Discount factor in (0, 1], default one.
   */
  discount?: number;
  /**
   * Information set for conditional marginal payoffs. Defaults to public.
   */
  information?: string | null;
  /**
   * Optional flow information cost subtracted before differentiation.
   */
  information_cost?: ModelOp[];
  /**
   * Additional constraints or laws of motion, default empty.
   */
  laws?: ModelEquation[];
  /**
   * Agent label used as a prefix on generated optimality conditions.
   */
  name: string;
  /**
   * Flow payoff in postfix order.
   */
  objective: ModelOp[];
}
/**
 * A labelled restriction with the convention residual equals zero.
 */
export interface ModelEquation {
  /**
   * Unique diagnostic identifier across the model.
   */
  label: string;
  /**
   * Scalar postfix expression.
   */
  residual: ModelOp[];
  /**
   * Interpretation of the equality, default identity.
   */
  role?: ModelRole;
  /**
   * Positive residual divisor for convergence checks, default one.
   */
  scale?: number;
  /**
   * Optional source reference such as a file and line or paper equation.
   */
  source?: string | null;
}
/**
 * A reusable collection of equations with explicit assembly dependencies.
 */
export interface ModelBlock {
  /**
   * Residuals in declaration order within the block.
   */
  equations: ModelEquation[];
  /**
   * Unique block name.
   */
  name: string;
  /**
   * Other blocks that must precede this one. Defaults to none.
   */
  requires?: string[];
}
/**
 * A custom quadrature grid for laws, objectives and information costs.
 */
export interface ModelGrid {
  /**
   * Unique grid symbol.
   */
  name: string;
  /**
   * Finite, strictly increasing support.
   */
  points: number[];
  /**
   * Positive probabilities summing to one, in point order.
   */
  weights: number[];
}
/**
 * Conditional distribution of hidden innovations at a given information set.
 * Other innovations and all dated levels are conditioned on as supplied.
 */
export interface ModelInformation {
  /**
   * Innovation symbols integrated out in each conditional expectation.
   */
  hidden: string[];
  /**
   * Unique information set, distinct from the built-in "public".
   */
  name: string;
  /**
   * Joint shock realizations, one row per outcome in hidden symbol order.
   */
  outcomes: number[][];
  /**
   * Positive conditional probabilities summing to one.
   */
  weights: number[];
}
/**
 * A fixed real parameter with optional open interval restrictions.
 */
export interface ModelParameter {
  /**
   * Strict lower bound, absent if unrestricted below.
   */
  lower?: number | null;
  /**
   * Unique parameter symbol.
   */
  name: string;
  /**
   * Strict upper bound, absent if unrestricted above.
   */
  upper?: number | null;
  /**
   * Finite value in the units used by the equations.
   */
  value: number;
}
/**
 * Endogenous variable, including an unknown calibrated against a target.
 */
export interface ModelVariable {
  /**
   * Starting level or supplied analytic steady state.
   */
  initial: number;
  /**
   * Strict lower bound in levels, omitted for an unbounded domain.
   */
  lower?: number | null;
  /**
   * Unique symbol, shared across all dated references.
   */
  name: string;
  /**
   * Positive size of one normalized Newton step, default one.
   */
  scale?: number;
  /**
   * Strict upper bound in levels, omitted for an unbounded domain.
   */
  upper?: number | null;
}
/**
 * Fitted loadings, factor dynamics and states using the selected vintage.
 */
export interface DynamicFactorFit {
  /**
   * Month by factor, conditioned on measurements through that month at
   * this vintage's parameters. Refit by vintage for historical decisions.
   */
  filtered: number[][];
  /**
   * First monthly ordinal of the grid, the month of the first `source_ids` row.
   */
  first_month: number;
  /**
   * Number of completed EM updates at convergence.
   */
  iterations: number;
  /**
   * Series by factor slopes in original units per aggregated factor.
   */
  loadings: number[][];
  /**
   * Gaussian log likelihood of observed cells in original measurement units.
   */
  log_likelihood: number;
  /**
   * Training means in original series units.
   */
  means: number[];
  /**
   * Series names in declared order, the inner axis of `source_ids`.
   */
  names: string[];
  /**
   * Factor autoregressive coefficients in initialization order.
   */
  persistence: number[];
  /**
   * White measurement error variances in the squared units of each series.
   */
  residual_variance: number[];
  /**
   * Training sample standard deviations in original units.
   */
  scales: number[];
  /**
   * Retrospective month by factor estimates using the full selected vintage.
   */
  smoothed: number[][];
  /**
   * Release identifiers by month then series, null for missing cells.
   */
  source_ids: (string | null)[];
}
/**
 * Series names, measurement rules, release dates, month ordinals, cutoff, factor count and convergence controls.
 */
export interface DynamicFactorSpec {
  /**
   * Inclusive information cutoff in days since 1970-01-01.
   */
  cutoff: number;
  /**
   * Positive rank supported by the monthly indicators. Each series needs
   * at least this many observations plus two at the selected cutoff.
   */
  factors: number;
  /**
   * First inclusive monthly ordinal in the estimation grid.
   */
  first_month: number;
  /**
   * Last inclusive monthly ordinal. Keep pending months on the grid.
   */
  last_month: number;
  /**
   * Positive limit on expectation-maximization updates.
   */
  max_iterations: number;
  /**
   * Unsorted archive. Latest available publication per series and month wins.
   */
  releases: FactorRelease[];
  /**
   * Output order. Supply more monthly indicators than latent factors.
   */
  series: FactorSeries[];
  /**
   * Positive convergence tolerance below one on the likelihood change
   * divided by one plus the absolute previous standardized likelihood.
   */
  tolerance: number;
}
/**
 * One vintage of a measured monthly or quarterly observation.
 */
export interface FactorRelease {
  /**
   * First observable day in days since 1970-01-01.
   */
  available: number;
  /**
   * Unique identifier of this particular publication.
   */
  id: string;
  /**
   * Monthly ordinal, three times the fiscal quarter plus 0, 1 or 2.
   * Quarterly observations use the closing month (offset 2).
   */
  month: number;
  /**
   * Series identifier in the model's declared order.
   */
  name: string;
  /**
   * Finite published amount in the series' own units.
   */
  value: number;
}
/**
 * One measured series, with fixed units across releases.
 */
export interface FactorSeries {
  /**
   * Frequency and aggregation of the monthly latent process.
   */
  aggregation: FactorAggregation;
  /**
   * Unique, nonblank identifier matching the release archive.
   */
  name: string;
}
/**
 * Lag and driver slopes, instrument counts, sampling covariance and specification tests.
 */
export interface DynamicPanelFit {
  /**
   * First-order serial correlation, normally expected after differencing.
   */
  ar1: SerialMomentTest;
  /**
   * Second-order serial correlation, which can invalidate lagged instruments.
   */
  ar2: SerialMomentTest;
  /**
   * Level equation slopes in original outcome units per input unit.
   */
  coefficients: number[];
  /**
   * Raw issuer-robust covariance in coefficient order, even for unsupported terms.
   */
  covariance: number[][];
  /**
   * Instrument count minus parameter count.
   */
  df: number;
  /**
   * Number of distinct issuers contributing moments.
   */
  entities: number;
  /**
   * Efficient quadratic form of summed issuer moments for overidentified two-step fits.
   */
  hansen_j?: number | null;
  /**
   * Available equations per instrument including observed zeros. For principal
   * components this counts rows supporting at least one resolved loading.
   */
  instrument_rows: number[];
  /**
   * Retained instruments in estimation order, with control instruments last.
   */
  instruments: string[];
  /**
   * Lagged outcome first, then contemporaneous controls.
   */
  names: string[];
  /**
   * Upper-tail chi-square probability for Hansen's test.
   */
  p_value?: number | null;
  /**
   * Observed minus fitted first differences in retained row order.
   */
  residuals: number[];
  /**
   * Zero-based source indices of retained equation dates, sorted by entity and period.
   */
  rows: number[];
  /**
   * Robust standard errors. Null for unresolved variance or a slope
   * unidentified after deleting a single issuer.
   */
  std_errors: (number | null)[];
  /**
   * Whether the efficient second step was used.
   */
  two_step: boolean;
  /**
   * Reason for withholding the overidentification test.
   */
  unavailable?: string | null;
  /**
   * Why one or more standard errors are unavailable.
   */
  uncertainty_unavailable?: string | null;
}
/**
 * Arellano–Bond serial dependence test on fitted first-difference residuals.
 */
export interface SerialMomentTest {
  /**
   * Asymptotic two-sided normal probability.
   */
  p_value?: number | null;
  /**
   * Number of within-issuer residual pairs separated by the requested number of periods.
   */
  pairs: number;
  /**
   * Signed normal statistic for zero autocorrelation.
   */
  statistic?: number | null;
  /**
   * Why the moment could not be tested, if applicable.
   */
  unavailable?: string | null;
}
/**
 * Issuer and period keys, outcomes, regressors, instrument lag bounds and estimation settings. Gaps remain missing.
 */
export interface DynamicPanelSpec {
  /**
   * Issuer identifiers, one per level observation, in any input order.
   */
  entities: number[];
  /**
   * Last instrument lag, inclusive. Collapse pools instrument columns across dates.
   */
  max_lag: number;
  /**
   * First instrument lag in periods, at least two. Every equation needs this much history.
   */
  min_lag: number;
  /**
   * Strictly exogenous control names in column order, excluding the lag and intercept.
   */
  names: string[];
  /**
   * Integer calendar periods, unique within each issuer. Gaps start new runs.
   */
  periods: number[];
  /**
   * Update the weight with one-step issuer moment products (corrected by default).
   */
  two_step: boolean;
  /**
   * Finite control levels, flat by row. Use an empty array for no controls.
   */
  x: number[];
  /**
   * Finite outcome levels, one per entity and period in consistent units.
   */
  y: number[];
}
/**
 * Observed spacings and decision at the effective cutoff.
 */
export interface DynamicRankFit {
  /**
   * Effective threshold, either supplied directly or looked up at the requested size.
   */
  critical_value: number;
  /**
   * Adjacent spacings ratio for each rank from null plus one through max rank.
   */
  ratios: number[];
  /**
   * True for strict exceedance of the effective cutoff.
   */
  reject: boolean;
  /**
   * Largest ratio over the specified alternatives.
   */
  statistic: number;
  /**
   * Hypotheses, frequency bin and calibration request.
   */
  test: DynamicRankSpec;
}
/**
 * Onatski (2009) spectral spacing test at a single prespecified interior frequency.
 */
export interface DynamicRankSpec {
  /**
   * Interior bin from one to the Bartlett bandwidth, excluding zero frequency.
   */
  bin: number;
  /**
   * Positive maximum-ratio cutoff from the complex edge law for this alternative width and size.
   */
  critical_value?: number | null;
  /**
   * Upper alternative, above the null and at most the series count minus two.
   */
  max_rank: number;
  /**
   * Number of dynamic factors under the null, possibly zero.
   */
  null_rank: number;
  /**
   * Upper-tail size 0.10, 0.05 or 0.01 for one to eight alternative ranks. Supply either this or a cutoff.
   */
  size?: number | null;
}
/**
 * Filtered and smoothed exposure estimates and prediction uncertainty.
 */
export interface DynamicRegressionFit {
  /**
   * Likelihood optimizer iterations, absent for fixed variances.
   */
  iterations?: number | null;
  /**
   * Final observation variance in squared response units.
   */
  measurement_variance: number;
  /**
   * State names in the same order as predictors.
   */
  names: string[];
  /**
   * One conditional response mean per date, before observing that response.
   */
  predicted: number[];
  /**
   * Final variance of each exposure innovation per observation period.
   */
  process_variance: number[];
  /**
   * Predicted, filtered and retrospective coefficient paths with their covariances.
   */
  states: KalmanFit;
  /**
   * Number of initial dates used to estimate variances, absent for fixed parameters.
   */
  train_rows?: number | null;
  /**
   * Predicted response variance per date including measurement noise.
   */
  variance: number[];
}
/**
 * Ordered responses and observation-specific predictor rows with state and variance settings.
 */
export interface DynamicRegressionSpec {
  /**
   * Row-major positive semidefinite covariance of the prior coefficients.
   */
  initial_covariance: number[];
  /**
   * Prior coefficient means immediately before the first measurement.
   */
  initial_mean: number[];
  /**
   * Positive measurement variance in squared response units or its ML starting value.
   */
  measurement_variance: number;
  /**
   * One unique name per exposure. Supply a constant column explicitly for an intercept.
   */
  names: string[];
  /**
   * Nonnegative coefficient innovation variances per period. Zeros fix the
   * corresponding coefficient through time. Positive values initialize ML if requested. Estimated innovations may settle at zero.
   */
  process_variance: number[];
  /**
   * If supplied, estimate variances by prediction-error likelihood on
   * this many leading dates and keep them fixed afterwards. Otherwise use given values.
   */
  train_rows?: number | null;
  /**
   * Finite known predictors by row, including dates with missing responses.
   */
  x: number[];
  /**
   * One response per consecutive period, oldest first. Missing responses skip updating.
   */
  y: (number | null)[];
}
/**
 * Level simulations, additive history, forecasts, impulse responses, forecast shares and stationary second moments.
 */
export interface DynamicsFit {
  /**
   * Unconditional row-major covariance for stationary solutions only, unit shock covariance.
   */
  covariance?: number[] | null;
  /**
   * Chronological observation labels.
   */
  dates: number[];
  /**
   * Expected future levels at leads one through horizon, conditional on the final observation.
   */
  forecast: number[][];
  /**
   * Contributions of realized innovations, flat date by variable by shock.
   */
  history: number[];
  /**
   * Initial condition contribution in deviations, one row per observation.
   */
  initial_effect: number[][];
  /**
   * Fixed point about which responses and contributions are measured.
   */
  levels: number[];
  /**
   * Largest absolute discrepancy when reconstructing the simulated deviations.
   */
  reconstruction_error: number;
  /**
   * Impulse deviations in flat horizon by variable by shock order, starting at zero.
   */
  responses: number[];
  /**
   * Cumulative variance shares with the same layout as responses, null at zero variance.
   */
  shares: (number | null)[];
  /**
   * Innovation order in impulses and contributions.
   */
  shocks: string[];
  /**
   * Levels after each observed innovation in date by variable rows.
   */
  simulation: number[][];
  /**
   * Row ordering for all variable vectors.
   */
  variables: string[];
  /**
   * Cumulative forecast variance by horizon and variable, starting with one step.
   */
  variance: number[];
}
/**
 * Declared policy, observation dates, initial levels, innovation rows and horizon including impact.
 */
export interface DynamicsSpec {
  /**
   * Strictly increasing integer period labels. Omit for zero-based indices.
   */
  dates?: number[] | null;
  /**
   * Number of impulse periods counting impact and future conditional means.
   */
  horizon: number;
  /**
   * Levels just before the first realization. Omit for the model steady state.
   */
  initial?: number[] | null;
  /**
   * Unit innovations in declaration order, one row per date. Empty for no history.
   */
  innovations?: number[][];
  /**
   * Declared equilibrium and solution method. The policy must be unique.
   */
  policy: PolicySpec;
}
/**
 * Linearization, timing and numerical controls for a policy solve.
 */
export interface PolicySpec {
  /**
   * Positive half-width below one for flagging near-unit roots. Default 1e-8.
   * The flag does not move the stability cutoff.
   */
  boundary?: number;
  /**
   * Graph construction method. Defaults to Klein.
   */
  method?: PolicyMethod;
  /**
   * Validated model declarations and equilibrium controls.
   */
  model: StructuralModelSpec;
  /**
   * Drop unused lag coordinates before solving. Defaults to true.
   */
  reduce?: boolean;
  /**
   * Permutation of the variables with nonzero lag columns. Defaults to model order.
   */
  state_order?: string[] | null;
  /**
   * Maximum normalized equation and Schur residual in (0,1e-4]. Default 1e-9.
   */
  tolerance?: number;
}
/**
 * Equilibrium residuals, adjustment speed and short-run responses with forecast evidence.
 */
export interface EcmFit {
  /**
   * Loading on the previous period's fitted spread.
   */
  adjustment: number;
  /**
   * Conditional dependent levels, one for each supplied future hedge value if supported.
   */
  forecasts?: number[] | null;
  /**
   * Effect per unit of contemporaneous hedge change.
   */
  impact: number;
  /**
   * Unrestricted intercept of the change equation in dependent units per period.
   */
  intercept: number;
  /**
   * Estimated levels equation, training spreads and residual-based cointegration test.
   */
  relation: EngleGrangerTest;
  /**
   * One-step errors in dependent units, starting after the first lags + 1 observations.
   */
  residuals: number[];
  /**
   * Change coefficients by increasing lag, dependent then hedge at each lag.
   */
  short_run: number[];
  /**
   * Largest absolute root of the conditional levels companion, holding the hedge path fixed.
   */
  spectral_radius: number;
  /**
   * Reason the forecast is withheld, if any.
   */
  unavailable?: string | null;
}
/**
 * Aligned chronological levels, deterministic terms, lag settings and forecast inputs in original units.
 */
export interface EcmSpec {
  /**
   * Assumed future hedge levels starting one step after training. Empty for estimation only.
   */
  future_x: number[];
  /**
   * Number of lagged changes of each series in the second step. Zero is allowed.
   */
  lags: number;
  /**
   * First-step deterministic terms and residual unit-root test lags.
   */
  relation: EngleGrangerSpec;
  /**
   * Weakly exogenous hedge levels on the same dates, in one consistent unit.
   */
  x: number[];
  /**
   * Dependent levels on consecutive equally spaced dates, oldest first.
   */
  y: number[];
}
/**
 * Ordered two-security cointegrating regression and residual test.
 */
export interface EngleGrangerSpec {
  /**
   * Fixed number of lagged residual changes in the second step.
   */
  lags: number;
  /**
   * First-step constant or constant and linear trend. Both are excluded
   * from the second step. The no-intercept case has no tabulated cutoffs here.
   */
  regression: AdfRegression;
}
/**
 * Structural economy model specification.
 */
export interface EconomySpec {
  /**
   * Constant c in equation units, one value per equation.
   */
  constant: number[];
  /**
   * Invertible n × n matrix A of current coefficients on the left side.
   */
  current: number[];
  /**
   * Positive number H of response periods, counting the impact period as the first.
   */
  horizon: number;
  /**
   * Levels of the n variables immediately before period zero. Omit to start at steady state.
   */
  initial?: number[] | null;
  /**
   * Supplied shocks in chronological T × k order. An empty path skips simulation.
   */
  innovations: number[];
  /**
   * Matrix B of n × n lag coefficients on the right side.
   */
  lagged: number[];
  /**
   * Matrix D of n × k innovation coefficients on the right side.
   */
  loadings: number[];
  /**
   * Nonempty, unique names for the k exogenous shocks in column order.
   */
  shocks: string[];
  /**
   * Nonempty, unique names for the n endogenous variables in column order.
   */
  variables: string[];
}
/**
 * Directional regression estimates and evidence for each matched sample, including Holm step-down adjusted_p_value across each group's available tests. Unverified depths suppress inference.
 */
export interface EncompassingFit {
  /**
   * Each group uses one issuer and reporting calendar.
   */
  groups: EncompassingGroup[];
}
/**
 * Pairwise directional tests for one forecast series.
 */
export interface EncompassingGroup {
  /**
   * Common origins for all directions and models.
   */
  sample: ComparisonSample;
  /**
   * Ordered model pairs. Empty if no origins matched.
   */
  tests: EncompassingTest[];
}
/**
 * Incremental value of one challenger after allowing constant bias in the baseline.
 */
export interface EncompassingTest {
  /**
   * Holm step-down probability across this group's available tests, absent when `p_value` is absent.
   */
  adjusted_p_value?: number | null;
  /**
   * Model whose actual-minus-forecast error is the response.
   */
  baseline: string;
  /**
   * Model supplying the challenger-minus-baseline regressor.
   */
  challenger: string;
  /**
   * Bias term in target units, absent for an unidentified regression.
   */
  intercept?: number | null;
  /**
   * Two-sided Student t test of a zero weight with N minus two degrees of freedom.
   */
  p_value?: number | null;
  /**
   * Unrestricted challenger weight, absent for an unidentified regression.
   */
  slope?: number | null;
  /**
   * Bartlett HAC standard error of the weight when supported.
   */
  std_error?: number | null;
  /**
   * Reason the test is unavailable, even when descriptive coefficients exist.
   */
  unavailable?: string | null;
}
/**
 * Frozen forecasts, matched release history and named models on a common fiscal ordinal schedule.
 */
export interface EncompassingSpec {
  /**
   * Frozen forecast schedule, at least two named models and dated outcomes.
   */
  evaluation: ForecastEvaluationSpec;
}
/**
 * Solved equilibrium values and convergence diagnostics.
 */
export interface EquilibriumFit {
  /**
   * Number H of response periods including impact.
   */
  horizon: number;
  /**
   * Reduced-form n × k effects of contemporaneous unit shocks.
   */
  impact: number[];
  /**
   * Largest equation error relative to the largest absolute term in that equation.
   * An equation with all terms equal to zero contributes zero.
   */
  max_relative_residual: number;
  /**
   * Number T of simulated periods.
   */
  periods: number;
  /**
   * Deviations from baseline in H × n × k order, starting on impact.
   */
  responses: number[];
  /**
   * Shock labels in impact and response column order.
   */
  shocks: string[];
  /**
   * Simulated levels in chronological T × n order, excluding the initial state.
   */
  simulation: number[];
  /**
   * Largest modulus among eigenvalues of the reduced-form transition matrix.
   */
  spectral_radius: number;
  /**
   * Levels that reproduce themselves with zero innovation, in variable order.
   */
  steady_state: number[];
  /**
   * Reduced-form n × n transition matrix from lagged to current variables.
   */
  transition: number[];
  /**
   * Variable labels in level, transition, impact and path order.
   */
  variables: string[];
}
/**
 * Structural coefficient selected for inference.
 */
export interface EstimatedParameter {
  /**
   * Exact model parameter name. The supplied value initializes estimation.
   */
  name: string;
  /**
   * Independent density. Mandatory for posterior estimation and sampling.
   */
  prior?: StructuralPrior | null;
}
/**
 * Estimates, likelihood, identification and state or posterior diagnostics.
 */
export interface EstimationFit {
  /**
   * Demeaning constants in observation order, zero where disabled.
   */
  centers: number[];
  /**
   * Date × variable × shock contributions in level units, excluding initial effects.
   */
  contributions: number[];
  /**
   * Negative Hessian of the selected objective in natural units, row-major.
   */
  curvature: number[];
  /**
   * Gaussian paths on lagged policy inputs before the oldest measurement
   * lag, in variable order, then standardized shocks from oldest to current.
   * Data exclude known trends.
   */
  filter: LinearStateFit;
  /**
   * Numerical rank of the stationary measurement moment Jacobian.
   */
  identification_rank: number;
  /**
   * Date-major deviations attributable to conditions preceding date zero.
   */
  initial_effect: number[];
  /**
   * Sum of squared jointly whitened prediction errors.
   */
  innovation_ss: number;
  /**
   * Date-major standardized marginal prediction errors, missing for masked cells.
   */
  innovations: (number | null)[];
  /**
   * Accepted quasi-Newton updates.
   */
  iterations: number;
  /**
   * Log marginal density by Laplace approximation at an interior posterior mode.
   */
  laplace?: number | null;
  /**
   * Log absolute Jacobian from unconstrained to natural coordinates.
   */
  log_jacobian: number;
  /**
   * Log density of observed, prefiltered cells only.
   */
  log_likelihood: number;
  /**
   * Sum of supplied independent log priors at the estimate.
   */
  log_prior: number;
  /**
   * Measurement axis.
   */
  observables: string[];
  /**
   * Free coefficient axis.
   */
  parameters: string[];
  /**
   * Optional simulation report.
   */
  posterior?: ModelPosterior | null;
  /**
   * Likelihood derivative in natural coordinates.
   */
  score: number[];
  /**
   * Structural policy derivatives in parameter order.
   */
  sensitivity: PolicySensitivity[];
  /**
   * Standardized shock axis.
   */
  shocks: string[];
  /**
   * Singular values of the column-normalized moment Jacobian.
   */
  singular_values: number[];
  /**
   * Date-major conditional means of structural levels.
   */
  smoothed_levels: number[];
  /**
   * Date-major conditional means of standardized innovations.
   */
  smoothed_shocks: number[];
  /**
   * Optional tempered posterior population and log marginal density.
   */
  tempered?: TemperedEstimate | null;
  /**
   * Selected natural parameter values.
   */
  values: number[];
  /**
   * Structural variable axis.
   */
  variables: string[];
}
/**
 * Monte Carlo diagnostics at retained parameter values.
 */
export interface ModelPosterior {
  /**
   * Bridge log marginal density with the normalized prior as reference.
   */
  bridge?: number | null;
  /**
   * Trajectories with invalid dynamics or energy loss above 1000 by chain.
   */
  divergences: number[];
  /**
   * Retained natural values in chain-major order if requested.
   */
  draws?: number[][] | null;
  /**
   * Geweke log marginal density with a truncated Gaussian reference in
   * unconstrained coordinates. Absent if the reference is unresolved.
   */
  geweke?: number | null;
  /**
   * Fraction of transitions changing state in each chain, including warm-up.
   */
  move_rate: number[];
  /**
   * Same discrepancy probability averaged over posterior draws.
   */
  posterior_predictive: number;
  /**
   * Fraction of prior proposals yielding usable stationary likelihoods.
   */
  prior_feasible: number;
  /**
   * Prior importance effective sample size divided by draw count.
   */
  prior_overlap: number;
  /**
   * Conditional predictive probability that the replicated whitened innovation sum of
   * squares exceeds the observed one, conditional on feasible prior draws.
   */
  prior_predictive?: number | null;
  /**
   * Means, variances, R-hat, batch ESS and standard errors in natural units.
   */
  summary: DrawSummary;
  /**
   * Flags low overlap, chain failures and untrustworthy evidence.
   */
  warnings: string[];
}
/**
 * Local derivatives per natural unit of a free parameter.
 */
export interface PolicySensitivity {
  /**
   * Row-major derivative of the impact of standardized shocks.
   */
  impact: number[];
  /**
   * Derivative of the equilibrium level vector.
   */
  levels: number[];
  /**
   * Row-major derivative of the transition on deviations.
   */
  transition: number[];
}
/**
 * Structural posterior population at unit likelihood power.
 */
export interface TemperedEstimate {
  /**
   * Final natural parameter vectors in particle order if requested.
   */
  draws?: number[][] | null;
  /**
   * Effective particle counts before each resampling.
   */
  ess: number[];
  /**
   * Accumulated log marginal density, including infeasible prior mass.
   */
  log_evidence: number;
  /**
   * Natural posterior means in parameter order.
   */
  mean: number[];
  /**
   * Fraction of accepted random-walk moves following each resampling.
   */
  move_rate: number[];
  /**
   * Fraction of prior proposals with a usable stationary likelihood.
   */
  prior_feasible: number;
  /**
   * Positive likelihood powers ending at one.
   */
  temperatures: number[];
  /**
   * Low overlap, poor mixing or disagreements with other evidence measures.
   */
  warnings: string[];
}
/**
 * Structural parameters, dated measurement definitions, observations, priors and estimation settings.
 */
export interface EstimationSpec {
  /**
   * Consecutive dates × observables in measurement units. Null marks a missing cell.
   */
  data: (number | null)[][];
  /**
   * Point estimator. Default evaluates the supplied calibration.
   */
  method?: EstimationMethod;
  /**
   * Fixed and initial parameters with strict optional bounds. The bijection
   * is identity, log distance to one bound, or logit between two bounds.
   */
  model: StructuralModelSpec;
  /**
   * Unique labels in data-column order.
   */
  observables: ModelObservation[];
  /**
   * Free parameters in output order. May be empty for a fixed evaluation.
   */
  parameters?: EstimatedParameter[];
  /**
   * Optional MCMC and predictive diagnostics at the selected starting point.
   */
  sampler?: ModelSampler | null;
  /**
   * Supply one positive scale per shock, or omit all for unit innovations.
   */
  shock_scales?: InnovationScale[];
  /**
   * Optional adaptive tempered SMC with a continuous parameter prior.
   */
  tempering?: ModelTempering | null;
}
/**
 * Affine measurement with independent white Gaussian error.
 */
export interface ModelObservation {
  /**
   * Remove observed sample mean after offsets and trends and use model deviations.
   * Likelihood then refers to the prefiltered series. Defaults to false.
   */
  demean?: boolean;
  /**
   * Standard deviation of independent measurement noise. Zero means exact.
   */
  error_sd?: number;
  /**
   * Unique label matching this data column.
   */
  name: string;
  /**
   * Known constant in measurement units. Defaults to zero.
   */
  offset?: number;
  /**
   * Weighted sum of dated levels, or deviations if demeaned.
   */
  terms: ObservationTerm[];
  /**
   * Known linear increment per model period from date zero. Defaults to zero.
   */
  trend?: number;
}
/**
 * Dated loading in one measurement equation.
 */
export interface ObservationTerm {
  /**
   * Lag if negative, current at zero, conditional forecast horizon if positive.
   */
  shift: number;
  /**
   * Exact endogenous variable label.
   */
  variable: string;
  /**
   * Multiplier converting levels to measurement units.
   */
  weight: number;
}
/**
 * Posterior simulation and evidence controls.
 */
export interface ModelSampler {
  /**
   * Proposal family.
   */
  kernel: ModelKernel;
  /**
   * Equal length chains with independent PCG64 stream selectors.
   */
  sampling: SamplingSpec;
  /**
   * Positive proposal standard deviation or leapfrog step size.
   */
  step_size: number;
}
/**
 * Independent chains with a common retention schedule.
 */
export interface SamplingSpec {
  /**
   * Initial transitions discarded per chain.
   */
  burn_in: number;
  /**
   * Positive number of independent chains.
   */
  chains: number;
  /**
   * Positive retained count per chain.
   */
  draws: number;
  /**
   * Also return individual draws in chain-major order.
   */
  retain: boolean;
  /**
   * PCG64 seed used with distinct stream selectors.
   */
  seed: number;
  /**
   * Positive transitions between retained iterations, including after burn-in.
   */
  thin: number;
}
/**
 * Scale of a declared white innovation before application of the policy impact.
 */
export interface InnovationScale {
  /**
   * Positive standard deviation in the innovation's equation units.
   */
  sd: number;
  /**
   * Exact model shock label.
   */
  shock: string;
}
/**
 * Adaptive likelihood tempering from the continuous structural prior.
 */
export interface ModelTempering {
  /**
   * Target effective fraction in (0,1) before systematic resampling.
   */
  ess_fraction: number;
  /**
   * Stop with an error if this many positive-temperature stages cannot reach one.
   */
  max_stages: number;
  /**
   * Number of independent prior proposals, at least two.
   */
  particles: number;
  /**
   * Include every equally weighted natural parameter draw at the endpoint.
   */
  retain: boolean;
  /**
   * Reproducible PCG64 stream seed.
   */
  seed: number;
  /**
   * Positive isotropic proposal standard deviation in unconstrained units.
   */
  step_size: number;
}
/**
 * Transition counts, probabilistic scores and calibration diagnostics.
 */
export interface EvaluateMigrationFit {
  /**
   * Mean sum of squared errors over grades, absent without mature observations.
   */
  brier?: number | null;
  /**
   * Issuer-clustered CR1 standard error of mean Brier loss.
   */
  brier_se?: number | null;
  /**
   * Downgrade ROC area including defaults, absent unless both classes occur.
   */
  downgrade_auc?: number | null;
  /**
   * Sum of forecast probabilities in the same layout as observed counts.
   */
  expected: number[][];
  /**
   * Grade labels in matrix order with default last.
   */
  grades: string[];
  /**
   * Number of outcomes assigned zero probability.
   */
  impossible: number;
  /**
   * Distinct issuers represented among scored observations.
   */
  issuers: number;
  /**
   * Mean negative log probability in nats, absent with no rows or any impossible outcome.
   */
  log_loss?: number | null;
  /**
   * Realized counts by performing starting grade and all ending states.
   */
  observed: number[][];
  /**
   * Zero-based indices used in all metrics.
   */
  scored_rows: number[];
  /**
   * Pending or censored observations excluded from scoring.
   */
  unavailable: number;
  /**
   * Reason for missing clustered uncertainty.
   */
  uncertainty_unavailable?: string | null;
}
/**
 * Grade distributions, observed transitions and issuer identifiers on the same ordered rating scale.
 */
export interface EvaluateMigrationSpec {
  /**
   * Inclusive outcome publication cutoff as a quarter ordinal.
   */
  as_of: number;
  /**
   * Best-to-worst performing grade labels, excluding the implicit default state.
   */
  grades: string[];
  /**
   * Positive forecast horizon in quarters shared by every prediction.
   */
  horizon: number;
  /**
   * One frozen forecast for each issuer and origin.
   */
  rows: MigrationOutcome[];
}
/**
 * Frozen borrower prediction and its observed horizon-end state.
 */
export interface MigrationOutcome {
  /**
   * Quarter the mature endpoint was available, required for observed states.
   */
  available?: number | null;
  /**
   * Realized grade including default, absent for incomplete follow-up.
   */
  end?: number | null;
  /**
   * Stable obligor identifier for clustered uncertainty.
   */
  issuer: string;
  /**
   * Decision quarter ordinal. Training and predictors must be frozen by then.
   */
  origin: number;
  /**
   * Predicted probabilities for every grade including default, summing to one.
   */
  probabilities: number[];
  /**
   * Zero-based starting grade, excluding default.
   */
  start: number;
}
/**
 * Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1.
 */
export interface EvaluateSignalsFit {
  /**
   * Scoring period used to select returns and exits.
   */
  as_of: number;
  /**
   * Benchmark series used throughout.
   */
  benchmark: string;
  /**
   * Cash series used after terminal proceeds are received.
   */
  cash: string;
  /**
   * Unselected signal releases, common to every horizon.
   */
  exclusions: SignalExclusion[];
  /**
   * Horizon-specific samples and estimates in requested order.
   */
  horizons: SignalHorizon[];
}
/**
 * A decision snapshot excluded before forming forward returns.
 */
export interface SignalExclusion {
  /**
   * Reason for exclusion from the decision universe.
   */
  reason: string;
  /**
   * Index in the original signal release list.
   */
  source_row: number;
}
/**
 * Signal evidence over one holding period, using all available decisions at that horizon.
 */
export interface SignalHorizon {
  /**
   * Number of periods held after entry.
   */
  horizon: number;
  /**
   * Outcomes by decision, security and requested delay, including unusable rows.
   */
  outcomes: SignalOutcome[];
  /**
   * Intercept and all characteristic slopes on complete excess-return rows.
   */
  premia: FamaMacBethFit;
  /**
   * Correlations and quantile returns based on arithmetic excess returns.
   */
  study: SignalStudy;
}
/**
 * Security and benchmark returns over exactly the same investment window.
 */
export interface SignalOutcome {
  /**
   * Compounded simple decimal return of the benchmark.
   */
  benchmark?: number | null;
  /**
   * Number of waiting periods before entry.
   */
  delay: number;
  /**
   * Security identifier from the decision snapshot.
   */
  entity: string;
  /**
   * Total minus benchmark, in decimal units. This can be below −1.
   */
  excess?: number | null;
  /**
   * Terminal event known at scoring through the end of this window, if any.
   */
  exit?: SignalExitKind | null;
  /**
   * Integer decision period before entry delay.
   */
  period: number;
  /**
   * Security total return in decimals, including cash reinvestment after exit.
   */
  total?: number | null;
  /**
   * Explanation for a missing excess return.
   */
  unavailable?: string | null;
}
/**
 * Fama–MacBeth cross-sectional results by entry delay.
 */
export interface FamaMacBethFit {
  /**
   * Results sorted by entry delay.
   */
  delays: FamaMacBethDelay[];
  /**
   * Number of periods held after each delay.
   */
  horizon: number;
  /**
   * Labels for coefficients and both covariance axes. Intercept first.
   */
  names: string[];
  /**
   * Bandwidth and interval coverage.
   */
  spec: FamaMacBethSpec;
}
/**
 * Date-weighted estimates and their joint covariance at a single entry delay.
 */
export interface FamaMacBethDelay {
  /**
   * Average intercept and premia in decimal return per predictor unit.
   */
  coefficients: DateMean[];
  /**
   * Calendar HAC covariance of mean coefficients in the same order on both axes.
   * Absent when calendar support is insufficient for inference.
   */
  covariance?: number[][] | null;
  /**
   * Time-ordered coefficient estimates, including failed dates.
   */
  dates: FamaMacBethDate[];
  /**
   * Waiting periods before the holding window begins.
   */
  delay: number;
}
/**
 * One cross-sectional regression using the available entities at a date.
 */
export interface FamaMacBethDate {
  /**
   * Intercept followed by slopes in panel order, absent for unsupported fits.
   */
  coefficients?: number[] | null;
  /**
   * Number of entities in the decision universe.
   */
  eligible: number;
  /**
   * Number with observed returns and complete characteristics.
   */
  matched: number;
  /**
   * Historical decision period.
   */
  period: number;
  /**
   * Reason this date was excluded from cross-date inference.
   */
  unavailable?: string | null;
}
/**
 * Cross-sectional regression inference settings.
 */
export interface FamaMacBethSpec {
  /**
   * Maximum lag in decision periods. Direct studies use Bartlett weights and require at least horizon minus one.
   */
  bandwidth: number;
  /**
   * Two-sided pointwise confidence level in (0, 1), default 0.95.
   */
  level?: number;
}
/**
 * Signal predictiveness by entry delay, keeping the investment horizon fixed.
 */
export interface SignalStudy {
  /**
   * Signal decay profile, sorted by delay.
   */
  delays: SignalDelay[];
  /**
   * Number of periods held after each delay.
   */
  horizon: number;
  /**
   * Characteristic, quantile count, confidence and inference settings.
   */
  spec: SignalSpec;
}
/**
 * Cross-sectional history and independent date averages at a fixed entry delay.
 */
export interface SignalDelay {
  /**
   * Each decision cross section, oldest first.
   */
  dates: SignalDate[];
  /**
   * Number of periods waited before entry.
   */
  delay: number;
  /**
   * Mean information coefficient across dates.
   */
  ic: DateMean;
  /**
   * Mean holding-period returns in ascending signal order.
   */
  quantiles: DateMean[];
  /**
   * Mean rank information coefficient across dates.
   */
  rank_ic: DateMean;
  /**
   * Mean paired high-minus-low return over dates with both portfolios.
   */
  spread: DateMean;
}
/**
 * A single cross section of signal and holding-period performance.
 */
export interface SignalDate {
  /**
   * Number initially assigned to each quantile from low to high.
   */
  counts: number[];
  /**
   * Members with an observable signal at the decision.
   */
  eligible: number;
  /**
   * Pearson correlation on matched entities.
   */
  ic?: number | null;
  /**
   * Members with both signal and realized return.
   */
  matched: number;
  /**
   * Decision period before waiting and holding.
   */
  period: number;
  /**
   * Decimal mean returns. Empty and incompletely observed portfolios are absent.
   */
  quantiles: (number | null)[];
  /**
   * Spearman correlation using average ranks for ties on matched entities.
   */
  rank_ic?: number | null;
  /**
   * Highest minus lowest portfolio return when both are observed.
   */
  spread?: number | null;
  /**
   * Reason for missing correlations.
   */
  unavailable?: string | null;
}
/**
 * Characteristics and portfolio choices for signal research.
 */
export interface SignalSpec {
  /**
   * Largest lag in decision periods. Direct studies use Bartlett weights and require at least horizon minus one.
   */
  bandwidth: number;
  /**
   * Two-sided pointwise confidence level in (0, 1), default 0.95.
   */
  level?: number;
  /**
   * At least two equally weighted portfolios, sorted low to high.
   */
  quantiles: number;
  /**
   * Exact name of a panel characteristic. Larger scores enter higher portfolios.
   */
  signal: string;
}
/**
 * Dated security signals and decimal returns, benchmark and exit information, and holding horizons in periods.
 */
export interface EvaluateSignalsSpec {
  /**
   * Last inclusive scoring period for returns and events.
   */
  as_of: number;
  /**
   * Identifier of the common benchmark in returns, for example an index or cash.
   */
  benchmark: string;
  /**
   * Identifier of the reinvestment series after an exit. May equal benchmark.
   */
  cash: string;
  /**
   * Distinct waiting periods after each decision before investing. Zero enters immediately.
   */
  delays: number[];
  /**
   * At most one terminal event per security. Missing returns never imply an exit.
   */
  exits?: SignalExit[];
  /**
   * Distinct positive holding lengths, for example 1, 3, 6 and 12 on a monthly grid.
   */
  horizons: number[];
  /**
   * Pointwise two-sided confidence level strictly between zero and one.
   */
  level: number;
  /**
   * Column names for all predictors and controls in the cross-sectional regression.
   */
  names: string[];
  /**
   * Count of equally weighted portfolios sorted low to high, at least two.
   */
  quantiles: number;
  /**
   * Single-period simple decimal total returns for securities, benchmark and cash.
   * A terminal return must include the value of exit proceeds.
   */
  returns: ReturnRelease[];
  /**
   * Exact name in names for correlations and sorted portfolios.
   */
  signal: string;
  /**
   * Membership and characteristics available at each decision, including revisions.
   */
  signals: SignalRelease[];
}
/**
 * Exit of a security with proceeds measured by its last return observation.
 */
export interface SignalExit {
  /**
   * First observable period of the event, at or after the exit.
   */
  available: number;
  /**
   * Security identifier. Use a new identifier following any relisting.
   */
  entity: string;
  /**
   * Economic reason the security ceases trading.
   */
  kind: SignalExitKind;
  /**
   * Last period earning a security return, inclusive.
   */
  period: number;
}
/**
 * Realized total return over a single period, including any distributions.
 */
export interface ReturnRelease {
  /**
   * First observable period, at or after the end of the return interval.
   */
  available: number;
  /**
   * Security identifier, matched exactly to the investment universe.
   */
  entity: string;
  /**
   * Period ending the return interval, on the decision grid.
   */
  period: number;
  /**
   * Simple decimal return of at least −1, or an explicit missing value.
   */
  value?: number | null;
}
/**
 * Characteristic snapshot and universe membership for one investment decision.
 */
export interface SignalRelease {
  /**
   * First observable period. A release after t cannot revise the historical decision.
   */
  available: number;
  /**
   * Security identifier, matched exactly to realized returns.
   */
  entity: string;
  /**
   * Membership at this release, defaulting to true.
   */
  member?: boolean;
  /**
   * Decision period t, on the common consecutive integer grid.
   */
  period: number;
  /**
   * One finite value or explicit missing observation per characteristic in declared order.
   */
  values: (number | null)[];
}
/**
 * Horizon-specific calibration and discrimination with censoring and support diagnostics.
 */
export interface EvaluateSurvivalFit {
  /**
   * Weighted concordance of cases versus all known controls, half credit for ties.
   */
  auc?: number | null;
  /**
   * Delete-issuer jackknife standard error of concordance.
   */
  auc_se?: number | null;
  /**
   * Mean squared error adjusted for right censoring.
   */
  brier?: number | null;
  /**
   * Delete-issuer jackknife standard error of the Brier score.
   */
  brier_se?: number | null;
  /**
   * Number right censored before the horizon in the mature sample.
   */
  censored: number;
  /**
   * Number of mature and available records, including censored records.
   */
  count: number;
  /**
   * Mean forecast probability across the mature sample.
   */
  expected?: number | null;
  /**
   * Distinct issuer clusters among the evaluated records.
   */
  issuers: number;
  /**
   * Estimated cumulative incidence of the target.
   */
  observed?: number | null;
  /**
   * Delete-issuer jackknife standard error of cumulative incidence.
   * Withheld alongside `auc_se` when the full-sample or any delete-issuer
   * replicate lacks a defined AUC (missing target exits or controls).
   */
  observed_se?: number | null;
  /**
   * Number awaiting horizon maturity or release.
   */
  pending: number;
  /**
   * Reasons that particular scores or sampling uncertainties could not be resolved.
   */
  warnings: string[];
}
/**
 * Dated probability forecasts and follow-up through the scoring cutoff with issuer identifiers for repeated observations.
 */
export interface EvaluateSurvivalSpec {
  /**
   * Inclusive quarter ordinal through which results may be observed.
   */
  as_of: number;
  /**
   * Target exit. Other first exits are controls in the probability forecast.
   */
  cause: ExitCause;
  /**
   * Positive number of quarters in every forecast window.
   */
  horizon: number;
  /**
   * Common risk population of all predictions.
   */
  population: RiskPopulation;
  /**
   * One record per risk entity and origin. Keep censored records.
   */
  rows: SurvivalForecast[];
}
/**
 * One frozen prediction and first-exit follow-up through a common horizon.
 */
export interface SurvivalForecast {
  /**
   * First quarter when this follow-up record was known.
   */
  available: number;
  /**
   * First exit at the end of observed follow-up. Null means no exit was seen.
   */
  event?: ExitCause | null;
  /**
   * Required loan key within issuer for facilities, absent for borrowers.
   */
  facility?: string | null;
  /**
   * Borrower key for ownership and uncertainty clustering.
   */
  issuer: string;
  /**
   * Completed quarters after origin up to first exit, censoring or horizon.
   */
  observed: number;
  /**
   * Calendar quarter ordinal at whose close the forecast was frozen.
   */
  origin: number;
  /**
   * Predicted cumulative probability of the specified cause by the horizon, from zero to one inclusive.
   */
  probability: number;
  /**
   * Latest quarter of training information, at or before origin.
   */
  trained_through: number;
}
/**
 * One issuer's daily security returns and announcement sessions.
 */
export interface EventAsset {
  /**
   * Distinct session IDs, one per announcement. Map after-close news to the next session.
   */
  announcements: number[];
  /**
   * Unique nonempty issuer label, shared by all events on this series.
   */
  issuer: string;
  /**
   * Simple decimal total returns on the market calendar. Null means unobserved.
   */
  returns: (number | null)[];
}
/**
 * One decision's allocation and scoring status, indexed to the source row.
 */
export interface EventDecision {
  /**
   * Reason for exclusion from scoring: future, pending or censored.
   * Absent for a mature observed outcome.
   */
  exclusion?: string | null;
  /**
   * Calendar days to a realized event, only for scored events.
   */
  lead_days?: number | null;
  /**
   * Selected by the probability ranking.
   */
  model: boolean;
  /**
   * Selected after applying documented overrides.
   */
  overridden: boolean;
  /**
   * Selected by the original policy flags.
   */
  policy: boolean;
  /**
   * Zero-based input row.
   */
  row: number;
}
/**
 * Event calibration, ranking and decision outcomes on a frozen review sample.
 */
export interface EventEvaluation {
  /**
   * Inclusive evaluation cutoff.
   */
  as_of: _common.DateWire;
  /**
   * Review limit applied independently on each decision date.
   */
  capacity: number;
  /**
   * Allocation and exclusion status in input order, including pending rows.
   */
  decisions: EventDecision[];
  /**
   * Statistics by incumbent grade for scored decisions with a grade.
   */
  grades: {
    [k: string]: EventMetrics;
  };
  /**
   * Event definition supplied by the caller.
   */
  outcome: string;
  /**
   * Combined statistics for all scored decisions.
   */
  overall: EventMetrics;
  /**
   * Statistics by segment for scored decisions.
   */
  segments: {
    [k: string]: EventMetrics;
  };
  /**
   * Statistics by vintage for scored decisions.
   */
  vintages: {
    [k: string]: EventMetrics;
  };
}
/**
 * Calibration, discrimination and review counts on the same mature sample.
 */
export interface EventMetrics {
  /**
   * ROC area with half credit for equal scores. Absent unless both classes occur.
   */
  auc?: number | null;
  /**
   * Mean squared probability error, absent on an empty sample.
   */
  brier?: number | null;
  /**
   * Number of mature, available and uncensored entity decisions.
   */
  count: number;
  /**
   * Expected event count, the sum of forecast probabilities.
   */
  expected: number;
  /**
   * Number of observations with infinite log loss. Probabilities are never clipped.
   */
  impossible: number;
  /**
   * Mean negative log likelihood in nats. Absent on an empty sample or
   * when a realized outcome had zero assigned probability (infinite loss).
   */
  log_loss?: number | null;
  /**
   * Mean forecast probability, absent on an empty sample.
   */
  mean_probability?: number | null;
  /**
   * Highest predicted probabilities up to the per-date limit.
   */
  model: ReviewMetrics;
  /**
   * Number of realized events.
   */
  observed: number;
  /**
   * Realized fraction, absent on an empty sample.
   */
  observed_rate?: number | null;
  /**
   * Realized over expected event count, absent with zero expected events.
   */
  observed_to_expected?: number | null;
  /**
   * Policy flags after documented overrides, at the same limit.
   */
  overridden: ReviewMetrics;
  /**
   * Number of evaluated rows with an override instruction.
   */
  overrides: number;
  /**
   * Original policy flags up to the per-date limit.
   */
  policy: ReviewMetrics;
}
/**
 * Review outcomes among scored trials, with no capacity reassignment.
 */
export interface ReviewMetrics {
  /**
   * Reviews with no event during the observation window.
   */
  false_alerts: number;
  /**
   * Reviews followed by the target event.
   */
  hits: number;
  /**
   * Mean calendar days from decision to event among hits, absent without hits.
   */
  mean_lead_days?: number | null;
  /**
   * Events among entities outside this queue.
   */
  missed: number;
  /**
   * Hits divided by reviews, absent without reviews.
   */
  precision?: number | null;
  /**
   * Hits divided by events, absent without events.
   */
  recall?: number | null;
  /**
   * Reviews with a mature, observed outcome.
   */
  reviewed: number;
}
/**
 * Dated probability forecasts, observed events, policy flags and review capacity.
 */
export interface EventEvaluationSpec {
  /**
   * Inclusive date when outcomes must be mature and available.
   */
  as_of: _common.DateWire;
  /**
   * Maximum number of reviews available on each decision date, across segments.
   */
  capacity: number;
  /**
   * Shared, nonempty name of the event being predicted, such as default.
   */
  outcome: string;
  /**
   * One forecast per entity and decision date in original input order.
   */
  rows: EventObservation[];
}
/**
 * A dated binary forecast, policy information and subsequent observation.
 * Each decision is a separate trial, even for a previously evaluated entity.
 */
export interface EventObservation {
  /**
   * True if observation ended before the event window was resolved.
   */
  censored?: boolean;
  /**
   * Date when the probability, flags, grade and group labels were frozen.
   */
  decision: _common.DateWire;
  /**
   * Stable entity identifier. This breaks ranking ties in ascending lexical order.
   */
  entity: string;
  /**
   * First event in (decision, maturity]. An absent event means no event
   * only once a complete, uncensored outcome window is available.
   */
  event_date?: _common.DateWire | null;
  /**
   * Optional incumbent risk grade known at the decision.
   */
  grade?: string | null;
  /**
   * Inclusive last date in the forecast window, strictly after the decision.
   */
  maturity: _common.DateWire;
  /**
   * Outcome release date. Defaults to maturity. A late release delays evaluation.
   */
  outcome_available?: _common.DateWire | null;
  /**
   * Optional replacement policy signal, evaluated in a separate queue.
   */
  override_flag?: boolean | null;
  /**
   * Nonblank contemporaneous rationale required exactly when an override is supplied.
   */
  override_reason?: string | null;
  /**
   * Original policy signal before any override.
   */
  policy_flag: boolean;
  /**
   * Forecast event probability as a fraction in the closed interval [0, 1].
   */
  probability: number;
  /**
   * Segment membership known at the decision.
   */
  segment: string;
  /**
   * Last training observation date, when applicable. Must precede the decision.
   */
  trained_through?: _common.DateWire | null;
  /**
   * Vintage identifier known at the decision.
   */
  vintage: string;
}
/**
 * Event returns, cumulative abnormal returns and uncertainty with overlap diagnostics.
 */
export interface EventStudyFit {
  /**
   * Event rows in asset and announcement input order, including overlapping windows.
   */
  events: AnnouncementEffect[];
  /**
   * Pointwise Student-t lower bound for the mean, if supported.
   */
  lower?: number | null;
  /**
   * Number of complete event windows included in the mean.
   */
  matched: number;
  /**
   * Equal-event mean cumulative abnormal return, in decimal units.
   */
  mean_car?: number | null;
  /**
   * Two-sided test probability for zero mean cumulative abnormal return.
   */
  p_value?: number | null;
  /**
   * Two-way CR1 standard error by issuer and announcement session, when supported.
   */
  std_error?: number | null;
  /**
   * Reason for withholding mean inference, including unresolved market-model arithmetic.
   */
  unavailable?: string | null;
  /**
   * Pointwise Student-t upper bound for the mean, if supported.
   */
  upper?: number | null;
  /**
   * Regression diagnostics and cautions about interpretation.
   */
  warnings: string[];
}
/**
 * Ordered trading sessions, aligned decimal market and issuer returns, announcement dates and estimation and event windows in sessions.
 */
export interface EventStudySpec {
  /**
   * Sessions after the announcement included in the cumulative abnormal return.
   */
  after: number;
  /**
   * Issuer panels using the same trading calendar, currency and distribution treatment.
   */
  assets: EventAsset[];
  /**
   * Sessions before the announcement included in the cumulative abnormal return.
   */
  before: number;
  /**
   * Number of preceding sessions used to estimate each market model, at least three.
   */
  estimation: number;
  /**
   * Sessions omitted between the estimation sample and start of the event window.
   */
  gap: number;
  /**
   * Two-sided coverage fraction in (0, 1) for the mean event effect.
   */
  level: number;
  /**
   * Simple decimal total market returns, in session order, each at least −1.
   */
  market: number[];
  /**
   * Strictly increasing common trading-session IDs, with no omitted trading days.
   */
  sessions: number[];
}
/**
 * Annotation on a horizontal coordinate, rendered by the consuming application.
 */
export interface ExhibitAnnotation {
  /**
   * Plain Unicode. Escape for each rendering destination.
   */
  text: string;
  /**
   * Apply only to panels containing this variable. Omit to annotate all panels.
   */
  variable?: string | null;
  /**
   * Position on the x axis, within the displayed range of each receiving panel.
   */
  x: number;
}
/**
 * Full-precision limits, with one pair per coordinate.
 */
export interface ExhibitBand {
  /**
   * Statistical meaning of these limits.
   */
  kind: ExhibitInterval;
  /**
   * Stored central coverage in (0,1). Absent exactly for sensitivity envelopes.
   */
  level?: number | null;
  /**
   * Lower limits. Both endpoints are absent when inference is unavailable.
   */
  lower: (number | null)[];
  /**
   * Upper limits, no smaller than the corresponding lower limits.
   */
  upper: (number | null)[];
}
/**
 * One measured path, uniquely identified by variable, shock and group.
 *
 * A missing ordinate breaks a line and its interval. Endpoints may be
 * unavailable for a reported estimate. Renderers must preserve those gaps.
 */
export interface ExhibitSeries {
  /**
   * Optional stored limits. Selection never changes coverage.
   */
  band?: ExhibitBand | null;
  /**
   * Optional cohort, regime or scenario.
   */
  group?: string | null;
  /**
   * Optional impulse or intervention label.
   */
  shock?: string | null;
  /**
   * Unit of y and its limits, without implicit conversion.
   */
  unit: string;
  /**
   * Exact outcome or statistic name.
   */
  variable: string;
  /**
   * Strictly increasing horizontal coordinates in the exhibit's x unit.
   */
  x: number[];
  /**
   * Optional category names aligned with x, for example industry labels.
   */
  x_labels?: string[] | null;
  /**
   * Original estimates aligned with x, preserving absent points.
   */
  y: (number | null)[];
}
/**
 * Full complex filter response on the requested grid.
 */
export interface FilterResponseFit {
  /**
   * Filter and supplied parameters.
   */
  filter: ResponseFilter;
  /**
   * Frequencies in cycles per observation.
   */
  frequency: number[];
  /**
   * Dimensionless amplitude response.
   */
  gain: number[];
  /**
   * Quadrature weights using negative exponent convention.
   */
  imaginary: number[];
  /**
   * Signed angle in radians, absent at gain zero.
   */
  phase: (number | null)[];
  /**
   * Signed in-phase weights.
   */
  real: number[];
}
/**
 * Posterior summaries conditional on the training fit and path selection policy.
 */
export interface TvpVarFit {
  /**
   * Initial discarded sweeps.
   */
  burn_in: number;
  /**
   * Coefficient random-walk covariance in row-major equation/term order,
   * empty for fixed coefficients. The fit reports the posterior mean.
   */
  coefficient_steps: number[];
  /**
   * Smoothed coefficient means by date, equation and term, beginning at training.
   */
  coefficients: number[];
  /**
   * Mean reduced innovation covariance by post-training date then row-major series.
   */
  covariance: number[];
  /**
   * Eligible draws by sweep, empty when retention was disabled.
   */
  draws: TvpVarDraw[];
  /**
   * Mean conditional path freezing each draw's final parameters, step then series.
   */
  forecasts: number[];
  /**
   * Innovation covariance of each loading row in row-major order, beginning
   * at equation two. Empty for fixed loadings. The fit reports posterior means.
   */
  loading_steps: number[][];
  /**
   * Smoothed recursive loadings by date then strict lower triangle in row order.
   */
  loadings: number[];
  /**
   * Smoothed log structural variance means by date then series.
   */
  log_variance: number[];
  /**
   * Series, lag order, intercept and horizon used throughout.
   */
  model: VarSpec;
  /**
   * Number of smoothed post-training dates.
   */
  n_obs: number;
  /**
   * Pointwise predictive tenth percentiles by horizon then series.
   */
  p10: number[];
  /**
   * Pointwise predictive medians by horizon then series.
   */
  p50: number[];
  /**
   * Pointwise predictive ninetieth percentiles by horizon then series.
   */
  p90: number[];
  /**
   * Future paths including state and observation shocks, step then series.
   * Batch diagnostics refer to the eligible draw sequence.
   */
  predictive: DrawSummary;
  /**
   * Number of thinned paths excluded by the stability rule.
   */
  rejected: number;
  /**
   * Means of draw-specific responses and shares, in requested date order.
   */
  responses: TvpResponse[];
  /**
   * Eligible path count used for all summaries.
   */
  retained: number;
  /**
   * Seed used for the chain and future trajectories.
   */
  seed: number;
  /**
   * Selection rule applied to complete parameter paths.
   */
  stability: TvpStability;
  /**
   * Fraction of eligible paths locally stable at each post-training date.
   */
  stable_probability: number[];
  /**
   * Selected terminal coefficients in equation and term order, with sampling diagnostics.
   */
  terminal: DrawSummary;
  /**
   * Sweeps between candidate paths.
   */
  thin: number;
  /**
   * Number of rows used to initialize parameters before smoothing.
   */
  training: number;
  /**
   * OLS training coefficients, equation then optional intercept and lag-major series.
   */
  training_coefficients: number[];
  /**
   * Training innovation covariance, row-major, using the ML divisor.
   */
  training_covariance: number[];
  /**
   * Log variance innovation variances in series order, empty for fixed
   * covariance. The fit reports posterior means.
   */
  volatility_steps: number[];
}
/**
 * A complete eligible posterior state path and one future predictive trajectory.
 */
export interface TvpVarDraw {
  /**
   * Coefficient random-walk covariance in row-major equation/term order,
   * empty for fixed coefficients. The fit reports the posterior mean.
   */
  coefficient_steps: number[];
  /**
   * Date, equation, optional intercept and then lag-major series.
   */
  coefficients: number[];
  /**
   * Date then row-major reduced innovation covariance in squared series units.
   */
  covariance: number[];
  /**
   * Terminal-parameter conditional path without future shocks, step then series.
   */
  forecasts: number[];
  /**
   * One-based sweep number including burn-in and skipped sweeps.
   */
  iteration: number;
  /**
   * Innovation covariance of each loading row in row-major order, beginning
   * at equation two. Empty for fixed loadings. The fit reports posterior means.
   */
  loading_steps: number[][];
  /**
   * Date then strictly lower triangle by row of recursive innovation regressions.
   */
  loadings: number[];
  /**
   * Date then series, natural log of each structural innovation variance.
   */
  log_variance: number[];
  /**
   * Future simulation including state changes and observation shocks, step then series.
   */
  predictive: number[];
  /**
   * Frozen-parameter structural analysis at requested dates.
   */
  responses: TvpResponse[];
  /**
   * Frozen-date companion spectral radii, one per post-training row.
   */
  spectral_radius: number[];
  /**
   * Log variance innovation variances in series order, empty for fixed
   * covariance. The fit reports posterior means.
   */
  volatility_steps: number[];
}
/**
 * Frozen-date recursive response paths and forecast error variance shares.
 */
export interface TvpResponse {
  /**
   * Zero-based input row at which dynamics and contemporaneous impact are frozen.
   */
  date: number;
  /**
   * Variance shares at steps one through horizon, then response and shock.
   */
  fevd: number[];
  /**
   * Original-unit responses to unit variance shocks from impact through horizon,
   * flattened by horizon, response and shock.
   */
  irf: number[];
}
/**
 * Particle evidence, calibration probabilities and chronological or tempering diagnostics.
 */
export interface ParticleFit {
  /**
   * Log of the estimated marginal density of the observed data in level units.
   */
  log_evidence: number;
  /**
   * Final weighted calibration probabilities in input order before the last mutation.
   */
  posterior: number[];
  /**
   * Sum of pointwise minima of prior and posterior probabilities.
   */
  prior_overlap: number;
  /**
   * One summary per date for the filter and SMC², or per power for tempered SMC.
   */
  stages: ParticleStage[];
  /**
   * True if a stage has fewer than two effective state or nontrivial outer draws.
   * A false flag does not establish Monte Carlo accuracy.
   */
  unreliable: boolean;
}
/**
 * Summary at a date or likelihood power, before outer resampling and mutation.
 */
export interface ParticleStage {
  /**
   * Proposals accepted after the full likelihood correction.
   */
  accepted: number;
  /**
   * Mean of the latest conditional level estimates under the updated outer weights.
   */
  filtered: number;
  /**
   * Contribution to the log marginal likelihood, including any particle exchange.
   */
  log_increment: number;
  /**
   * Effective parameter sample size, one for the ordinary filter.
   */
  parameter_ess: number;
  /**
   * State particles per parameter after any adaptive exchange.
   */
  particles: number;
  /**
   * Number of processed dates including missing observations.
   */
  periods: number;
  /**
   * Mean observable before the latest observation under the preceding parameter weights.
   * At a tempering step this uses the preceding power's weights.
   */
  predicted: number;
  /**
   * Whether systematic outer resampling and one Metropolis sweep took place.
   */
  resampled: boolean;
  /**
   * Proposals rejected by the delayed-acceptance screen.
   */
  screened: number;
  /**
   * Smallest effective state sample size across the current parameter population.
   */
  state_ess: number;
  /**
   * Current likelihood power, always one for chronological filtering.
   */
  temperature: number;
}
/**
 * Chronological rolling estimates, one row per right endpoint.
 */
export interface RollingFit {
  /**
   * Estimated intercept and slopes in original units, by window.
   */
  coefficients: number[][];
  /**
   * Last observed period of each window, inclusive.
   */
  end_periods: number[];
  /**
   * Pointwise two-sided coverage probability.
   */
  level: number;
  /**
   * Lower pointwise confidence limits, null for unresolved variance.
   */
  lower: (number | null)[][];
  /**
   * Coefficient labels in matrix column order, intercept first when fitted.
   */
  names: string[];
  /**
   * HAC standard errors by window and coefficient.
   */
  std_errors: number[][];
  /**
   * Upper pointwise confidence limits, null for unresolved variance.
   */
  upper: (number | null)[][];
}
/**
 * Realized path and decision-time expectations under successive information sets.
 */
export interface TransitionFit {
  /**
   * Binding dates including weak equalities, one list per bound.
   */
  active_dates: number[][];
  /**
   * Raw residuals less lower multipliers plus upper multipliers in equation order.
   */
  adjusted_residuals: number[][];
  /**
   * Pair labels for the multiplier and binding-date axes.
   */
  bounds: TransitionBound[];
  /**
   * Largest absolute bound violation or complementary slackness product.
   */
  complementarity_error: number;
  /**
   * Dates numbered from zero.
   */
  dates: number[];
  /**
   * Equation columns in residual order.
   */
  equations: string[];
  /**
   * Realized innovation values by date and shock.
   */
  innovations: number[][];
  /**
   * Total regime solves or Newton updates across all information sets.
   */
  iterations: number;
  /**
   * Next-period levels anticipated at each decision, before subsequent surprises.
   */
  leads: number[][];
  /**
   * Nonnegative multipliers in residual units, date by bound.
   */
  lower_multipliers: number[][];
  /**
   * Maximum of adjusted, projected, complementarity and boundary errors.
   */
  max_error: number;
  /**
   * Solver and interpretation of residuals.
   */
  method: TransitionMethod;
  /**
   * Realized levels by date and variable.
   */
  path: number[][];
  /**
   * Raw equation values at decision-time leads. OccBin uses linearized equations.
   */
  residuals: number[][];
  /**
   * Innovation columns in declaration order.
   */
  shocks: string[];
  /**
   * Last anticipated lead, at the first date outside the reported path.
   */
  terminal: number[];
  /**
   * Largest terminal departure from the reference steady state, in levels.
   */
  terminal_distance: number;
  /**
   * Largest absolute departure of a terminal lead from its boundary equation.
   */
  terminal_error: number;
  /**
   * Nonnegative multipliers in residual units, date by bound.
   */
  upper_multipliers: number[][];
  /**
   * Level columns in the model's solution order.
   */
  variables: string[];
  /**
   * Forecast origin used for each realized date.
   */
  vintages: number[];
}
/**
 * Pair an equation with a scalar variable for complementarity.
 *
 * With the variable at its lower bound, the equation residual must be
 * nonnegative. At the upper bound it must be nonpositive. Interior values
 * require a zero residual. Distinct bounds use distinct equations and variables.
 */
export interface TransitionBound {
  /**
   * Residual label, for example an interest-rate rule in actual-minus-shadow units.
   */
  equation: string;
  /**
   * Inclusive floor in levels. Omit for no floor.
   */
  lower?: number | null;
  /**
   * Inclusive ceiling in levels. Omit for no ceiling.
   */
  upper?: number | null;
  /**
   * Variable name on the model axis.
   */
  variable: string;
}
/**
 * Complete risk forecast schedule and inference on the successfully matched sample.
 */
export interface RiskReplay {
  /**
   * Backtest on successful forecasts, absent if none succeeded.
   */
  backtest?: RiskBacktest | null;
  /**
   * Number of missing or failed forecasts.
   */
  failed: number;
  /**
   * Chronological target records including failures.
   */
  forecasts: RiskAttempt[];
}
/**
 * VaR breach frequency, clustering, severity and joint ES calibration.
 */
export interface RiskBacktest {
  /**
   * Count of outcomes strictly below the forecast quantile.
   */
  breaches: number;
  /**
   * Joint test of unconditional coverage and independence.
   */
  conditional_coverage: RiskTest;
  /**
   * Expected count under correct conditional coverage.
   */
  expected_breaches: number;
  /**
   * First-order Markov alternative against independent breach indicators.
   */
  independence: RiskTest;
  /**
   * Joint test of zero mean quantile and expected shortfall identification scores.
   */
  joint_calibration: RiskTest;
  /**
   * Unconditional coverage test of a breach frequency of one minus confidence.
   */
  kupiec: RiskTest;
  /**
   * Mean signed outcome on breach dates, absent without a breach.
   */
  mean_breach_actual?: number | null;
  /**
   * Mean of VaR minus actual over breaches in original units, absent without a breach.
   */
  mean_exceedance?: number | null;
  /**
   * Number of scored forecasts, excluding any failed replay attempts.
   */
  n_obs: number;
  /**
   * Confidence and joint test lag policy used.
   */
  spec: RiskSpec;
  /**
   * Count of exact ties, excluded from breaches.
   */
  ties: number;
  /**
   * Adjacent transition counts indexed by prior then current status.
   * Index 0 denotes a nonbreach, index 1 a breach.
   *
   * @minItems 2
   * @maxItems 2
   */
  transitions: [[number, number], [number, number]];
}
/**
 * Upper-tail chi-squared inference, with an explicit reason if unidentified.
 */
export interface RiskTest {
  /**
   * Degrees of freedom of the asymptotic reference distribution.
   */
  df: number;
  /**
   * Probability of at least this statistic under the null hypothesis.
   */
  p_value?: number | null;
  /**
   * Likelihood ratio or joint Wald statistic when identified.
   */
  statistic?: number | null;
  /**
   * Reason the statistic and probability are absent.
   */
  unavailable?: string | null;
}
/**
 * Lower-tail confidence and inference choices for matched forecasts.
 */
export interface RiskSpec {
  /**
   * Largest Bartlett lag for joint VaR and ES scores, below the number
   * of scheduled observations. Zero (default) uses only the same date.
   */
  bandwidth?: number;
  /**
   * VaR and ES confidence in (0.5, 1), e.g. 0.99 for the worst 1%.
   */
  confidence: number;
}
/**
 * A scheduled risk forecast together with the subsequently realized outcome.
 */
export interface RiskAttempt {
  /**
   * Signed decimal return or P&L over the target period.
   */
  actual: number;
  /**
   * True when the realized outcome falls strictly below VaR. Ties are
   * false and failed or missing forecasts have no classification.
   */
  breached?: boolean | null;
  /**
   * Signed forecast tail mean if supplied or successfully estimated.
   */
  es?: number | null;
  /**
   * Reason for a missing forecast. A failed date is never bridged for transitions.
   */
  failure?: string | null;
  /**
   * Last training date or external issue period, absent for a missing submission.
   */
  issued?: number | null;
  /**
   * Target period ordinal.
   */
  period: number;
  /**
   * Earliest inclusive training period for replayed fits, absent for external forecasts.
   */
  training_start?: number | null;
  /**
   * Signed forecast quantile when available.
   */
  var?: number | null;
}
/**
 * A fitted VAR. All arrays are flat in row-major order, with the last axis
 * varying fastest. Let k be the number of series, p the lag order and H
 * the requested horizon. Response and shock axes follow the series names.
 */
export interface VarFit {
  /**
   * One row per response. Each row contains the optional intercept first,
   * then k slopes for lag one, k for lag two, and so on through lag p.
   */
  coefficients: number[];
  /**
   * k × k innovation cross-products divided by n_obs, in squared or
   * cross-series units. No residual degrees-of-freedom correction is applied.
   */
  covariance: number[];
  /**
   * Contributions of the equation constants, n_obs × k. Zero without intercepts.
   */
  deterministic: number[];
  /**
   * Forecast error variance shares, H × k × k in step, response, shock
   * order. Step h uses squared responses from impact through h − 1.
   */
  fevd: number[];
  /**
   * In-sample one-step predictions, n_obs × k, starting at input row p.
   */
  fitted: number[];
  /**
   * Unconditional forecast error covariance, H × k × k starting at step
   * one. Accounts for future innovations with fitted coefficients held fixed.
   */
  forecast_covariance: number[];
  /**
   * Recursive conditional means in series units, H × k for steps 1 through H.
   */
  forecasts: number[];
  /**
   * Exclusion tests for distinct ordered pairs, cause first then response.
   * Empty for a univariate model. Predictive content does not establish causality.
   */
  granger: GrangerTest[];
  /**
   * Contributions of past and current shocks, n_obs × k × k in date, response,
   * shock order. Sum over shocks and add initial and deterministic terms
   * to recover each observation beginning at row p.
   */
  history: number[];
  /**
   * Contributions of the first p observations to each response, n_obs × k.
   */
  initial: number[];
  /**
   * Observed minus fitted in original series units, n_obs × k.
   */
  innovations: number[];
  /**
   * Orthogonalized impulse responses, (H + 1) × k × k in time, response,
   * shock order. Impact is the lower Cholesky factor of the ML covariance.
   */
  irf: number[];
  /**
   * Estimation sample size after excluding the first p observations.
   */
  n_obs: number;
  /**
   * Standardized shocks in Cholesky order, n_obs × k beginning at row p.
   */
  shocks: number[];
  /**
   * Series order, lag count, deterministic term and forecast horizon.
   */
  spec: VarSpec;
  /**
   * Largest absolute eigenvalue of the fitted companion matrix.
   */
  spectral_radius: number;
  /**
   * True when the estimated spectral radius is below 1 − 64 × machine epsilon.
   */
  stable: boolean;
}
/**
 * Classical conditional Granger exclusion test in a single equation.
 * The null excludes all lags of the named cause given the other regressors.
 */
export interface GrangerTest {
  /**
   * Zero-based series index whose lags are jointly tested.
   */
  cause: number;
  /**
   * Unrestricted residual degrees of freedom in the response equation.
   */
  df_den: number;
  /**
   * Numerator degrees of freedom, equal to the lag order.
   */
  df_num: number;
  /**
   * Upper-tail F reference probability. Interpret cautiously for unstable systems.
   */
  p_value: number;
  /**
   * Zero-based series index of the response equation.
   */
  response: number;
  /**
   * Homoskedastic Wald F statistic for the joint exclusion.
   */
  statistic: number;
}
/**
 * Results ordered by increasing requested probability. Fits are unconstrained across quantiles.
 */
export interface QuantileFit {
  /**
   * Coefficients in original units, by quantile then term.
   */
  coefficients: number[][];
  /**
   * Total adjacent quantile inversions over the fitted observations, excluding numerical ties.
   */
  crossings: number;
  /**
   * Absolute difference between the realized loss and its dual bound, in response units.
   */
  duality_gaps: number[];
  /**
   * Largest normalized constraint violation per quantile, including the residual decomposition.
   */
  feasibility: number[];
  /**
   * Conditional quantiles in response units, by quantile then training observation.
   */
  fitted: number[][];
  /**
   * Whether each coefficient vector includes a leading constant.
   */
  intercept: boolean;
  /**
   * Interior point iterations in quantile order, zero for exact intercept-only fits.
   */
  iterations: number[];
  /**
   * Number of observations used for every fit.
   */
  n_obs: number;
  /**
   * Coefficient labels, starting with "intercept" when a constant was fitted.
   */
  names: string[];
  /**
   * Summed asymmetric absolute losses in original response units, one per quantile.
   */
  objectives: number[];
  /**
   * Probability associated with each row of coefficients and fitted values.
   */
  quantiles: number[];
  /**
   * Observed minus fitted responses, by quantile then training observation.
   */
  residuals: number[][];
  /**
   * Optional bootstrap summaries flattened in quantile-major, then coefficient order.
   */
  uncertainty?: BootstrapFit | null;
}
/**
 * Two-stage least squares estimates and first-stage relevance diagnostics.
 */
export interface IvFit {
  /**
   * Joint test that the excluded instrument coefficients in the first stage are zero.
   */
  first_stage: InstrumentTest;
  /**
   * Structural estimates in intercept, controls and treatment order, with structural errors.
   */
  fit: LinearFit;
  /**
   * Absorption and original-row provenance for panel fits only.
   */
  panel?: PanelSummary | null;
  /**
   * Fraction of treatment variation after controls explained by the excluded instruments.
   */
  partial_r_squared: number;
}
/**
 * Estimated within slopes and a record of the absorbed effects.
 */
export interface FeFit {
  /**
   * Entity codes in retained residual order, excluding pruned singletons.
   */
  entities: number[];
  /**
   * Regression on the transformed retained sample. Rank and residual
   * degrees of freedom include the absorbed design.
   */
  fit: LinearFit;
  /**
   * Retained rows, excluded singletons, effect counts and convergence.
   */
  panel: PanelSummary;
  /**
   * Fiscal period codes in retained residual order. Calendar gaps are preserved.
   */
  periods: number[];
  /**
   * Absolute roundoff tolerance for each retained residual, in outcome units.
   */
  residual_tolerances: number[];
}
/**
 * Binary logit coefficients and training diagnostics, reusable with [`predict_logit`].
 */
export interface LogitFit {
  /**
   * Changes in log odds per unit of the original predictors.
   */
  coefficients: number[];
  /**
   * Whether the first coefficient is the constant.
   */
  intercept: boolean;
  /**
   * Number of damped Fisher scoring updates.
   */
  iterations: number;
  /**
   * Summed Bernoulli log likelihood at the reported coefficients, excluding any penalty.
   */
  log_likelihood: number;
  /**
   * Number of binary outcomes used in estimation.
   */
  n_obs: number;
  /**
   * Coefficient order, with "intercept" first when estimated.
   */
  names: string[];
  /**
   * Fitted probabilities of outcome one in training row order.
   */
  probabilities: number[];
  /**
   * Applied ridge multiplier on the summed likelihood scale.
   */
  ridge: number;
  /**
   * Model-based standard errors from inverse Fisher information, absent for positive ridge with slopes.
   */
  std_errors?: number[] | null;
}
/**
 * Fitted Huber regression and final observation weights.
 */
export interface RobustFit {
  /**
   * Coefficients in the original predictor and response units.
   */
  coefficients: number[];
  /**
   * Estimated responses in training row order and original response units.
   */
  fitted: number[];
  /**
   * Whether the first coefficient represents a constant.
   */
  intercept: boolean;
  /**
   * Number of weighted least-squares updates after the initial ordinary fit.
   */
  iterations: number;
  /**
   * Number of observations used in the fit.
   */
  n_obs: number;
  /**
   * Coefficient labels, with "intercept" first when a constant was estimated.
   */
  names: string[];
  /**
   * Observed minus fitted responses in training row order.
   */
  residuals: number[];
  /**
   * Median absolute residual about zero divided by the standard normal 75th percentile.
   */
  scale: number;
  /**
   * Optional bootstrap standard errors and pointwise intervals in coefficient order.
   */
  uncertainty?: BootstrapFit | null;
  /**
   * Huber weights in (0, 1] evaluated at the reported residuals and scale.
   */
  weights: number[];
}
/**
 * Regression, decomposition and endpoint revision evidence.
 */
export interface SeasonalFit {
  /**
   * Predictions preceding the sample in chronological order, medians for log fits.
   */
  backcasts: number[];
  /**
   * Candidate transformation likelihoods and failures.
   */
  choices: SeasonalChoice[];
  /**
   * Original-scale components, absent when the selected decomposition failed.
   */
  components?: SeasonalComponents | null;
  /**
   * Failure of extraction or revision analysis, absent on success.
   */
  diagnostic?: string | null;
  /**
   * Model predictions following the sample in original units, medians for log fits.
   */
  forecasts: number[];
  /**
   * Explicit interventions followed by detected events in selection order.
   */
  interventions: SeasonalIntervention[];
  /**
   * Method actually applied, absent on extraction failure.
   */
  method?: SeasonalMethod | null;
  /**
   * Underlying model on the transformed scale, including the internal filter extension.
   */
  model: SarimaFit;
  /**
   * Number of original levels.
   */
  n_obs: number;
  /**
   * Observations per year.
   */
  period: number;
  /**
   * Observations after transformation and regression removal.
   */
  preadjusted: number[];
  /**
   * Regression labels in coefficient order.
   */
  regressors: string[];
  /**
   * Requested extraction method.
   */
  requested: SeasonalMethod;
  /**
   * Endpoint comparison when requested and both fits succeeded.
   */
  revision?: SeasonalRevision | null;
  /**
   * One-based month or quarter of the first input level.
   */
  start_period: number;
  /**
   * Year of the first input level.
   */
  start_year: number;
  /**
   * Chosen transformation, always additive or log.
   */
  transform: SeasonalTransform;
  /**
   * Actual X-11 filter spans, endpoint choice and irregular weights.
   */
  x11?: X11Diagnostics | null;
}
/**
 * Transformation comparison on the original measurement scale.
 */
export interface SeasonalChoice {
  /**
   * Reason for an unavailable candidate.
   */
  diagnostic?: string | null;
  /**
   * Maximized log likelihood including the log-transform Jacobian.
   */
  log_likelihood?: number | null;
  /**
   * Best SARIMA order before any automatic interventions.
   */
  order?: SarimaOrder | null;
  /**
   * Candidate transformation.
   */
  transform: SeasonalTransform;
}
/**
 * Reconstructed observations and adjusted levels in chronological order.
 */
export interface SeasonalComponents {
  /**
   * Trend and irregular components combined, without calendar or seasonal effects.
   */
  adjusted: number[];
  /**
   * Trading-day, leap-year and Easter effects.
   */
  calendar: number[];
  /**
   * Residual component including pulses and temporary effects.
   */
  irregular: number[];
  /**
   * Recombined observations in original level units.
   */
  original: number[];
  /**
   * Combination rule for each row.
   */
  scale: SeasonalScale;
  /**
   * Periodic component in observation units or positive factors.
   */
  seasonal: number[];
  /**
   * Trend in observed units, including permanent shifts.
   */
  trend: number[];
}
/**
 * Dated deterministic effect in the level regression.
 */
export interface SeasonalIntervention {
  /**
   * Per-period retention in (0,1), required only for temporary changes.
   */
  decay?: number | null;
  /**
   * Shape of the intervention.
   */
  kind: SeasonalKind;
  /**
   * One-based month or quarter within that year.
   */
  period: number;
  /**
   * Gregorian year of the first affected observation.
   */
  year: number;
}
/**
 * Change over the last common year after appending one year of new data.
 */
export interface SeasonalRevision {
  /**
   * Full-sample adjusted levels minus earlier adjusted levels in original units.
   */
  difference: number[];
  /**
   * Earlier order after repeating the specified search.
   */
  order: SarimaOrder;
  /**
   * Earlier adjusted levels in original units over the last common year.
   */
  previous: number[];
  /**
   * Zero-based index of the first comparison in the original sample.
   */
  start: number;
  /**
   * Selected transformation of the earlier vintage.
   */
  transform: SeasonalTransform;
}
/**
 * X-11 decisions before restoring regression effects.
 */
export interface X11Diagnostics {
  /**
   * Whether endpoints used asymmetric filters on observed data.
   */
  asymmetric: boolean;
  /**
   * Irregular-to-trend movement ratio, absent for a fixed span or zero trend movement.
   */
  ic_ratio?: number | null;
  /**
   * Moving seasonality ratio used for selection, absent for fixed
   * controls or zero seasonal movement.
   */
  msr?: number | null;
  /**
   * Selected final seasonal span k in the 3×k filter.
   */
  seasonal_span: number;
  /**
   * Selected final Henderson length in periods.
   */
  trend_span: number;
  /**
   * Final extreme-value weights, one per observation. One retains the observation.
   */
  weights: number[];
}
/**
 * Expected future conditional variances at fixed fitted coefficients.
 */
export interface VolatilityForecast {
  /**
   * Number of simulated paths, zero for analytic forecasts.
   */
  paths: number;
  /**
   * Horizon and random stream settings used for the forecast.
   */
  spec: VolatilitySpec;
  /**
   * Individual period variances starting one period after the fitted sample.
   */
  variance: number[];
  /**
   * Square root of each expected variance, without annualization.
   */
  volatility: number[];
}
/**
 * State-specific regressions ordered by the mean at training-average predictors.
 */
export interface RegimeFit {
  /**
   * One coefficient vector per state in original units and term order.
   *
   * @minItems 2
   * @maxItems 2
   */
  coefficients: [number[], number[]];
  /**
   * Expected uninterrupted spell lengths in modeled periods, equal to the
   * reciprocals of the state exit probabilities.
   *
   * @minItems 2
   * @maxItems 2
   */
  durations: [number, number];
  /**
   * State probabilities after each outcome. Only dates from the training endpoint
   * onwards avoid using later data to estimate parameters.
   */
  filtered: [number, number][];
  /**
   * Zero-based first modeled date, equal to the lag order.
   */
  first: number;
  /**
   * BFGS iterations polishing the chosen deterministic initialization.
   */
  iterations: number;
  /**
   * Conditional log likelihood of training outcomes after the initial lag dates.
   */
  log_likelihood: number;
  /**
   * State means holding all predictors at their training averages, in outcome units.
   *
   * @minItems 2
   * @maxItems 2
   */
  means: [number, number];
  /**
   * State probabilities before observing each modeled outcome, starting at first.
   */
  predicted: [number, number][];
  /**
   * Retrospective probabilities using all supplied dates, including holdout rows.
   */
  smoothed: [number, number][];
  /**
   * Intercept, supplied variables, then observed outcome lags from newest to oldest.
   */
  terms: string[];
  /**
   * Number of initial dates used for fitting, including lag history.
   */
  train_rows: number;
  /**
   * Transition probabilities from row state to column state.
   *
   * @minItems 2
   * @maxItems 2
   */
  transition: [[number, number], [number, number]];
  /**
   * Conditional innovation variances in squared outcome units.
   *
   * @minItems 2
   * @maxItems 2
   */
  variances: [number, number];
}
/**
 * Conditional likelihood, probability paths and optional predictive distribution.
 */
export interface SwitchingFit {
  /**
   * Conditional log density of each modeled observation, including the holdout.
   */
  contributions: number[];
  /**
   * Expected duration of each state in periods. Absorbing states have no finite duration.
   */
  durations: (number | null)[];
  /**
   * EM initialization steps on the selected regression start. Zero for fixed parameters.
   */
  em_iterations: number;
  /**
   * Updated probabilities using only outcomes observed by that date at fixed parameters.
   */
  filtered: number[][];
  /**
   * First modeled zero-based row, equal to p.
   */
  first: number;
  /**
   * Predictive summaries conditional on fitted or fixed equations.
   */
  forecast?: SwitchingPrediction | null;
  /**
   * Number of possible current and lagged state sequences at a modeled date.
   */
  histories: number;
  /**
   * Effective initial probabilities on the first input date.
   */
  initial: number[];
  /**
   * BFGS refinement steps on the selected start. Zero for fixed parameters.
   */
  iterations: number;
  /**
   * Sum of conditional training log densities after lag conditioning.
   */
  log_likelihood: number;
  /**
   * One-period-ahead state probabilities after the last observed outcome.
   */
  next: number[];
  /**
   * Estimated states ordered by fitted mean at training-average predictors,
   * or the original supplied state order for known equations.
   */
  parameters: SwitchingParameters;
  /**
   * Dates after conditioning on the first p rows.
   */
  periods: number[];
  /**
   * Predicted probabilities before observing each modeled outcome, by date then state.
   */
  predicted: number[][];
  /**
   * Largest absolute derivative of mean negative log likelihood in standardized
   * unconstrained coordinates at the optimum. Absent for fixed parameters.
   */
  score_norm?: number | null;
  /**
   * Retrospective probabilities conditional on all rows, including any holdout.
   */
  smoothed: number[][];
  /**
   * Intercept followed by exogenous labels in coefficient order.
   */
  terms: string[];
  /**
   * Number of training rows including the conditioning observations.
   */
  train_rows: number;
}
/**
 * Fixed-parameter simulated outcome distribution by forecast horizon.
 */
export interface SwitchingPrediction {
  /**
   * Optional unsorted outcome paths by replication then horizon.
   */
  draws?: number[][] | null;
  /**
   * Central interval coverage as a fraction.
   */
  level: number;
  /**
   * Lower equal-tail empirical quantiles.
   */
  lower: number[];
  /**
   * Monte Carlo mean path in outcome units.
   */
  mean: number[];
  /**
   * Empirical median by horizon.
   */
  median: number[];
  /**
   * Consecutive forecast periods following the sample.
   */
  periods: number[];
  /**
   * Exact state probabilities by horizon then state, before simulated observations.
   */
  probabilities: number[][];
  /**
   * Simulation configuration including seed and replication count.
   */
  simulation: SimulationSpec;
  /**
   * Sample standard deviations in outcome units.
   */
  standard_deviation: number[];
  /**
   * Upper equal-tail empirical quantiles.
   */
  upper: number[];
}
/**
 * Gaussian regression equations and transition law in supplied state order.
 */
export interface SwitchingParameters {
  /**
   * Empty without lags. Otherwise one shared row or K current-state rows,
   * each of length p and ordered from lag one to lag p.
   */
  ar: number[][];
  /**
   * K regression rows in original units, constant then predictors.
   */
  coefficients: number[][];
  /**
   * K by K transition probabilities, previous state by next state.
   */
  transition: number[][];
  /**
   * Positive innovation variances in squared outcome units, one shared or K.
   */
  variances: number[];
}
/**
 * Estimated principal axes, frozen training transforms and in-sample decomposition.
 */
export interface PcaFit {
  /**
   * Training centering offsets relative to `center_origins` in original series units.
   */
  center_offsets: number[];
  /**
   * Training centering origins in original series units.
   */
  center_origins: number[];
  /**
   * Number of retained axes, in decreasing order of variance.
   */
  components: number;
  /**
   * Sample variances of the retained scores, using an n − 1 divisor.
   */
  eigenvalues: number[];
  /**
   * Fraction of total transformed variance explained by each retained axis.
   */
  explained_variance: number[];
  /**
   * Orthonormal directions indexed by series, then retained component.
   */
  loadings: number[][];
  /**
   * Training arithmetic means in original series units.
   */
  means: number[];
  /**
   * Training observation count.
   */
  n_obs: number;
  /**
   * Original series labels in input column order.
   */
  names: string[];
  /**
   * Numerical rank of the transformed training matrix before truncation.
   */
  rank: number;
  /**
   * Original minus reconstructed training data in original units, row by series.
   */
  residuals: number[][];
  /**
   * Training sample standard deviations, or ones for centring alone.
   */
  scales: number[];
  /**
   * Transformed training observations projected onto the axes, row by component.
   */
  scores: number[][];
  /**
   * Singular values of the transformed data for the retained axes.
   */
  singular_values: number[];
  /**
   * Whether training series were divided by sample standard deviations.
   */
  standardize: boolean;
}
/**
 * Retained subspaces, reconstructed common components and optional predictions.
 */
export interface StaticFactorFit {
  /**
   * Selected dimension per block, possibly zero for information and edge rules.
   */
  block_ranks: number[];
  /**
   * Reconstructed observations including training means.
   */
  common: number[][];
  /**
   * Original-unit coefficients by series and retained factor.
   */
  loadings: number[][];
  /**
   * Original-unit column means.
   */
  means: number[];
  /**
   * Series order used by all panel quantities.
   */
  names: string[];
  /**
   * Joint forecasts when requested.
   */
  prediction?: FactorPrediction | null;
  /**
   * Sum of the retained block dimensions.
   */
  rank: number;
  /**
   * Observations less reconstructed values.
   */
  residuals: number[][];
  /**
   * Training sample standard deviations, or one when unscaled.
   */
  scales: number[];
  /**
   * Transformed projections by observation and retained factor.
   */
  scores: number[][];
  /**
   * Retained singular values grouped by block.
   */
  singular_values: number[];
  /**
   * Positive sample eigenvalues per block before truncation.
   */
  spectra: number[][];
}
/**
 * Forecasts and impulse responses in latent and observed coordinates.
 */
export interface FactorPrediction {
  /**
   * Factor VAR including innovations and recursively identified latent responses.
   */
  dynamics: VarFit;
  /**
   * Pointwise lower interval endpoints in original units.
   */
  lower: number[][];
  /**
   * Point forecasts by step then original series.
   */
  mean: number[][];
  /**
   * Responses to unit orthogonal shocks from impact through H, time by series by factor.
   */
  responses: number[][][];
  /**
   * Pointwise upper interval endpoints in original units.
   */
  upper: number[][];
}
/**
 * Equal-weight averages of segment powers at nonnegative Fourier frequencies.
 */
export interface SpectrumFit {
  /**
   * Magnitude squared coherence in [0, 1], unavailable if either power vanishes. Absent without X.
   */
  coherence?: (number | null)[] | null;
  /**
   * Imaginary part of Y times conjugate X in product units per bin. Absent without X.
   */
  cross_imag?: number[] | null;
  /**
   * Real part of Y times conjugate X in product units per bin. Absent without X.
   */
  cross_real?: number[] | null;
  /**
   * Whether each segment's mean was removed.
   */
  demean: boolean;
  /**
   * Unused trailing row count after the last complete segment.
   */
  dropped_tail: number;
  /**
   * Fourier frequencies in cycles per sampling period from zero through floor(length/2)/length.
   */
  frequency: number[];
  /**
   * Cross magnitude divided by X power, unavailable at zero X power. Absent without X.
   */
  gain?: (number | null)[] | null;
  /**
   * Input row count including unused trailing rows.
   */
  n_obs: number;
  /**
   * X power per bin in squared input units. Absent for a single series.
   */
  other_power?: number[] | null;
  /**
   * Shared row count between adjacent segments.
   */
  overlap: number;
  /**
   * Cross phase in radians from −π to π. Unavailable at zero cross magnitude. Absent without X.
   */
  phase?: (number | null)[] | null;
  /**
   * Y power in squared response units per bin. Total power equals mean square for untapered data.
   */
  power: number[];
  /**
   * Number of consecutive observations per segment, without zero padding.
   */
  segment_length: number;
  /**
   * Count of complete segments entering the average.
   */
  segments: number;
  /**
   * Circular Daniell half-width in bins before folding.
   */
  smooth: number;
  /**
   * Requested cosine taper fraction per end.
   */
  taper: number;
}
/**
 * Market clearing results with nominal GDP fixed at benchmark final expenditure.
 */
export interface NetworkFit {
  /**
   * All requested replacements of negative flows.
   */
  adjustments: NetworkAdjustment[];
  /**
   * Each industry's unit-cost shares, suppliers first and then factors.
   */
  cost_shares: number[][];
  /**
   * Counterfactual supplies measured at benchmark wages.
   */
  endowments: number[];
  /**
   * Total factor payments across industries in table units.
   */
  factor_payments: number[];
  /**
   * Factor order for supplies, wages and aggregate payments.
   */
  factors: string[];
  /**
   * Accepted wage steps with market errors.
   */
  history: NetworkIteration[];
  /**
   * Shares of final household expenditure.
   */
  household_shares: number[];
  /**
   * Gross markup ratios after shocks.
   */
  markups: number[];
  /**
   * Nominal GDP in table units.
   */
  nominal_gdp: number;
  /**
   * Final demand deflator relative to the benchmark.
   */
  price_index: number;
  /**
   * Gross output prices relative to unit benchmark prices.
   */
  prices: number[];
  /**
   * Sales less total costs by industry, rebated to the household.
   */
  profits: number[];
  /**
   * Gross production at benchmark prices.
   */
  quantities: number[];
  /**
   * Real GDP in benchmark monetary units.
   */
  real_gdp: number;
  /**
   * Final log supply over demand by factor.
   */
  residuals: number[];
  /**
   * Gross sales in table units.
   */
  sales: number[];
  /**
   * Industry order for all sector vectors.
   */
  sectors: string[];
  /**
   * Factor prices relative to unit benchmark wages.
   */
  wages: number[];
}
/**
 * Negative input flow removed by explicit request.
 */
export interface NetworkAdjustment {
  /**
   * Signed original flow in benchmark monetary units, replaced by zero.
   */
  original: number;
  /**
   * Intermediate user, absent for a final sale.
   */
  purchaser?: string | null;
  /**
   * Sector selling the input.
   */
  supplier: string;
}
/**
 * Diagnostics for each accepted outer iterate including the initial wages.
 */
export interface NetworkIteration {
  /**
   * Maximum absolute log supply relative to factor demand.
   */
  factor_error: number;
  /**
   * Maximum goods-market discrepancy relative to sector sales.
   */
  goods_error: number;
  /**
   * Maximum absolute log price equation discrepancy.
   */
  price_error: number;
  /**
   * Price updates used at these wages.
   */
  price_iterations: number;
  /**
   * Fraction of the proposed log wage update, zero at initialization.
   */
  step: number;
}
/**
 * Ordered exhibit panels with unmodified model estimates, missing values and bands.
 */
export interface ExhibitFit {
  /**
   * Source model family or series for supplied coordinates.
   */
  model: string;
  /**
   * Ordered panels. Applications escape all text for the destination format.
   */
  panels: ExhibitPanel[];
  /**
   * Whether the horizontal extent was shared.
   */
  shared_x: boolean;
  /**
   * Whether the vertical extent was shared.
   */
  shared_y: boolean;
  /**
   * Origin and provenance copied from the request.
   */
  source: string;
  /**
   * Plain title copied from the request.
   */
  title: string;
  /**
   * Actual selected result block, including any accumulation.
   */
  view: string;
  /**
   * Horizontal quantity.
   */
  x_label: string;
  /**
   * Common horizontal unit.
   */
  x_unit: string;
}
/**
 * A homogeneous vertical scale containing one or more labelled series.
 */
export interface ExhibitPanel {
  /**
   * Selected annotation anchors in caller order.
   */
  annotations: ExhibitAnnotation[];
  /**
   * Panel key in requested display order.
   */
  label: string;
  /**
   * Ordered full-precision paths including their original grouping keys.
   */
  series: ExhibitSeries[];
  /**
   * Common unit of all ordinates.
   */
  unit: string;
  /**
   * Actual horizontal extent, equal endpoints for a single coordinate.
   *
   * @minItems 2
   * @maxItems 2
   */
  x_range: [number, number];
  /**
   * Extent of estimates and limits, equal endpoints for a constant panel.
   *
   * @minItems 2
   * @maxItems 2
   */
  y_range: [number, number];
}
/**
 * Labelled result coordinates, display order, scales and publication metadata.
 */
export interface ExhibitSpec {
  /**
   * Optional text anchors. Variable-specific annotations follow their selected series.
   */
  annotations?: ExhibitAnnotation[];
  /**
   * Full-precision result coordinates or typed fit.
   */
  data: ExhibitData;
  /**
   * Distinct group labels in requested display order, omitted for all groups.
   */
  groups?: string[] | null;
  /**
   * Optional requested coverage. Every selected series must already have this level.
   */
  level?: number | null;
  /**
   * Panel partition, default variable.
   */
  panels?: ExhibitGrouping;
  /**
   * Share the union of x domains, default false.
   */
  shared_x?: boolean;
  /**
   * Share the union of y domains across like units, default false.
   */
  shared_y?: boolean;
  /**
   * Distinct shock labels in requested display order, omitted for all shocks.
   */
  shocks?: string[] | null;
  /**
   * Source and vintage or a reproducible study identifier.
   */
  source: string;
  /**
   * Plain figure title, never interpreted as markup.
   */
  title: string;
  /**
   * Distinct variable labels in requested display order, omitted for source order.
   */
  variables?: string[] | null;
  /**
   * Horizontal quantity, for example horizon or event time.
   */
  x_label: string;
  /**
   * Common horizontal unit, such as calendar quarters or cycles per sample.
   */
  x_unit: string;
}
/**
 * Moment estimates, joint node count and refinement diagnostics.
 */
export interface ExpectationFit {
  /**
   * Absolute change per term from the preceding order, absent for a fixed rule.
   */
  changes?: number[] | null;
  /**
   * Joint evaluations across every order attempted.
   */
  nodes: number;
  /**
   * Nodes per dimension in the last rule.
   */
  order: number;
  /**
   * Unnormalized moment expectations in term order.
   */
  values: number[];
}
/**
 * Forecast distribution and moments to integrate.
 */
export interface ExpectationSpec {
  /**
   * Forecast distribution in the coordinate order used by every term.
   */
  law: ForecastLaw;
  /**
   * Initial nodes per dimension. Gaussian accepts 5, 7, 10, 15 or 20,
   * uniform accepts 2, 4, 8 or 16.
   */
  order: number;
  /**
   * One or more moment requests, evaluated together at each node.
   */
  terms: ForecastMoment[];
  /**
   * Positive absolute/relative refinement target. Omit for a fixed rule.
   */
  tolerance?: number | null;
}
/**
 * One raw moment, optionally multiplied by exp(tilt · x).
 */
export interface ForecastMoment {
  /**
   * Nonnegative integer exponent per coordinate, each at most 24.
   */
  powers: number[];
  /**
   * Optional exponential loadings in inverse coordinate units. Omit for raw moments.
   */
  tilt?: number[] | null;
}
/**
 * Frozen component forecasts, update contributions, weights and realized releases.
 */
export interface ExplanationSpec {
  /**
   * First publication and optional revision, required unless an update is supplied.
   */
  actual?: ForecastOutcome | null;
  /**
   * Original models and frozen weights. Use one model of weight one for a single fit.
   */
  components: ForecastComponent[];
  /**
   * Original decision in whole days since 1970-01-01.
   */
  decision: number;
  /**
   * Fiscal ordinal of the outcome, common to all components and decisions.
   */
  period: number;
  /**
   * Nonblank series identifier including issuer, measure, reporting basis and units.
   */
  target: string;
  /**
   * Later decision, required unless an actual is supplied.
   */
  update?: ForecastUpdate | null;
}
/**
 * Actual observations used solely to explain the original forecast error.
 */
export interface ForecastOutcome {
  /**
   * First reported amount in the forecast's units and reporting basis.
   */
  first: number;
  /**
   * First publication in days since 1970-01-01, later than all decisions.
   */
  first_day: number;
  /**
   * Optional revised amount. Supply together with latest_day.
   */
  latest?: number | null;
  /**
   * Revision day since 1970-01-01, strictly later than first_day.
   */
  latest_day?: number | null;
}
/**
 * One frozen model in the original forecast.
 */
export interface ForecastComponent {
  /**
   * Original forecast in target units, before observing any actual release.
   */
  forecast: number;
  /**
   * Distinct model identifier matched exactly across both decisions.
   */
  model: string;
  /**
   * Inputs for a Rust ARDL rerun. The original level must reconcile to forecast.
   */
  projection?: FrozenProjection | null;
  /**
   * Externally rerun forecast with realized economic drivers and the original fit
   * and borrower history. Omit for opaque forecasts or when supplying a projection.
   */
  realized?: number | null;
  /**
   * Original nonnegative share. Shares sum to one over the decision.
   */
  weight: number;
}
/**
 * Reproduce one original point and optionally substitute realized driver values.
 */
export interface FrozenProjection {
  /**
   * Original equation from [`crate::ardl`]. Hindsight calculations never re-estimate it.
   */
  fit: ArdlFit;
  /**
   * Original outcome history and full driver path at the decision.
   */
  initial: ProjectionPath;
  /**
   * Realized drivers from the first unreported quarter through the target,
   * with known values unchanged. No borrower outcomes enter this substitution.
   */
  realized?: number[][] | null;
}
/**
 * Contiguous inputs for replaying an ARDL projection in its original units.
 */
export interface ProjectionPath {
  /**
   * Consecutive driver rows ending at the target, including historical lags.
   * Column order follows the frozen fit's driver names.
   */
  drivers: number[][];
  /**
   * Consecutive observed responses through last_period, including all required lags.
   */
  history: number[];
  /**
   * Last observed borrower quarter, strictly before the target fiscal ordinal.
   */
  last_period: number;
}
/**
 * Forecast for the same period and target on a later pre-publication day.
 */
export interface ForecastUpdate {
  /**
   * All new members including entrants. Omitted original members are exits.
   */
  components: UpdatedComponent[];
  /**
   * New decision day in whole days since 1970-01-01.
   */
  decision: number;
}
/**
 * Component levels after each ordered change. Entrants supply only a final level.
 */
export interface UpdatedComponent {
  /**
   * External rerun after changed assumptions or guidance, before refitting.
   */
  assumptions?: number | null;
  /**
   * Final forecast after refitting, in original target units.
   */
  forecast: number;
  /**
   * Model identifier for the new decision.
   */
  model: string;
  /**
   * External rerun after new observations. Omission preserves the previous step.
   */
  news?: number | null;
  /**
   * ARDL reruns in place of external levels. Requires the original projection.
   */
  paths?: UpdatePaths | null;
  /**
   * External rerun after historical revisions. Omission preserves the original level.
   */
  revised?: number | null;
  /**
   * Updated nonnegative share. Shares sum to one at the new decision.
   */
  weight: number;
}
/**
 * Successive ARDL counterfactuals, omitting steps with no change.
 */
export interface UpdatePaths {
  /**
   * New assumed driver rows after the last observed quarter through the target.
   */
  assumptions?: number[][] | null;
  /**
   * New releases, including newly observed quarters, at the old coefficients.
   */
  news?: ProjectionPath | null;
  /**
   * New fit using the same driver columns. Omit to retain the original fit.
   */
  refit?: ArdlFit | null;
  /**
   * Revised data on the old borrower calendar, still using the old coefficients.
   */
  revised?: ProjectionPath | null;
}
/**
 * Losses from extraction, measured against the original table.
 */
export interface ExtractionLoss {
  /**
   * Gross loss divided by baseline aggregate gross output, as a fraction.
   */
  output_share: number;
  /**
   * Gross output loss divided by baseline total value added, as a fraction.
   */
  output_to_value_added: number;
  /**
   * Gross output displaced in each sector, in table units.
   */
  sector_loss: number[];
  /**
   * Sum of displaced gross output.
   */
  total_loss: number;
}
/**
 * Joint facility survival and cumulative default, maturity, refinancing and prepayment probabilities.
 */
export interface FacilityPathFit {
  /**
   * Origin quarter ordinal. Step one ends in the next quarter.
   */
  as_of: number;
  /**
   * Columns in default, maturity, refinancing and prepayment order.
   */
  causes: ExitCause[];
  /**
   * First-exit probabilities and remaining mass, with zero hazards after closure.
   */
  curve: SurvivalPoint[];
  /**
   * Individual loan spell identifier.
   */
  facility: string;
  /**
   * Borrower key common to both inputs.
   */
  issuer: string;
  /**
   * Common scenario name.
   */
  scenario: string;
}
/**
 * Conditional and cumulative probabilities at one quarter close.
 */
export interface SurvivalPoint {
  /**
   * Cause-specific conditional exit probabilities given survival to this quarter.
   */
  hazards: number[];
  /**
   * Cumulative probability of each first exit, in the same cause order.
   */
  incidence: number[];
  /**
   * One-based age in the historical curve or forward step in a projection.
   */
  quarter: number;
  /**
   * Probability of remaining at risk through this quarter, as a fraction.
   */
  survival: number;
}
/**
 * Opening loan and matched borrower default and survivor-only loan exit paths in quarterly probabilities.
 */
export interface FacilityPathSpec {
  /**
   * Borrower path with default as its only cause. Its as_of quarter is the origin.
   */
  borrower: PredictSurvivalFit;
  /**
   * Facility path given borrower survival, with refinancing then prepayment.
   * Fit on open pre-maturity intervals, excluding borrower defaults and contractual
   * payoffs. Match the borrower origin, horizon and scenario. Only pre-maturity
   * hazards enter the joint calculation.
   */
  conditional: PredictSurvivalFit;
  /**
   * One-based loan age at step one, equal to the origin quarter plus two minus start.
   */
  entry: number;
  /**
   * Nonblank ID of this loan spell. Use a new ID for a replacement facility.
   */
  facility: string;
  /**
   * Borrower identifier associated with the default projection.
   */
  issuer: string;
  /**
   * Last contractual quarter of exposure in one-based loan age, at least entry.
   */
  maturity_age: number;
  /**
   * Issuer owning the facility in the loan records. Must match issuer.
   */
  owner: string;
  /**
   * Calendar quarter ordinal of this loan's first at-risk interval.
   */
  start: number;
}
/**
 * Quarterly conditional and cumulative first-exit probabilities.
 */
export interface PredictSurvivalFit {
  /**
   * Inclusive training cutoff in quarter ordinals.
   */
  as_of: number;
  /**
   * Cause order for probabilities.
   */
  causes: ExitCause[];
  /**
   * One row per future quarter in increasing horizon order.
   */
  curve: SurvivalPoint[];
  /**
   * Original risk population.
   */
  population: RiskPopulation;
  /**
   * Scenario label copied from the request.
   */
  scenario: string;
}
/**
 * Series that share a PCA eigenspace.
 */
export interface FactorBlock {
  /**
   * Positive upper bound on retained factors.
   */
  cap: number;
  /**
   * Distinct zero-based columns. The blocks must partition the input.
   */
  columns: number[];
  /**
   * Rule for choosing the number of factors in this block.
   */
  method: FactorRank;
}
/**
 * Paired bootstrap test of equal loading subspaces across endpoint probabilities.
 */
export interface FactorBlockTest {
  /**
   * Length of each circular time block, positive and below sample length.
   */
  block_length: number;
  /**
   * Number of independent resampled panels, at least two.
   */
  replications: number;
  /**
   * Deterministic PCG stream seed.
   */
  seed: number;
}
/**
 * A vector autoregression drives location factors and optionally conditional scales.
 */
export interface FactorDesign {
  /**
   * Optional degrees of freedom above two for unit-variance Student idiosyncratic
   * innovations. Omit for normal errors.
   */
  degrees?: number | null;
  /**
   * Optional factor-by-shock impact matrix. Identity by default. A rectangular
   * matrix can restrict shocks to the current block of a companion transition.
   */
  impact?: number[][] | null;
  /**
   * Optional loading rows on previous factors for distributed common shocks.
   */
  lagged?: number[][] | null;
  /**
   * Series by factor location loadings.
   */
  loadings: number[][];
  /**
   * Optional rows loading factors into the log conditional innovation scale.
   */
  log_scale?: number[][] | null;
  /**
   * Stationary persistence of series-specific errors, initialized at zero.
   */
  persistence: number;
  /**
   * Optional conditional quantile probability for population targets.
   */
  quantile?: number | null;
  /**
   * Number of final columns reporting quarterly sums with weights 1,2,3,2,1.
   */
  quarterly?: number;
  /**
   * Nonnegative idiosyncratic innovation standard deviation before scaling.
   */
  std: number;
  /**
   * Square one-step factor transition, initialized at zero, with unit normal shocks.
   */
  transition: number[][];
}
/**
 * Joint score VAR and pointwise observation interval settings.
 */
export interface FactorForecast {
  /**
   * Joint residual block bootstrap. Omit for analytic Gaussian bands.
   */
  bootstrap?: FactorResampling | null;
  /**
   * Positive forecast horizon in sample periods.
   */
  horizon: number;
  /**
   * Number of preceding score vectors in each equation.
   */
  lags: number;
  /**
   * Central interval coverage strictly between zero and one.
   */
  level: number;
}
/**
 * Predictive innovation simulation at fixed estimated loadings and dynamics.
 */
export interface FactorResampling {
  /**
   * Positive number of consecutive residual dates in each nonwrapping block.
   */
  block_length: number;
  /**
   * Number of complete future paths, at least two.
   */
  draws: number;
  /**
   * Seed for PCG64 stream zero.
   */
  seed: number;
}
/**
 * Direct conditional growth forecasts in target units.
 */
export interface FactorGrowthFit {
  /**
   * Adjacent inversions in the raw forecast.
   */
  crossings: number;
  /**
   * Average quantile from zero through alpha with constant lower extrapolation.
   */
  expected_shortfall?: number | null;
  /**
   * Date by probability, through the last in-sample target.
   */
  fitted: number[][];
  /**
   * Possibly rearranged out-of-sample forecast.
   */
  forecast: number[];
  /**
   * Conditional quantile at alpha, absent for unrearranged crossing curves.
   */
  growth_at_risk?: number | null;
  /**
   * Raw forecast at the end of the panel in input probability order.
   */
  raw: number[];
}
/**
 * Distributional regression for future growth conditional on current factors.
 */
export interface FactorGrowthSpec {
  /**
   * Lower-tail probability covered by the quantile grid.
   */
  alpha: number;
  /**
   * Positive forecast lead in periods. The regressions pair f(t) with target(t+h).
   */
  horizon: number;
  /**
   * Sort predicted values into ascending order after recording crossings.
   */
  rearrange: boolean;
  /**
   * Aligned growth series, already measured in the desired forecast units.
   */
  target: number[];
}
/**
 * Measurement equation and corresponding panel projections.
 */
export interface FactorMeasurement {
  /**
   * Whether the iterative measurement fit attained its stopping criterion.
   */
  converged: boolean;
  /**
   * Predicted observations by date and series.
   */
  fitted: number[][];
  /**
   * Recursive forecasts projected into panel units by future date and series.
   */
  forecasts: number[][];
  /**
   * Panel intercepts.
   */
  intercept: number[];
  /**
   * Iterations of measurement estimation.
   */
  iterations: number;
  /**
   * Coefficients by panel series and full system variable.
   */
  loadings: number[][];
  /**
   * Quantile probability, absent for a Gaussian model.
   */
  probability?: number | null;
  /**
   * Impulses by horizon, panel series and system shock.
   */
  responses: number[][][];
  /**
   * Variational standard deviations of the signals by date and series, otherwise empty.
   */
  signal_errors: number[][];
}
/**
 * Target estimate and conditional variance in original and squared units with release evidence.
 */
export interface FactorNowcastFit {
  /**
   * Parameter estimates, release mask and factor paths used for the estimate.
   */
  model: DynamicFactorFit;
  /**
   * Selected publication when known, null for an estimate.
   */
  observed_id?: string | null;
  /**
   * Published value when known, otherwise the conditional observation mean.
   */
  value: number;
  /**
   * Model variance in squared target units at fixed fitted parameters,
   * including measurement noise for unpublished outcomes. Zero once known.
   * This is distinct from empirical coverage measured by vintage replay.
   */
  variance: number;
}
/**
 * Mixed-frequency factor specification, target series name and target month ordinal. Quarter ends use month three of the quarter.
 */
export interface FactorNowcastSpec {
  /**
   * Joint indicator and target archive, including pending periods.
   */
  model: DynamicFactorSpec;
  /**
   * Target month on the grid, a closing month for quarterly measurements.
   */
  month: number;
  /**
   * Declared series whose original units should be returned.
   */
  target: string;
}
/**
 * Common input panel for low-rank measurements.
 */
export interface FactorPanelData {
  /**
   * Distinct, nonempty panel identifiers.
   */
  names: string[];
  /**
   * Positive latent dimension strictly below both panel dimensions.
   */
  rank: number;
  /**
   * Complete, equally spaced observations by date then series. Keep comparable units.
   */
  values: number[][];
}
/**
 * Training means and scales, selected release identifiers, filtered and smoothed factors, original-unit loadings, conditional cell estimates, innovation variances, factor transition coefficients by lag, response and predictor, innovation covariance, companion stability, latent forecasts with covariance, observation forecasts and intervals, latent and measured responses from impact. White errors enter at observation frequency and autoregressive errors aggregate from monthly states.
 */
export interface FactorSystemFit {
  /**
   * Smoothed common levels with training means, by month and series. Quarterly windows roll monthly.
   */
  common: number[][];
  /**
   * Inclusive information cutoff in days since the Unix epoch.
   */
  cutoff: number;
  /**
   * Predictive factor covariance by future month, factor and factor.
   */
  factor_forecast_covariance: number[][][];
  /**
   * Predictive factor means by future month and factor.
   */
  factor_forecasts: number[][];
  /**
   * Filtered paths by month then factor, conditional on fitted parameters.
   */
  filtered: number[][];
  /**
   * First monthly ordinal of all historical paths.
   */
  first_month: number;
  /**
   * Forecasts by future month and series, absent outside eligible months.
   */
  forecasts: (number | null)[][];
  /**
   * Optional AR(1) coefficients by measured series.
   */
  idiosyncratic_ar: (number | null)[];
  /**
   * Optional monthly idiosyncratic innovation variance in squared publication units.
   */
  idiosyncratic_variance: (number | null)[];
  /**
   * Factor innovation covariance in factor order, using the ML divisor.
   */
  innovation_covariance: number[][];
  /**
   * Completed EM updates. Zero for a two-step fit.
   */
  iterations: number;
  /**
   * Responses to unit orthogonal innovations from impact, month by factor by shock.
   */
  latent_responses: number[][][];
  /**
   * Original-unit slopes by series and factor before time aggregation.
   */
  loadings: number[][];
  /**
   * Observed Gaussian log likelihood in original measurement units.
   */
  log_likelihood: number;
  /**
   * Pointwise Gaussian lower endpoints including future observation noise.
   */
  lower: (number | null)[][];
  /**
   * Original training means by series.
   */
  means: number[];
  /**
   * Estimation method applied to the training panel.
   */
  method: FactorMethod;
  /**
   * Ordered observation labels.
   */
  names: string[];
  /**
   * White measurement variances in squared publication units.
   */
  noise: number[];
  /**
   * Conditional measurement means by date and series, absent outside eligible months.
   * Known releases retain their selected values.
   */
  nowcasts: (number | null)[][];
  /**
   * Own-lag coefficient at lag one per common factor.
   */
  persistence: number[];
  /**
   * Responses in original units by month, series and shock. Quarterly windows roll monthly.
   */
  responses: number[][][];
  /**
   * Original training sample standard deviations.
   */
  scales: number[];
  /**
   * Smoothed paths by month then factor, using all selected publications.
   */
  smoothed: number[][];
  /**
   * Selected publication IDs by month and series, absent for missing cells.
   */
  source_ids: (string | null)[][];
  /**
   * Maximum absolute factor companion root.
   */
  spectral_radius: number;
  /**
   * True if all factor companion roots lie strictly within the stability boundary.
   */
  stable: boolean;
  /**
   * Factor transition coefficients by lag starting at one, response, then predictor.
   */
  transition: number[][][];
  /**
   * Pointwise Gaussian upper endpoints including future observation noise.
   */
  upper: (number | null)[][];
  /**
   * Corresponding variances in squared publication units, zero for published observations.
   */
  variance: (number | null)[][];
}
/**
 * Fit restricted monthly factors to a dated release archive and project identified shocks into measured series.
 */
export interface FactorSystemSpec {
  /**
   * Series by factor. False fixes this coefficient at zero.
   */
  allowed: boolean[][];
  /**
   * Include an additional monthly AR(1) idiosyncratic state for each true entry.
   * White measurement noise remains at the publication frequency.
   */
  autoregressive: boolean[];
  /**
   * Months of observation predictions after the grid and response lags after impact.
   */
  horizon: number;
  /**
   * Pointwise predictive coverage as a fraction strictly between zero and one.
   */
  level: number;
  /**
   * Two-step estimates or EM initialized at those estimates.
   */
  method: FactorMethod;
  /**
   * Archive, publication cutoff, monthly grid, rank and EM stopping controls.
   */
  model: DynamicFactorSpec;
  /**
   * Orthogonal rotation applied on the right of the lower innovation Cholesky factor. Identity if absent.
   */
  rotation?: number[][] | null;
  /**
   * Positive lag order of an unrestricted monthly factor VAR with correlated innovations.
   * Omit for independent AR(1) factors with unit innovation variance.
   */
  transition_lags?: number | null;
}
/**
 * System order, estimates and paths by probability or a single Gaussian path. Forecasts start at step one, responses at impact by horizon, response and shock. Latent factors precede observables in recursive shock order. Separate panel projections retain original units. Gibbs reports posterior means and draws. Quantile models report raw scenario crossings before any rearrangement.
 */
export interface FactorVarFit {
  /**
   * Number of adjacent inversions across quantile panel forecasts.
   */
  crossings: number;
  /**
   * All retained Gibbs paths, empty for other methods.
   */
  draws: FactorVarPath[];
  /**
   * Dates remaining after initial lags.
   */
  n_obs: number;
  /**
   * Original panel labels.
   */
  panel_names: string[];
  /**
   * Point fit or componentwise posterior means including derived quantities.
   */
  path: FactorVarPath;
  /**
   * Factor and observable labels in recursive shock order.
   */
  system_names: string[];
}
/**
 * Latent and observed dynamics for one parameter realization or point estimate.
 */
export interface FactorVarPath {
  /**
   * Transition coefficients by equation then constant and lag-major series.
   */
  coefficients: number[][];
  /**
   * System innovation covariance by response then response.
   */
  covariance: number[][];
  /**
   * Recursive system forecasts by step and system variable.
   */
  forecasts: number[][];
  /**
   * Single Gaussian measurement or one measurement per probability.
   */
  measurements: FactorMeasurement[];
  /**
   * Orthogonalized system impulses by horizon, variable and shock.
   */
  responses: number[][][];
  /**
   * Training states by date, factors first and observables last.
   */
  states: number[][];
}
/**
 * Estimate factor-augmented vector autoregressions and map responses to panel series.
 */
export interface FactorVarSpec {
  /**
   * Positive forecast length. Impulse responses include impact through this horizon.
   */
  horizon: number;
  /**
   * Positive transition lag count.
   */
  lags: number;
  /**
   * Estimator and options.
   */
  method: FactorVarMethod;
  /**
   * Aligned rows of observed transition variables, oldest first.
   */
  observed: number[][];
  /**
   * Nonempty unique observable labels in recursive order.
   */
  observed_names: string[];
  /**
   * Complete measurements, distinct from the observed transition variables.
   */
  panel: FactorPanelData;
}
/**
 * Panel keys, fixed effects and inference choices for a within regression.
 */
export interface FeSpec {
  /**
   * Classical, entity-clustered or entity-period-clustered CR0 or CR1 inference.
   */
  covariance: Covariance;
  /**
   * Coverage probability of each coefficient interval, strictly between zero and one.
   */
  level: number;
  /**
   * Unique slope labels in predictor order. The effects absorb the constant.
   */
  names: string[];
  /**
   * Entity and date keys for the rows of the response and predictors.
   */
  panel: PanelIndex;
}
/**
 * Evaluate idealized trend and cycle filter responses.
 */
export interface FilterResponseSpec {
  /**
   * Selected filter and its parameters.
   */
  filter: ResponseFilter;
  /**
   * Increasing frequencies in cycles per observation from zero to 0.5.
   */
  frequency: number[];
}
/**
 * A final-use column, distinct from intermediate purchases.
 */
export interface FinalUse {
  /**
   * Use within that destination, such as household consumption.
   */
  category: string;
  /**
   * Receiving region, also represented on the production axis.
   */
  region: string;
}
/**
 * Fiscal period with an explicit closing day. Consecutive quarters differ by one.
 */
export interface FiscalPeriod {
  /**
   * Fiscal quarter ordinal, with Q1 divisible by four.
   */
  period: number;
  /**
   * Final day of this quarter in days since 1970-01-01.
   */
  period_end: number;
}
/**
 * A decision with predictors frozen at issuance and a subsequently measured outcome.
 */
export interface FoldRow {
  /**
   * First period the supplied vintage could be used, at or after through. Null if pending.
   */
  available?: number | null;
  /**
   * Stable issuer or series label, unique in combination with period.
   */
  entity: string;
  /**
   * Decision period on a consecutive integer grid.
   */
  period: number;
  /**
   * Last period covered by the outcome, at or after the decision.
   */
  through: number;
}
/**
 * Original training and validation row positions and exclusions for each cutoff.
 */
export interface FoldsFit {
  /**
   * Walk-forward partitions in chronological order.
   */
  folds: TimeFold[];
  /**
   * All reserved issuer rows, regardless of maturity.
   */
  holdout: number[];
  /**
   * Final estimation rows inside the window ending at as_of, without a validation embargo.
   */
  refit: number[];
}
/**
 * One fold of original zero-based row indices in source order.
 */
export interface TimeFold {
  /**
   * Last allowed training release, equal to origin − 1 − gap.
   */
  cutoff: number;
  /**
   * Decision period for all validation rows.
   */
  origin: number;
  /**
   * Rows at origin whose labels remain unavailable at as_of.
   */
  pending: number[];
  /**
   * Prior rows excluded for embargo, overlapping outcome or late publication, within the window.
   */
  purged: number[];
  /**
   * Eligible observations inside the training window.
   */
  training: number[];
  /**
   * Rows at origin with labels released by as_of.
   */
  validation: number[];
}
/**
 * Observation periods, outcome ends and publication dates on one ordinal grid, validation origins, holdout names and gap in periods.
 */
export interface FoldsSpec {
  /**
   * Inclusive cutoff for scoring validation outcomes and fitting the final model.
   */
  as_of: number;
  /**
   * Number of embargo periods between training cutoff and validation, default zero.
   */
  gap?: number;
  /**
   * Distinct issuers in the data reserved for external testing. Excluded from estimation and tuning.
   */
  holdouts?: string[];
  /**
   * Distinct increasing periods. Each period is scored in its own validation fold.
   */
  origins: number[];
  /**
   * Unsorted decision rows, one per entity and origin.
   */
  rows: FoldRow[];
  /**
   * Number of calendar periods ending at each training cutoff. Omit to expand.
   */
  window?: number | null;
}
/**
 * Additive attribution by base-period final use in the indicator's physical unit.
 */
export interface FootprintChange {
  /**
   * Later consumption less baseline consumption, including direct use.
   */
  change: number[];
  /**
   * Additive direct final-use changes, outside the production chain.
   */
  direct: number[];
  /**
   * Polar-average embodied contributions by factor row and final-use column.
   */
  effects: number[][];
  /**
   * Order of the forward path. The second path reverses it.
   */
  factors: FootprintFactor[];
  /**
   * Change less embodied factor contributions and direct changes by use.
   */
  residual: number[];
  /**
   * Global embodied contribution of each factor.
   */
  totals: number[];
  /**
   * Year of the comparison account.
   */
  year: number;
}
/**
 * Sector and regional footprints, shock responses and change attribution.
 */
export interface FootprintFit {
  /**
   * Independent accounts in caller-supplied indicator order.
   */
  accounts: SatelliteFit[];
  /**
   * Distinct industries in first production appearance order.
   */
  industries: string[];
  /**
   * Region order of regional totals.
   */
  regions: string[];
  /**
   * Aggregated table, including units and the sector and final-use axes.
   */
  table: RegionalTable;
}
/**
 * Production, consumption and scenario results for one physical indicator.
 */
export interface SatelliteFit {
  /**
   * Purchased product sector by final use, including upstream requirements.
   */
  by_product: number[][];
  /**
   * Matched two-period decomposition when requested.
   */
  change?: FootprintChange | null;
  /**
   * Embodied purchases plus direct use by consuming region.
   */
  consumption: number[];
  /**
   * Embodied consumption by final product industry, excluding direct use.
   */
  consumption_by_industry: number[];
  /**
   * Direct plus embodied consumption for each use column.
   */
  consumption_by_use: number[];
  /**
   * Worldwide consumption including direct final use.
   */
  consumption_total: number;
  /**
   * Direct physical flows by final use.
   */
  direct: number[];
  /**
   * Direct use per monetary unit of each use column, absent for zero expenditure.
   */
  direct_intensities: (number | null)[];
  /**
   * Worldwide direct final-use flows.
   */
  direct_total: number;
  /**
   * Producing sector by final use, excluding direct final consumption.
   */
  embodied: number[][];
  /**
   * Net indicator response to the demand experiment at fixed direct flows.
   */
  impact?: number | null;
  /**
   * Demand experiment contributions by producing sector.
   */
  impact_by_sector?: number[] | null;
  /**
   * Demand experiment contributions by final use.
   */
  impact_by_use?: number[] | null;
  /**
   * Production flows per monetary unit of gross output. Zero for inactive sectors.
   */
  intensities: number[];
  /**
   * Production flows along the full supply chain per monetary unit of final product.
   */
  multipliers: number[];
  /**
   * Matched indicator name.
   */
  name: string;
  /**
   * Territorial production flows in sector order.
   */
  production: number[];
  /**
   * Production by industry, excluding direct final use.
   */
  production_by_industry: number[];
  /**
   * Worldwide indicator flows from production only.
   */
  production_total: number;
  /**
   * Production plus local direct use by region.
   */
  territorial: number[];
  /**
   * Physical unit for all flows, effects and totals.
   */
  unit: string;
}
/**
 * Multi-region transactions and final uses in a single monetary unit and valuation basis.
 */
export interface RegionalTable {
  /**
   * Final sales by supplier row and final-use column.
   */
  demand: number[][];
  /**
   * Geographic coverage, vintage, monetary unit, price basis and source.
   */
  metadata: IoMetadata;
  /**
   * Reported sector outputs, or omit to derive from total sales.
   */
  output?: number[] | null;
  /**
   * Unique producer keys shared by both intermediate axes, in source order.
   */
  sectors: IoSector[];
  /**
   * Intermediate flows by supplier row and purchasing industry column.
   */
  transactions: number[][];
  /**
   * Unique destination and use keys in final-demand column order.
   */
  uses: FinalUse[];
  /**
   * Reported sector primary inputs, or omit to derive from output less purchases.
   */
  value_added?: number[] | null;
}
/**
 * A producer on both the supplying and purchasing axes.
 */
export interface IoSector {
  /**
   * Industry code within the producing region.
   */
  industry: string;
  /**
   * Producing economy or subnational area.
   */
  region: string;
}
/**
 * Additional observation for structural decomposition.
 */
export interface FootprintPeriod {
  /**
   * Same named indicators in matching physical units. Order may differ.
   */
  satellites: Satellite[];
  /**
   * Later balanced table with comparable units, valuation and labels.
   */
  table: RegionalTable;
}
/**
 * Signed physical flows for one indicator, such as emissions net of removals.
 */
export interface Satellite {
  /**
   * Direct final-use flows in use-column order, excluded from production.
   */
  direct: number[];
  /**
   * Unique indicator label, also used for matching years.
   */
  name: string;
  /**
   * Production flows in sector order. Inactive sectors require zero flows.
   */
  production: number[];
  /**
   * Physical unit shared by production and direct final uses of this indicator.
   */
  unit: string;
}
/**
 * Regional production and direct final-use extensions in account-specific units.
 */
export interface FootprintSpec {
  /**
   * Optional later year for additive polar decomposition.
   */
  current?: FootprintPeriod | null;
  /**
   * Optional additive monetary changes by supplier and final use in original order.
   * Final demand must remain nonnegative. Direct physical use stays fixed.
   */
  demand_shock?: number[][] | null;
  /**
   * Ordered polar switches. Default intensity, technology, final demand.
   * Replace final demand with level, mix and destination for positive use totals.
   */
  factors?: FootprintFactor[] | null;
  /**
   * Original industry to combined industry on both production axes.
   */
  industry_map?: {
    [k: string]: string;
  } | null;
  /**
   * Original region to combined region on both axes. Unlisted labels stay unchanged.
   */
  region_map?: {
    [k: string]: string;
  } | null;
  /**
   * One or more signed indicators, each measured in its own physical unit.
   */
  satellites: Satellite[];
  /**
   * Balanced regional accounts, with suppliers in rows and destinations in columns.
   */
  table: RegionalTable;
}
/**
 * Weighted contributions in target units. A component absent from a calculation
 * contributes zero. The aggregate identifies which calculations were requested.
 */
export interface ForecastContribution {
  /**
   * Effect of changed assumptions or management guidance.
   */
  assumptions: number;
  /**
   * Frozen weight times original forecast less the realized-driver projection.
   */
  driver_error: number;
  /**
   * Original forecast, absent for an entrant.
   */
  forecast?: number | null;
  /**
   * New weighted forecast on entry or negative original weighted forecast on exit.
   */
  membership: number;
  /**
   * Original or newly entered model identifier.
   */
  model: string;
  /**
   * Effect of new observations after revisions.
   */
  news: number;
  /**
   * Original projection with observed drivers only, absent for an opaque model.
   */
  realized?: number | null;
  /**
   * Remaining change from applying the new fit.
   */
  refit: number;
  /**
   * Frozen weight times the realized-driver projection less the first outcome.
   */
  residual_error: number;
  /**
   * Effect of revised historical data.
   */
  revisions: number;
  /**
   * Weight change times the updated level, for continuing members only.
   */
  reweight: number;
  /**
   * Weighted first-release error for a forecast without a driver rerun.
   */
  unattributed: number;
  /**
   * Updated forecast, absent for an exit or without an update.
   */
  updated?: number | null;
  /**
   * Updated weight, absent for an exit or without an update.
   */
  updated_weight?: number | null;
  /**
   * Original weight, absent for an entrant.
   */
  weight?: number | null;
}
/**
 * Forecast-minus-actual error decomposition against first and revised releases.
 */
export interface ForecastErrorBreakdown {
  /**
   * Weighted error due to driver assumptions for rerunnable models only.
   */
  driver_error?: number | null;
  /**
   * First release day in whole days since 1970-01-01.
   */
  first_day: number;
  /**
   * Original forecast minus first publication.
   */
  first_error: number;
  /**
   * Revision day in whole days since 1970-01-01, absent without a revision.
   */
  latest_day?: number | null;
  /**
   * Original forecast minus revised publication, absent without a revision.
   */
  latest_error?: number | null;
  /**
   * Weighted remaining first-release error for rerunnable models only.
   */
  residual_error?: number | null;
  /**
   * First minus revised publication, absent without a revision.
   */
  revision?: number | null;
  /**
   * Weighted first-release error without an available rerun.
   */
  unattributed: number;
}
/**
 * Reconciliation of forecast changes and errors against first and revised outcomes.
 */
export interface ForecastExplanation {
  /**
   * One row per model ordered by model name, including entrants and exits.
   */
  contributions: ForecastContribution[];
  /**
   * Original decision day since 1970-01-01.
   */
  decision: number;
  /**
   * Forecast-minus-actual decomposition, absent without a published actual.
   */
  error?: ForecastErrorBreakdown | null;
  /**
   * Original weighted forecast in target units.
   */
  forecast: number;
  /**
   * Fiscal ordinal of the forecasted outcome.
   */
  period: number;
  /**
   * Original target identifier including reporting basis and units.
   */
  target: string;
  /**
   * Sequential update attribution, absent without a later decision.
   */
  update?: ForecastUpdateBreakdown | null;
}
/**
 * Ordered sequential attribution of a forecast update in target units.
 */
export interface ForecastUpdateBreakdown {
  /**
   * Old-weight effect of changed assumptions or guidance.
   */
  assumptions: number;
  /**
   * Updated less original weighted forecast.
   */
  change: number;
  /**
   * Later decision day in whole days since 1970-01-01.
   */
  decision: number;
  /**
   * Updated weighted level in target units.
   */
  forecast: number;
  /**
   * Net effect of model entry and exit.
   */
  membership: number;
  /**
   * Old-weight effect of new observations after revisions.
   */
  news: number;
  /**
   * Old-weight effect of refitting.
   */
  refit: number;
  /**
   * Old-weight effect of historical revisions.
   */
  revisions: number;
  /**
   * Weight changes evaluated at updated model levels for continuing members.
   */
  reweight: number;
}
/**
 * Aligned signal observations and realized forward returns by entity, period and delay.
 */
export interface ForwardReturns {
  /**
   * Excluded decision releases. Defaults to empty for caller-prepared panels.
   */
  exclusions?: SignalExclusion[];
  /**
   * Number of periods held for every observation.
   */
  horizon: number;
  /**
   * Labels for predictors, excluding the regression intercept.
   */
  names: string[];
  /**
   * One row per entity, decision and delay. Retain rows with missing outcomes.
   */
  rows: ForwardRow[];
}
/**
 * A characteristic vector fixed at the decision, paired with a later outcome.
 */
export interface ForwardRow {
  /**
   * Waiting periods between the decision and start of the holding window.
   */
  delay: number;
  /**
   * Universe member at the decision, including any subsequent delisting.
   */
  entity: string;
  /**
   * Compounded decimal return over the holding window, absent when not fully observed.
   */
  outcome?: number | null;
  /**
   * Decision period, the date used for inference.
   */
  period: number;
  /**
   * Reason for a missing outcome, optional for caller-prepared panels.
   */
  unavailable?: string | null;
  /**
   * Decision-time characteristic values in panel column order, including missing cells.
   */
  values: (number | null)[];
}
/**
 * Dated signal vintages, returns, execution delays and holding horizon.
 */
export interface ForwardSpec {
  /**
   * Inclusive scoring period. Later realizations and revisions remain hidden.
   */
  as_of: number;
  /**
   * Distinct nonnegative waiting periods before entry. Use `[0]` for immediate entry.
   */
  delays: number[];
  /**
   * Number of consecutive investment periods per holding window, at least one.
   */
  horizon: number;
  /**
   * Unique nonempty characteristic names in signal column order.
   */
  names: string[];
  /**
   * One-period realized returns with publication dates.
   */
  returns: ReturnRelease[];
  /**
   * Decision snapshots, possibly including multiple vintages at different availability dates.
   */
  signals: SignalRelease[];
}
/**
 * Filtered component and remainder in original units and input order, plus the retained nonnegative frequency bins and their frequencies. A zero lower cutoff retains the sample mean.
 */
export interface FourierFilterFit {
  /**
   * Retained nonnegative Fourier bin indexes. Zero is the mean.
   */
  bins: number[];
  /**
   * Pass-band reconstruction in input units and row order.
   */
  component: number[];
  /**
   * Retained frequencies in cycles per observation.
   */
  frequency: number[];
  /**
   * Excluded frequencies in input units and row order.
   */
  remainder: number[];
}
/**
 * Reconstruct a historical band of a regularly sampled series by Fourier projection.
 */
export interface FourierFilterSpec {
  /**
   * Upper cutoff through 0.5 cycles per observation.
   */
  high: number;
  /**
   * Lower cutoff from zero through high, in cycles per observation.
   */
  low: number;
  /**
   * Consecutive integer periods. Omit for regularly spaced rows.
   */
  periods?: number[] | null;
  /**
   * At least three finite observations in increasing time order.
   */
  y: number[];
}
/**
 * Upper-tail asymptotic normal p-value and centered spectral statistic for fundamentalness under independent non-Gaussian shocks. When factors are present, also returns one joint F test of all lagged factor coefficients per innovation, in column order. Rejection indicates remaining predictability.
 */
export interface FundamentalnessFit {
  /**
   * Estimated null mean of the spectral distance.
   */
  centering: number;
  /**
   * Integrated squared generalized spectral distance.
   */
  distance: number;
  /**
   * One factor-predictability test per innovation column, empty if factors were omitted.
   */
  information: InformationTest[];
  /**
   * Number of Wold innovation rows before lag alignment.
   */
  n_obs: number;
  /**
   * Upper-tail asymptotic standard normal probability.
   */
  p_value: number;
  /**
   * Centered and standardized spectral statistic.
   */
  statistic: number;
  /**
   * Estimated null variance of the spectral distance.
   */
  variance: number;
}
/**
 * Joint lagged-factor test for a single shock.
 */
export interface InformationTest {
  /**
   * Residual degrees of freedom of the unrestricted fit.
   */
  denominator_df: number;
  /**
   * Joint restrictions, the number of factors times the lag count.
   */
  numerator_df: number;
  /**
   * Classical upper-tail F probability, without multiplicity correction.
   */
  p_value: number;
  /**
   * F statistic against the intercept-only regression.
   */
  statistic: number;
}
/**
 * Test Wold innovation predictability and information sufficiency.
 */
export interface FundamentalnessSpec {
  /**
   * Integer Bartlett bandwidth in (1, T). The largest positive weight is at lag one.
   */
  bandwidth: number;
  /**
   * Optional external information factors, one row per innovation, factors in columns.
   */
  factors?: number[][] | null;
  /**
   * Centered innovations, chronological rows by shock, in the units used by the Gaussian kernel.
   */
  innovations: number[][];
  /**
   * Positive order of lagged factors in the auxiliary regressions, zero without factors.
   */
  lags: number;
}
/**
 * Periods with full driver history, lag values and publication dates newest first, normalized beta weights, long-run variance in squared return units, dimensionless short multipliers, conditional variances and standardized residuals, one-step forecast, parameters, log likelihood and iteration count. No annualization.
 */
export interface GarchMidasFit {
  /**
   * Most recent driver levels available before the forecast date.
   */
  forecast_lag_values: number[];
  /**
   * One-step slow variance.
   */
  forecast_long: number;
  /**
   * Next trading date.
   */
  forecast_period: number;
  /**
   * Publication dates matching each forecast driver.
   */
  forecast_publication_days: number[];
  /**
   * One-step short multiplier.
   */
  forecast_short: number;
  /**
   * One-step conditional variance in squared decimal units.
   */
  forecast_variance: number;
  /**
   * BFGS iterations at the selected optimum, zero for fixed parameters.
   */
  iterations: number;
  /**
   * Driver observations at each return date, most recent period first.
   */
  lag_values: number[][];
  /**
   * Gaussian log likelihood including the first eligible date.
   */
  log_likelihood: number;
  /**
   * Slow variance per return, in squared decimal units.
   */
  long: number[];
  /**
   * Fitted or supplied parameters.
   */
  parameters: GarchMidasParameters;
  /**
   * Dates of included returns.
   */
  periods: number[];
  /**
   * Sum of short shock and lag weights.
   */
  persistence: number;
  /**
   * Publication dates matching each cell of lag values.
   */
  publication_days: number[][];
  /**
   * Short multiplier before observing each return, including the initialization.
   */
  short: number[];
  /**
   * Return divided by conditional standard deviation.
   */
  standardized: number[];
  /**
   * Conditional variance per return, in squared decimal units.
   */
  variance: number[];
  /**
   * Unit-sum beta weights, most recent driver first.
   */
  weights: number[];
}
/**
 * Parameters of the unit-mean short multiplier and exponential slow variance.
 */
export interface GarchMidasParameters {
  /**
   * Short loading on squared innovations divided by lagged slow variance.
   */
  alpha: number;
  /**
   * Persistence of the short multiplier. Both loadings are nonnegative with sum below one.
   */
  beta: number;
  /**
   * Intercept of log slow variance in squared decimal return units.
   */
  intercept: number;
  /**
   * Log variance change per unit of the weighted driver.
   */
  loading: number;
  /**
   * Second beta shape at least one, with first shape fixed at one.
   */
  shape: number;
}
/**
 * Decompose dated innovation variance into short GARCH and slow MIDAS components.
 */
export interface GarchMidasSpec {
  /**
   * Point-in-time driver archive or realized variance sampling rule.
   */
  driver: VarianceDriver;
  /**
   * Next trading date, strictly after the final period.
   */
  forecast_period: number;
  /**
   * Positive dimensionless initial multiplier at the first eligible return.
   */
  initial_short: number;
  /**
   * Number of most recent completed observations to weight, two to 120.
   */
  lags: number;
  /**
   * Fixed coefficients. Omit to estimate jointly by Gaussian quasi-likelihood.
   */
  parameters?: GarchMidasParameters | null;
  /**
   * Strictly increasing integer dates on the same calendar as publication days.
   */
  periods: number[];
  /**
   * Zero-mean decimal returns in period order.
   */
  returns: number[];
}
/**
 * A high-frequency observation or revision.
 */
export interface MidasRelease {
  /**
   * Inclusive publication day of this vintage, in the cutoff calendar.
   */
  available: number;
  /**
   * High-frequency period ordinal on the same calendar as the anchors.
   */
  period: number;
  /**
   * Finite level in the driver's units.
   */
  value: number;
}
/**
 * Time rows in names order give two-sided common components, one-sided common nowcasts and completed observations in original units, two-sided cycles and one-sided band_nowcasts as band-limited deviations in transformed units and a standardized coincident index. Integrated paths start from the initial row or local anchor. Final-window spectra, projectors, common covariance, optional rank decision, overlap and positive-semidefinite corrections describe the fit. Forecast rows begin one period after the final row. The fit records the resolved bandwidth and selected window. Optional cointegration gives normalized Johansen directions on common levels. Optional block_var gives block slopes, principal shock impacts and dynamic responses through the forecast horizon in input units (changes for integrated panels).
 */
export interface GeneralizedFactorsFit {
  /**
   * One-sided common deviations in the selected band, in original units or first differences.
   */
  band_nowcasts: number[][];
  /**
   * Bartlett lag limit actually used, including automatic selection.
   */
  bandwidth: number;
  /**
   * Optional structural model of the final window's common component.
   */
  block_var?: SingularBlockVar | null;
  /**
   * Equal-weight average of one-sided common deviations divided by observed series deviations.
   */
  coincident: number[];
  /**
   * Optional Johansen cointegrating directions on the requested common level columns.
   */
  cointegration?: JohansenTest | null;
  /**
   * Two-sided common levels, using centered zero padding at window boundaries.
   */
  common: number[][];
  /**
   * Last window's common lag-zero covariance in estimation units.
   */
  common_covariance: number[][];
  /**
   * Last window's integrated common power as a fraction of total positive power.
   */
  common_share: number;
  /**
   * Original levels with missing entries replaced by the one-sided common estimates.
   */
  completed: number[][];
  /**
   * Zero-mean filter contributions in original units, in first differences for integrated panels.
   */
  cycles: number[][];
  /**
   * Future common levels in original units, earliest first, conditional on final available columns.
   */
  forecasts: number[][];
  /**
   * Last window's observed means of levels or first differences.
   */
  means: number[];
  /**
   * Minimum pair count over all ordered pairs, lags and windows.
   */
  min_overlap: number;
  /**
   * Input rows before differencing or trimming.
   */
  n_obs: number;
  /**
   * Series order for all observation rows and covariance matrices.
   */
  names: string[];
  /**
   * Common levels from generalized projections using current and requested lagged observations.
   */
  nowcasts: number[][];
  /**
   * Periods of recovered rows, excluding the initial integrated anchor and local warmup.
   */
  periods: number[];
  /**
   * Optional dynamic rank test result for the final window.
   */
  rank_test?: DynamicRankFit | null;
  /**
   * Last window's divisors in estimation order, one without standardization.
   */
  scales: number[];
  /**
   * Trailing window used after any selection, absent for a single global fit.
   */
  selected_window?: number | null;
  /**
   * Last window's spectral estimates, including DC and omitting negative conjugates.
   */
  spectrum: GeneralizedSpectrum[];
}
/**
 * Fixed-order singular block representation of common dynamics.
 */
export interface SingularBlockVar {
  /**
   * Zero-based series indexes of each block in estimation order.
   */
  blocks: number[][];
  /**
   * Centered equation coefficients in input units, response by lag then series.
   */
  coefficients: number[][];
  /**
   * From impact at zero through horizon, then panel series by principal shock in descending variance order.
   * Units are levels for stationary fits and changes for integrated fits.
   */
  responses: number[][][];
  /**
   * Fraction of innovation variance retained in the dynamic-rank structural shocks, in estimation units.
   */
  retained_share: number;
  /**
   * Centered unit sample variance principal shocks, final window after lag trimming.
   */
  shocks: number[][];
  /**
   * Maximum absolute companion root of the assembled system.
   */
  spectral_radius: number;
}
/**
 * Spectral diagnostics at one nonnegative Fourier frequency.
 */
export interface GeneralizedSpectrum {
  /**
   * Sum of magnitudes of negative eigenvalues removed after pairwise estimation.
   */
  clipped_mass: number;
  /**
   * Descending nonnegative eigenvalues of the two-sided density per cycle in estimation units.
   */
  eigenvalues: number[];
  /**
   * Cycles per period on the odd grid of length twice the bandwidth plus one.
   */
  frequency: number;
  /**
   * Imaginary part under a negative-exponent forward transform.
   */
  projector_imag: number[][];
  /**
   * Real part of the orthogonal dynamic projector, series by series.
   */
  projector_real: number[][];
}
/**
 * Recover generalized dynamic factors and ragged-panel nowcasts with Bartlett spectra.
 */
export interface GeneralizedFactorsSpec {
  /**
   * At least two distinct trailing spans of three or more rows, instead of local_window.
   * The longest span plus its floored square root forms a pilot excluded from reported endpoints.
   */
  auto_window?: number[] | null;
  /**
   * Inclusive frequency interval in cycles per period in [0, 0.5]. Omit for all bins.
   *
   * @minItems 2
   * @maxItems 2
   */
  band?: [number, number] | null;
  /**
   * Bartlett lag limit below the transformed window length. Zero selects automatically.
   */
  bandwidth: number;
  /**
   * Optional singular block VAR lag order from one through the effective bandwidth.
   */
  block_lags?: number | null;
  /**
   * Optional Johansen system on an ordered subset of reconstructed integrated common levels.
   */
  cointegration?: JohansenSpec | null;
  /**
   * Number of lagged panel rows to include in the one-sided projection. Defaults to zero.
   */
  history?: number | null;
  /**
   * Future periods for common projections, from zero to the Bartlett lag limit minus history.
   */
  horizon: number;
  /**
   * Estimate on first differences and accumulate fitted changes from an observed level.
   */
  integrated: boolean;
  /**
   * Optional trailing estimation span of at least three transformed rows. Emit each endpoint.
   */
  local_window?: number | null;
  /**
   * Distinct nonblank series labels in data column order.
   */
  names: string[];
  /**
   * Optional consecutive increasing integer periods. Defaults to zero-based row indexes.
   */
  periods?: number[] | null;
  /**
   * Dynamic principal components retained at every frequency, positive and below panel width.
   */
  rank: number;
  /**
   * Optional spacing-ratio test applied to the final window.
   */
  rank_test?: DynamicRankSpec | null;
  /**
   * Divide each centered series by its observed population standard deviation.
   */
  standardize: boolean;
  /**
   * Positive number of generalized directions for one-sided projection. Omit for all estimable directions.
   */
  static_rank?: number | null;
  /**
   * Chronological rows of finite levels in original units. Null marks a missing observation.
   */
  values: (number | null)[][];
}
/**
 * Indexed results retaining numerical failures without resampling.
 */
export interface GeneratorBatchFit {
  /**
   * Number of paths without a sample. No failed outcome is discarded.
   */
  failed: number;
  /**
   * One result per requested index, in request order across chunk boundaries.
   */
  outcomes: GeneratorOutcome[];
  /**
   * Master PCG64 seed, a canonical decimal string on every host.
   */
  seed: string;
}
/**
 * One attempted simulation. Exactly one of sample and error is present.
 */
export interface GeneratorOutcome {
  /**
   * Numerical failure for this path, without replacement or reseeding.
   */
  error?: string | null;
  /**
   * Absolute stream index, including the offset in the input source.
   */
  replicate: number;
  /**
   * Complete observable and latent history when the simulation succeeded.
   */
  sample?: GeneratorFit | null;
}
/**
 * Observable sample and the primitive coordinates and economic targets behind it.
 */
export interface GeneratorFit {
  /**
   * Number of initial rows excluded from values.
   */
  burn_in: number;
  /**
   * Standard normal inputs in simulation order, including burn-in.
   */
  innovations: number[][];
  /**
   * Ordered variable names corresponding to columns in values.
   */
  names: string[];
  /**
   * Zero-based stream index, absent for fixed inputs.
   */
  replicate?: number | null;
  /**
   * Decimal PCG64 seed for indexed draws, absent for fixed inputs.
   */
  seed?: string | null;
  /**
   * Named population quantities and latent vectors before masking and burn-in removal.
   * Multicolumn paths are flattened in row-major order.
   */
  truth: {
    [k: string]: number[];
  };
  /**
   * Retained rows, with unavailable or masked entries represented by null.
   */
  values: (number | null)[][];
}
/**
 * Seeded economic design, initial path index, replicate count and chunk size.
 */
export interface GeneratorBatchSpec {
  /**
   * Paths scheduled together, from one to replications. All results are retained.
   */
  chunk_size: number;
  /**
   * Number of consecutive replicate indices, positive and without u32 wrap.
   */
  replications: number;
  /**
   * Shared design, mask and observation schedule. The seeded source supplies
   * the master seed and the first replicate index. Fixed inputs are excluded.
   */
  sample: GeneratorSpec;
}
/**
 * One indexed study. Burn-in and masking never change the primitive draw sequence.
 */
export interface GeneratorSpec {
  /**
   * Additional initial rows to generate before retaining observations.
   */
  burn_in?: number;
  /**
   * Model, coefficients, scales and initial conditions.
   */
  design: GeneratorDesign;
  /**
   * Optional retained-row by output-column availability, true for observed entries.
   */
  mask?: boolean[][] | null;
  /**
   * Positive number of returned rows. Panel and staggered studies are entity-major.
   * Panel VAR and pooled mean group studies have one row per date.
   */
  observations: number;
  /**
   * Supplied normal coordinates or a reproducible indexed stream.
   */
  source: GeneratorSource;
}
/**
 * Damped stochastic oscillation.
 */
export interface TimeCycle {
  /**
   * Companion root modulus in (0,1).
   */
  modulus: number;
  /**
   * Root period in observations, greater than two.
   */
  period: number;
  /**
   * Positive cycle shock scale.
   */
  sigma: number;
}
/**
 * Structural vector autoregression. Lag and shock histories before the first
 * draw are zero. Constants enter each equation as intercepts.
 * For a stationary law the truth map reports `mean`, `covariance` and
 * `innovation_covariance`. It reports `irf` and `fevd` from zero through the
 * requested horizon in horizon, response, shock order. Shares cumulate
 * through each horizon. `historical` uses date, response, shock order and
 * `deterministic` contains the remaining intercept effects by date then
 * response. Historical components and `shocks` are available for each
 * single-regime time series. All matrices are in row-major order.
 */
export interface VectorLaw {
  /**
   * Lag matrices A1 through Ap in equation by variable order. May be empty.
   */
  ar: number[][][];
  /**
   * Last included impulse horizon, zero for impact only.
   */
  horizon: number;
  /**
   * Square nonsingular contemporaneous shock loadings B. For a prescribed
   * Gaussian innovation covariance supply its lower Cholesky factor.
   */
  impact: number[][];
  /**
   * Constant by equation. Omit for zero intercepts.
   */
  intercept?: number[] | null;
}
/**
 * Linear moment estimates with covariance and overidentification diagnostics.
 */
export interface GmmFit {
  /**
   * Structural parameters in original units.
   */
  coefficients: number[];
  /**
   * HC0 sandwich covariance using final residuals, indexed by `names` on both axes.
   */
  covariance: number[][];
  /**
   * Instrument count less parameter count, including any added constants on both sides.
   */
  df: number;
  /**
   * N times the objective for an overidentified, two-step robust fit.
   */
  hansen_j?: number | null;
  /**
   * Moment order, including the leading constant when requested.
   */
  instruments: string[];
  /**
   * Common sample size used by every moment.
   */
  n_obs: number;
  /**
   * Structural coefficient order and covariance axes, with any intercept first.
   */
  names: string[];
  /**
   * Minimized weighted quadratic form in the mean moments, before multiplication by N.
   */
  objective: number;
  /**
   * Upper tail of the asymptotic chi-square law with `df` degrees of freedom.
   */
  p_value?: number | null;
  /**
   * Numerical rank of the weighted moment Jacobian, including any intercept.
   */
  rank: number;
  /**
   * Observed minus structural fitted outcomes in input row order.
   */
  residuals: number[];
  /**
   * Nonnegative coefficient standard errors in the same order as `names`.
   */
  std_errors: number[];
  /**
   * Reason Hansen's test is unavailable, absent when the test is reported.
   */
  unavailable?: string | null;
  /**
   * Weight used for the reported estimates and objective.
   */
  weighting: GmmWeighting;
}
/**
 * Regressor and instrument labels, intercept and moment weighting method.
 */
export interface GmmSpec {
  /**
   * Unique instrument labels in column order. Include exogenous controls used as instruments.
   */
  instruments: string[];
  /**
   * Add a leading constant to both designs. Omit it from the supplied columns.
   */
  intercept: boolean;
  /**
   * Unique regressor labels in column order, including any exogenous controls.
   */
  names: string[];
  /**
   * Choice of moment weight. All three fits use a heteroskedasticity-robust sandwich.
   */
  weighting: GmmWeighting;
}
/**
 * Sample size, test, distribution, fitted flag and parameters in input order, dimensionless statistic, plus-one Monte Carlo upper-tail probability, exceedances, simulations and seed. Simulation error depends on replicate count.
 */
export interface GoodnessFit {
  /**
   * Continuous null family.
   */
  distribution: GoodnessDistribution;
  /**
   * Count of simulated statistics at least as large as observed.
   */
  exceedances: number;
  /**
   * True when parameters were estimated on every sample.
   */
  fitted: boolean;
  /**
   * Number of observations in the sample and each replicate.
   */
  n_obs: number;
  /**
   * Plus-one Monte Carlo upper-tail probability.
   */
  p_value: number;
  /**
   * Observed parameters in family order and original units.
   */
  parameters: number[];
  /**
   * PCG seed used for calibration.
   */
  seed: number;
  /**
   * Number of completed replicates.
   */
  simulations: number;
  /**
   * Dimensionless observed statistic.
   */
  statistic: number;
  /**
   * Selected discrepancy.
   */
  test: GoodnessTest;
}
/**
 * Calibrate empirical distribution tests against a fixed or re-estimated continuous null by simulation.
 */
export interface GoodnessSpec {
  /**
   * Candidate family and parameter order.
   */
  distribution: GoodnessDistribution;
  /**
   * Complete fixed parameters in family order. Omit for refitted moment estimates.
   */
  parameters?: number[] | null;
  /**
   * At least three finite observations, strictly positive for positive-support nulls.
   */
  sample: number[];
  /**
   * PCG seed, stream zero.
   */
  seed: number;
  /**
   * Positive number of independent Monte Carlo samples.
   */
  simulations: number;
  /**
   * Upper-tail test statistic to calibrate.
   */
  test: GoodnessTest;
}
/**
 * Individual publication weights, surprises, impacts and refitting effect, plus group totals in first appearance order, change and reconciliation residual in original target units.
 */
export interface GroupedNewsFit {
  /**
   * Current estimate minus the earlier estimate.
   */
  change: number;
  /**
   * Group effects in first occurrence order, including unchanged groups.
   */
  groups: NewsGroup[];
  /**
   * Change less the sum of all groups and the refit, in target units.
   */
  residual: number;
  /**
   * Frozen-parameter effects and separate model refit.
   */
  update: NewsFit;
}
/**
 * Frozen-parameter effects of the changed publications in one group.
 */
export interface NewsGroup {
  /**
   * Included publication IDs in contribution order.
   */
  ids: string[];
  /**
   * Supplied group label.
   */
  name: string;
  /**
   * Combined impact of newly visible cells.
   */
  news: number;
  /**
   * Combined impact of corrections to previously visible cells.
   */
  revision: number;
}
/**
 * Sequential attribution of a mixed-frequency nowcast revision.
 */
export interface NewsFit {
  /**
   * Changed cells in chronological and declared series order.
   */
  contributions: ReleaseContribution[];
  /**
   * Target estimate at the current cutoff, in original units.
   */
  current: number;
  /**
   * Change from conditioning jointly on newly available observations.
   */
  news: number;
  /**
   * Target estimate at the previous cutoff.
   */
  prior: number;
  /**
   * Remaining change from refitting parameters and training transformations.
   */
  refit: number;
  /**
   * Change from updating previously released values at frozen parameters.
   */
  revision: number;
}
/**
 * Contribution of one revision or one previously missing observation.
 */
export interface ReleaseContribution {
  /**
   * Latest publication at the new cutoff.
   */
  id: string;
  /**
   * Weight times surprise, in target units.
   */
  impact: number;
  /**
   * Superseded publication for revisions, null for new observations.
   */
  previous_id?: string | null;
  /**
   * Published change or surprise relative to the revised prior, in series units.
   */
  surprise: number;
  /**
   * Conditional projection coefficient in target units per series unit.
   */
  weight: number;
}
/**
 * Reconcile publication groups against a mixed-frequency nowcast revision.
 */
export interface GroupedNewsSpec {
  /**
   * One nonblank group per model series, repeated labels combine contributions.
   */
  groups: string[];
  /**
   * Identical target and archive at two ordered cutoffs.
   */
  vintages: NewsSpec;
}
/**
 * Two publication vintages for a single, unchanged target and monthly grid.
 */
export interface NewsSpec {
  /**
   * Target and estimation archive with the current inclusive cutoff.
   */
  nowcast: FactorNowcastSpec;
  /**
   * Strictly earlier cutoff in days since 1970-01-01, applied to the same archive.
   */
  previous_cutoff: number;
}
/**
 * Persistence confidence set and estimated bounds on shock half-life.
 */
export interface HalfLifeInterval {
  /**
   * Estimated shock magnitude half-life in periods, absent for |phi| ≥ 1.
   */
  half_life?: number | null;
  /**
   * Inverted coverage probability for the autoregressive coefficient.
   */
  level: number;
  /**
   * Lower endpoint in periods, zero if the hull contains zero and
   * absent if the only accepted coefficient is a unit root.
   */
  lower?: number | null;
  /**
   * Number of observed one-step transitions.
   */
  n_obs: number;
  /**
   * Unrestricted AR(1) persistence point estimate.
   */
  phi: number;
  /**
   * Lower endpoint of the accepted persistence hull on [−1, 1].
   */
  phi_lower: number;
  /**
   * Upper endpoint of the accepted persistence hull on [−1, 1].
   */
  phi_upper: number;
  /**
   * Number of simulated paths at each grid point.
   */
  replications: number;
  /**
   * Common seed used to reproduce all resampled innovation paths.
   */
  seed: number;
  /**
   * True if no finite upper bound on the half-life can be established.
   */
  unbounded: boolean;
  /**
   * Upper endpoint in periods, absent when a unit root is accepted.
   */
  upper?: number | null;
}
/**
 * Seed, replication count and coverage for autoregressive grid inference.
 */
export interface HalfLifeSpec {
  /**
   * Equal-tail coverage in (0, 1 − 2/(B+1)], default 0.95.
   */
  level?: number;
  /**
   * Number B of resampled paths per candidate, default 999.
   */
  replications?: number;
  /**
   * PCG seed for the innovation indices shared across candidate coefficients.
   */
  seed: number;
}
/**
 * Fitted trend and residual cycle in level units at retained target periods, leading count lost_start, and coefficients in intercept then newest-first lag order. The full-sample coefficients use future data.
 */
export interface HamiltonFit {
  /**
   * Level intercept followed by dimensionless slopes from newest to oldest.
   */
  coefficients: number[];
  /**
   * Observed minus predicted levels.
   */
  cycle: number[];
  /**
   * Forecast lead from the newest predictor, in periods.
   */
  horizon: number;
  /**
   * Leading observations required for predictor history and forecast lead.
   */
  lost_start: number;
  /**
   * Retained target dates in chronological order.
   */
  periods: number[];
  /**
   * Predicted levels with parameters fit over all targets.
   */
  trend: number[];
}
/**
 * Separate a historical trend from Hamilton regression errors.
 */
export interface HamiltonSpec {
  /**
   * Positive lead in periods from the most recent predictor to the target.
   */
  horizon: number;
  /**
   * Positive count of consecutive predictors, including the origin itself.
   */
  lags: number;
  /**
   * Consecutive integer dates, or zero-based positions when omitted.
   */
  periods?: number[] | null;
  /**
   * Finite chronological level observations.
   */
  y: number[];
}
/**
 * Bank balance sheet, loan pricing and investment demand.
 */
export interface HankBank {
  /**
   * Positive semi-elasticity of desired financed capital to its net loan rate.
   */
  duration: number;
  /**
   * Steady loans divided by net worth, strictly above one.
   */
  leverage: number;
  /**
   * Fraction of lagged excess net worth paid out each date, in `[0, 1]`.
   */
  payout: number;
  /**
   * Nonnegative elasticity of the loan spread to end-of-date leverage.
   */
  sensitivity: number;
  /**
   * Positive steady loan spread over the deposit rate in decimal units.
   */
  spread: number;
}
/**
 * Market-clearing prices, employment, consumption and rate paths.
 */
export interface HankFit {
  /**
   * Baseline equilibrium with the supplied news.
   */
  baseline: HankPath;
  /**
   * Independent solution with the same news under the requested alternative rule.
   */
  counterfactual?: HankPath | null;
  /**
   * Initial household mass by income and asset node.
   */
  distribution: number[][];
  /**
   * Real asset grid used for each rule.
   */
  grid: number[];
  /**
   * Stationary household savings.
   */
  steady_deposits: number;
  /**
   * Stationary loans and corresponding productive capital.
   */
  steady_loans: number;
  /**
   * Stationary bank equity.
   */
  steady_net_worth: number;
  /**
   * Real output and consumption in the stationary economy.
   */
  steady_output: number;
}
/**
 * Equilibrium path under one monetary rule.
 */
export interface HankPath {
  /**
   * Dates on which the nominal floor limits the policy rate.
   */
  active_dates: number[];
  /**
   * Newton updates accepted for this path.
   */
  iterations: number;
  /**
   * Largest absolute market, budget, loan-demand or mass discrepancy.
   */
  max_error: number;
  /**
   * Dated endogenous variables and clearing residuals.
   */
  periods: HankPeriod[];
  /**
   * Rule applied to current inflation and log output deviations.
   */
  rule: HankRule;
  /**
   * Mass after the last transition, by income then asset node.
   */
  terminal_distribution: number[][];
}
/**
 * Equilibrium levels and flows at one date. All rates are net decimal rates.
 */
export interface HankPeriod {
  /**
   * Absolute discrepancy in the aggregate household budget.
   */
  budget_error: number;
  /**
   * Aggregate real household consumption.
   */
  consumption: number;
  /**
   * Contributions to consumption by income state, in goods per total population.
   */
  consumption_by_state: number[];
  /**
   * Deposits plus net worth less loans.
   */
  credit_error: number;
  /**
   * Date index starting at zero.
   */
  date: number;
  /**
   * Household savings supplied to the bank at the end of the date.
   */
  deposits: number;
  /**
   * Bank distribution to household owners, negative for a capital call.
   */
  dividends: number;
  /**
   * Log deviation of output from steady production.
   */
  gap: number;
  /**
   * Output less consumption, public purchases and investment.
   */
  goods_error: number;
  /**
   * Current inflation, with zero inflation immediately after the horizon.
   */
  inflation: number;
  /**
   * Current capital formation, equal to the change in the stock of financed capital.
   */
  investment: number;
  /**
   * End-of-period loans divided by bank equity.
   */
  leverage: number;
  /**
   * Absolute discrepancy in loan demand in real goods.
   */
  loan_error: number;
  /**
   * Loan rate quoted today, before any next-date write-down.
   */
  loan_rate: number;
  /**
   * End-of-period loans funding productive capital.
   */
  loans: number;
  /**
   * Beginning-of-date fraction of households at the lowest asset node.
   */
  lower_mass: number;
  /**
   * End-of-period bank equity after coupon income, defaults and distributions.
   */
  net_worth: number;
  /**
   * Nominal policy rate between this date and the next.
   */
  nominal_rate: number;
  /**
   * Current real output per person.
   */
  output: number;
  /**
   * Corporate net distribution to household owners, negative for a capital call.
   */
  profits: number;
  /**
   * Real deposit return from this date to the next, via the gross Fisher equation.
   */
  real_rate: number;
  /**
   * Unconstrained policy rate before applying the floor.
   */
  shadow_rate: number;
  /**
   * New loan rate less new real deposit rate.
   */
  spread: number;
  /**
   * Beginning-of-date population probabilities in income order.
   */
  state_mass: number[];
  /**
   * Per-person net distribution after government purchases.
   */
  transfer: number;
  /**
   * Real pay per unit of idiosyncratic household efficiency.
   */
  wage: number;
}
/**
 * One-period nominal policy rate rule, in deviations from the steady real rate.
 */
export interface HankRule {
  /**
   * Optional lower limit on the net nominal rate, above −1 and at most the steady rate.
   */
  floor?: number | null;
  /**
   * Nonnegative response to current decimal inflation before smoothing.
   */
  inflation: number;
  /**
   * Nonnegative response to the log output gap before smoothing.
   */
  output: number;
  /**
   * Weight on the last nominal rate in [0,1).
   */
  smoothing: number;
}
/**
 * Deterministic news known at date zero. Omitted amounts are zero.
 */
export interface HankShock {
  /**
   * Additive Phillips curve cost shock in decimal inflation.
   */
  cost?: number;
  /**
   * Fraction of inherited loan principal written off and credited to the firm, in `[0, 1]`.
   */
  default?: number;
  /**
   * Addition to the probability of moving from state zero to one, for two states only.
   */
  finding?: number;
  /**
   * Additive net nominal interest rate shock after smoothing, before the floor.
   */
  monetary?: number;
  /**
   * Nonnegative goods purchases financed by a uniform household tax.
   */
  purchases?: number;
  /**
   * Addition to the probability of moving from state one to zero, for two states only.
   */
  separation?: number;
}
/**
 * Household behavior, intermediary conditions, sticky prices and monetary rule.
 */
export interface HankSpec {
  /**
   * Intermediation and loan demand parameters.
   */
  bank: HankBank;
  /**
   * Optional alternative rule, solved again with the identical stationary economy and news.
   */
  counterfactual?: HankRule | null;
  /**
   * Stationary income process and household preferences. Supply a fixed real
   * rate yielding positive aggregate savings. Omit household market, search,
   * sequence inputs and shocks. The household step controls the central
   * log-output differences used here, default 1e-5.
   */
  household: HouseholdSpec;
  /**
   * Maximum Newton updates for each rule, default 40.
   */
  max_iterations?: number;
  /**
   * Baseline policy rule.
   */
  rule: HankRule;
  /**
   * One or more consecutive dates, including any desired recovery periods.
   */
  shocks: HankShock[];
  /**
   * Positive coefficient on the log output gap in the forward Phillips curve.
   */
  slope: number;
  /**
   * Maximum absolute equilibrium residual, default 1e-9.
   */
  tolerance?: number;
}
/**
 * Outcome and probit coefficients with covariance matrices, outcome error scale, error correlation and number of observed outcomes. Two-step outcome covariance includes first-stage uncertainty.
 */
export interface HeckmanFit {
  /**
   * Latent outcome regression in original units.
   */
  coefficients: number[];
  /**
   * Corrected two-step or joint observed-information covariance for outcome coefficients.
   */
  covariance: number[][];
  /**
   * Total joint log likelihood for the joint estimator only.
   */
  log_likelihood?: number | null;
  /**
   * Estimator used.
   */
  method: HeckmanMethod;
  /**
   * Coefficient on the inverse Mills ratio in the selected conditional mean.
   */
  mills_coefficient: number;
  /**
   * Outcome coefficient labels, intercept first.
   */
  names: string[];
  /**
   * Correlation between latent outcome and selection disturbances.
   */
  rho: number;
  /**
   * Number of observed outcomes.
   */
  selected: number;
  /**
   * Selection probit coefficients.
   */
  selection_coefficients: number[];
  /**
   * Probit or joint covariance of the selection coefficients.
   */
  selection_covariance: number[][];
  /**
   * Selection coefficient labels, intercept first.
   */
  selection_names: string[];
  /**
   * Standard deviation of the latent outcome disturbance.
   */
  sigma: number;
}
/**
 * Estimate a normal sample-selection model with correlated outcome and selection errors.
 */
export interface HeckmanSpec {
  /**
   * Correction or likelihood estimator.
   */
  method: HeckmanMethod;
  /**
   * Outcome slope labels.
   */
  names: string[];
  /**
   * Probit design on all rows, excluding the implicit constant.
   */
  selection: number[][];
  /**
   * Selection slope labels.
   */
  selection_names: string[];
  /**
   * Finite outcome design on all rows, excluding the implicit constant.
   */
  x: number[][];
  /**
   * Observed outcomes in input units, with None for each unselected row.
   */
  y: (number | null)[];
}
/**
 * Choice policies, stationary masses and aggregates by population.
 */
export interface HouseholdChoiceFit {
  /**
   * Fraction changing the illiquid position.
   */
  adjustment: number;
  /**
   * Average end-of-period liquid assets.
   */
  assets: number;
  /**
   * Supremum one-step Bellman error at returned values.
   */
  bellman_error: number;
  /**
   * Feasible alternatives in increasing stock order, working before nonworking.
   */
  choices: HouseholdOption[][];
  /**
   * Average consumption.
   */
  consumption: number;
  /**
   * Stationary probability by joint state.
   */
  distribution: number[];
  /**
   * L1 stationarity error.
   */
  distribution_error: number;
  /**
   * Histogram iterations.
   */
  distribution_iterations: number;
  /**
   * Share working.
   */
  employment: number;
  /**
   * Average end-of-period illiquid assets.
   */
  illiquid_assets: number;
  /**
   * Bellman evaluations.
   */
  iterations: number;
  /**
   * Absolute aggregate budget error including fixed costs.
   */
  resource_error: number;
  /**
   * Income, illiquid and liquid axis lengths.
   *
   * @minItems 3
   * @maxItems 3
   */
  shape: [number, number, number];
  /**
   * Expected value before observing current tastes.
   */
  value: number[];
}
/**
 * Conditional policy for one feasible discrete action.
 */
export interface HouseholdOption {
  /**
   * Current spending in goods.
   */
  consumption: number;
  /**
   * Choice probability, conditional on the current state.
   */
  probability: number;
  /**
   * Next-period liquid assets in goods.
   */
  saving: number;
  /**
   * Next-period index on the illiquid stock grid.
   */
  stock: number;
  /**
   * Whether this action earns work income.
   */
  works: boolean;
}
/**
 * Household populations, feasible discrete choices and asset positions.
 */
export interface HouseholdChoiceSpec {
  /**
   * Nonnegative goods paid whenever the stock position changes.
   */
  adjustment_cost: number;
  /**
   * Discount factor in (0,1).
   */
  beta: number;
  /**
   * At least two finite increasing liquid nodes, whose endpoints constrain saving.
   */
  grid: number[];
  /**
   * Nonempty increasing nonnegative stock positions. One node fixes the stock.
   */
  illiquid: number[];
  /**
   * Net illiquid return above -1, in decimal units.
   */
  illiquid_rate: number;
  /**
   * Positive work income per productivity state in goods.
   */
  income: number[];
  /**
   * Optional unit mass in state, illiquid, liquid order for multiple recurrent classes.
   */
  initial?: number[] | null;
  /**
   * Optional work decision. Absent means everyone works.
   */
  participation?: Participation | null;
  /**
   * Net liquid return above -1, in decimal units.
   */
  rate: number;
  /**
   * Positive curvature of CRRA felicity, normalized to zero at unit consumption.
   */
  risk_aversion: number;
  /**
   * Scale of mean-zero independent type-I extreme-value tastes. Zero selects the first maximizer.
   */
  taste_scale?: number;
  /**
   * Row-stochastic current-to-next productivity law.
   */
  transition: number[][];
}
/**
 * Per-period extensive-margin employment decision.
 */
export interface Participation {
  /**
   * Positive nonmarket income in goods for a nonworker.
   */
  outside_income: number;
  /**
   * Nonnegative utility cost of working.
   */
  work_cost: number;
}
/**
 * Historical levels, consecutive periods, HP penalty and smoothing pass count.
 */
export interface HpSpec {
  /**
   * Positive number of passes, including the first ordinary HP fit.
   */
  iterations: number;
  /**
   * Nonnegative finite weight on squared second differences per period.
   * Zero interpolates the observations. No adjustment for frequency is made.
   */
  lambda: number;
  /**
   * Consecutive integer periods aligned with the levels. Omit to start at zero.
   */
  periods?: number[] | null;
  /**
   * At least three finite levels in chronological order.
   */
  y: number[];
}
/**
 * Hurst exponent and dispersion of changes by lag.
 */
export interface HurstFit {
  /**
   * Slope of log standard deviation on log lag, without clipping.
   */
  exponent: number;
  /**
   * Population standard deviations in level units for lags one through
   * `max_lag`. Lag h uses all n_obs − h overlapping differences.
   */
  lag_std_dev: number[];
  /**
   * Largest lag in observation periods, included in the fit.
   */
  max_lag: number;
  /**
   * Number of levels in the input series.
   */
  n_obs: number;
}
/**
 * Identify structural shocks and admissible impulse responses from a reduced-form VAR.
 */
export interface IdentificationSpec {
  /**
   * Equation-major VAR coefficients, optional intercept then lag-major blocks.
   */
  coefficients: number[];
  /**
   * Positive definite row-major innovation covariance in series order.
   */
  covariance: number[];
  /**
   * Optional row-major residuals by date and series, required for narratives and proxies.
   */
  innovations?: number[] | null;
  /**
   * Restriction system including any randomization policy.
   */
  method: IdentificationMethod;
  /**
   * Consecutive integer period ordinals aligned with innovation rows. Omit for zero-based dates.
   */
  periods?: number[] | null;
  /**
   * Series labels, lag count, intercept convention and final response horizon.
   */
  spec: VarSpec;
}
/**
 * One point on a proportional shock path, relative to the unshocked benchmark.
 */
export interface IncidenceCurve {
  /**
   * Solved log real GDP change.
   */
  exact: number;
  /**
   * First-order log real GDP change.
   */
  linear: number;
  /**
   * Second-order log real GDP change including the linear term.
   */
  quadratic: number;
  /**
   * Multiplier applied to every supplied log shock.
   */
  scale: number;
}
/**
 * Domar weights, local responses, exact shock paths and welfare gaps.
 */
export interface IncidenceFit {
  /**
   * Negative flows removed once from the shared benchmark before calibration.
   */
  adjustments: NetworkAdjustment[];
  /**
   * Sum of markup and factor-payment contributions.
   */
  allocative: number;
  /**
   * Centered second difference from independent equilibrium solutions.
   */
  central_curvature: number;
  /**
   * Centered equilibrium second differences in the same order as the analytical Hessian.
   */
  central_hessian?: number[][] | null;
  /**
   * Centered first difference from independent equilibrium solutions.
   */
  central_linear: number;
  /**
   * Final expenditure shares propagated through cost shares.
   */
  cost_domar: number[];
  /**
   * Implicit second derivative along that direction.
   */
  curvature: number;
  /**
   * Shock comparisons in supplied scale order.
   */
  curves: IncidenceCurve[];
  /**
   * Real GDP after removing all benchmark markups at fixed resources.
   */
  efficient_output: number;
  /**
   * Solved log real GDP change at unit shock scale.
   */
  exact: number;
  /**
   * Negative log factor payment changes weighted by cost exposure.
   */
  factor_effects: number[];
  /**
   * Directional log wage responses.
   */
  factor_incidence: number[];
  /**
   * Cost-weighted primary input exposure by factor.
   */
  factor_weights: number[];
  /**
   * Factor labels in payment order.
   */
  factors: string[];
  /**
   * Symmetric log real GDP Hessian in primitive order.
   */
  full_hessian?: number[][] | null;
  /**
   * Directional log sector price responses.
   */
  goods_incidence: number[];
  /**
   * Log real GDP gradient in primitive order when full is requested.
   */
  gradient?: number[] | null;
  /**
   * Negative half of the efficient-point curvature along benchmark log wedges.
   */
  harberger: number;
  /**
   * Direct technology and factor supply terms at benchmark cost weights.
   */
  hulten: number;
  /**
   * Implicit first derivative of log real GDP along the requested direction.
   */
  linear: number;
  /**
   * Negative log markup contributions weighted by cost exposure.
   */
  markup_effects: number[];
  /**
   * Observed benchmark real GDP in table units.
   */
  observed_output: number;
  /**
   * Log output curvature at observed markups in the benchmark log wedge direction.
   */
  observed_wedge_curvature: number;
  /**
   * Log efficient minus log observed output.
   */
  output_gap: number;
  /**
   * Log price Jacobian, sectors by primitives, when full is requested.
   */
  price_jacobian?: number[][] | null;
  /**
   * Second-order log real GDP response at unit shock scale.
   */
  quadratic: number;
  /**
   * Log output derivative at observed markups toward unit markups.
   */
  removal_linear: number;
  /**
   * Gross sector sales divided by nominal GDP.
   */
  revenue_domar: number[];
  /**
   * Directional changes in sales as fractions of GDP.
   */
  sales_incidence: number[];
  /**
   * Producing sector labels in table order.
   */
  sectors: string[];
  /**
   * Cost-weighted endowment contributions by factor.
   */
  supply: number[];
  /**
   * Cost-weighted technology contributions by sector.
   */
  technology: number[];
  /**
   * Log wage Jacobian, factors by primitives, when full is requested.
   */
  wage_jacobian?: number[][] | null;
}
/**
 * Calibrated network, log shock direction, scales and derivative options.
 */
export interface IncidenceSpec {
  /**
   * Include derivatives for each primitive and the full log-output Hessian.
   */
  full: boolean;
  /**
   * Network calibration and log changes in productivity, endowments and markups.
   */
  network: NetworkSpec;
  /**
   * Finite scalar multiples of the shock vector, in requested order.
   */
  scales: number[];
  /**
   * Positive scalar displacement for the central equilibrium check.
   */
  step: number;
}
/**
 * CES calibration and simultaneous technology, supply and wedge shocks.
 */
export interface NetworkSpec {
  /**
   * Set negative transactions and final sales to zero before calibration.
   * Report every change. Reported totals must still balance. Default false.
   */
  adjust_negative?: boolean;
  /**
   * Nonnegative substitution elasticities in sector order. Defaults to one.
   */
  elasticity?: number[] | null;
  /**
   * Log changes to primary supplies in factor order. Omission means zero.
   */
  endowments?: number[] | null;
  /**
   * Primary cost allocation. Omit for one economy-wide factor.
   */
  factors?: NetworkFactors | null;
  /**
   * Consumer substitution elasticity among final goods. Default one.
   */
  household_elasticity?: number;
  /**
   * Optional nonnegative elasticities within each industry's intermediate
   * bundle. If omitted, intermediates and factors enter one common CES.
   */
  intermediate_elasticity?: number[] | null;
  /**
   * Log changes to gross markups. Counterfactual subsidies are permitted.
   */
  markup_shocks?: number[] | null;
  /**
   * Benchmark gross price over cost by sector, at least one. Default one.
   */
  markups?: number[] | null;
  /**
   * Separate positive iteration limit for each loop. Default 200.
   */
  max_iterations?: number;
  /**
   * Log productivity changes in sector order. Omission means zero.
   */
  productivity?: number[] | null;
  /**
   * Inner price method. Defaults to sparse Newton.
   */
  solver?: NetworkSolver;
  /**
   * Balanced benchmark accounts in common monetary units, with no linear scenarios.
   */
  table: IoSpec;
  /**
   * Maximum log market error, positive and at most 1e-4. Default 1e-10.
   */
  tolerance?: number;
}
/**
 * One certified allocation of Gaussian attention.
 */
export interface InformationAllocation {
  /**
   * Realized information in bits. Absent for exact revelation of a random state.
   */
  bits?: number | null;
  /**
   * Consensus response to the true state innovation in original coordinates.
   */
  gain: number[][];
  /**
   * Covariance of individual forecast revisions, equal to prior minus posterior.
   */
  innovation: number[][];
  /**
   * Number of fixed point sweeps.
   */
  iterations: number;
  /**
   * Individual posterior error covariance.
   */
  posterior: number[][];
  /**
   * Marginal loss saved per nat. At zero capacity this is the entry threshold.
   */
  price: number;
  /**
   * Pre-signal error covariance.
   */
  prior: number[][];
  /**
   * Covariance in a revision due to private noise alone.
   */
  private_noise: number[][];
  /**
   * Number of informative signal directions.
   */
  rank: number;
  /**
   * Maximum scaled covariance or marginal value discrepancy.
   */
  residual: number;
  /**
   * Marginal continuation loss per unit of prior uncertainty.
   */
  shadow: number[][];
  /**
   * Population error-on-revision slope for the requested stationary target.
   * Absent on transition paths or when consensus revisions have zero variance.
   */
  slope?: number | null;
  /**
   * State and individual conditional mean stacked in that order, measuring the mean.
   * Supplied for steady-state allocations only.
   */
  system?: KalmanSpec | null;
}
/**
 * A cohort observing all structural shocks at random update dates.
 */
export interface InformationCohort {
  /**
   * Square loading of the cohort's average nowcast in the current equation.
   */
  loading: number[][];
  /**
   * Independent probability of refreshing information this period in `[0, 1]`.
   */
  probability: number;
}
/**
 * Local tracking problem for a household type.
 */
export interface InformationHousehold {
  /**
   * Signal constraint specific to this household.
   */
  budget: InformationBudget;
  /**
   * Optional finite-action environment with its own Shannon constraint in nats.
   */
  choices?: AttentionSpec | null;
  /**
   * Positive utility loss per squared deviation from this optimum.
   */
  curvature: number;
  /**
   * Marginal optimum response to a unit of news.
   */
  exposure: number;
  /**
   * Full-information sequence Jacobian by response date then announcement target date.
   */
  jacobian: number[][];
  /**
   * Population fraction. Across households the fractions sum to one.
   */
  mass: number;
  /**
   * Prior variance of the scalar news, in squared input units.
   */
  variance: number;
}
/**
 * One regime of a deterministic sequence of attention opportunities.
 */
export interface InformationRegime {
  /**
   * Information constraint for the current date.
   */
  budget: InformationBudget;
  /**
   * Innovation covariance entering this date's prior, except at the initial date.
   * The last covariance also determines the stationary terminal regime.
   */
  covariance: number[][];
}
/**
 * Matching input-output releases, verified file identities and cache reuse.
 */
export interface IoCatalogueFit {
  /**
   * Complete index, including unchanged files from other releases.
   */
  manifest: IoManifest[];
  /**
   * Vintages matching all supplied filters, in source and release order.
   */
  releases: IoRelease[];
  /**
   * Names in this request that matched existing entries exactly.
   */
  reused: string[];
}
/**
 * Verified identity and provenance of one acquired file.
 */
export interface IoManifest {
  /**
   * Recorded provider licence or terms.
   */
  licence: string;
  /**
   * Safe filename within that vintage and year.
   */
  name: string;
  /**
   * Database and table system.
   */
  provider: IoProvider;
  /**
   * Edition identifier.
   */
  release: string;
  /**
   * Verified SHA-256 digest of the original file.
   */
  sha256: string;
  /**
   * File size in bytes.
   */
  size: number;
  /**
   * Source URL or local provenance label.
   */
  source: string;
  /**
   * Selected reference year.
   */
  year: number;
}
/**
 * A catalogue vintage and its available annual coverage.
 */
export interface IoRelease {
  /**
   * Earliest covered year, inclusive.
   */
  first_year: number;
  /**
   * Latest covered year, including nowcasts where distributed.
   */
  last_year: number;
  /**
   * Source database and table system.
   */
  provider: IoProvider;
  /**
   * Exact edition identifier.
   */
  release: string;
  /**
   * Provider page for retrieval, access conditions and source terms.
   */
  url: string;
}
/**
 * Database filters, incoming files, digest pins and prior cache entries.
 */
export interface IoCatalogueSpec {
  /**
   * Existing entries keyed by provider, release, year and name.
   */
  cache: IoManifest[];
  /**
   * New files to verify. Supply all three filters when nonempty.
   */
  files: IoFile[];
  /**
   * Optional provider or product system.
   */
  provider?: IoProvider | null;
  /**
   * Optional exact release identifier.
   */
  release?: string | null;
  /**
   * Allow overwriting changed content or provenance in a cache slot.
   */
  replace: boolean;
  /**
   * Optional reference year within a release.
   */
  year?: number | null;
}
/**
 * An externally acquired, unmodified file with independent digest pin.
 */
export interface IoFile {
  /**
   * Original nonempty file bytes, compressed if acquired as an archive.
   */
  bytes: number[];
  /**
   * Applicable licence or provider terms identifier.
   */
  licence: string;
  /**
   * Single filename without directory components.
   */
  name: string;
  /**
   * Expected 64-character lowercase hexadecimal SHA-256.
   */
  sha256: string;
  /**
   * Original download URL or offline source identifier.
   */
  source: string;
}
/**
 * Input-output quantities, prices and balance diagnostics.
 */
export interface IoFit {
  /**
   * Fraction of supplier sales allocated to each intermediate purchaser.
   */
  allocation: number[][];
  /**
   * Multipliers with endogenous household demand if requested.
   */
  closed?: IoMultipliers | null;
  /**
   * Final demand changes including implied sales of fixed-output industries.
   */
  demand_change: number[];
  /**
   * Counterfactual extraction losses if requested.
   */
  extraction?: ExtractionLoss | null;
  /**
   * Supply allocation inverse, related by output scaling on the active sectors.
   */
  ghosh_inverse: number[][];
  /**
   * Descriptive allocation-based price response `G c` in decimal units,
   * where `c` combines cost and tax wedges per unit of sector output.
   */
  ghosh_price_change: number[];
  /**
   * Ghosh value-added cost pass-through in output-value units `G^T (x ⊙ c)`,
   * equal by Dietzenbacher duality to `x ⊙ (L^T c)`.
   */
  ghosh_value_change: number[];
  /**
   * Total requirements per unit of exogenous demand, including direct output.
   */
  leontief_inverse: number[][];
  /**
   * Leontief cost pass-through, expressed as changes from unit prices.
   */
  leontief_price_change: number[];
  /**
   * Source and valuation units copied from the table.
   */
  metadata?: IoMetadata | null;
  /**
   * Sector linkages and distances based on the open table.
   */
  network: IoNetwork;
  /**
   * Open multipliers. Output multipliers also measure downstreamness.
   */
  open: IoMultipliers;
  /**
   * Baseline output in table units. Zero indicates an inactive industry.
   */
  output: number[];
  /**
   * Output responses to the demand experiment in table units.
   */
  output_change: number[];
  /**
   * Labels shared by all vectors and both matrix axes.
   */
  sectors: string[];
  /**
   * Inputs per unit of purchasing-sector output, by supplier and purchaser.
   */
  technical: number[][];
  /**
   * Baseline value added by sector in table units.
   */
  value_added: number[];
  /**
   * Sector value-added responses at unchanged primary-input coefficients.
   */
  value_added_change: number[];
}
/**
 * Effects of one additional table unit of exogenous final demand by sector.
 */
export interface IoMultipliers {
  /**
   * Jobs per unit of demand when employment is available.
   */
  employment?: number[] | null;
  /**
   * Economy-wide labor payments per unit of demand when income is available.
   */
  income?: number[] | null;
  /**
   * Economy-wide gross output per unit of demand.
   */
  output: number[];
}
/**
 * Interindustry linkage statistics with zero scores for inactive sectors.
 */
export interface IoNetwork {
  /**
   * Mean-normalized column sums of the Leontief inverse.
   */
  backward: number[];
  /**
   * Rasmussen quadrants with Ghosh forward linkages.
   */
  classification: Linkage[];
  /**
   * Herfindahl concentration of shares in aggregate gross output.
   */
  concentration: number;
  /**
   * Sum of squared Domar weights. Can exceed one because gross output
   * includes intermediate sales while the denominator excludes them.
   */
  domar_concentration: number;
  /**
   * Gross output divided by economy-wide value added, in sector order.
   */
  domar_weights: number[];
  /**
   * Leontief column sums measuring distance from primary inputs.
   * Equal to open output multipliers, with zero for inactive sectors.
   */
  downstreamness: number[];
  /**
   * Mean-normalized row sums of the Ghosh inverse.
   */
  forward: number[];
  /**
   * Number of distinct other suppliers to each sector.
   */
  in_degree: number[];
  /**
   * Rasmussen quadrants with Leontief forward linkages.
   */
  leontief_classification: Linkage[];
  /**
   * Mean-normalized row sums of the Leontief inverse.
   */
  leontief_forward: number[];
  /**
   * Population standard deviation of open output multipliers across active sectors.
   */
  multiplier_dispersion: number;
  /**
   * Number of distinct other customers of each sector.
   */
  out_degree: number[];
  /**
   * Average steps along intermediate paths, excluding the zero-step identity.
   * A missing cell denotes no path from the row to the column.
   */
  propagation_lengths: (number | null)[][];
  /**
   * Ghosh row sums measuring distance from final demand.
   */
  upstreamness: number[];
}
/**
 * Raw signed accounts with source identity, reported purchaser totals and margin discrepancies before repair.
 */
export interface IoInspection {
  /**
   * Applied provider transformation and subdivision settings.
   */
  layout: IoLayout;
  /**
   * Selected outer ZIP member, if any.
   */
  member?: string | null;
  /**
   * Gross outputs in purchaser order when the source reports a bottom row.
   */
  purchase_output?: number[] | null;
  /**
   * Output less intermediate purchases and primary inputs by sector in table units.
   */
  purchase_rounding: number[];
  /**
   * Substitutions in row-major order.
   */
  replacements: IoReplacement[];
  /**
   * Output less intermediate and final sales by sector in table units.
   */
  sales_rounding: number[];
  /**
   * SHA-256 of the complete original bytes, in lowercase hexadecimal.
   */
  sha256: string;
  /**
   * Selected worksheet name, if any.
   */
  sheet?: string | null;
  /**
   * Regional production and destination uses with complete accounts.
   */
  table: RegionalTable;
}
/**
 * A nonnumeric worksheet observation deliberately set to zero.
 */
export interface IoReplacement {
  /**
   * One-based column from the left edge of the sheet.
   */
  column: number;
  /**
   * Decoded value before the substitution. Empty for a missing cell.
   */
  original: string;
  /**
   * One-based row from the top of the sheet.
   */
  row: number;
}
/**
 * Decoded table, sector model, source fingerprint and cell adjustments.
 */
export interface IoReadFit {
  /**
   * Applied provider transformation and subdivision settings.
   */
  layout: IoLayout;
  /**
   * Selected outer ZIP member, if any.
   */
  member?: string | null;
  /**
   * Final uses summed over destinations with all producers retained.
   */
  national: IoSpec;
  /**
   * Output less intermediate purchases and primary inputs by sector in table units.
   */
  purchase_rounding: number[];
  /**
   * Substitutions in row-major order.
   */
  replacements: IoReplacement[];
  /**
   * Output less intermediate and final sales by sector in table units.
   */
  sales_rounding: number[];
  /**
   * SHA-256 of the complete original bytes, in lowercase hexadecimal.
   */
  sha256: string;
  /**
   * Selected worksheet name, if any.
   */
  sheet?: string | null;
  /**
   * Regional production and destination uses with complete accounts.
   */
  table: RegionalTable;
}
/**
 * Table bytes, optional digest, format, member, sheet, layout and units.
 */
export interface IoReadSpec {
  /**
   * Raw bytes of the entire file or outer ZIP, up to 128 MiB.
   */
  bytes: number[];
  /**
   * Selected file format, including inside a ZIP.
   */
  format: IoFormat;
  /**
   * Generic numeric rectangle or provider-specific labelled layout.
   */
  layout: IoLayout;
  /**
   * Exact safe ZIP path. Omit for a unique text member or unique matching year.
   */
  member?: string | null;
  /**
   * Source, year, units, valuation and aggregate labels.
   */
  metadata: IoMetadata;
  /**
   * Generic row keys in the same order as the first n columns. Omit for providers.
   */
  sectors?: IoSector[];
  /**
   * Optional expected SHA-256 of those bytes, 64 hexadecimal digits.
   */
  sha256?: string | null;
  /**
   * Required for multiple worksheets and invalid for text.
   */
  sheet?: IoSheet | null;
  /**
   * Generic final-use keys in the remaining column order. Omit for providers.
   */
  uses?: FinalUse[];
  /**
   * Replace nonnumeric generic worksheet cells with zero and report them. Default false.
   */
  zero_non_numeric?: boolean;
}
/**
 * Partial pooling of one issuer's deviation from the fitted population.
 */
export interface IssuerEffect {
  /**
   * Number of retained issuer observations.
   */
  count: number;
  /**
   * Training issuer identifier.
   */
  issuer: string;
  /**
   * Conditional issuer intercept adjustment in outcome units.
   */
  offset: number;
  /**
   * Sector used when estimating the effect.
   */
  sector: string;
  /**
   * Weight on the issuer's mean residual. Zero means complete pooling.
   */
  weight: number;
}
/**
 * Relevance of excluded instruments for one endogenous variable.
 */
export interface IvRelevance {
  /**
   * Fraction of variation after controls explained by excluded instruments.
   */
  partial_r_squared: number;
  /**
   * Joint test of excluded instruments with the requested sampling covariance.
   */
  test: InstrumentTest;
  /**
   * Endogenous variable label.
   */
  treatment: string;
}
/**
 * One component's bootstrap test, with unbounded endpoints represented by null.
 */
export interface JointMetric {
  /**
   * Probability adjusted across all returned metrics.
   */
  adjusted_p_value: number;
  /**
   * Estimate on the full original sample.
   */
  estimate: number;
  /**
   * Pointwise lower confidence bound, absent for a less-than alternative.
   */
  lower?: number | null;
  /**
   * Callback output key, or `value` for a scalar.
   */
  name: string;
  /**
   * Hypothesized value in metric units.
   */
  null_value: number;
  /**
   * Unadjusted bootstrap probability, including ties and the plus-one correction.
   */
  p_value: number;
  /**
   * Single-step maximum-statistic lower bound, absent for a less-than alternative.
   */
  simultaneous_lower?: number | null;
  /**
   * Single-step maximum-statistic upper bound, absent for a greater-than alternative.
   */
  simultaneous_upper?: number | null;
  /**
   * Signed difference from the null divided by the bootstrap standard error.
   */
  statistic: number;
  /**
   * Sample standard deviation across bootstrap estimates.
   */
  std_error: number;
  /**
   * Pointwise upper confidence bound, absent for a greater-than alternative.
   */
  upper?: number | null;
}
/**
 * Resampling controls, column labels and nulls for simultaneous metric inference.
 */
export interface JointMetricSpec {
  /**
   * Correction for the p-values. Defaults to Romano–Wolf.
   */
  adjustment?: PValueAdjustment;
  /**
   * Common alternative for all metrics. Defaults to two-sided.
   */
  alternative?: Alternative;
  /**
   * Consecutive observations per block, from one to half the row count.
   */
  block_length: number;
  /**
   * Pointwise and simultaneous confidence level in (0, B/(B+1)]. Defaults to 0.95.
   */
  level?: number;
  /**
   * Unique nonblank input names in matrix column order.
   */
  names: string[];
  /**
   * Finite nulls in metric units keyed by every output label, or empty for all zeros.
   */
  null_values?: {
    [k: string]: number;
  };
  /**
   * Number of bootstrap replications B, at least two. Defaults to 999.
   */
  replications?: number;
  /**
   * PCG seed for the common draw stream.
   */
  seed: number;
}
/**
 * Joint metric estimates, adjusted probabilities, intervals and bootstrap covariance.
 */
export interface JointMetricTest {
  /**
   * Bootstrap sample covariance matrix in the same order on both axes.
   */
  covariance: number[][];
  /**
   * Tests in lexicographic order of output labels.
   */
  metrics: JointMetric[];
  /**
   * Number of aligned dates.
   */
  n_obs: number;
  /**
   * Input labels, resampling settings and requested hypotheses.
   */
  spec: JointMetricSpec;
}
/**
 * Structural coefficients in intercept, control and treatment order, covariance based on structural residuals holding kappa fixed, estimated kappa, ranks, partial strength and joint first-stage tests. Cragg–Donald and Sargan diagnostics require independent homoskedastic errors.
 */
export interface KClassFit {
  /**
   * Structural outcome change per regressor unit in label order.
   */
  coefficients: number[];
  /**
   * Covariance of the coefficients, conditional on kappa, in label order.
   */
  covariance: number[][];
  /**
   * Sampling assumption for coefficient covariance and first-stage relevance tests.
   */
  covariance_method: Covariance;
  /**
   * Cragg–Donald minimum-eigenvalue Wald F under independent homoskedastic
   * errors. Compare with design-specific weak-instrument critical values.
   * Absent for a singular first-stage error block or nonclassical covariance.
   */
  cragg_donald?: number | null;
  /**
   * Individual relevance diagnostics in treatment order.
   */
  first_stage: IvRelevance[];
  /**
   * Joint rank of projected treatments after partialling out included controls.
   */
  first_stage_rank: number;
  /**
   * Rank of the full instrument space including controls and any intercept.
   */
  instrument_rank: number;
  /**
   * Fitted k-class weight after any Fuller adjustment.
   */
  kappa: number;
  /**
   * Intercept if requested, then included controls, then endogenous regressors.
   */
  names: string[];
  /**
   * Observations less the structural rank.
   */
  residual_df: number;
  /**
   * Observed outcome less the structural prediction, in input order.
   */
  residuals: number[];
  /**
   * Classical auxiliary 2SLS test. Absent for exact identification,
   * zero structural residual variation or nonclassical covariance.
   */
  sargan?: SarganTest | null;
}
/**
 * Auxiliary 2SLS overidentification test under independent homoskedastic errors.
 */
export interface SarganTest {
  /**
   * Excluded instruments less endogenous regressors.
   */
  df: number;
  /**
   * Asymptotic chi-square upper-tail probability for valid instruments.
   */
  p_value: number;
  /**
   * Sample size times explained fraction of structural residual variation.
   */
  statistic: number;
}
/**
 * Estimate a structural equation with one or more endogenous regressors by k-class instrumental variables.
 */
export interface KClassSpec {
  /**
   * One integer group per row, required for cluster covariance only.
   */
  clusters?: number[] | null;
  /**
   * Distinct control labels in input column order.
   */
  control_names: string[];
  /**
   * Flat observation-major matrix of included exogenous regressors. Empty for no controls.
   */
  controls: number[];
  /**
   * Classical or HC1 for independent observations, CR0 or CR1 with clusters.
   */
  covariance: Covariance;
  /**
   * Distinct instrument labels in input column order.
   */
  instrument_names: string[];
  /**
   * Flat observation-major matrix of excluded instruments only.
   */
  instruments: number[];
  /**
   * Include an additional constant in the first and structural stages.
   */
  intercept: boolean;
  /**
   * Fixed, limited-information maximum likelihood or Fuller rule.
   */
  method: KClassMethod;
  /**
   * Distinct treatment labels in input column order.
   */
  treatment_names: string[];
  /**
   * Flat observation-major matrix of endogenous regressors.
   */
  treatments: number[];
  /**
   * Finite structural outcomes in observation order.
   */
  y: number[];
}
/**
 * Deterministic terms and bandwidth for the stationarity null.
 */
export interface KpssSpec {
  /**
   * Largest included Bartlett lag, between zero and N − 1.
   */
  bandwidth: number;
  /**
   * Deterministic terms removed before calculating partial sums.
   */
  regression: KpssRegression;
}
/**
 * Gaussian system information criteria on a fixed estimation window.
 */
export interface LagScore {
  /**
   * Akaike criterion per observation, with smaller values preferred.
   */
  aic: number;
  /**
   * Schwarz Bayesian criterion per observation, with smaller values preferred.
   */
  bic: number;
  /**
   * Hannan–Quinn criterion per observation, with smaller values preferred.
   */
  hq: number;
  /**
   * Number of lags in each equation.
   */
  lags: number;
}
/**
 * VAR lag scores and selected orders on a common estimation window.
 */
export interface LagSelection {
  /**
   * Order with minimum Akaike criterion.
   */
  aic: number;
  /**
   * Order with minimum Schwarz Bayesian criterion.
   */
  bic: number;
  /**
   * Order with minimum Hannan–Quinn criterion.
   */
  hq: number;
  /**
   * Number of observations used by every candidate after maximum lag trimming.
   */
  n_obs: number;
  /**
   * Scores in increasing lag order starting at one.
   */
  scores: LagScore[];
}
/**
 * Names, intercept, covariance estimator, confidence level and optional observation weights or clusters.
 */
export interface LinearSpec {
  /**
   * First grouping dimension, one code per observation for all clustered methods.
   */
  clusters?: number[] | null;
  /**
   * Sampling covariance used for standard errors, tests and intervals.
   */
  covariance: Covariance;
  /**
   * Fit an additional constant and report it before the slopes.
   */
  intercept: boolean;
  /**
   * Two-sided coverage probability, strictly between zero and one.
   */
  level: number;
  /**
   * Distinct slope labels in design order. Exclude the automatically named intercept.
   */
  names: string[];
  /**
   * Second grouping dimension, one code per observation for two-way clustering only.
   */
  other_clusters?: number[] | null;
  /**
   * Strictly increasing integer ordinals for HAC. Gaps preserve their length.
   * Omit for consecutive observations or any other covariance estimator.
   */
  periods?: number[] | null;
  /**
   * Positive finite inverse-variance weights, one per row. None gives OLS.
   */
  weights?: number[] | null;
}
/**
 * Paired, centered circular block bootstrap of loading projectors.
 */
export interface LoadingSubspaceTest {
  /**
   * Distances of centered bootstrap projector contrasts.
   */
  bootstrap: number[];
  /**
   * Upper-tail fraction including the observed statistic.
   */
  p_value: number;
  /**
   * Squared Frobenius distance between endpoint projectors.
   */
  statistic: number;
}
/**
 * Dated observations, shock and outcome units, lags, horizons and inference settings. Supply each current state. The estimator uses the preceding period.
 */
export interface LocalProjectionSpec {
  /**
   * Distinct dates in any order, with consistent instrument, state and control columns.
   */
  rows: ProjectionRow[];
  /**
   * Which horizons, lag controls and confidence bands to estimate.
   */
  spec: ProjectionSpec;
}
/**
 * One dated observation. Use the same sampling frequency and measurement units throughout.
 */
export interface ProjectionRow {
  /**
   * Predetermined controls known before this shock, in a fixed order without a constant.
   */
  controls?: number[];
  /**
   * One excluded instrument for the current shock. Set for every row or none.
   */
  instrument?: number | null;
  /**
   * Finite response in original units. Supply increments for a cumulative response.
   */
  outcome: number;
  /**
   * Calendar period ordinal. A gap of two means one period is missing.
   */
  period: number;
  /**
   * Finite shock at this date, e.g. 0.01 for a one percentage point rate surprise.
   */
  shock: number;
  /**
   * Observable state at this date. If set throughout, split by the state one period earlier.
   */
  state?: boolean | null;
}
/**
 * Estimated y values and effective positive-weight counts in grid order, with polynomial bandwidth and optional cross-validation scores.
 */
export interface LocalSmoothFit {
  /**
   * Fixed or selected radius, absent for LOWESS.
   */
  bandwidth?: number | null;
  /**
   * Leave-one-out mean squared errors in candidate order, empty for fixed fits and LOWESS.
   */
  cv_scores: number[];
  /**
   * Response-scale estimates in grid order.
   */
  fitted: number[];
  /**
   * Unmodified predictor grid.
   */
  grid: number[];
  /**
   * Count of strictly positive final weights at each grid point.
   */
  support: number[];
}
/**
 * Fit local polynomials or robust LOWESS at supplied points.
 */
export interface LocalSmoothSpec {
  /**
   * Nonempty prediction points in x units, evaluated independently.
   */
  grid: number[];
  /**
   * Kernel polynomial or robust nearest-neighbor smoother.
   */
  method: LocalMethod;
  /**
   * Nonempty finite predictor values.
   */
  x: number[];
  /**
   * Finite responses in predictor order.
   */
  y: number[];
}
/**
 * Binary logit predictor labels, intercept and optional ridge penalty.
 */
export interface LogitSpec {
  /**
   * Estimate an unpenalized constant before the slopes.
   */
  intercept: boolean;
  /**
   * Unique nonblank predictor labels in column order, excluding any implicit intercept.
   */
  names: string[];
  /**
   * Nonnegative multiplier of half the squared slope norm added to summed negative
   * log likelihood. Defaults to zero. Predictors are not standardized.
   */
  ridge?: number;
}
/**
 * The symmetric covariance matrix in name order, effective row count and applied divisor, optional equation-by-lag coefficient matrix and companion radius. Prewhitening drops one leading row and restores the long-run response after weighting the residuals. Gaps otherwise use exact calendar offsets. No positive semidefinite projection is applied.
 */
export interface LongRunFit {
  /**
   * Requested bandwidth in periods.
   */
  bandwidth: number;
  /**
   * Fitted VAR(1) slopes by equation then lagged series, absent without prewhitening.
   */
  coefficients?: number[][] | null;
  /**
   * Score covariance after any recoloring, in product units. No eigenvalue projection.
   */
  covariance: number[][];
  /**
   * Whether centering was applied before any prewhitening.
   */
  demean: boolean;
  /**
   * Denominator applied to the weighted sum, one for unnormalized output.
   */
  denominator: number;
  /**
   * Denominator policy applied to every weighted lag product.
   */
  divisor: LongRunDivisor;
  /**
   * Lag window used for the covariance calculation.
   */
  kernel: HacKernel;
  /**
   * Number of lag-product observations after losing one row if prewhitened.
   */
  n_obs: number;
  /**
   * Series labels for rows and columns of both matrices.
   */
  names: string[];
  /**
   * Retained score dates in chronological order. Omitted dates use the original zero-based row indexes.
   */
  periods: number[];
  /**
   * Largest modulus of a VAR(1) root, absent without prewhitening.
   */
  spectral_radius?: number | null;
}
/**
 * Estimate a multivariate long-run covariance with optional first-order VAR prewhitening.
 */
export interface LongRunSpec {
  /**
   * Integer width from zero to effective rows minus one. Positive widths set kernel scale to width plus one.
   */
  bandwidth: number;
  /**
   * Remove each column's arithmetic mean before fitting or weighting.
   */
  demean: boolean;
  /**
   * Common denominator convention for lagged product sums.
   */
  divisor: LongRunDivisor;
  /**
   * Lag window. Positive-width quadratic spectral uses every observed pair.
   */
  kernel: HacKernel;
  /**
   * Unique nonblank score labels in matrix order.
   */
  names: string[];
  /**
   * Optional strictly increasing integer dates. Omit for consecutive rows.
   */
  periods?: number[] | null;
  /**
   * Fit a no-intercept VAR(1) and recolor its residual covariance. Requires consecutive rows.
   */
  prewhiten: boolean;
  /**
   * Finite row-major observations, one column per name, oldest row first.
   */
  scores: number[];
}
/**
 * Fitted calibration, matched targets and objective diagnostics.
 */
export interface MatchFit {
  /**
   * Estimated parameter values in declaration units.
   */
  estimates: number[];
  /**
   * Fitted targets in request order.
   */
  fitted: number[];
  /**
   * Completed quasi-Newton steps.
   */
  iterations: number;
  /**
   * Weighted residual sum of squares.
   */
  loss: number;
  /**
   * Parameter names in requested order.
   */
  parameters: string[];
  /**
   * Numerical column rank of the weighted sensitivity.
   */
  rank: number;
  /**
   * Fitted minus empirical moments.
   */
  residuals: number[];
  /**
   * Raw target derivatives, one row per target and column per varied parameter.
   */
  sensitivity: number[][];
  /**
   * Singular values of the weighted sensitivity, largest first.
   */
  singular_values: number[];
}
/**
 * Equations, structural targets, weighting and shared innovation draws.
 */
export interface MatchSpec {
  /**
   * Number of simulated observations discarded at the start. Defaults to zero.
   */
  burn?: number;
  /**
   * Required only for simulated targets. Common innovations in unit standard
   * deviations by date and declared shock. Initial deviations are zero.
   */
  draws?: number[][] | null;
  /**
   * Declared model. Starting parameter values and strict bounds come from the declarations.
   */
  model: StructuralModelSpec;
  /**
   * Unique names to vary in estimation order, at most 32.
   */
  parameters: string[];
  /**
   * Ordered response, autocovariance or simulation targets.
   */
  targets: MatchTarget[];
  /**
   * Symmetric positive definite loss weights, square in target order.
   */
  weight: number[][];
}
/**
 * Original rank and condition, checked products, factorization, shifts and residuals.
 */
export interface MatrixDiagnosticsFit {
  /**
   * Lower triangular rows in elimination order. Columns beyond the
   * Cholesky rank are zero under pivoting.
   */
  cholesky?: number[][] | null;
  /**
   * Requested Cholesky policy, if any.
   */
  cholesky_policy?: CholeskyPolicy | null;
  /**
   * Number of successful pivots, using the factor's own rank criterion.
   */
  cholesky_rank?: number | null;
  /**
   * Relative maximum absolute reconstruction error on the factorized matrix.
   */
  cholesky_residual?: number | null;
  /**
   * Original column count.
   */
  columns: number;
  /**
   * Ratio of extreme singular values, absent at numerical rank loss.
   */
  condition?: number | null;
  /**
   * Absolute cutoff in the units of the singular values.
   */
  cutoff: number;
  /**
   * Requested inverse, one row per original column.
   */
  inverse?: number[][] | null;
  /**
   * Requested inverse policy, if any.
   */
  inverse_policy?: InversePolicy | null;
  /**
   * Maximum discrepancy of the two identity products or the four
   * Moore–Penrose conditions on the retained matrix.
   */
  inverse_residual?: number | null;
  /**
   * Diagonal addition applied to the Cholesky input alone, zero if none.
   */
  jitter: number;
  /**
   * Zero-based original index at each elimination position.
   */
  order?: number[] | null;
  /**
   * Count of singular values strictly above the cutoff.
   */
  rank: number;
  /**
   * Effective fraction of the largest singular value used in the rank test.
   */
  relative_cutoff: number;
  /**
   * Maximum absolute solve error relative to the largest absolute right-hand side.
   */
  residual?: number | null;
  /**
   * Diagonal addition applied to the inverse input alone, zero if none.
   */
  ridge: number;
  /**
   * Original row count.
   */
  rows: number;
  /**
   * Singular values in nonincreasing order and original units.
   */
  singular_values: number[];
  /**
   * Unique solution in the original column order if a right-hand side was supplied.
   */
  solution?: number[] | null;
  /**
   * Largest discarded singular value relative to the largest original
   * singular value for a truncated pseudoinverse, zero otherwise.
   */
  truncation: number;
  /**
   * Conservative in-memory reservation for inputs, outputs and numerical work.
   */
  workspace_bytes: number;
}
/**
 * Rectangular matrix, identifying equation and explicit inverse and Cholesky policies.
 */
export interface MatrixDiagnosticsSpec {
  /**
   * Optional factorization of a symmetric square matrix.
   */
  cholesky?: CholeskyPolicy | null;
  /**
   * Optional inverse, restricted to square matrices except for the pseudoinverse.
   */
  inverse?: InversePolicy | null;
  /**
   * Nonempty finite rectangular rows, in original units.
   */
  matrix: number[][];
  /**
   * Relative singular value cutoff in (0,1). The default and minimum
   * effective value is binary64 epsilon times the larger dimension.
   */
  relative_cutoff?: number | null;
  /**
   * Right-hand side for a strict square solve of A x = b, one value per row.
   * No shift or rank truncation is allowed for this identifying equation.
   */
  rhs?: number[] | null;
}
/**
 * AR(1) parameters with equilibrium and shock half-life for stable fits.
 */
export interface MeanReversion {
  /**
   * Long-run mean in level units, absent unless |phi| < 1.
   */
  equilibrium?: number | null;
  /**
   * Periods for a shock's magnitude to halve, absent unless |phi| < 1.
   * Zero denotes no persistence beyond the current observation.
   */
  half_life?: number | null;
  /**
   * Fitted constant in the original level units.
   */
  intercept: number;
  /**
   * Number of adjacent transitions, one fewer than the number of levels.
   */
  n_obs: number;
  /**
   * Dimensionless one-period persistence. Negative values imply oscillation.
   */
  phi: number;
}
/**
 * Fractional estimate d, bin settings and retained count, asymptotic standard error, two-sided normal test against null and regression standard error for GPH. Local Whittle reports boundary optima at ±0.5 without a normal test.
 */
export interface MemoryTestFit {
  /**
   * Last included Fourier bin.
   */
  bandwidth: number;
  /**
   * True at either endpoint of the local Whittle search.
   */
  boundary: boolean;
  /**
   * Estimated fractional order. The regression estimate is unrestricted.
   */
  d: number;
  /**
   * Estimation convention.
   */
  method: MemoryMethod;
  /**
   * Number of input rows.
   */
  n_obs: number;
  /**
   * Tested value of the fractional order.
   */
  null: number;
  /**
   * Two-sided normal probability, omitted at a boundary.
   */
  p_value?: number | null;
  /**
   * Conventional least-squares slope standard error for GPH only.
   */
  regression_std_error?: number | null;
  /**
   * Number of frequencies used for the estimate.
   */
  retained: number;
  /**
   * Normal statistic based on the asymptotic standard error, omitted at a boundary.
   */
  statistic?: number | null;
  /**
   * Asymptotic interior standard error, assuming negligible trimming for local Whittle.
   */
  std_error: number;
  /**
   * Number of omitted lowest positive bins.
   */
  trim: number;
}
/**
 * Estimate fractional memory by log-periodogram regression or local Whittle likelihood.
 */
export interface MemoryTestSpec {
  /**
   * Highest positive Fourier bin to include, strictly below Nyquist.
   */
  bandwidth: number;
  /**
   * Regression or local spectral likelihood.
   */
  method: MemoryMethod;
  /**
   * Fractional order under the null, strictly between -0.5 and 0.5.
   */
  null: number;
  /**
   * Optional consecutive integer periods aligned with the observations.
   */
  periods?: number[] | null;
  /**
   * Skip this many lowest positive bins. Keep at least three bins.
   */
  trim: number;
  /**
   * Equally spaced finite levels in time order.
   */
  y: number[];
}
/**
 * Hypothesized value and circular block bootstrap settings for a scalar statistic.
 */
export interface MetricSpec {
  /**
   * Consecutive observations per block, from one (independent rows) to floor(N/2).
   */
  block_length: number;
  /**
   * Two-sided confidence level in (0, B/(B+1)]. Defaults to 0.95.
   */
  level?: number;
  /**
   * Hypothesized value of the metric or of A minus B, in metric units. Defaults to zero.
   */
  null_value?: number;
  /**
   * Number B of bootstrap samples. Defaults to 999. At least two are required.
   */
  replications?: number;
  /**
   * Reproducible seed for the row-index stream shared by the input series.
   */
  seed: number;
}
/**
 * One-sample or paired metric estimate with bootstrap uncertainty and a two-sided test.
 */
export interface MetricTest {
  /**
   * Number of consecutive periods per block, truncating the final block as needed.
   */
  block_length: number;
  /**
   * Tested quantity, A alone or A minus B.
   */
  estimate: number;
  /**
   * Metric computed on the first original sample.
   */
  estimate_a: number;
  /**
   * Metric on the paired sample, absent for a one-sample test.
   */
  estimate_b?: number | null;
  /**
   * Requested pointwise confidence level.
   */
  level: number;
  /**
   * Lower bound of the symmetric confidence interval for the tested quantity.
   */
  lower: number;
  /**
   * Number of consecutive periods per series.
   */
  n_obs: number;
  /**
   * Hypothesized value of the tested quantity.
   */
  null_value: number;
  /**
   * Two-sided probability from absolute centered bootstrap errors, with a plus-one correction.
   */
  p_value: number;
  /**
   * Number of bootstrap samples evaluated.
   */
  replications: number;
  /**
   * Seed used for the row-index stream.
   */
  seed: number;
  /**
   * Sample standard deviation of the bootstrap estimates.
   */
  std_error: number;
  /**
   * Upper bound of the symmetric confidence interval for the tested quantity.
   */
  upper: number;
}
/**
 * A complete release archive for one high-frequency driver.
 */
export interface MidasDriver {
  /**
   * Polynomial degree for either Almon family. Defaults to two. Omit otherwise.
   */
  degree?: number | null;
  /**
   * Number of consecutive high-frequency levels ending at each anchor.
   */
  lags: number;
  /**
   * Unique nonblank series label.
   */
  name: string;
  /**
   * Revisions are allowed on distinct publication days for the same period.
   */
  releases: MidasRelease[];
  /**
   * Restriction on the lag coefficients.
   */
  weight: MidasWeight;
}
/**
 * Estimated intercept, autoregressive coefficients, driver lag coefficients from newest to oldest, shape parameters, selected release days, residuals and recursive conditional forecasts in original outcome units. Unsupported lags, rank failures and gaps in the visible calendar fail the fit. Pointwise normal prediction intervals include linearized parameter and independent innovation uncertainty.
 */
export interface MidasFit {
  /**
   * Coefficients on past low-frequency outcomes, most recent first.
   */
  autoregressive: number[];
  /**
   * Fitted high-frequency responses in requested series order.
   */
  drivers: MidasLagFit[];
  /**
   * Future or unpublished low-frequency period ordinals.
   */
  forecast_periods: number[];
  /**
   * Prediction standard errors including independent innovations and local parameter uncertainty.
   */
  forecast_std_errors: number[];
  /**
   * Conditional means in outcome units, recursively using previous forecasts.
   */
  forecasts: number[];
  /**
   * Constant in low-frequency outcome units.
   */
  intercept: number;
  /**
   * Accepted BFGS iterations, zero for a linear model.
   */
  iterations: number;
  /**
   * First included low-frequency outcome lag.
   */
  lead: number;
  /**
   * Requested pointwise prediction coverage.
   */
  level: number;
  /**
   * Lower Gaussian prediction limits in forecast-period order.
   */
  lower: number[];
  /**
   * Estimation rows after conditioning on the initial outcome history.
   */
  n_obs: number;
  /**
   * Low-frequency estimation period ordinals.
   */
  periods: number[];
  /**
   * Number of estimated parameters, including all nonlinear shape parameters.
   */
  rank: number;
  /**
   * Observed minus fitted levels on the estimation rows.
   */
  residuals: number[];
  /**
   * Residual sum of squares in squared outcome units.
   */
  rss: number;
  /**
   * Upper Gaussian prediction limits in forecast-period order.
   */
  upper: number[];
}
/**
 * Estimated shape and lag response for one named driver.
 */
export interface MidasLagFit {
  /**
   * Outcome response per driver unit at each lag, newest first.
   */
  coefficients: number[];
  /**
   * Driver label from the request.
   */
  name: string;
  /**
   * Polynomial coefficients by increasing power, beta shape pair with
   * optional additive shift, or empty for unrestricted weights.
   */
  parameters: number[];
  /**
   * Selected publication day by equation or forecast row, then by lag.
   */
  publication_days: number[][];
  /**
   * Fitted scale multiplying normalized weights, absent for linear families.
   */
  scale?: number | null;
  /**
   * Classical local-linear standard errors of those lag responses.
   */
  std_errors: number[];
  /**
   * Fitted family.
   */
  weight: MidasWeight;
  /**
   * Unit-sum weight vector for nonlinear families, absent otherwise.
   */
  weights?: number[] | null;
}
/**
 * One low-frequency outcome and the high-frequency lag zero for that row.
 */
export interface MidasPeriod {
  /**
   * Latest high-frequency period used for this outcome, specified even for a forecast.
   */
  anchor: number;
  /**
   * First publication day for this outcome, in the same calendar as cutoff.
   */
  available?: number | null;
  /**
   * Consecutive low-frequency ordinal in chronological order.
   */
  period: number;
  /**
   * Low-frequency outcome level. Omit together with available for a future target.
   */
  y?: number | null;
}
/**
 * Estimate mixed-frequency distributed lags and recursive forecasts at one dated information cutoff.
 */
export interface MidasSpec {
  /**
   * Number of consecutive low-frequency outcome lags, zero for static MIDAS.
   */
  ar: number;
  /**
   * Inclusive information day for historical estimation and all forecasts.
   */
  cutoff: number;
  /**
   * High-frequency series with individual lag counts and weight families.
   */
  drivers: MidasDriver[];
  /**
   * First included outcome lag for direct projections, at least one.
   * Defaults to one. Set each high-frequency anchor explicitly at the intended lead.
   */
  lead?: number;
  /**
   * Pointwise Gaussian prediction coverage strictly between zero and one, default 0.95.
   */
  level?: number;
  /**
   * Low-frequency history followed by zero or more forecast rows.
   */
  periods: MidasPeriod[];
}
/**
 * Ordered probit slopes, grade thresholds and estimation evidence.
 */
export interface MigrationFit {
  /**
   * Last quarter whose released outcomes could enter the fit.
   */
  as_of: number;
  /**
   * Starting-grade slope followed by the additional slopes in original units.
   */
  coefficients: number[];
  /**
   * Increasing thresholds for a unit-variance latent score with no constant.
   */
  cutpoints: number[];
  /**
   * Number of observed defaults excluded from the survivor likelihood.
   */
  defaults: number;
  /**
   * Performing grade names, from best to worst.
   */
  grades: string[];
  /**
   * Accepted quasi-Newton updates.
   */
  iterations: number;
  /**
   * Summed probit log likelihood excluding regularization.
   */
  log_likelihood: number;
  /**
   * Additional predictor names, in fitted order.
   */
  names: string[];
  /**
   * Applied penalty on standardized slopes.
   */
  ridge: number;
  /**
   * Zero-based input rows of mature surviving borrowers used in estimation.
   */
  training_rows: number[];
  /**
   * Rows with incomplete or unpublished follow-up at the cutoff.
   */
  unavailable: number;
}
/**
 * A borrower and its outcome one quarter after the forecast origin.
 */
export interface MigrationRow {
  /**
   * First quarter the outcome was available, required exactly for observed outcomes.
   */
  available?: number | null;
  /**
   * Next grade index, number of performing grades for default, null for incomplete follow-up.
   */
  end?: number | null;
  /**
   * Nonblank borrower key, shared across facilities.
   */
  issuer: string;
  /**
   * Integer quarter ordinal at which the inputs were frozen.
   */
  origin: number;
  /**
   * Performing grade index at the origin, starting with zero for the best grade.
   */
  start: number;
  /**
   * Finite exposures in column order known at the origin.
   */
  x: number[];
}
/**
 * Borrower observations, surviving grades ordered best to worst, starting grades, predictors and training cutoff.
 */
export interface MigrationSpec {
  /**
   * Inclusive information cutoff as an integer quarter ordinal.
   */
  as_of: number;
  /**
   * Performing grade names from best to worst. Reserve "default" for the absorbing state.
   */
  grades: string[];
  /**
   * Additional predictor names in order. Starting grade enters automatically.
   */
  names: string[];
  /**
   * Nonnegative coefficient on half the squared standardized slopes, on summed loss.
   */
  ridge?: number;
  /**
   * One row per borrower and origin, with no duplicated facilities.
   */
  rows: MigrationRow[];
}
/**
 * A closed interval on a single decision variable.
 */
export interface MinimumBound {
  /**
   * Inclusive lower limit in variable units. Omit for no floor.
   */
  lower?: number | null;
  /**
   * Inclusive upper limit in variable units. Omit for no ceiling.
   */
  upper?: number | null;
  /**
   * Exact decision variable name, at most once per problem.
   */
  variable: string;
}
/**
 * A closed interval or equality on a scalar nonlinear function.
 */
export interface MinimumConstraint {
  /**
   * Scalar postfix expression in the optimization variables.
   */
  formula: ModelOp[];
  /**
   * Unique constraint identifier.
   */
  label: string;
  /**
   * Inclusive lower limit in expression units. Omit for no floor.
   */
  lower?: number | null;
  /**
   * Inclusive upper limit in expression units. Equal limits give an equality.
   */
  upper?: number | null;
}
/**
 * Optimizing levels, objective, multipliers and first-order residuals.
 */
export interface MinimumFit {
  /**
   * Maximum multiplier-times-gap error.
   */
  complementarity: number;
  /**
   * Multipliers on lower nonlinear limits, in constraint order.
   */
  constraint_lower: number[];
  /**
   * Multipliers on upper nonlinear limits, in constraint order.
   */
  constraint_upper: number[];
  /**
   * Nonlinear constraint labels in declaration order.
   */
  constraints: string[];
  /**
   * Maximum violation of original bounds or constraints.
   */
  feasibility: number;
  /**
   * Total interior-point iterations of the quadratic subproblems.
   */
  interior_iterations: number;
  /**
   * Number of quadratic subproblems solved.
   */
  iterations: number;
  /**
   * Candidate optimum in variable units.
   */
  levels: number[];
  /**
   * Lower-bound multipliers in variable order, zero for unbounded variables.
   */
  lower_multipliers: number[];
  /**
   * Maximum first-order error in the supplied units.
   */
  max_error: number;
  /**
   * Objective evaluated at returned levels.
   */
  objective: number;
  /**
   * Gradient of the Lagrangian in variable order.
   */
  stationarity: number[];
  /**
   * Upper-bound multipliers in variable order.
   */
  upper_multipliers: number[];
  /**
   * Original nonlinear expressions at the solution.
   */
  values: number[];
  /**
   * Decision names in input order.
   */
  variables: string[];
}
/**
 * Typed objective and constraint expressions with initial levels and bounds.
 */
export interface MinimumSpec {
  /**
   * Optional variable intervals, default none.
   */
  bounds?: MinimumBound[];
  /**
   * Optional nonlinear constraints, default none.
   */
  constraints?: MinimumConstraint[];
  /**
   * Finite initial levels in variable order, inside the domain of all expressions.
   */
  initial: number[];
  /**
   * Maximum sequential quadratic subproblems, default 100.
   */
  max_iterations?: number;
  /**
   * Scalar objective in postfix order.
   */
  objective: ModelOp[];
  /**
   * Absolute first-order and complementary slackness tolerance, default 1e-8.
   */
  tolerance?: number;
  /**
   * Nonempty distinct names fixing variable order.
   */
  variables: string[];
}
/**
 * Another nearby REML minimum with a material impact on an issuer forecast.
 */
export interface MixedAlternative {
  /**
   * Increase in minus twice the profiled log likelihood from the selected minimum.
   */
  criterion_gap: number;
  /**
   * Issuer with the largest absolute offset change.
   */
  issuer: string;
  /**
   * Alternative issuer adjustment in original outcome units.
   */
  offset: number;
  /**
   * Alternative between-issuer variance divided by its residual variance.
   */
  variance_ratio: number;
  /**
   * Alternative weight on this issuer's mean residual.
   */
  weight: number;
}
/**
 * Fixed slopes, estimated variance components and shrunken issuer effects.
 */
export interface MixedEffectsFit {
  /**
   * Fixed effects in original units.
   */
  coefficients: number[];
  /**
   * Predictors with sector-specific slopes.
   */
  interactions: string[];
  /**
   * Input predictor labels in training order.
   */
  names: string[];
  /**
   * Variance components and issuer-level shrinkage estimates.
   */
  random: RandomIntercepts;
  /**
   * Ordered training sectors. The first is the reference level.
   */
  sectors: string[];
  /**
   * Intercept, slopes and sector contrasts in coefficient order.
   */
  terms: string[];
}
/**
 * Estimated variance components and conditional issuer effects.
 */
export interface RandomIntercepts {
  /**
   * Other minima within two criterion units that change an issuer offset
   * by at least a tenth of the selected residual standard deviation.
   */
  competitors: MixedAlternative[];
  /**
   * Shrunken intercept adjustments in lexical issuer order.
   */
  effects: IssuerEffect[];
  /**
   * Between-issuer variance in squared outcome units, possibly zero.
   */
  issuer_variance: number;
  /**
   * Idiosyncratic variance in squared outcome units.
   */
  residual_variance: number;
}
/**
 * Aligned outcomes, predictor rows, issuer identities and sector labels. Keep each column in consistent units.
 */
export interface MixedEffectsSpec {
  /**
   * Predictors given separate slopes per sector. Omit for common slopes.
   */
  interactions?: string[];
  /**
   * Distinct predictor labels. Empty fits sector means with issuer offsets.
   */
  names: string[];
  /**
   * Complete observations, with one frozen sector classification per issuer.
   */
  rows: MixedObservation[];
}
/**
 * One released observation of an issuer in a frozen sector classification.
 */
export interface MixedObservation {
  /**
   * Stable, nonempty borrower identifier across observations.
   */
  issuer: string;
  /**
   * Nonempty sector name, constant within each issuer.
   */
  sector: string;
  /**
   * Finite predictors in the declared order, excluding the intercept.
   */
  x: number[];
  /**
   * Finite outcome in common units, for example decimal EBITDA margin.
   */
  y: number;
}
/**
 * Predictive summary for one publication at the information cutoff.
 */
export interface MixedNowcast {
  /**
   * Selected release ID if observed, null for an unreleased target.
   */
  observed_id?: string | null;
  /**
   * Empirical 5th, 50th and 95th percentiles in published units.
   *
   * @minItems 3
   * @maxItems 3
   */
  quantiles: [number, number, number];
  /**
   * Target measured at its declared frequency.
   */
  target: MixedTarget;
  /**
   * Average of conditional predictions in published units.
   */
  value: number;
  /**
   * Predictive variance in squared published units, combining the conditional
   * Kalman variance and the dispersion of conditional means across draws.
   */
  variance: number;
}
/**
 * One monthly or quarter-end cell to predict at the selected cutoff.
 */
export interface MixedTarget {
  /**
   * Grid or future month ordinal, with a full aggregation window.
   */
  month: number;
  /**
   * Exact declared series name.
   */
  name: string;
}
/**
 * One posterior state and predictive path in original series units.
 */
export interface MixedVarDraw {
  /**
   * Monthly coefficients by equation, optional intercept then lag blocks.
   */
  coefficients: number[];
  /**
   * Monthly innovation covariance in row-major order.
   */
  covariance: number[];
  /**
   * Measurements of this path, null outside a complete eligible window.
   */
  mapped: (number | null)[];
  /**
   * Monthly history and stochastic forecast, date then series.
   */
  monthly: number[];
}
/**
 * Monthly conditional means and mapped observations from first_month through last_month plus horizon, dated source IDs, ordered Cholesky responses from impact at the first forecast month, corresponding aggregate responses, maximum absolute release error, optional target nowcast with predictive variance in squared mapped units and empirical percentiles and optional posterior paths. Numeric arrays are flat, date-major then series, with shock varying fastest for responses. Mapping returns null outside eligible dates or when the initial history is incomplete. Draws include parameter, latent and future innovation uncertainty.
 */
export interface MixedVarFit {
  /**
   * Mean coefficient vector, equation-major with optional intercept first.
   */
  coefficients: number[];
  /**
   * Mean innovation covariance, row-major.
   */
  covariance: number[];
  /**
   * Inclusive information cutoff in days since 1970-01-01.
   */
  cutoff: number;
  /**
   * Number of posterior paths entering the summaries.
   */
  draws: number;
  /**
   * Mapped means, null outside eligible dates or incomplete windows.
   */
  mapped: (number | null)[];
  /**
   * Corresponding measurements on publication dates, null between releases.
   * Pre-impact changes in the response are zero.
   */
  mapped_responses: (number | null)[];
  /**
   * Largest absolute release discrepancy across conditional paths in published units.
   */
  max_release_error: number;
  /**
   * Average conditional means in monthly units by month then series.
   */
  monthly: number[];
  /**
   * Month ordinals, including the fixed history and H forecast months.
   */
  months: number[];
  /**
   * Requested target summary, absent if no target was requested.
   */
  nowcast?: MixedNowcast | null;
  /**
   * Response dates, impact at the first future month through horizon H.
   */
  response_months: number[];
  /**
   * Posterior mean Cholesky responses by horizon, response then shock.
   */
  responses: number[];
  /**
   * Saved paths in iteration order, omitted in summary mode.
   */
  retained?: MixedVarDraw[] | null;
  /**
   * Series labels and measurement rules in column order.
   */
  series: FactorSeries[];
  /**
   * Source IDs by estimation month then series, null for no visible release.
   */
  source_ids: (string | null)[];
}
/**
 * Fit a monthly VAR under exact mixed-frequency releases and nowcast an optional target.
 */
export interface MixedVarSpec {
  /**
   * Number of iterations discarded before recording results, default zero.
   */
  burn_in?: number;
  /**
   * Inclusive publication day in days since 1970-01-01.
   */
  cutoff: number;
  /**
   * Positive number of draws after burn-in.
   */
  draws: number;
  /**
   * First month of the fixed initial history, equal to 3q + 2 at quarter end.
   */
  first_month: number;
  /**
   * Positive number of additional months to forecast.
   */
  horizon: number;
  /**
   * Complete monthly values from the first month, date then series. Provide
   * at least p initial rows. Rows after p also enter the parameter likelihood.
   */
  initial: number[];
  /**
   * Include a separate constant in every monthly equation.
   */
  intercept: boolean;
  /**
   * Positive VAR order p in months.
   */
  lags: number;
  /**
   * Last estimation month inclusive, including unreleased cells.
   */
  last_month: number;
  /**
   * Fixed coefficients or a Litterman prior on monthly coefficients.
   */
  parameters: MixedVarParameters;
  /**
   * Unsorted publication archive. Latest publication per cell at cutoff wins.
   */
  releases: FactorRelease[];
  /**
   * Return full saved draws in addition to summaries, default false.
   */
  retain_draws?: boolean;
  /**
   * Seed for separate conditional path, parameter and prediction streams.
   */
  seed: number;
  /**
   * Series in VAR and Cholesky order, each with an explicit measurement rule.
   */
  series: FactorSeries[];
  /**
   * Optionally summarize the predictive distribution for a mapped cell.
   */
  target?: MixedTarget | null;
}
/**
 * Conditional pair families, fitted parameters, edge scores and held-out target probabilities.
 */
export interface MixedVineFit {
  /**
   * Triangular rows in root order. Each row links that root to later columns.
   */
  edges: VineEdge[][];
  /**
   * Column labels in conditioning order with target last.
   */
  names: string[];
  /**
   * Target conditional CDF for every row after the training cutoff.
   */
  probabilities: number[];
  /**
   * Fixed degrees of freedom if Student t was among the requested families.
   */
  student_df?: number | null;
  /**
   * Number of formation rows.
   */
  training: number;
}
/**
 * Winning conditional pair estimated on the formation prefix.
 */
export interface VineEdge {
  /**
   * Edge pseudo-AIC, counting one free parameter except for independence.
   */
  aic: number;
  /**
   * True when an estimated parameter equals a numerical search endpoint.
   */
  at_bound: boolean;
  /**
   * Selected or caller-specified family.
   */
  family: VineFamily;
  /**
   * Sum of log copula densities on the training prefix.
   */
  log_likelihood: number;
  /**
   * Fitted correlation or Archimedean strength. Absent for independence.
   */
  parameter?: number | null;
}
/**
 * Model elimination sequence and retained competitors on matched dates, or reasons the test is unavailable.
 */
export interface ModelConfidenceSetFit {
  /**
   * Series-specific tests and support diagnostics.
   */
  groups: ConfidenceGroup[];
}
/**
 * Named forecasts, outcomes, confidence level and block bootstrap settings. Block lengths count consecutive origins.
 */
export interface ModelConfidenceSetSpec {
  /**
   * Dated forecasts, releases, loss and required moving-block bootstrap options.
   */
  evaluation: ForecastEvaluationSpec;
  /**
   * Desired coverage as a fraction strictly between zero and one.
   */
  level: number;
}
/**
 * Selected linear fit, evaluated terms and acceptance history, retained forced terms, omitted aliases, slope VIFs, deleted residuals in outcome units and studentized influence measures. Undefined deletion quantities are null. Intervals after selection are unadjusted for search.
 */
export interface ModelSearchFit {
  /**
   * Deleted prediction residuals in response units, null for unit leverage.
   */
  deleted_residuals: (number | null)[];
  /**
   * Signed standardized change in fitted response on deletion, in row order.
   */
  dffits: (number | null)[];
  /**
   * Final linear estimates with leverage and Cook's distances.
   */
  fit: LinearFit;
  /**
   * Forced slope labels as supplied.
   */
  forced: string[];
  /**
   * All evaluations in search order, with one selected index into this history.
   */
  history: SearchStep[];
  /**
   * Slope labels omitted during rank screening, in input order.
   */
  omitted: string[];
  /**
   * Zero-based index of the retained model in history.
   */
  selected: number;
  /**
   * Externally studentized whitened residuals, null for undefined deletion or scale.
   */
  studentized: (number | null)[];
  /**
   * Variance inflation by retained slope, centered when a constant is fitted.
   */
  vif: number[];
}
/**
 * One evaluated candidate on the common sample.
 */
export interface SearchStep {
  /**
   * Whether the search adopted this model.
   */
  accepted: boolean;
  /**
   * Zero-based retained slope indices in input order.
   */
  columns: number[];
  /**
   * Largest optional-term p-value for significance-based elimination, absent if no removable term.
   */
  largest_p?: number | null;
  /**
   * Gaussian criterion to minimize for information-based searches.
   */
  score?: number | null;
  /**
   * Zero-based move number. Competing moves share this number.
   */
  step: number;
}
/**
 * Select a named least-squares model and report variance inflation and deletion diagnostics.
 */
export interface ModelSearchSpec {
  /**
   * Objective for subset comparisons, default BIC. Unused for fixed and significance-based fits.
   */
  criterion?: SearchCriterion;
  /**
   * Terms present throughout the search. Defaults to no forced slopes.
   */
  forced?: string[];
  /**
   * Common naming, weighting, intercept, inference and covariance policy.
   */
  linear: LinearSpec;
  /**
   * How to traverse subsets of the optional columns.
   */
  method: SearchMethod;
  /**
   * Pivot on residual column norms after forcing required terms. Default false rejects rank deficiency.
   */
  omit_aliases?: boolean;
  /**
   * Observation-major predictors in the order of linear.names.
   */
  x: number[][];
  /**
   * Finite outcomes in row order.
   */
  y: number[];
}
/**
 * Structural coefficients, criterion, derivative, sandwich, weight diagnostics and an efficient overidentification test when applicable.
 */
export interface MomentFit {
  /**
   * Final parameters in model units.
   */
  coefficients: number[];
  /**
   * Sandwich covariance of the estimated coefficients, including simulation noise.
   */
  covariance: number[][];
  /**
   * Total optimizer iterations across fixed-weight stages.
   */
  iterations: number;
  /**
   * Derivatives of mean discrepancies by structural coefficient, moments by parameters.
   */
  jacobian: number[][];
  /**
   * Mean observed minus implied contributions.
   */
  means: number[];
  /**
   * Final long-run covariance of root-n mean discrepancies.
   */
  moment_covariance: number[][];
  /**
   * Names in discrepancy order.
   */
  moments: string[];
  /**
   * Number of observed periods.
   */
  nobs: number;
  /**
   * Final weighted squared norm of the mean discrepancies, without a sample-size factor.
   */
  objective: number;
  /**
   * Names in coefficient order.
   */
  parameters: string[];
  /**
   * Retained simulated periods, absent for GMM.
   */
  simulation_length?: number | null;
  /**
   * Variance inflation of one plus inverse length ratio, or one for GMM.
   */
  simulation_multiplier: number;
  /**
   * Retained simulation length divided by observed sample size, absent for GMM.
   */
  simulation_ratio?: number | null;
  /**
   * Square roots of the diagonal of the coefficient covariance.
   */
  std_errors: number[];
  /**
   * Available only for efficient weighting with more moments than coefficients.
   */
  test?: MomentTest | null;
  /**
   * Diagonal of the derivative of coefficients with respect to optimizer coordinates.
   */
  transform_jacobian: number[];
  /**
   * Optimizer coordinates before imposing bounds.
   */
  unconstrained: number[];
  /**
   * Weight diagnostics in computation order, including the final weight.
   */
  updates: WeightUpdate[];
  /**
   * Final weight in discrepancy order.
   */
  weight: number[][];
  /**
   * Policy used to estimate the criterion weight.
   */
  weighting: MomentWeighting;
}
/**
 * Efficient overidentification test and Andrews–Lu model and moment selection criteria.
 */
export interface MomentTest {
  /**
   * Number of moments minus number of parameters.
   */
  df: number;
  /**
   * Sample size times the minimized efficient criterion.
   */
  hansen_j: number;
  /**
   * J minus twice the excess moment count. Smaller is preferred.
   */
  mmsc_aic: number;
  /**
   * J minus log(n) times the excess moment count.
   */
  mmsc_bic: number;
  /**
   * J minus 2.01 log(log(n)) times the excess moment count.
   */
  mmsc_hqic: number;
  /**
   * Upper chi-square probability under the joint moment restrictions.
   */
  p_value: number;
}
/**
 * Numerical diagnostics for one criterion weight, including each CUE evaluation.
 */
export interface WeightUpdate {
  /**
   * Spectral condition number of the weight.
   */
  condition: number;
  /**
   * Number of resolved positive eigenvalues.
   */
  rank: number;
}
/**
 * Fit observation-level generalized moments with a deterministic model callback.
 */
export interface MomentSpec {
  /**
   * Number of positive Bartlett lags, zero by default for independent observations.
   */
  bandwidth?: number;
  /**
   * One open interval per parameter, omitted for an unconstrained fit.
   */
  bounds?: ParameterBound[] | null;
  /**
   * Center scores for covariance estimation. Defaults to false. SMM always centers.
   */
  center?: boolean;
  /**
   * Finite starting coefficients strictly inside any bounds.
   */
  initial: number[];
  /**
   * Unique discrepancy labels in column order.
   */
  moments: string[];
  /**
   * Finite observed contributions, one row per consecutive period, oldest first.
   */
  observed: number[][];
  /**
   * Unique parameter names in callback order.
   */
  parameters: string[];
  /**
   * Square symmetric positive definite matrix, required only for supplied weighting.
   */
  weight?: number[][] | null;
  /**
   * Criterion weight policy. Optimal requires a consistent initial estimate.
   */
  weighting: MomentWeighting;
}
/**
 * One vintage of an indicator already mapped to a fiscal quarter by date.
 */
export interface MonthlyRelease {
  /**
   * First observable day in whole days since 1970-01-01.
   */
  available: number;
  /**
   * Unique release ID, including the revision identity.
   */
  id: string;
  /**
   * One-based month within the mapped fiscal quarter, from 1 to 3.
   */
  month: number;
  /**
   * Indicator name, with one consistent level unit across all vintages.
   */
  name: string;
  /**
   * Fiscal quarter ordinal, increasing by one between adjacent quarters.
   */
  period: number;
  /**
   * Finite level in indicator units, or a decimal rate for a rate series.
   */
  value: number;
}
/**
 * Signed response paths, symmetry tests and supported long-run effects in outcome units per driver unit.
 */
export interface NardlFit {
  /**
   * Selected model on cumulative increases (+) and cumulative signed decreases (−).
   */
  equation: ArdlFit;
  /**
   * One pair of signed step responses per original driver, in column order.
   */
  responses: NardlResponse[];
}
/**
 * Dynamic response to a permanent one-unit change in one original driver.
 */
export interface NardlResponse {
  /**
   * Outcome changes after a −1 step, including the sign of the change.
   */
  decrease: number[];
  /**
   * Outcome changes after a +1 step from impact to the requested horizon.
   */
  increase: number[];
  /**
   * Classical F test that the positive and negative coefficients coincide at every lag.
   */
  lag_symmetry?: WaldTest | null;
  /**
   * Limiting effect of a −1 step, absent for unresolved adjustment.
   */
  long_run_decrease?: number | null;
  /**
   * Limiting effect of a +1 step, absent for unresolved adjustment.
   */
  long_run_increase?: number | null;
  /**
   * Classical F test that their sums coincide, conditional on stable adjustment.
   */
  long_run_symmetry?: WaldTest | null;
  /**
   * Driver label before the partial-sum decomposition.
   */
  name: string;
  /**
   * Explanations for missing multiplier estimates or unsupported restrictions.
   */
  warnings: string[];
}
/**
 * Ordered outcome and predictor levels with autoregressive and distributed lag orders measured in periods.
 */
export interface NardlSpec {
  /**
   * Driver names, BIC candidate orders and optional seasonal effects.
   */
  dynamics: ArdlSpec;
  /**
   * Last reported response horizon in quarters. Zero returns only the impact.
   */
  horizon: number;
  /**
   * Consecutive fiscal quarter ordinals. Q1 is divisible by four.
   */
  periods: number[];
  /**
   * Complete raw driver levels in period-major order, one column per dynamics name.
   */
  x: number[][];
  /**
   * Released outcomes in one unit per quarter. A missing value excludes affected lags.
   */
  y: (number | null)[];
}
/**
 * Sample size, marginal Jarque-Bera tests in column order and joint Jarque-Bera, Doornik-Hansen, Mardia skewness and kurtosis and Henze-Zirkler tests. Statistics and asymptotic p-values use population divisors and symmetric whitening for joint moment tests.
 */
export interface NormalityFit {
  /**
   * Jarque–Bera statistics on the original variables in input column order.
   */
  components: NormalityTest[];
  /**
   * Sum of transformed squared skewness and kurtosis scores after whitening.
   */
  doornik_hansen: NormalityTest;
  /**
   * Henze–Zirkler statistic with lognormal approximation.
   */
  henze_zirkler: NormalityTest;
  /**
   * Sum of Jarque–Bera statistics after symmetric correlation whitening.
   */
  joint: NormalityTest;
  /**
   * Mardia kurtosis standardized under its asymptotic Gaussian law.
   */
  mardia_kurtosis: NormalityTest;
  /**
   * Mardia skewness times N / 6, with chi-squared reference.
   */
  mardia_skewness: NormalityTest;
  /**
   * Number of complete observations.
   */
  n_obs: number;
}
/**
 * Dimensionless normality statistic with its nominal asymptotic probability.
 */
export interface NormalityTest {
  /**
   * Degrees of freedom for chi-squared tests, absent for other laws.
   */
  df?: number | null;
  /**
   * Upper-tail probability, two-sided for Mardia kurtosis.
   */
  p_value: number;
  /**
   * Test statistic on the indicated reference scale.
   */
  statistic: number;
}
/**
 * Diagnose univariate or joint normality with moment and characteristic-function tests.
 */
export interface NormalitySpec {
  /**
   * At least eight finite rows, each containing the same ordered variables.
   */
  rows: number[][];
}
/**
 * One historical block considered for the joint quarterly error covariance.
 */
export interface NowcastAttempt {
  /**
   * Inclusive historical cutoff in days since 1970-01-01, absent if unrepresentable.
   */
  cutoff?: number | null;
  /**
   * First-release IDs collected for pending targets in quarterly row order.
   */
  outcome_ids: string[];
  /**
   * Last fiscal quarter ordinal of the historical block.
   */
  period: number;
  /**
   * Specific exclusion diagnostic, absent for accepted dates.
   */
  reason?: string | null;
  /**
   * Accepted or the first reason the joint block was excluded.
   */
  status: NowcastStatus;
}
/**
 * Factor estimation settings for the quarterly replay's own release archive.
 */
export interface NowcastFactors {
  /**
   * Positive number of factors below the monthly indicator count.
   */
  factors: number;
  /**
   * Maximum EM iterations per vintage, including historical refits.
   */
  max_iterations: number;
  /**
   * Monthly indicator names plus each quarterly driver and its measurement rule.
   */
  series: FactorSeries[];
  /**
   * Relative likelihood tolerance strictly between zero and one.
   */
  tolerance: number;
}
/**
 * Ragged quarterly estimates, bridge equations, update attribution and error covariance.
 */
export interface NowcastFit {
  /**
   * All candidate historical blocks in fiscal order, including failures.
   */
  attempts: NowcastAttempt[];
  /**
   * Row-major joint sample covariance in products of series units, conditional
   * on each current contributing equation's month positions and target lag.
   * Known components have zero variance. Absent for inadequate aligned history.
   */
  covariance?: number[] | null;
  /**
   * Last quarter of each historical forecast block in the error sample.
   */
  error_periods: number[];
  /**
   * Number of prior complete, matured out-of-sample error vectors.
   */
  errors: number;
  /**
   * Last quarters excluded from error estimation because at least one pending
   * component lacked a comparable fit or an eligible matured first release.
   */
  excluded_error_periods: number[];
  /**
   * Estimated dynamic factors and release provenance, absent for bridge equations.
   */
  factor?: DynamicFactorFit | null;
  /**
   * Estimates or observations in original series units, null if unavailable.
   */
  means: (number | null)[];
  /**
   * Explanation when joint uncertainty is unavailable.
   */
  reason?: string | null;
  /**
   * Source and equation diagnostics in the order of the means.
   */
  rows: BridgeEstimate[];
}
/**
 * Vintage-aligned quarterly and monthly releases, bridge rules and estimation cutoff.
 */
export interface NowcastSpec {
  /**
   * Optional fiscal calendar mapping quarter ordinals to closing days.
   */
  calendar?: FiscalPeriod[];
  /**
   * Inclusive information cutoff in whole days since 1970-01-01.
   */
  cutoff: number;
  /**
   * Entity key matching the target quarterly `releases` (for example `"macro"`).
   */
  entity: string;
  /**
   * Use jointly estimated monthly factors with an empty rules list. Omit for bridges.
   */
  factor?: NowcastFactors | null;
  /**
   * First requested fiscal quarter ordinal (`last` or `last - 1`).
   */
  first: number;
  /**
   * Last requested fiscal quarter ordinal.
   */
  last: number;
  /**
   * Minimum aligned prior forecast errors for sample covariance, at least two.
   */
  min_errors: number;
  /**
   * Minimum eligible quarterly outcomes per equation, at least four.
   */
  min_history: number;
  /**
   * Unsorted monthly releases. A later availability day denotes a revision.
   */
  monthly: MonthlyRelease[];
  /**
   * Closing day of `last` in whole days since 1970-01-01.
   */
  period_end: number;
  /**
   * Optional earlier cutoff strictly before `cutoff` for revision attribution.
   */
  previous_cutoff?: number | null;
  /**
   * Quarterly outcome releases including historical vintages and revisions.
   */
  releases: Release[];
  /**
   * Distinct target and indicator pairs. Each eligible equation gets one vote.
   */
  rules: BridgeRule[];
  /**
   * Distinct nonblank target series names in output row order.
   */
  targets: string[];
  /**
   * Optional fixed training window in fiscal quarters. Omit for an expanding sample.
   */
  window?: number | null;
}
/**
 * One observed scalar, possibly revising an earlier release of the same series.
 */
export interface Release {
  /**
   * First publication day of this version, in days since 1970-01-01.
   */
  available: number;
  /**
   * Issuer key, or `macro` for a common economic series.
   */
  entity: string;
  /**
   * Unique source ID, stable under input reordering.
   */
  id: string;
  /**
   * Series name. Keep one unit and accounting basis per name.
   */
  name: string;
  /**
   * Fiscal quarter being measured.
   */
  period: number;
  /**
   * Final day covered, in days since 1970-01-01.
   */
  period_end: number;
  /**
   * Observation in the declared series units, with genuine zeros retained.
   */
  value: number;
}
/**
 * Optimal long-spread OU cycle with fixed round-trip cost and continuous monitoring.
 */
export interface OuBands {
  /**
   * Mean time from entry to exit plus waiting flat for the next entry.
   */
  cycle_time: number;
  /**
   * Lower level at which to enter long, in spread units.
   */
  entry: number;
  /**
   * Upper level at which to exit, in spread units.
   */
  exit: number;
  /**
   * Expected net spread units earned per time unit over repeated cycles.
   */
  reward_rate: number;
}
/**
 * Ornstein–Uhlenbeck parameters calibrated from equally spaced observations.
 */
export interface OuFit {
  /**
   * Instantaneous diffusion in level units per square root of time.
   */
  diffusion: number;
  /**
   * Estimated long-run mean in level units.
   */
  equilibrium: number;
  /**
   * Time for the conditional mean deviation to halve, in time units.
   */
  half_life: number;
  /**
   * Number of one-step transitions.
   */
  n_obs: number;
  /**
   * Fitted one-step persistence, strictly between zero and one.
   */
  phi: number;
  /**
   * Positive speed of reversion per time unit.
   */
  speed: number;
  /**
   * Long-run marginal standard deviation in level units.
   */
  stationary_std: number;
  /**
   * Elapsed time per sample, in the caller's chosen unit.
   */
  time_step: number;
}
/**
 * Auditable imputation decisions and fit for one pairwise regression.
 */
export interface PairwiseBridge {
  /**
   * Monthly ordinals copied after the last release.
   */
  carried: number[];
  /**
   * Intercept and slope in the original series units when estimable.
   *
   * @minItems 2
   * @maxItems 2
   */
  coefficients?: [number, number] | null;
  /**
   * Conditional quarterly estimate, absent for excluded equations.
   */
  estimate?: number | null;
  /**
   * Reason an equation was excluded from the median.
   */
  exclusion?: string | null;
  /**
   * Predictor name.
   */
  indicator: string;
  /**
   * Monthly ordinals interpolated within this vintage.
   */
  interpolated: number[];
  /**
   * Lag from quarter close in months.
   */
  lag: number;
  /**
   * Closing months of the fitted historical quarters.
   */
  training: number[];
  /**
   * Monthly values on the full grid, null where the vintage gives no support.
   */
  values: (number | null)[];
}
/**
 * Unit adjustments and short-run terms, long-run outcome per driver unit, covariance, likelihood and convergence diagnostics. Unidentified mean group ratios, nonconverged inference and invalid Hausman comparisons are omitted or null with warnings.
 */
export interface PanelArdlFit {
  /**
   * Equal-weight mean adjustment in inverse periods.
   */
  adjustment: number;
  /**
   * Whether a direct fit completed or the PMG scoring step met tolerance.
   */
  converged: boolean;
  /**
   * MG between-unit covariance of the mean, PMG inverse efficient information or
   * DFE delta-method entity-clustered CR1. Absent for undefined ratios or failed convergence.
   */
  covariance?: number[][] | null;
  /**
   * Restricted versus MG comparison, absent for MG or an unidentified comparison.
   */
  hausman?: PanelArdlHausman | null;
  /**
   * Number of accepted PMG updates, zero for direct fits.
   */
  iterations: number;
  /**
   * Gaussian conditional log likelihood, including the normalizing constant.
   */
  log_likelihood: number;
  /**
   * Equal-weight average under MG, common vector otherwise. Absent for weak MG or DFE ratios.
   */
  long_run?: number[] | null;
  /**
   * Pooling restrictions used in the fit.
   */
  method: PanelArdlMethod;
  /**
   * Labels for long-run slopes and both covariance axes.
   */
  names: string[];
  /**
   * Fitted lag orders in calendar periods.
   */
  order: ArdlOrder;
  /**
   * Equal-weight mean of the unit short-run slopes in short_run_names order.
   */
  short_run: number[];
  /**
   * Labels for differenced outcome lags, differenced drivers by lag, and optional time slope.
   */
  short_run_names: string[];
  /**
   * Long-run standard errors in driver order, absent when covariance is unavailable.
   */
  std_errors?: number[] | null;
  /**
   * Fitted deterministic terms.
   */
  trend: PanelArdlTrend;
  /**
   * Conditional equation estimates by entity.
   */
  units: PanelArdlUnit[];
  /**
   * Weak adjustment, unstable dynamics, failed convergence or unavailable test diagnostics.
   */
  warnings: string[];
}
/**
 * Joint test of equality to the unrestricted mean group long-run slopes.
 */
export interface PanelArdlHausman {
  /**
   * Number of driver coefficients compared.
   */
  df: number;
  /**
   * Unrestricted mean group estimate on the same sample.
   */
  mean_group: number[];
  /**
   * Asymptotic upper-tail chi-squared probability under the pooling restrictions.
   */
  p_value: number;
  /**
   * Quadratic form using mean group covariance less restricted covariance.
   */
  statistic: number;
}
/**
 * Fitted equation for one entity.
 */
export interface PanelArdlUnit {
  /**
   * Loading on the lagged disequilibrium, in inverse periods.
   */
  adjustment: number;
  /**
   * Entity identifier.
   */
  entity: number;
  /**
   * Constant in outcome units per period, absent under the no-trend specification.
   */
  intercept?: number | null;
  /**
   * Outcome per driver unit, common under PMG and DFE. Weak unrestricted ratios are absent.
   */
  long_run?: number[] | null;
  /**
   * Largest autoregressive companion eigenvalue modulus. Values at least one imply instability.
   */
  radius: number;
  /**
   * Outcome innovations in retained row order.
   */
  residuals: number[];
  /**
   * Retained zero-based source row numbers in calendar order.
   */
  rows: number[];
  /**
   * Slopes on differences and any linear trend, in short_run_names order.
   */
  short_run: number[];
  /**
   * Gaussian maximum likelihood variance in squared outcome units, pooled for DFE.
   */
  variance: number;
  /**
   * Absolute adjustment at most the square root of machine epsilon.
   */
  weak_adjustment: boolean;
}
/**
 * A level observation, before any lags or differences.
 */
export interface PanelArdlRow {
  /**
   * Unit identifier, jointly unique with period.
   */
  entity: number;
  /**
   * Integer calendar ordinal, with unit spacing between consecutive observations.
   */
  period: number;
  /**
   * Contemporaneous drivers in level units and specification order.
   */
  x: number[];
  /**
   * Outcome in level units.
   */
  y: number;
}
/**
 * Fit a panel autoregressive distributed lag model in error correction form.
 */
export interface PanelArdlSpec {
  /**
   * Positive maximum count of PMG scoring steps. Defaults to 200.
   */
  max_iter?: number;
  /**
   * Degree of pooling across entities.
   */
  method: PanelArdlMethod;
  /**
   * Distinct nonempty driver labels in column order. At least one driver is required.
   */
  names: string[];
  /**
   * Positive autoregressive order p and nonnegative common last driver lag q.
   */
  order: ArdlOrder;
  /**
   * Finite observations for at least two entities in any order. Unbalanced samples are allowed.
   */
  rows: PanelArdlRow[];
  /**
   * Relative PMG slope-step tolerance strictly between zero and one. Defaults to 1e-8.
   */
  tolerance?: number;
  /**
   * Deterministic terms to fit.
   */
  trend: PanelArdlTrend;
}
/**
 * Issuer-specific Wald statistics in increasing ID order, their mean, the finite-time standardized statistic and two-sided normal probability. The large-time statistic is available for balanced samples.
 */
export interface PanelCausalityFit {
  /**
   * Entity IDs in ascending order.
   */
  entities: number[];
  /**
   * Two-sided normal probability for z_tilde.
   */
  p_value: number;
  /**
   * Arithmetic mean of the individual statistics.
   */
  w_bar: number;
  /**
   * Issuer Wald statistics with classical covariance in entity order.
   */
  wald: number[];
  /**
   * Large-time standardization, only reported for equal sample lengths.
   */
  z_bar?: number | null;
  /**
   * Two-sided asymptotic normal probability for z_bar.
   */
  z_bar_p?: number | null;
  /**
   * Standardized average using issuer-specific finite-time null moments.
   */
  z_tilde: number;
}
/**
 * Test heterogeneous Granger non-causality with Dumitrescu–Hurlin statistics.
 */
export interface PanelCausalitySpec {
  /**
   * Predictor label whose coefficients are jointly tested against zero.
   */
  cause: string;
  /**
   * Positive lag count used for both the predictor and the response.
   */
  lags: number;
  /**
   * Consecutive periods within each issuer, with possibly different run lengths.
   */
  panel: PanelVarData;
  /**
   * Distinct label of the dependent variable.
   */
  response: string;
}
/**
 * A panel of jointly endogenous series, with gaps represented by absent dates.
 */
export interface PanelVarData {
  /**
   * Entity identifiers aligned with observations.
   */
  entities: number[];
  /**
   * Distinct series labels in equation and shock order.
   */
  names: string[];
  /**
   * Integer calendar periods, unique within entity.
   */
  periods: number[];
  /**
   * Observation by series, in finite original units.
   */
  values: number[][];
}
/**
 * Coefficient names, estimates and observed-information standard errors, log likelihood, iterations, retained row indices, excluded entity IDs and optional latent Gaussian scale. Population probabilities follow input order. Mean probability derivatives per predictor unit hold entity means fixed and include delta-method errors. Conditioning omits probabilities and effects.
 */
export interface PanelChoiceFit {
  /**
   * Index coefficients per original predictor unit, in label order.
   */
  coefficients: number[];
  /**
   * Sorted IDs of entities with no within-entity outcome variation excluded by conditioning.
   */
  dropped_entities: number[];
  /**
   * Delta-method errors including random scale uncertainty, in marginal effect order.
   */
  effect_std_errors?: number[] | null;
  /**
   * Number of likelihood optimization updates.
   */
  iterations: number;
  /**
   * Summed log likelihood, conditional on entity totals for fixed effects.
   */
  log_likelihood: number;
  /**
   * Mean probability derivative per original predictor unit, in input label order.
   * Entity means are held fixed. Unidentified under conditioning.
   */
  marginal_effects?: number[] | null;
  /**
   * Intercept if present, input columns and any additional mean columns.
   */
  names: string[];
  /**
   * Population success probabilities in input order, unidentified under conditioning.
   */
  probabilities?: number[] | null;
  /**
   * Retained zero-based input indices in ascending order.
   */
  rows: number[];
  /**
   * Gaussian random-intercept standard deviation in latent index units, when fitted.
   */
  sigma?: number | null;
  /**
   * Model-based slope and intercept standard errors in coefficient order.
   */
  std_errors: number[];
}
/**
 * Fit a binary pooled, Gaussian random-intercept, Mundlak or conditional panel likelihood.
 */
export interface PanelChoiceSpec {
  /**
   * Integer entity identifier per observation.
   */
  entities: number[];
  /**
   * Latent error distribution, restricted to logit for conditional fits.
   */
  link: PanelLink;
  /**
   * Specify pooling, random intercepts, Mundlak means or conditioning.
   */
  model: PanelChoiceModel;
  /**
   * Distinct nonblank predictor labels excluding the common intercept.
   */
  names: string[];
  /**
   * Integer date identifier, unique within entity.
   */
  periods: number[];
  /**
   * Gaussian quadrature nodes for random and correlated fits (5, 7, 10, 15 or 20, default 20).
   */
  quadrature?: number | null;
  /**
   * Finite rows of predictors in label order, one per outcome.
   */
  x: number[][];
  /**
   * Zero or one per observation.
   */
  y: number[];
}
/**
 * Long-run slopes or named test statistics, individual contributions in input order, rejection tails, bootstrap settings and available probabilities. Panel bootstrap samples common time blocks. Fisher combines unit probabilities under cross-unit independence.
 */
export interface PanelCointFit {
  /**
   * Simulation settings when applied.
   */
  bootstrap?: CointBootstrap | null;
  /**
   * Reference distribution and cross-unit assumptions.
   */
  calibration: string;
  /**
   * Covariance of aggregated slopes under independent units. Empty for tests.
   */
  covariance: number[][];
  /**
   * Individual long-run regressions for mean-group or pooled estimates.
   */
  fits: CointegratingFit[];
  /**
   * True for left-tail rejection of no cointegration.
   */
  lower_tail: boolean[];
  /**
   * Selected aggregation or diagnostic.
   */
  method: PanelCointMethod;
  /**
   * Number of contributing units.
   */
  n_units: number;
  /**
   * Panel statistic labels in output order.
   */
  names: string[];
  /**
   * Panel probabilities. Absent entries require bootstrap calibration.
   */
  p_values: (number | null)[];
  /**
   * Original number of periods per unit.
   */
  periods: number;
  /**
   * Aggregated level slopes in column order. Empty for tests.
   */
  slopes: number[];
  /**
   * Panel statistics, unstandardized for Pedroni and Westerlund.
   */
  statistics: number[];
  /**
   * Columns of unit_statistics in order.
   */
  unit_names: string[];
  /**
   * Fisher component bootstrap probabilities in the same order, otherwise empty.
   */
  unit_p_values: number[][];
  /**
   * One row of test inputs or individual statistics per unit.
   */
  unit_statistics: number[][];
}
/**
 * Estimate panel long-run slopes or test for panel cointegration on a common time axis.
 */
export interface PanelCointSpec {
  /**
   * HAC window in periods. Set zero when unused by Fisher–Johansen.
   */
  bandwidth: number;
  /**
   * Optional circular calibration of test statistics. Required by Fisher, unavailable for slopes.
   */
  bootstrap?: CointBootstrap | null;
  /**
   * Kernel for serial covariance corrections.
   */
  kernel: HacKernel;
  /**
   * Lagged changes in ADF, ECM, DOLS or Johansen. Levels VAR order is lags plus one.
   */
  lags: number;
  /**
   * Leading regressor differences in DOLS or Westerlund, zero otherwise.
   */
  leads: number;
  /**
   * Mean-group or pooled slope estimator, residual tests, ECM tests or rank tests.
   */
  method: PanelCointMethod;
  /**
   * Within-unit deterministic terms. Kao requires a constant.
   */
  regression: AdfRegression;
  /**
   * Two or more aligned units with the same ordered integrated regressors.
   */
  units: CointData[];
}
/**
 * Cross-sectional residual dependence with pairwise overlap and Pesaran CD diagnostics.
 */
export interface PanelDependence {
  /**
   * Signed CD statistic, available only for full pair support without date absorption.
   */
  cd?: number | null;
  /**
   * Number of entities after singleton removal.
   */
  entities: number;
  /**
   * Number of distinct entity pairs with insufficient overlap or no residual variation.
   */
  excluded_pairs: number;
  /**
   * Unweighted mean absolute correlation over the same valid pairs.
   */
  mean_absolute_correlation?: number | null;
  /**
   * Unweighted mean over valid pairs, absent when no correlations are defined.
   */
  mean_correlation?: number | null;
  /**
   * Two-sided asymptotic standard normal probability for the null of independence.
   */
  p_value?: number | null;
  /**
   * All unordered pairs, sorted by left then right entity code.
   */
  pairs: PanelPair[];
  /**
   * Why inference is absent, one of `too_few_entities`, `time_effects` or `undefined_pairs`.
   */
  reason?: string | null;
  /**
   * Number of distinct entity pairs with defined residual correlation.
   */
  valid_pairs: number;
}
/**
 * Residual correlation for two distinct entities over exactly shared periods.
 */
export interface PanelPair {
  /**
   * Pearson correlation after centring each residual series on the shared dates.
   */
  correlation?: number | null;
  /**
   * Smaller entity code in this unordered pair.
   */
  left: number;
  /**
   * Number of retained periods observed for both entities.
   */
  overlap: number;
  /**
   * `insufficient_overlap` for fewer than two dates or `constant_residuals` for
   * zero variation, including residuals indistinguishable from numerical noise.
   */
  reason?: string | null;
  /**
   * Larger entity code in this unordered pair.
   */
  right: number;
}
/**
 * Coefficients in outcome units per predictor unit, sampling covariance and standard errors, transformed residuals, retained source rows, lag or overlap counts and any estimated AR coefficients. Inference is conditional on the AR estimates.
 */
export interface PanelErrorsFit {
  /**
   * Effect rank, projection convergence and singleton exclusions for within fits.
   */
  absorption?: PanelSummary | null;
  /**
   * Estimated coefficients in response units per predictor unit.
   */
  coefficients: number[];
  /**
   * Sampling covariance, without degrees-of-freedom scaling.
   */
  covariance: number[][];
  /**
   * Sorted unit codes for pair counts, AR estimates and overlap axes.
   */
  entities: number[];
  /**
   * Counts of exact date pairs at lags zero through the reported bandwidth only, otherwise empty.
   */
  lag_counts: number[];
  /**
   * Coefficient and covariance axis labels, including a leading constant if fitted.
   */
  names: string[];
  /**
   * Dates used to estimate each residual cross moment, empty for HAC.
   */
  overlap: number[][];
  /**
   * Consecutive observation pairs per retained entity.
   */
  pair_counts: number[];
  /**
   * Final transformed residuals in retained row order.
   */
  residuals: number[];
  /**
   * Estimated lag coefficient per entity, repeated if common and empty if unused.
   */
  rho: number[];
  /**
   * Retained zero-based source indices.
   */
  rows: number[];
  /**
   * Square roots of the diagonal covariance entries.
   */
  std_errors: number[];
}
/**
 * Estimate panel coefficients with Driscoll–Kraay or panel-corrected standard errors.
 */
export interface PanelErrorsSpec {
  /**
   * Residual AR correction, available for pooled estimation only.
   */
  ar: PanelAr;
  /**
   * Dependence model for inference after any transformation.
   */
  covariance: PanelCovariance;
  /**
   * Include a leading constant in the pooled equation.
   */
  intercept: boolean;
  /**
   * Distinct slope labels in column order.
   */
  names: string[];
  /**
   * Unique unit and date keys. Time effects require within estimation.
   */
  panel: PanelIndex;
  /**
   * Absorb entity and optionally time effects instead of pooling.
   */
  within: boolean;
  /**
   * Flat row-major predictors, excluding any constant.
   */
  x: number[];
  /**
   * Outcomes in input row order.
   */
  y: number[];
}
/**
 * One instrument column before any principal-component reduction.
 */
export interface PanelInstrument {
  /**
   * Periods back for the outcome level or difference. Null for a control.
   */
  lag?: number | null;
  /**
   * True for level equations and false for first differences.
   */
  level: boolean;
  /**
   * Unique source label, including the period for date-specific moments.
   */
  name: string;
  /**
   * Calendar date, or null for pooled lags and strictly exogenous instruments.
   */
  period?: number | null;
  /**
   * Retained equations with available input, including observed zeros.
   */
  support: number;
}
/**
 * Structural coefficients in named order, entity-clustered CR1 covariance, transformed residuals and original source rows. Returns exact pair support and any estimated variance ratio and quasi-demeaning factors. Each difference is indexed by its later row.
 */
export interface PanelIvFit {
  /**
   * Structural coefficients, in original response units per predictor unit.
   */
  coefficients: number[];
  /**
   * Entity-clustered CR1 covariance in coefficient order, conditional on the ratio.
   */
  covariance: number[][];
  /**
   * All entity codes, in ascending order, including entities without adjacent dates.
   */
  entities: number[];
  /**
   * Partial strength and entity-clustered relevance tests in endogenous column order.
   */
  first_stage: IvRelevance[];
  /**
   * Rank of the projected endogenous variables after conditioning on controls.
   */
  first_stage_rank: number;
  /**
   * Rank of the full transformed instrument design, including exogenous controls.
   */
  instrument_rank: number;
  /**
   * Additional instrument columns beyond exogenous controls, in projection order.
   */
  instruments: string[];
  /**
   * Coefficient labels in original predictor order with any intercept first.
   */
  names: string[];
  /**
   * Available adjacent pairs per entity before transformation.
   */
  pair_counts: number[];
  /**
   * Transformed structural residuals in retained row order.
   */
  residuals: number[];
  /**
   * Original zero-based row indices, the later date for each difference.
   */
  rows: number[];
  /**
   * Fraction of each entity mean removed, empty for first differences.
   */
  theta: number[];
  /**
   * Supplied or estimated variance ratio, absent for first differences.
   */
  variance_ratio?: number | null;
}
/**
 * Fit first-difference, error-components or Hausman–Taylor panel 2SLS.
 */
export interface PanelIvSpec {
  /**
   * Nonempty subset of predictor names endogenous to the error. For
   * Hausman–Taylor these may correlate with unit effects only.
   */
  endogenous: string[];
  /**
   * Excluded instrument labels in column order, disjoint from predictor names.
   */
  instruments: string[];
  /**
   * Include a leading exogenous constant in level models.
   */
  intercept: boolean;
  /**
   * All and only the predictors constant within every unit.
   */
  invariant: string[];
  /**
   * Identification assumptions and sample transformation.
   */
  method: PanelIvMethod;
  /**
   * Unique labels in predictor order, including endogenous predictors.
   */
  names: string[];
  /**
   * Unique entity and period keys. No time effects are absorbed.
   */
  panel: PanelIndex;
  /**
   * Unit-effect variance divided by idiosyncratic variance, finite and
   * nonnegative. Omit for residual moments or first differences.
   */
  variance_ratio?: number | null;
  /**
   * Flat row-major structural predictors, excluding the constant.
   */
  x: number[];
  /**
   * Finite outcomes in original row order.
   */
  y: number[];
  /**
   * Flat row-major excluded instruments, empty for Hausman–Taylor.
   */
  z: number[];
}
/**
 * Labelled panel observations on a common period grid, shocks, controls and projection settings.
 */
export interface PanelProjectionSpec {
  /**
   * Integer entity codes aligned with the rows. Each entity gets its own intercept.
   */
  entities: number[];
  /**
   * Distinct entity-period observations in any order, with consistent columns.
   */
  rows: ProjectionRow[];
  /**
   * Which horizons, lag controls and confidence bands to estimate.
   */
  spec: ProjectionSpec;
}
/**
 * Reproducible empirical reference distribution for one panel statistic.
 */
export interface PanelRootCalibration {
  /**
   * True if the observed statistic lies beyond the empirical tail.
   */
  at_floor: boolean;
  /**
   * Empirical 5% cutoff in raw statistic units. Reject strictly beyond it.
   */
  critical_5pct: number;
  /**
   * Number of simulated statistics at least as extreme as the observation.
   */
  exceedances: number;
  /**
   * Mean of the simulated raw statistics.
   */
  null_mean: number;
  /**
   * Sample standard deviation of the simulated raw statistics.
   */
  null_std: number;
  /**
   * Gaussian innovation model used for the simulated statistics.
   */
  reference: PanelRootReference;
  /**
   * Number of simulated statistics, without discarding failed draws.
   */
  replications: number;
  /**
   * Smallest attainable simulated tail probability, 1/(replications+1).
   */
  resolution: number;
  /**
   * Original PCG64 seed.
   */
  seed: number;
}
/**
 * Raw statistic and its components, effective dates, test direction, null, simulation calibration and upper or lower tail probability with a finite simulation floor. Hadri tests stationarity. PANIC tests idiosyncratic unit roots and reports separate factor diagnostics.
 */
export interface PanelRootFit {
  /**
   * Null simulation law, rank cutoff and reproducibility metadata.
   */
  calibration: PanelRootCalibration;
  /**
   * ADF tests of recumulated common scores for PANIC only. These use an intercept
   * and univariate MacKinnon reference laws, conditional on the estimated axes.
   */
  factor_tests: AdfTest[];
  /**
   * Number of retained factors, zero for tests without explicit factor extraction.
   */
  factors: number;
  /**
   * Fixed augmentation order or Bartlett bandwidth from the specification.
   */
  lags: number;
  /**
   * Orthonormal loading directions by unit then factor, empty for nonfactor tests.
   */
  loadings: number[][];
  /**
   * Statistic family and deterministic transformation.
   */
  method: PanelRootMethod;
  /**
   * Companion Moon–Perron t-a statistic. Inference applies to t-b.
   */
  moon_perron_ta?: number | null;
  /**
   * Number of retained dates per unit.
   */
  n_obs: number;
  /**
   * Unit labels in input order.
   */
  names: string[];
  /**
   * Stationarity, unit roots in levels, or idiosyncratic unit roots.
   */
  null: PanelRootNull;
  /**
   * Tail probability using inclusive exceedances and the plus-one correction.
   */
  p_value: number;
  /**
   * Effective dates in each unit after differences, lags and any forward transformation.
   */
  periods: number[];
  /**
   * Deterministic specification applied separately to each unit.
   */
  regression: AdfRegression;
  /**
   * Raw statistic minus simulated null mean, divided by simulated standard deviation.
   */
  standardized: number;
  /**
   * Raw panel statistic before simulation centering and scaling.
   */
  statistic: number;
  /**
   * Rejection direction used to count simulated exceedances.
   */
  tail: PanelRootTail;
  /**
   * Unit ADF t, CADF t or KPSS statistics in name order for IPS, Fisher,
   * PANIC, CIPS or Hadri. Empty for pooled regression and score tests.
   */
  unit_statistics: number[];
}
/**
 * Test unit roots or stationarity across a balanced panel with finite-sample simulation.
 */
export interface PanelRootSpec {
  /**
   * Positive retained loading rank for Moon–Perron and PANIC, zero otherwise.
   */
  factors: number;
  /**
   * Fixed lagged differences. For Hadri and Moon–Perron this is instead the
   * maximum Bartlett lag. No data-dependent lag search is performed.
   */
  lags: number;
  /**
   * Finite levels by unit then period, in comparable units for averages or factor extraction.
   */
  levels: number[][];
  /**
   * Statistic to compute and calibrate.
   */
  method: PanelRootMethod;
  /**
   * Unique nonempty unit labels in the row order of `levels`.
   */
  names: string[];
  /**
   * Common, consecutive, strictly increasing integer date ordinals.
   */
  periods: number[];
  /**
   * Individual intercepts, intercepts with trends, or no deterministic terms.
   * Hadri and CIPS require intercepts. Factor tests require intercepts without trend.
   */
  regression: AdfRegression;
  /**
   * Number of null panels simulated, at least 19 for a 5% rank cutoff.
   */
  replications: number;
  /**
   * Seed of the PCG64 null simulation on stream zero.
   */
  seed: number;
}
/**
 * Test statistic, reference law, degrees of freedom, upper-tail probability and original source rows. Singular comparisons and insufficient samples raise a validation error.
 */
export interface PanelTestFit {
  /**
   * Denominator degrees of freedom for F tests only.
   */
  denominator_df?: number | null;
  /**
   * Chi-square degrees of freedom or F numerator degrees of freedom.
   */
  df: number;
  /**
   * Reference distribution under the null.
   */
  law: TestLaw;
  /**
   * Hypothesis evaluated.
   */
  method: PanelDiagnostic;
  /**
   * Upper-tail probability in the reported reference distribution.
   */
  p_value: number;
  /**
   * Original zero-based input indices, one per row or a consecutive
   * triple per observation of the Wooldridge auxiliary regression.
   */
  source_rows: number[][];
  /**
   * Nonnegative F or chi-square statistic.
   */
  statistic: number;
}
/**
 * Test entity effects, slope consistency, serial dependence or unequal unit variances in a static panel.
 */
export interface PanelTestSpec {
  /**
   * Complete observations, without an intercept column.
   */
  data: StaticPanelData;
  /**
   * Diagnostic with its specified variance and reference-law convention.
   */
  method: PanelDiagnostic;
}
/**
 * Complete observations for a static regression. Input order is arbitrary.
 */
export interface StaticPanelData {
  /**
   * Entity identifiers, one per observation.
   */
  entities: number[];
  /**
   * Distinct labels for the slopes. Reserve "intercept" for the fitted constant.
   */
  names: string[];
  /**
   * Ordinal dates, unique within each entity. A unit step means consecutive dates.
   */
  periods: number[];
  /**
   * Finite predictor rows, one entry per name, without an intercept.
   */
  x: number[][];
  /**
   * Finite outcomes aligned with the predictor rows.
   */
  y: number[];
}
/**
 * Selected zero-based candidate index, scores, equation fits, instrument matrix, stability and Wald tests, Cholesky responses through the requested horizon and variance shares by step, response and shock. Bootstrap draws refit the selected model using complete issuers. Singular resamples fail the request.
 */
export interface PanelVarFit {
  /**
   * Variance share paths by draw in supplied order.
   */
  bootstrap_fevd: number[][];
  /**
   * Orthogonal response paths by draw in supplied order, conditional on model choice.
   */
  bootstrap_irf: number[][];
  /**
   * Level innovation covariance under serial independence, in squared units.
   */
  covariance: number[][];
  /**
   * Equation fits in series order. Slopes are lag-major, then series.
   * Residuals and AR diagnostics use first differences for both transforms.
   */
  equations: DynamicPanelFit[];
  /**
   * Variance shares at steps one through horizon, then response and shock.
   */
  fevd: number[];
  /**
   * One-standard-deviation generalized responses with the same axes as irf.
   */
  generalized: number[];
  /**
   * Robust zero-lag-block tests for each ordered pair of distinct series.
   */
  granger: PanelVarWald[];
  /**
   * Raw instruments by equation row and moment column. Within each entity
   * the transformed block precedes the corresponding optional level block.
   */
  instrument_matrix: number[][];
  /**
   * Orthogonal responses from impact through horizon, then response and shock.
   */
  irf: number[];
  /**
   * Retained transformed dates over all entities.
   */
  n_obs: number;
  /**
   * Labels in equation and shock order.
   */
  names: string[];
  /**
   * Selection measures for each candidate in supplied order.
   */
  scores: PanelVarScore[];
  /**
   * Zero-based selected model index, earliest on a tie.
   */
  selected: number;
  /**
   * Largest modulus of the companion eigenvalues.
   */
  spectral_radius: number;
  /**
   * True when all companion roots are resolved inside the unit circle.
   */
  stable: boolean;
}
/**
 * Robust conditional exclusion test on all lags of one series.
 */
export interface PanelVarWald {
  /**
   * Label of the predictor being excluded.
   */
  cause: string;
  /**
   * Number of lag restrictions.
   */
  df: number;
  /**
   * Upper-tail chi-square probability when estimable.
   */
  p_value?: number | null;
  /**
   * Label of the response equation.
   */
  response: string;
  /**
   * Wald statistic, absent for unsupported or singular restrictions.
   */
  statistic?: number | null;
}
/**
 * Equation-wise overidentification scores summed over responses.
 */
export interface PanelVarScore {
  /**
   * Andrews–Lu AIC, absent for one step.
   */
  aic?: number | null;
  /**
   * Andrews–Lu BIC, absent for one step.
   */
  bic?: number | null;
  /**
   * Total overidentifying restrictions across equations.
   */
  df: number;
  /**
   * Andrews–Lu HQ, absent for one step.
   */
  hq?: number | null;
  /**
   * Number of moment columns in each equation.
   */
  instruments: number;
  /**
   * Candidate specification in input order.
   */
  model: PanelVarModel;
  /**
   * Summed efficient criteria, null for one step. This is a selection
   * objective with correlated equations, without a joint chi-square claim.
   */
  objective?: number | null;
}
/**
 * A candidate lag order and moment window.
 */
export interface PanelVarModel {
  /**
   * Positive number of lags per endogenous series.
   */
  lags: number;
  /**
   * Deepest level instrument lag, inclusive.
   */
  max_lag: number;
  /**
   * Earliest level instrument, at least two periods back.
   */
  min_lag: number;
}
/**
 * Estimate a panel vector autoregression using equation-wise dynamic GMM.
 */
export interface PanelVarSpec {
  /**
   * Draw by sampled entity ID, one ID per original entity with replacement.
   * Each copy is a separate entity. Empty disables resampling.
   */
  bootstrap: number[][];
  /**
   * Pool transformed and level moments separately across dates for each lag.
   */
  collapse: boolean;
  /**
   * Positive final response horizon, measured in calendar periods.
   */
  horizon: number;
  /**
   * Nonempty candidate list. Comparing multiple models requires two steps.
   */
  models: PanelVarModel[];
  /**
   * Endogenous series, panel keys and recursive identification order.
   */
  panel: PanelVarData;
  /**
   * Criterion minimized across models on a common retained date sample.
   */
  selection: PanelVarCriterion;
  /**
   * Add level equations using one-period lagged changes as instruments.
   */
  system: boolean;
  /**
   * First differences or forward orthogonal deviations.
   */
  transform: PanelVarTransform;
  /**
   * Estimate efficient issuer weights after one-step estimation.
   */
  two_step: boolean;
  /**
   * Correct two-step uncertainty for weight estimation.
   */
  windmeijer: boolean;
}
/**
 * Partial cointegration hedge, variance decomposition and sequentially filtered states.
 */
export interface PartialFit {
  /**
   * Hedge coefficient in dependent units per explanatory unit.
   */
  beta: number;
  /**
   * One-step spread forecast errors in level units, beginning at the second row.
   */
  innovations: number[];
  /**
   * Gaussian log likelihood of training changes conditional on the initial level.
   */
  log_likelihood: number;
  /**
   * Filtered random-walk component in spread units, starting at the first spread.
   */
  permanent: number[];
  /**
   * Random-walk shock standard deviation in spread units per step.
   */
  permanent_std: number;
  /**
   * AR coefficient per observation, reported as zero for a pure random walk.
   */
  persistence: number;
  /**
   * Transient fraction of total shock variance, before AR propagation.
   */
  share: number;
  /**
   * Formation levels used, including the initial observation.
   */
  training: number;
  /**
   * Filtered mean-reverting component in spread units, starting at zero.
   */
  transient: number[];
  /**
   * Transient shock standard deviation in spread units per step.
   */
  transient_std: number;
}
/**
 * A point of the discrete structural parameter prior.
 */
export interface ParticleModel {
  /**
   * Calibrated structural equations, with the same variable and shock order at every point.
   */
  policy: PolicySpec;
  /**
   * Strictly positive prior probability. The supplied masses must sum to one.
   */
  prior: number;
}
/**
 * Particle model, calibration probabilities, observations, sampling schedule and seed.
 */
export interface ParticleSpec {
  /**
   * Screen outer proposals with the zero-innovation path before likelihood correction.
   * The ordinary filter has no proposals and requires false.
   */
  delayed_acceptance: boolean;
  /**
   * Pre-sample deviations from each model's deterministic steady state in variable order.
   */
  initial: number[];
  /**
   * Upper bound for SMC² count doubling. Equal to particles for fixed-count methods.
   */
  max_particles: number;
  /**
   * Positive standard deviation of independent Gaussian measurement noise in level units.
   */
  measurement_std: number;
  /**
   * Nonempty finite prior support. The ordinary filter requires one calibration.
   */
  models: ParticleModel[];
  /**
   * Name of the variable observed in levels after each transition.
   */
  observable: string;
  /**
   * Consecutive scalar levels. Missing dates propagate without a measurement update.
   */
  observations: (number | null)[];
  /**
   * Pruned transition order, one through three.
   */
  order: number;
  /**
   * Initial number of state particles per calibration draw, at least two.
   */
  particles: number;
  /**
   * Independent outer replicas per prior point. Use one for the ordinary filter.
   */
  replicates: number;
  /**
   * Resample when relative effective sample size falls below this fraction in (0,1].
   */
  resample_fraction: number;
  /**
   * Common positive scale multiplying independent standard normal structural shocks.
   */
  scale: number;
  /**
   * Seed for the reproducible PCG64 draw sequence.
   */
  seed: number;
  /**
   * Increasing positive likelihood powers ending at one. Use `[1]` for date sequencing.
   */
  temperatures: number[];
}
/**
 * Series order, scaling and principal component selection.
 */
export interface PcaSpec {
  /**
   * Positive retained rank. Supply exactly one of `components` and `threshold`.
   */
  components?: number | null;
  /**
   * Unique nonblank series labels in input column order.
   */
  names: string[];
  /**
   * After centring, divide by training sample standard deviations (n − 1 divisor).
   */
  standardize: boolean;
  /**
   * Smallest cumulative variance fraction to retain, in (0, 1].
   */
  threshold?: number | null;
}
/**
 * Validation errors and a refitted model with original-unit coefficients and training transformations.
 */
export interface PenalizedFit {
  /**
   * Selected coefficients for prediction.
   */
  model: PenaltyModel;
  /**
   * Penalties and estimates in decreasing penalty order.
   */
  path: PenaltyCandidate[];
  /**
   * Zero-based path index minimizing validation MSE or the requested criterion, preferring stronger penalties on ties.
   */
  selected: number;
  /**
   * Final training and tuning row evidence.
   */
  splits: FoldsFit;
}
/**
 * Original-unit coefficients and the optional training-only imputation rule.
 */
export interface PenaltyModel {
  /**
   * Slopes per original unit of each named predictor.
   */
  coefficients: number[];
  /**
   * Column means in training units, present only when imputation was requested.
   */
  imputation?: number[] | null;
  /**
   * Unpenalized constant in original response units.
   */
  intercept: number;
  /**
   * Distinct predictor labels in slope order.
   */
  names: string[];
}
/**
 * One point of the penalty path fitted on the final training rows.
 */
export interface PenaltyCandidate {
  /**
   * Original-unit slopes on the final training window.
   */
  coefficients: number[];
  /**
   * Mean squared error for each validation date or explicit fold, in squared response units.
   */
  fold_mse: number[];
  /**
   * Original-unit fitted intercept.
   */
  intercept: number;
  /**
   * Coordinate sweeps to convergence, warm-started along the path.
   */
  iterations: number;
  /**
   * Maximum absolute free intercept or standardized slope optimality violation.
   */
  kkt_error: number;
  /**
   * Positive regularization strength.
   */
  lambda: number;
  /**
   * Half training MSE plus the penalty on standardized slopes.
   */
  objective: number;
  /**
   * Equal-fold average validation error. Absent without validation.
   */
  validation_mse?: number | null;
}
/**
 * Row-aligned predictors and outcomes, fold settings, mixing fraction from zero for ridge to one for lasso, penalties and training-only imputation choice.
 */
export interface PenalizedSpec {
  /**
   * Penalty mixture. Zero gives ridge, one gives lasso, intermediate values give elastic net.
   */
  alpha: number;
  /**
   * Fill missing predictors with each training sample's column means. Defaults to false.
   */
  impute?: boolean;
  /**
   * Strictly decreasing positive penalties on standardized slopes, with unscaled responses.
   */
  lambdas: number[];
  /**
   * Predictor labels in column order, excluding the fitted constant.
   */
  names: string[];
  /**
   * Frozen decision dates and label availability in matrix row order.
   */
  splits: FoldsSpec;
  /**
   * Decision-time predictors, one row per split record, null for missing values.
   */
  x: (number | null)[][];
  /**
   * Label for each row in response units. Pending labels can be null.
   */
  y: (number | null)[];
}
/**
 * Path, selected model and splits, sorted fold labels, adaptive L1 factors and information scores when requested. Slopes use original predictor units. Post-selection OLS intervals are unadjusted for tuning or selection.
 */
export interface PenaltyPathFit {
  /**
   * Final training L1 multipliers in predictor order when adaptive weighting is enabled.
   */
  adaptive_weights?: number[] | null;
  /**
   * Path, chosen model, dated partitions and retained row numbers.
   */
  fit: PenalizedFit;
  /**
   * Validation origins or sorted explicit labels, in fold_mse order.
   */
  fold_labels: number[];
  /**
   * Classical 95% OLS inference after selection, with original row indices and no selection correction.
   */
  post_ols?: LinearFit | null;
  /**
   * Explicit labels in final estimation row order. Absent for ordered schedules.
   */
  refit_fold_ids?: number[] | null;
  /**
   * Information score by penalty, absent if no criterion was requested.
   */
  scores?: number[] | null;
}
/**
 * Tune a Gaussian elastic-net path with optional adaptive penalties and post-selection OLS.
 */
export interface PenaltyPathSpec {
  /**
   * Optional adaptive weighting of the L1 component. Requires positive alpha.
   */
  adaptive?: AdaptivePenalty | null;
  /**
   * Select by training information score instead of equal-fold validation MSE.
   */
  criterion?: SearchCriterion | null;
  /**
   * Frozen decision rows, aligned responses, optional imputation, penalty mixture and decreasing grid.
   */
  data: PenalizedSpec;
  /**
   * Exchangeable-data fold labels aligned with all rows. Only final estimation rows
   * participate. Mutually exclusive with ordered validation origins or an embargo.
   */
  fold_ids?: number[] | null;
  /**
   * Refit a strict OLS model on selected slopes, default false.
   */
  post_ols?: boolean;
}
/**
 * Interior frequencies in cycles per observation, normalized cumulative power, first peak, Fisher g and its finite-sample upper tail. Includes both the cumulative deviation from the uniform frequency grid and the two-sided uniform empirical CDF distance, each with its own asymptotic bridge probability.
 */
export interface PeriodogramTestFit {
  /**
   * Two-sided uniform empirical CDF distance of all cumulative ordinates except the last.
   */
  bartlett_d: number;
  /**
   * Asymptotic bridge upper-tail probability with sample size equal to interior bin count minus one.
   */
  bartlett_p_value: number;
  /**
   * Proportions of interior power at or below each frequency, ending at one.
   */
  cumulative: number[];
  /**
   * Largest interior power divided by the sum of all interior powers.
   */
  fisher_g: number;
  /**
   * Finite-sample upper-tail probability under independent Gaussian white noise.
   */
  fisher_p_value: number;
  /**
   * Positive frequencies strictly below Nyquist, in cycles per observation.
   */
  frequency: number[];
  /**
   * Maximum absolute difference between cumulative power and the fraction of bins visited.
   */
  grid_d: number;
  /**
   * Asymptotic bridge upper tail for grid_d with the interior bin count as sample size.
   */
  grid_p_value: number;
  /**
   * Number of observations used.
   */
  n_obs: number;
  /**
   * Frequency of the first maximum, in cycles per observation.
   */
  peak_frequency: number;
}
/**
 * Test a dominant periodic component and cumulative spectral departures from Gaussian white noise.
 */
export interface PeriodogramTestSpec {
  /**
   * Optional consecutive increasing dates. Omit for regularly spaced rows.
   */
  periods?: number[] | null;
  /**
   * Five or more finite measurements from oldest to newest.
   */
  y: number[];
}
/**
 * Symmetric policy terms, risk corrections, pruned path components and paired responses.
 */
export interface PerturbationFit {
  /**
   * Stationary covariance by variable through the requested order. Gaussian odd
   * moments vanish, so higher corrections first enter at degree four.
   */
  covariance?: number[][] | null;
  /**
   * Cubic polynomial multipliers by variable, with zero columns at order two.
   */
  cubic: number[][];
  /**
   * Nondecreasing zero-based triples indexing cubic columns. Empty at order two.
   */
  cubic_terms: number[][];
  /**
   * First-order deviations on the first baseline path, date by variable.
   */
  first: number[][];
  /**
   * Linear effect per unit scaled innovation, row-major variable by shock.
   */
  impact: number[];
  /**
   * Deterministic steady state levels.
   */
  levels: number[];
  /**
   * Stationary mean levels through the requested order. Absent for a nonstationary law.
   */
  mean?: number[] | null;
  /**
   * Highest retained total degree.
   */
  order: number;
  /**
   * Number of paired paths averaged.
   */
  paths: number;
  /**
   * Quadratic polynomial multipliers, variable by term.
   */
  quadratic: number[][];
  /**
   * Nondecreasing zero-based pairs indexing quadratic columns.
   */
  quadratic_terms: number[][];
  /**
   * Maximum normalized residual across higher-order coefficient recursions.
   */
  residual: number;
  /**
   * Average paired response in model units, date by variable starting on impact.
   */
  response: number[][];
  /**
   * Second-order constant correction by variable, including scale squared.
   */
  risk: number[];
  /**
   * Third-order slope corrections including scale squared, by variable and axis.
   * Zero at order two.
   */
  risk_slope: number[][];
  /**
   * Common innovation standard deviation.
   */
  scale: number;
  /**
   * Second-order deviations including the risk constant on the same path.
   */
  second: number[][];
  /**
   * Names of innovations following the lag axes.
   */
  shocks: string[];
  /**
   * Simulated levels on the first baseline path, date by variable.
   */
  simulation: number[][];
  /**
   * Third-order deviations on the same path, zero at order two.
   */
  third: number[][];
  /**
   * Linear lag effect, row-major variable by variable.
   */
  transition: number[];
  /**
   * Variable names in output order.
   */
  variables: string[];
}
/**
 * Perturbation order, policy, innovation scale, common path draws and response horizon.
 */
export interface PerturbationSpec {
  /**
   * Positive count of simulated dates including the impulse date.
   */
  horizon: number;
  /**
   * Additional impact innovation in standard deviations in declared shock order.
   */
  impulse: number[];
  /**
   * Initial first-order deviations in variable order. Omit for the steady state.
   */
  initial?: number[] | null;
  /**
   * Optional standard draws in flat path, date, shock order replacing generated draws.
   */
  innovations?: number[] | null;
  /**
   * Highest total Taylor degree, either two or three.
   */
  order: number;
  /**
   * Positive number of paired paths with common innovations.
   */
  paths: number;
  /**
   * Dated equations and first-order solution settings. At least one shock is required.
   */
  policy: PolicySpec;
  /**
   * Common nonnegative innovation standard deviation, default one.
   */
  scale?: number;
  /**
   * Reproducible seed for the independent PCG stream of each path.
   */
  seed: number;
}
/**
 * Transition probabilities by horizon including default.
 */
export interface PredictMigrationFit {
  /**
   * Origin quarter ordinal.
   */
  as_of: number;
  /**
   * Ordered grades including the absorbing default state last.
   */
  grades: string[];
  /**
   * Scenario used for all quarterly inputs.
   */
  scenario: string;
  /**
   * Cumulative matrices by increasing horizon, starting at one quarter.
   * In each matrix rows index original grade and columns index current grade.
   */
  transitions: number[][][];
}
/**
 * Fitted grade model and future paths with matching borrower population and default probabilities in decimal units.
 */
export interface PredictMigrationSpec {
  /**
   * Borrower-only conditional hazards with matching origin, scenario and horizon.
   */
  default_risk: PredictSurvivalFit;
  /**
   * Fitted survivor equation at the projection origin.
   */
  fit: MigrationFit;
  /**
   * Predictor names matching the training columns in order.
   */
  names: string[];
  /**
   * Nonblank scenario name shared with the default curve.
   */
  scenario: string;
  /**
   * Future exposures in training units, one row per consecutive quarter from step one.
   */
  x: number[][];
}
/**
 * Predicted levels in outcome units and evidence of the issuer effect used.
 */
export interface PredictMixedFit {
  /**
   * Conditional mean in the training outcome units.
   */
  mean: number;
  /**
   * Estimated issuer offset, absent for an unseen issuer.
   */
  offset?: number | null;
  /**
   * Sector prediction before applying the issuer adjustment.
   */
  population: number;
}
/**
 * Fitted mixed model, one predictor row in training order, issuer name and represented sector.
 */
export interface PredictMixedSpec {
  /**
   * Frozen fit, estimated before the prediction date.
   */
  fit: MixedEffectsFit;
  /**
   * Stable borrower ID. Unseen borrowers receive zero offset.
   */
  issuer: string;
  /**
   * Predictor names matching the training order.
   */
  names: string[];
  /**
   * A represented sector, matching the fitted one for known borrowers.
   */
  sector: string;
  /**
   * One row of finite predictors, in original training units.
   */
  x: number[];
}
/**
 * Predictions in response units in input order.
 */
export interface PredictPenalizedFit {
  /**
   * Predicted responses in original units and input row order.
   */
  mean: number[];
}
/**
 * Saved model, matching column names and new rows in training units. Missing cells require fitted imputation.
 */
export interface PredictPenalizedSpec {
  /**
   * Selected model produced by penalized.
   */
  model: PenaltyModel;
  /**
   * New predictor labels in exactly the training order.
   */
  names: string[];
  /**
   * New rows in original predictor units. Nulls require fitted imputation means.
   */
  x: (number | null)[][];
}
/**
 * A fitted hazard model and ordered scenario predictors in training units for each projection period.
 */
export interface PredictSurvivalSpec {
  /**
   * One-based age at the first projected interval.
   */
  entry: number;
  /**
   * Saved quarterly logit model.
   */
  fit: CompetingRisksFit;
  /**
   * Predictor labels matching the fitted order.
   */
  names: string[];
  /**
   * Nonblank label such as base or downside.
   */
  scenario: string;
  /**
   * One row per future quarter, with predictors in the fitted units.
   */
  x: number[][];
}
/**
 * Conditional means with pointwise confidence intervals for new linear design rows.
 */
export interface Prediction {
  /**
   * Two-sided coverage probability inherited from the regression.
   */
  level: number;
  /**
   * Pointwise lower bounds in response units.
   */
  lower: number[];
  /**
   * Predicted means in the units of the fitted response.
   */
  mean: number[];
  /**
   * Standard errors of the fitted means, excluding new observation noise.
   */
  std_errors: number[];
  /**
   * Pointwise upper bounds in response units.
   */
  upper: number[];
}
/**
 * IVX estimates and inference, rolling forecast errors and performance relative to the historical mean.
 */
export interface PredictiveFit {
  /**
   * Bartlett lag limit for the innovation correction, floor of the cube root of N.
   */
  bandwidth: number;
  /**
   * Full-sample IVX estimates on horizon sums of the lagged predictors. For inference only.
   */
  coefficients: number[];
  /**
   * Reason for withholding the forecast comparison.
   */
  comparison_unavailable?: string | null;
  /**
   * Corrected IVX covariance in slope order, absent for unsupported inference.
   */
  covariance?: number[][] | null;
  /**
   * Fraction of forecast signs matching the realized sign. Exact zeros match only exact zeros.
   */
  directional_accuracy: number;
  /**
   * Walk-forward OLS forecasts and historical-mean comparisons.
   */
  forecasts: PredictiveOrigin[];
  /**
   * Number of periods in each additive outcome.
   */
  horizon: number;
  /**
   * Number of complete, possibly overlapping windows in the full-sample test.
   */
  n_obs: number;
  /**
   * Predictor order for IVX slopes, covariance and direct OLS slopes.
   */
  names: string[];
  /**
   * Full-sample direct fit of forward sums on origin levels, intercept first.
   */
  ordinary: number[];
  /**
   * One minus the ratio of OLS to historical-mean squared errors, absent for a perfect or numerically unresolved benchmark.
   */
  out_of_sample_r2?: number | null;
  /**
   * Asymptotic upper-tail chi-squared probability of the joint IVX statistic.
   */
  p_value?: number | null;
  /**
   * Persistence of the IVX instrument, 1 − N^(-0.95).
   */
  rho: number;
  /**
   * IVX coefficient standard errors, absent with the covariance.
   */
  std_errors?: number[] | null;
  /**
   * Reason for withholding IVX uncertainty, if any.
   */
  unavailable?: string | null;
  /**
   * Joint Wald test of zero slopes with one degree of freedom per predictor.
   */
  wald?: number | null;
}
/**
 * One expanding-window direct regression forecast, in additive return units.
 */
export interface PredictiveOrigin {
  /**
   * Subsequently realized sum over the requested horizon.
   */
  actual: number;
  /**
   * Expanding historical mean of the same training outcomes.
   */
  benchmark: number;
  /**
   * Direct OLS prediction using only origin levels and earlier information.
   */
  forecast: number;
  /**
   * Calendar period of the last known return and current predictor snapshot.
   */
  origin: number;
  /**
   * Last period of the forward return window.
   */
  target: number;
  /**
   * Number of overlapping training outcomes fully observed by the origin.
   */
  training: number;
}
/**
 * N additive decimal returns, N+1 consecutive predictor rows, holding horizon in periods and zero-based first_forecast origin. Use log returns for multi-period growth.
 */
export interface PredictiveSpec {
  /**
   * Zero-based index of the first forecast origin, with at least names.len() + 2 complete training windows.
   */
  first_forecast: number;
  /**
   * Positive number of periods to sum, including the first return after each origin.
   */
  horizon: number;
  /**
   * Distinct predictor labels in column order. Exclude the intercept.
   */
  names: string[];
  /**
   * Consecutive period ordinals including the initial observation and final return date.
   */
  periods: number[];
  /**
   * N one-period decimal returns, observed at periods 1 through N. Use log returns for additive multi-period growth.
   */
  returns: number[];
  /**
   * One finite predictor row frozen at each period close. Row i predicts the next return.
   */
  x: number[][];
}
/**
 * One typed series and its transformation options.
 */
export interface PreparationColumn {
  /**
   * FRED code 1 through 7. Defaults to unchanged levels.
   */
  code?: number;
  /**
   * Optional nonblank variable definition.
   */
  description?: string | null;
  /**
   * Optional nonnegative HP penalty for two-sided decomposition of each regular level spell.
   */
  hp_lambda?: number | null;
  /**
   * Optional row mask. False also marks a supplied placeholder missing.
   */
  present?: boolean[] | null;
  /**
   * Optional output column name applied after selection.
   */
  rename?: string | null;
  /**
   * Original nonblank measurement unit.
   */
  unit: string;
  /**
   * Numeric or indicator cells with explicit nulls.
   */
  values: PreparationValues;
}
/**
 * Frozen sample, group and repair diagnostics, transformed cells and dated anchors.
 */
export interface PreparationFit {
  /**
   * True when every peer has the same nonempty consecutive period grid.
   */
  balanced: boolean;
  /**
   * Repaired levels, both row permutations, release audit and exact shifts.
   */
  calendar: CalendarFit;
  /**
   * Row-major matrix for finite-data estimators, absent when retained rows have nulls.
   */
  dense?: number[][] | null;
  /**
   * Per-peer membership and balance diagnostics in cohort order.
   */
  groups: PreparationGroup[];
  /**
   * Labels aligned with the selected rows.
   */
  labels: (string | null)[];
  /**
   * Transformed cells in selected row by variable order, including nulls.
   */
  matrix: (number | null)[][];
  /**
   * Chronological inversion requests by column, entity and spell.
   */
  paths: RestorationPath[];
  /**
   * Cell changes in original units.
   */
  repairs: PreparationRepair[];
  /**
   * Selected row indices kept in the requested matrix view.
   */
  retained: number[];
  /**
   * Earliest release day for each transformed cell, null for absent values.
   */
  usable: (number | null)[][];
  /**
   * Whether any repair or historical decomposition can require future periods.
   */
  uses_future: boolean;
  /**
   * Column labels, transformation losses and summary statistics.
   */
  variables: PreparedVariable[];
}
/**
 * One peer's selected observations and level summaries.
 */
export interface PreparationGroup {
  /**
   * Number of released rows.
   */
  count: number;
  /**
   * Membership key in the supplied cohort.
   */
  entity: string;
  /**
   * First observed period in the selected vintage.
   */
  first?: number | null;
  /**
   * Number of absent periods inside this peer's observed range.
   */
  gaps: number;
  /**
   * Last observed period in the selected vintage.
   */
  last?: number | null;
  /**
   * Level summaries after repairs, in output column order.
   */
  summaries: PreparationSummary[];
}
/**
 * Distribution of finite cells in a single variable or group.
 */
export interface PreparationSummary {
  /**
   * Observed cells.
   */
  count: number;
  /**
   * Largest observation.
   */
  max?: number | null;
  /**
   * Arithmetic mean or null for no observations.
   */
  mean?: number | null;
  /**
   * Median of available observations.
   */
  median?: number | null;
  /**
   * Smallest observation.
   */
  min?: number | null;
  /**
   * Absent cells, excluding absent calendar periods.
   */
  missing: number;
  /**
   * Sample standard deviation or null below two observations.
   */
  std_dev?: number | null;
}
/**
 * One consecutive non-null transformed spell with enough context to reconstruct levels.
 */
export interface RestorationPath {
  /**
   * Original levels immediately before the first transformed period, oldest first.
   */
  anchors: number[];
  /**
   * Stationarity transformation from 1 through 7.
   */
  code: number;
  /**
   * Entity for this path.
   */
  entity: string;
  /**
   * First period represented by values.
   */
  first: number;
  /**
   * Output variable name.
   */
  name: string;
  /**
   * Original level unit.
   */
  unit: string;
  /**
   * Transformed observations, optionally extended with consecutive forecasts.
   */
  values: number[];
}
/**
 * Provenance of a filled cell on the original level scale.
 */
export interface PreparationRepair {
  /**
   * Zero-based selected column index.
   */
  column: number;
  /**
   * Last donor period, even for releases published early.
   */
  last_period: number;
  /**
   * Repair rule, including factor rank if used.
   */
  method: PreparationMissing;
  /**
   * Zero-based index of the original release.
   */
  source_row: number;
  /**
   * First usable day, accounting for the row and all donor releases.
   */
  usable: number;
  /**
   * Whether the calculation used a later period within the frozen vintage.
   */
  uses_future: boolean;
  /**
   * Replacement in original units.
   */
  value: number;
}
/**
 * Output metadata and sample losses for one selected column.
 */
export interface PreparedVariable {
  /**
   * FRED transformation number.
   */
  code: number;
  /**
   * Optional historical decomposition of levels.
   */
  components?: PreparedComponents | null;
  /**
   * Variable definition.
   */
  description?: string | null;
  /**
   * Input positions unavailable after transformation, including anchor rows.
   */
  dropped: number[];
  /**
   * Input positions whose selected levels are missing before repair.
   */
  missing: number[];
  /**
   * Output name.
   */
  name: string;
  /**
   * Original name.
   */
  source: string;
  /**
   * Distribution of observable transformed entries.
   */
  summary: PreparationSummary;
  /**
   * Unit of transformed entries.
   */
  transformed_unit: string;
  /**
   * Original level unit.
   */
  unit: string;
}
/**
 * Dated two-sided level components. Shorter-than-three spells remain null.
 */
export interface PreparedComponents {
  /**
   * Cycle in original level units and selected row order.
   */
  cycle: (number | null)[];
  /**
   * User-selected HP smoothing penalty.
   */
  lambda: number;
  /**
   * Trend in original level units and selected row order.
   */
  trend: (number | null)[];
  /**
   * Latest donor release day per component estimate.
   */
  usable: (number | null)[];
}
/**
 * One observation or revision, in the original order of the column arrays.
 */
export interface PreparationRow {
  /**
   * First public release day since 1970-01-01.
   */
  available: number;
  /**
   * Exact, nonblank group key.
   */
  entity: string;
  /**
   * Stable nonblank identifier, unique across all releases.
   */
  id: string;
  /**
   * Optional nonblank human-readable observation label.
   */
  label?: string | null;
  /**
   * Common period ordinal. Consecutive periods differ by one.
   */
  period: number;
  /**
   * Fiscal period end in days since 1970-01-01.
   */
  period_end: number;
  /**
   * Revision within an entity and period, increasing by release day. Defaults to zero.
   */
  revision?: number;
}
/**
 * Labelled typed release columns, vintage, missingness and transformation controls.
 */
export interface PreparationSpec {
  /**
   * Inclusive release day cutoff since 1970-01-01.
   */
  as_of: number;
  /**
   * Source names mapped to equally long typed columns. A series uses a single entity.
   */
  columns: {
    [k: string]: PreparationColumn;
  };
  /**
   * Drop rows with any null transformed cell in the dense view only, default false.
   */
  common_sample?: boolean;
  /**
   * Inclusive period-end day cutoff since 1970-01-01.
   */
  data_cutoff: number;
  /**
   * Observations per year on a regular ordinal grid.
   */
  frequency: number;
  /**
   * Positive lag and difference distance in periods, default one.
   */
  lag?: number;
  /**
   * Positive lead distance in periods, default one.
   */
  lead?: number;
  /**
   * Within-entity repair before transformations, default keep.
   */
  missing?: PreparationMissing;
  /**
   * Last admissible period ordinal.
   */
  origin: number;
  /**
   * Frozen nonempty cohort, including peers with no eligible releases.
   */
  peers: string[];
  /**
   * Keys in original order. For a cross section use one common period and distinct entities.
   */
  rows: PreparationRow[];
  /**
   * Distinct input names in output order. Empty selects every name in lexical order.
   */
  select?: string[];
}
/**
 * Marginal estimation support and impulse estimates.
 */
export interface ProjectionEstimate {
  /**
   * Nonrejection mask in supplied candidate order for IV.
   */
  ar_accepted: boolean[];
  /**
   * Consecutive accepted grid runs without interpolation, truncated at grid endpoints.
   */
  ar_set: AndersonRubinComponent[];
  /**
   * Starting row and column in the joint covariance, absent without supported inference.
   */
  covariance_offset?: number | null;
  /**
   * Number of distinct shock dates.
   */
  dates: number;
  /**
   * Responses in label order. Empty when unavailable.
   */
  effects: number[];
  /**
   * Single-instrument first-stage robust Wald statistic when defined.
   */
  first_stage_wald?: number | null;
  /**
   * Requested lead in calendar periods.
   */
  horizon: number;
  /**
   * Excluded instruments after control and fixed-effect projection for joint GMM.
   */
  instruments: number[][];
  /**
   * Pointwise normal intervals in effect units.
   */
  pointwise: ProjectionBand[];
  /**
   * Treatment probabilities or high-state weights in retained row order.
   */
  probabilities: number[];
  /**
   * Zero-based original row numbers at the shock origins after all exclusions.
   */
  rows: number[];
  /**
   * Sandwich errors in label order. Suppressed when IV is weak.
   */
  std_errors: number[];
  /**
   * Reason for an unavailable estimate or withheld uncertainty.
   */
  unavailable?: string | null;
  /**
   * True for an unresolved or weak IV first stage under the Wald threshold of ten.
   */
  weak_instrument: boolean;
}
/**
 * A single horizon in a multi-shock projection.
 */
export interface ProjectionImpulse {
  /**
   * Delete-one bias-corrected variance shares, unconstrained and not normalized across shocks.
   */
  corrected_fevd: (number | null)[][];
  /**
   * Unadjusted R-squared of direct forecast errors on shock paths, by response and shock.
   */
  fevd: (number | null)[][];
  /**
   * Reason for each unavailable variance share, including unsupported deletions.
   */
  fevd_unavailable: (string | null)[][];
  /**
   * Response lag, starting with zero for immediate impact.
   */
  horizon: number;
  /**
   * Pointwise normal intervals conditional on the supplied or estimated shocks.
   */
  pointwise: ProjectionBand[][];
  /**
   * Responses in outcome units per unit shock, by series then shock.
   */
  response: number[][];
  /**
   * Original zero-based shock origin rows.
   */
  rows: number[];
  /**
   * Conditional HAC errors in response by shock order.
   */
  std_errors: number[][];
  /**
   * Reason for an unsupported regression. Matrices are then empty.
   */
  unavailable?: string | null;
}
/**
 * Effects per shock unit or treatment contrasts, labels, original retained rows, uncertainty, joint covariance across supported responses, grid-based Anderson–Rubin sets for IV, and reasons for unavailable horizons. Intervals use normal critical values and condition on the supplied identification assumptions.
 */
export interface ProjectionStudyFit {
  /**
   * Sandwich ordered by supported horizon then label. See each covariance offset.
   */
  covariance: number[][];
  /**
   * Excess instrument moments in the joint system.
   */
  hansen_df?: number | null;
  /**
   * Joint two-step GMM overidentifying statistic, absent for exact identification.
   */
  hansen_j?: number | null;
  /**
   * Upper-tail chi-square probability for Hansen's statistic.
   */
  hansen_p_value?: number | null;
  /**
   * Inference rule and effective truncation lag.
   */
  inference: ProjectionInference;
  /**
   * Within-horizon effect labels in coefficient order.
   */
  labels: string[];
  /**
   * One record per requested horizon, preserving unsupported leads.
   */
  responses: ProjectionEstimate[];
}
/**
 * Estimate dated local projections with horizon-specific support and joint inference.
 */
export interface ProjectionStudySpec {
  /**
   * Sum increments through the horizon inclusive, requiring a gap-free path.
   */
  cumulative: boolean;
  /**
   * Optional aligned entity codes. Absorb entity effects separately at each horizon.
   */
  entities?: number[] | null;
  /**
   * Unique nonnegative periods from the shock to the outcome, in requested order.
   */
  horizons: number[];
  /**
   * Sandwich calculation with an explicit common truncation lag.
   */
  inference: ProjectionInference;
  /**
   * Number of consecutive lags of both outcome and shock.
   */
  lags: number;
  /**
   * Two-sided normal coverage in (0,1).
   */
  level: number;
  /**
   * Shock and conditioning model.
   */
  method: ProjectionMethod;
  /**
   * Dated observations. Omit binary state. Supply the instrument only for IV.
   */
  rows: ProjectionRow[];
}
/**
 * Criterion path from rank zero through the fitted maximum.
 */
export interface QuantileFactorRank {
  /**
   * Count of strengths above the threshold.
   */
  count: number;
  /**
   * Mean unsmoothed check loss at each candidate dimension.
   */
  losses: number[];
  /**
   * IC1 to IC3 minimizing dimensions with logarithmic mean loss.
   */
  selected: number[];
  /**
   * Ordered eigenvalues of the loading cross-product divided by series count.
   */
  strengths: number[];
  /**
   * Threshold for the rank counting rule in squared panel units.
   */
  threshold: number;
}
/**
 * Results for one probability in a quantile factor panel.
 */
export interface QuantileFactorSlice {
  /**
   * Principal angle cosines of the fitted factor and PCA spaces.
   */
  canonical_correlations: number[];
  /**
   * True if the final relative change met tolerance.
   */
  converged: boolean;
  /**
   * Score standard errors conditional on the loadings, by date then factor.
   */
  factor_errors: (number[] | null)[];
  /**
   * Factor scores by date and factor, with identity sample second moment.
   */
  factors: number[][];
  /**
   * Common component plus observed-regressor effects by date and series.
   */
  fitted: number[][];
  /**
   * Loading standard errors conditional on the scores, by series then factor.
   */
  loading_errors: (number[] | null)[];
  /**
   * Series by factor. Largest absolute loading per axis has positive sign.
   */
  loadings: number[][];
  /**
   * Conditional quantile probability.
   */
  probability: number;
  /**
   * Rank diagnostics through the chosen dimension.
   */
  rank: QuantileFactorRank;
  /**
   * Common slopes, empty when no additional regressors were supplied.
   */
  slopes: number[];
  /**
   * Fraction of each score's centered variation explained by the PCA subspace.
   */
  spanning_r2: (number | null)[];
  /**
   * Conditional objective per cell at the end of every sweep.
   */
  trace: number[];
}
/**
 * Fits in probability order with normalized scores, loadings, fitted values, conditional sandwich errors, rank criteria, PCA spanning diagnostics, convergence, original crossings, optional block test and direct growth quantiles, growth at risk and expected shortfall. Nonconverged iteration limits are reported. Unordered growth forecasts without rearrangement suppress tail summaries.
 */
export interface QuantileFactorsFit {
  /**
   * Count of fitted adjacent inversions before rearrangement.
   */
  crossings: number;
  /**
   * Estimated decompositions in probability order.
   */
  fits: QuantileFactorSlice[];
  /**
   * Optional distributional prediction.
   */
  growth?: FactorGrowthFit | null;
  /**
   * Mean check losses, without smoothing, in quantile order.
   */
  losses: number[];
  /**
   * Number of training dates.
   */
  n_obs: number;
  /**
   * Series labels in panel order.
   */
  names: string[];
  /**
   * Optional paired bootstrap comparing the endpoint probabilities.
   */
  subspace?: LoadingSubspaceTest | null;
}
/**
 * Extract quantile-specific factors and forecast growth at risk.
 */
export interface QuantileFactorsSpec {
  /**
   * Positive residual kernel scale for loading uncertainty and optional convolution.
   */
  bandwidth: number;
  /**
   * Optional test comparing the first and final loading spaces.
   */
  block_test?: FactorBlockTest | null;
  /**
   * Optional fixed design by date, series and regressor, with common slopes.
   */
  covariates?: number[][][] | null;
  /**
   * Optional direct prediction of a separate growth series.
   */
  growth?: FactorGrowthSpec | null;
  /**
   * Bartlett lag count in periods below the panel length.
   */
  hac_lags: number;
  /**
   * Positive maximum sweeps per alternating fit.
   */
  iterations: number;
  /**
   * Unscaled panel. No intercept or time demeaning is implicit.
   */
  panel: FactorPanelData;
  /**
   * Strictly increasing probabilities in (0,1).
   */
  quantiles: number[];
  /**
   * Objective used in the conditional fits.
   */
  solver: FactorQuantileSolver;
  /**
   * Relative objective tolerance strictly between zero and one.
   */
  tolerance: number;
}
/**
 * Quantile-major coefficients (constant first), fitted responses, residuals, summed check losses, iteration counts, objective gap bounds and solver feasibility diagnostics. Analytic inference includes bandwidths, covariance matrices and coefficient standard errors. Pairs inference reports flattened quantile-major bootstrap summaries, including failed draws.
 */
export interface QuantileInferenceFit {
  /**
   * Probability (Hall–Sheather) or response (Powell) bandwidths, empty for pairs.
   */
  bandwidths: number[];
  /**
   * Pairs-bootstrap results flattened by probability then coefficient, absent for analytic methods.
   */
  bootstrap?: BootstrapFit | null;
  /**
   * Coefficients per probability, in design order.
   */
  coefficients: number[][];
  /**
   * Analytic covariance in coefficient order per quantile, empty for pairs.
   */
  covariance: number[][][];
  /**
   * Normalized constraint violations of the certifying primal-dual solutions.
   */
  feasibility: number[];
  /**
   * Predicted responses per probability in training order.
   */
  fitted: number[][];
  /**
   * Solver iterations per probability, zero for exact order statistics.
   */
  iterations: number[];
  /**
   * Coefficient names, constant first when included.
   */
  names: string[];
  /**
   * Absolute objective gap bounds from the primal-dual certificate, in response units.
   */
  objective_gaps: number[];
  /**
   * Summed check losses in response units.
   */
  objectives: number[];
  /**
   * Requested probabilities.
   */
  quantiles: number[];
  /**
   * Observed minus fitted responses per probability.
   */
  residuals: number[][];
  /**
   * Analytic standard errors in coefficient order per quantile, empty for pairs.
   */
  std_errors: number[][];
}
/**
 * Fit multiple linear quantiles with analytic or pairs-bootstrap inference.
 */
export interface QuantileInferenceSpec {
  /**
   * Pointwise analytic or pairs-bootstrap inference.
   */
  inference: QuantileInference;
  /**
   * Estimate a leading constant.
   */
  intercept: boolean;
  /**
   * Unique labels in predictor column order.
   */
  names: string[];
  /**
   * Strictly increasing probabilities in (0,1).
   */
  quantiles: number[];
  /**
   * Numerical method for all point estimates and resamples.
   */
  solver: QuantileSolver;
  /**
   * Finite predictors, flattened by observation, excluding the constant.
   */
  x: number[];
  /**
   * Finite response in observation order.
   */
  y: number[];
}
/**
 * Predictions in quantile order with adjacent crossing count.
 */
export interface QuantilePrediction {
  /**
   * Adjacent inversions summed over observations, excluding numerical ties.
   */
  crossings: number;
  /**
   * Responses in original units, by quantile then new observation.
   */
  predictions: number[][];
}
/**
 * Conditional quantiles, design labels and optional pairs bootstrap settings.
 */
export interface QuantileSpec {
  /**
   * Optional paired resampling of rows or entire clusters, shared across quantiles.
   */
  bootstrap?: BootstrapSpec | null;
  /**
   * Estimate a separate constant for each probability.
   */
  intercept: boolean;
  /**
   * Unique slope labels in predictor order, excluding the implicit intercept.
   */
  names: string[];
  /**
   * Strictly increasing probabilities in (0, 1). Supply 0.5 for the median.
   */
  quantiles: number[];
}
/**
 * Equation-wise quantile regressions, crossing diagnostics and one path per quantile. Forecasts are recursive plug-in paths in outcome units. Responses are indexed by horizon from zero, response and one-unit structural shock in supplied order.
 */
export interface QuantileVarFit {
  /**
   * Total training inversions across all conditional equations, excluding numerical ties.
   */
  crossings: number;
  /**
   * Conditional regressions with lagged terms followed by earlier current series.
   */
  equations: QuantileFit[];
  /**
   * Number of common fitted dates after lagging.
   */
  n_obs: number;
  /**
   * Series and structural shock order.
   */
  names: string[];
  /**
   * Reduced laws, forecasts and structural unit responses in quantile order.
   */
  paths: QuantileVarPath[];
}
/**
 * Structural shock propagation at a fixed conditional probability level.
 */
export interface QuantileVarPath {
  /**
   * Reduced coefficients by response then constant and lag-major series.
   */
  coefficients: number[][];
  /**
   * Recursive plug-in path by step then response, in original units.
   */
  forecasts: number[][];
  /**
   * Unit structural shock responses by horizon from zero, response and shock.
   */
  irf: number[];
  /**
   * Common probability for the conditional equations.
   */
  quantile: number;
}
/**
 * Fit recursive conditional quantile systems and trace structural unit shocks.
 */
export interface QuantileVarSpec {
  /**
   * Positive number of forecast periods. Responses also include impact.
   */
  horizon: number;
  /**
   * Positive common lag count for all equations.
   */
  lags: number;
  /**
   * Distinct labels defining both series and recursive shock order.
   */
  names: string[];
  /**
   * Strictly increasing probability levels between zero and one.
   */
  quantiles: number[];
  /**
   * Equally spaced observations, oldest first, then series in original units.
   */
  values: number[][];
}
/**
 * Regression-discontinuity cutoff, bandwidth and polynomial specification.
 */
export interface RdSpec {
  /**
   * Positive finite half-width of the local-linear fit, in score units.
   */
  bandwidth: number;
  /**
   * Positive finite half-width of the local-quadratic pilot, in score units.
   */
  bias_bandwidth: number;
  /**
   * Finite score at which assignment changes. Ties belong to the right side.
   */
  cutoff: number;
  /**
   * Two-sided normal interval coverage, strictly between zero and one.
   */
  level: number;
}
/**
 * Measurements on the realization, in deviations from steady state.
 */
export interface RealizationData {
  /**
   * Number of future dates for observation forecasts, zero for in-sample analysis.
   */
  horizon: number;
  /**
   * Nonnegative independent measurement variances in squared output units, one per output.
   */
  measurement_variances: number[];
  /**
   * Availability flags in measurement order, true for observed cells.
   */
  observed: boolean[];
  /**
   * Nonnegative independent innovation variances in squared input units, one per input.
   */
  shock_variances: number[];
  /**
   * Use stationary moments if true, a known zero initial state otherwise.
   */
  stationary: boolean;
  /**
   * Flat finite measurements in date-major blocks, including placeholders for missing cells.
   */
  y: number[];
}
/**
 * Reduced state realization with impulse reconstruction and optional filtered estimates.
 */
export interface RealizationFit {
  /**
   * Absolute rank threshold after enforcing the dimension-scaled roundoff floor.
   */
  cutoff: number;
  /**
   * Row-major outputs-by-inputs D acting on the current shock.
   */
  direct: number[];
  /**
   * Row-major order-by-inputs B.
   */
  impact: number[];
  /**
   * Optional likelihood and conditional inference from the shared linear-state engine.
   */
  inference?: LinearStateFit | null;
  /**
   * Shock labels in B and D column order.
   */
  inputs: string[];
  /**
   * Largest absolute response discrepancy over all dates, including any held-out tail.
   */
  max_error: number;
  /**
   * Row-major outputs-by-order C.
   */
  observation: number[];
  /**
   * Number of retained state coordinates.
   */
  order: number;
  /**
   * Observable labels in C and D row order.
   */
  outputs: string[];
  /**
   * Number of singular values above the effective threshold.
   */
  rank: number;
  /**
   * Reconstructed impact-first response matrices in the same layout as the input.
   */
  reconstructed: number[][];
  /**
   * Singular values of the unshifted block Hankel matrix in descending order.
   */
  singular_values: number[];
  /**
   * Row-major order-by-order A.
   */
  transition: number[];
}
/**
 * Block response matrices or household sensitivities, rank convention and optional observations.
 */
export interface RealizationSpec {
  /**
   * Positive number of lag blocks stacked horizontally. At least rows + columns + 1 dates required.
   */
  block_columns: number;
  /**
   * Positive number of lag blocks stacked vertically in both Hankel matrices.
   */
  block_rows: number;
  /**
   * Optional data, noise variances, initial law and forecast horizon for Gaussian inference.
   */
  inference?: RealizationData | null;
  /**
   * Optional positive target order no larger than the numerical rank.
   * Truncation must separate distinct singular values. Omit to keep the full rank.
   */
  order?: number | null;
  /**
   * Impact-first responses or full household sequence derivatives.
   */
  source: RealizationSource;
  /**
   * Relative singular-value threshold in (0,1), subject to a roundoff floor.
   */
  tolerance: number;
}
/**
 * Original and calibrated intervals in outcome units with support counts and missing-result reasons.
 */
export interface RecalibrateFit {
  /**
   * Zero-based input release indices, one per retained schedule index.
   */
  actual_rows: number[];
  /**
   * Forecast reissued at the cutoff with adjusted P10/P90 and interval bounds.
   * Its point and any submitted median are preserved.
   */
  adjusted?: ForecastPoint | null;
  /**
   * Original forecast, with any submitted quantiles and bounds unchanged.
   */
  original: ForecastPoint;
  /**
   * Zero-based input schedule indices in chronological order.
   */
  rows: number[];
  /**
   * Reason for withholding an adjusted interval.
   */
  unavailable?: string | null;
}
/**
 * A forecast archive for one model, current schedule identifier, comparable month masks and lags, window and minimum sample sizes.
 */
export interface RecalibrateSpec {
  /**
   * One-model archive including the current forecast. Set as_of to the current
   * cutoff. The release policy applies to prior errors. Omit cohort bootstrap.
   */
  archive: ForecastEvaluationSpec;
  /**
   * Required count of comparable historical errors, from two to window.
   */
  min_errors: number;
  /**
   * Current schedule ID. Its decision must follow the cutoff.
   */
  schedule_id: string;
  /**
   * One record per schedule, including the current forecast.
   */
  vintages: CalibrationVintage[];
  /**
   * Maximum number of most recent comparable, matured observations.
   */
  window: number;
}
/**
 * Minimal state system, transmission zeros, innovations, recoverability by lead and projected responses.
 */
export interface RecoveryFit {
  /**
   * State transition in reduced coordinates, flat row-major.
   */
  a: number[];
  /**
   * State loading by structural shock, flat row-major.
   */
  b: number[];
  /**
   * Measurement loading on the previous state, flat row-major.
   */
  c: number[];
  /**
   * Impact by structural shock, flat row-major.
   */
  d: number[];
  /**
   * Fractions of shock variance explained by the information set through each lead.
   */
  explained: number[][];
  /**
   * Prediction gain from current observation innovations to next state, flat row-major.
   */
  gain: number[];
  /**
   * Numerical rank of D.
   */
  impact_rank: number;
  /**
   * Steady one-step prediction error covariance of measurements, flat row-major.
   */
  innovations: number[];
  /**
   * Measurement order in C and D.
   */
  observables: string[];
  /**
   * Dimension after controllability and observability reduction.
   */
  order: number;
  /**
   * Finite-lag comparison. Absent if measurements or joint lag moments lack rank.
   */
  projection?: ResponseProjection | null;
  /**
   * Requested subsets sorted by final mean information share, then by labels.
   */
  ranking: RecoverySubset[];
  /**
   * True if the noiseless measurements alone admit a strictly stable causal left inverse.
   */
  recoverable: boolean;
  /**
   * Exact measurement responses in horizon, observable, shock order.
   */
  responses: number[];
  /**
   * Structural shock order in B and D.
   */
  shocks: string[];
  /**
   * Finite transmission-zero moduli for full-column-rank D. Absent otherwise.
   */
  zero_moduli?: number[] | null;
}
/**
 * Finite-order projection of stationary observables.
 */
export interface ResponseProjection {
  /**
   * Lag-by-input rows and outcome columns, flat row-major.
   */
  coefficients: number[];
  /**
   * Row-major residual covariance in measurement units squared.
   */
  covariance: number[];
  /**
   * Recursive Cholesky responses in horizon, observable, observable innovation order.
   */
  recursive: number[];
  /**
   * Finite-lag responses with true contemporaneous structural impacts.
   */
  responses: number[];
  /**
   * Responses minus the exact responses in horizon, observable, shock order.
   */
  truncation: number[];
}
/**
 * Subset quality at the requested information horizon.
 */
export interface RecoverySubset {
  /**
   * Share of each innovation explained by the history through the last requested lead.
   */
  explained: number[];
  /**
   * Rank of contemporaneous structural impact.
   */
  impact_rank: number;
  /**
   * Measurement labels retained in input order.
   */
  observables: string[];
  /**
   * Mean of the shock shares, descending in the ranking.
   */
  score: number;
}
/**
 * Recursive forecasts in outcome units at horizons one through the requested horizon.
 */
export interface RegimeForecast {
  /**
   * Lower equal-tail empirical quantiles of simulated levels.
   */
  lower: number[];
  /**
   * Monte Carlo conditional means, accounting for regime changes.
   */
  mean: number[];
  /**
   * Conditional path with future innovations fixed at zero.
   */
  path: number[];
  /**
   * Upper equal-tail empirical quantiles of simulated levels.
   */
  upper: number[];
}
/**
 * Recursive residual bootstrap conditional on estimated autoregression parameters.
 */
export interface RegimeForecastSpec {
  /**
   * Number of simulation paths, at least two.
   */
  draws: number;
  /**
   * One finite trigger per forecast period, in the same units as the training
   * driver. Required for external drivers and absent for self-exciting fits.
   */
  future_driver?: number[] | null;
  /**
   * Finite predictors by forecast period and then model column order,
   * excluding intercept and outcome lags. Exactly horizon times the number
   * of exogenous columns. Omit or supply an empty array without predictors.
   */
  future_x?: number[];
  /**
   * Positive number of future periods to simulate.
   */
  horizon: number;
  /**
   * Central prediction interval probability, default 0.95.
   */
  level?: number;
  /**
   * PCG seed from zero through 2^53 - 1.
   */
  seed: number;
}
/**
 * Chronological response levels, explanatory rows and autoregressive settings on a common time grid.
 */
export interface RegimeSpec {
  /**
   * Number of observed outcome lags in both equations. At most 13 slopes in total.
   */
  lags: number;
  /**
   * Unique predictor names, excluding the automatic intercept and lag terms.
   */
  names: string[];
  /**
   * Number of initial dates used to estimate all parameters, including lag history.
   * Later rows update probabilities with the fitted parameters held fixed.
   */
  train_rows: number;
  /**
   * Known predictors by date, flattened by row including the initial lag dates.
   * Supply an empty vector for an intercept-only or autoregressive equation.
   */
  x: number[];
  /**
   * Finite consecutive outcomes, oldest first, in one consistent unit.
   */
  y: number[];
}
/**
 * Extraction of productive sectors in one or more regions.
 */
export interface RegionExtraction {
  /**
   * Direction of intermediate links affected and treatment of final sales.
   */
  mode: ExtractionMode;
  /**
   * Distinct region labels after aggregation. Each must have positive output.
   */
  regions: string[];
  /**
   * Fraction removed in (0, 1]. Complete removal requires one.
   */
  share: number;
}
/**
 * Submatrices for one ordered region pair, including domestic transactions.
 */
export interface RegionalBlock {
  /**
   * Intermediate sales per unit of each supplying industry's gross output.
   */
  allocation: number[][];
  /**
   * Final sales by supplier and destination category, in table units.
   */
  demand: number[][];
  /**
   * Purchasing region for industry inputs and final consumption.
   */
  destination: string;
  /**
   * Allocation block of the global Ghosh inverse in the same axis order.
   */
  ghosh_inverse: number[][];
  /**
   * Requirements block of the global Leontief inverse, including indirect paths via other regions.
   */
  leontief_inverse: number[][];
  /**
   * Purchaser column indexes into the returned table's sectors.
   */
  purchaser_indices: number[];
  /**
   * Origin of production and supplying industries.
   */
  source: string;
  /**
   * Supplier row indexes into the returned table's sectors.
   */
  supplier_indices: number[];
  /**
   * Intermediate inputs per unit of each purchasing industry's gross output.
   */
  technical: number[][];
  /**
   * Intermediate sales by supplier and purchaser, in table units.
   */
  transactions: number[][];
  /**
   * Final-use column indexes into the returned table's uses.
   */
  use_indices: number[];
}
/**
 * Bilateral intermediate and final trade, regional blocks and sector accounts.
 */
export interface RegionalFit {
  /**
   * Global system in returned sector order, including any extraction losses.
   */
  accounts: IoFit;
  /**
   * All ordered region pairs in source-major order, with domestic blocks included.
   */
  blocks: RegionalBlock[];
  /**
   * Foreign sales of each producing region, in table monetary units.
   */
  exports: number[];
  /**
   * Final exports from each row region to each column region, zero diagonal.
   */
  final_trade: number[][];
  /**
   * Foreign purchases of each using region, in table monetary units.
   */
  imports: number[];
  /**
   * Intermediate exports from each row region to each column region, zero diagonal.
   */
  intermediate_trade: number[][];
  /**
   * Order of the trade axes and totals, from first occurrence among producers.
   */
  regions: string[];
  /**
   * Flow table after both mappings, preserving first occurrence of each distinct label pair.
   */
  table: RegionalTable;
  /**
   * Combined bilateral exports, excluding domestic sales.
   */
  trade: number[][];
}
/**
 * Regional flow axes, optional aggregation maps and hypothetical extraction.
 */
export interface RegionalSpec {
  /**
   * Optional extraction experiment on the resulting production regions.
   */
  extraction?: RegionExtraction | null;
  /**
   * Optional original industry to group label, applied once across all regions.
   * Unmapped labels remain unchanged. Unknown sources and blank targets fail.
   */
  industry_map?: {
    [k: string]: string;
  } | null;
  /**
   * Optional original region to group label, applied once to both producers and users.
   * Unmapped labels remain unchanged. Unknown sources and blank targets fail.
   */
  region_map?: {
    [k: string]: string;
  } | null;
  /**
   * Supplier rows, intermediate purchasers and destination-by-category final demand.
   */
  table: RegionalTable;
}
/**
 * Latest visible value, source ID and publication day of each requested series in one quarter.
 */
export interface ReleaseRow {
  /**
   * Publication days of the selected releases, in days since 1970-01-01.
   */
  available: (number | null)[];
  /**
   * Source IDs of the selected releases.
   */
  ids: (string | null)[];
  /**
   * Fiscal quarter ordinal being measured.
   */
  period: number;
  /**
   * Latest visible observations in the units of their series.
   */
  values: (number | null)[];
}
/**
 * Dated release archive, entity, series names, last quarter and information cutoff.
 */
export interface ReleasesAsOfSpec {
  /**
   * Inclusive information cutoff in whole days since 1970-01-01.
   */
  cutoff: number;
  /**
   * Entity to select, matched exactly.
   */
  entity: string;
  /**
   * Inclusive last fiscal quarter ordinal.
   */
  last: number;
  /**
   * Distinct nonblank series names in output column order.
   */
  names: string[];
  /**
   * Unsorted releases of any entity and series. Every row is validated.
   */
  releases: Release[];
}
/**
 * Named post-estimation diagnostics, coefficient and prediction tables, CSV, text, HTML and LaTeX.
 */
export interface ReportFit {
  /**
   * Akaike criterion counting all fitted likelihood parameters.
   */
  aic?: number | null;
  /**
   * Schwarz criterion counting all fitted likelihood parameters.
   */
  bic?: number | null;
  /**
   * Meaning of supported coefficient intervals.
   */
  coefficient_band: ReportBand;
  /**
   * Equation-major coefficient rows in the requested term order.
   */
  coefficients: ReportedCoefficient[];
  /**
   * Coefficient critical quantile applied to the uncertainty scale.
   */
  critical?: number | null;
  /**
   * Full-precision coefficient data with a CSV header. Missing numbers are empty fields.
   */
  csv: string;
  /**
   * Numerical design rank cutoff if stored.
   */
  cutoff?: number | null;
  /**
   * Flat retained regression design including any explicit constant,
   * omitting absorbed effects and using observed treatment for IV.
   */
  design?: number[] | null;
  /**
   * Original equation order.
   */
  equations: string[];
  /**
   * Flat model predictions on the retained data, including any absorbed effects.
   */
  fitted?: number[] | null;
  /**
   * Number of forecast periods, zero for cross-sectional models.
   */
  horizon: number;
  /**
   * Escaped HTML tables.
   */
  html: string;
  /**
   * Escaped LaTeX tables using standard tabular environments.
   */
  latex: string;
  /**
   * Resolved two-sided coverage probability.
   */
  level: number;
  /**
   * Optional call-local diagnostic messages.
   */
  log: string[];
  /**
   * Maximized or conditional log likelihood, absent when unsupported or degenerate.
   */
  log_likelihood?: number | null;
  /**
   * Fitted estimator family.
   */
  model: string;
  /**
   * Retained observations, after initial lags for VAR.
   */
  n_obs: number;
  /**
   * Same-sample intercept-only likelihood, or zero-mean null without an intercept.
   */
  null_log_likelihood?: number | null;
  /**
   * Meaning of supported out-of-sample intervals.
   */
  prediction_band: ReportBand;
  /**
   * Full-precision prediction data with a CSV header.
   */
  prediction_csv: string;
  /**
   * Step-major out-of-sample rows, empty when no predictions were requested.
   */
  predictions: ReportedPrediction[];
  /**
   * Ordinary or analytically weighted R², including absorbed effects for panel regressions.
   */
  r_squared?: number | null;
  /**
   * Full design rank per equation if identified.
   */
  rank?: number | null;
  /**
   * Reference t degrees of freedom for coefficient inference, absent for normal reference.
   */
  reference_df?: number | null;
  /**
   * Replication summary if requested.
   */
  replication?: string | null;
  /**
   * Residual degrees of freedom per equation, where defined.
   */
  residual_df?: number | null;
  /**
   * Observed minus fitted, in original units.
   */
  residuals?: number[] | null;
  /**
   * Flat retained outcomes in original units.
   */
  response?: number[] | null;
  /**
   * Original zero-based retained row indices, if supplied by the estimator.
   */
  rows: number[];
  /**
   * True for Bonferroni simultaneous coverage within each table.
   */
  simultaneous: boolean;
  /**
   * Largest absolute autoregressive companion root.
   */
  spectral_radius?: number | null;
  /**
   * Coefficient and design column order after the requested permutation.
   */
  terms: string[];
  /**
   * Rounded plain-text summary.
   */
  text: string;
  /**
   * Diagnostics, undefined statistics and model-specific limitations.
   */
  warnings: string[];
  /**
   * Explicit analytic weights, absent for unweighted fits.
   */
  weights?: number[] | null;
}
/**
 * One coefficient in a long-form equation table.
 */
export interface ReportedCoefficient {
  /**
   * Response variable in original model order.
   */
  equation: string;
  /**
   * Original coefficient in fitted units.
   */
  estimate: number;
  /**
   * Lower confidence or credible endpoint in coefficient units.
   */
  lower?: number | null;
  /**
   * Two-sided marginal probability for the zero null, when defined.
   */
  p_value?: number | null;
  /**
   * Signed zero-null t or z statistic, absent for Bayesian inference.
   */
  statistic?: number | null;
  /**
   * Sampling standard error or posterior standard deviation when available.
   */
  std_error?: number | null;
  /**
   * Regressor label, including the lag for a dynamic term.
   */
  term: string;
  /**
   * Upper endpoint, absent with the lower endpoint.
   */
  upper?: number | null;
}
/**
 * One out-of-sample conditional mean or forecast.
 */
export interface ReportedPrediction {
  /**
   * Response equation in original model order.
   */
  equation: string;
  /**
   * Prediction in response units, absent outside the verified predictive mean range.
   */
  estimate?: number | null;
  /**
   * Lower endpoint, if supported.
   */
  lower?: number | null;
  /**
   * Sampling error of the fitted mean or innovation forecast error standard deviation.
   */
  std_error?: number | null;
  /**
   * One-based predictor row or forecast step.
   */
  step: number;
  /**
   * Upper endpoint, if supported.
   */
  upper?: number | null;
}
/**
 * Data and controls for a regression with seasonal ARIMA errors.
 */
export interface SarimaSpec {
  /**
   * Selection criterion on a common sample.
   */
  criterion: SarimaCriterion;
  /**
   * If present, interpret shared d and seasonal_d as maxima. Choose D by
   * the joint HEGY seasonal test, then d by level KPSS. A zero maximum
   * skips its test. Omit to estimate the supplied differences exactly.
   */
  differencing?: SarimaDifferencing | null;
  /**
   * Optional fixed point for one order, otherwise estimate parameters.
   */
  fixed?: SarimaFixed | null;
  /**
   * Level regressor rows for each horizon, empty if there are no regressors.
   */
  future_x?: number[][];
  /**
   * Positive number of future periods in levels.
   */
  horizon: number;
  /**
   * Pointwise prediction coverage strictly between zero and one.
   */
  level: number;
  /**
   * Initial state and likelihood convention.
   */
  method: SarimaMethod;
  /**
   * Nonempty list sharing both differencing orders. Ties retain request order.
   */
  orders: SarimaOrder[];
  /**
   * Integer observations per season, at least two for seasonal factors or differences.
   */
  period: number;
  /**
   * Candidate traversal strategy.
   */
  search: SarimaSearch;
  /**
   * Meaning of the reported constant.
   */
  term: SarimaTerm;
  /**
   * Optional rectangular level regressors with one row per y.
   */
  x?: number[][];
  /**
   * Consecutive finite levels, oldest first.
   */
  y: number[];
}
/**
 * Sequential differencing before candidate ARMA fits. Tests use a 5% size.
 */
export interface SarimaDifferencing {
  /**
   * Largest Bartlett lag for each ordinary KPSS test. Zero uses sample variance.
   */
  bandwidth: number;
  /**
   * PCG stream-zero seed for HEGY. Unused without seasonal testing.
   */
  seed: number;
  /**
   * HEGY Gaussian null draws, at least 19. Unused without seasonal testing.
   */
  simulations: number;
}
/**
 * Presentation, logging and inference controls. Omitted settings inherit the outer choice.
 */
export interface ReportOptions {
  /**
   * Presentation decimals from zero through 15, default four. CSV always retains precision.
   */
  digits?: number | null;
  /**
   * Two-sided probability in (0,1). Defaults to the supplied level for linear,
   * IV, fixed effects, bootstrap and SARIMA fits, 0.90 for other micro models,
   * 0.80 for Bayesian VAR and 0.68 otherwise.
   */
  level?: number | null;
  /**
   * Attach a diagnostic log to this result only, default false.
   */
  log?: boolean | null;
  /**
   * Include model and estimation details in the presentation, default false.
   */
  replication?: boolean | null;
  /**
   * Bonferroni coverage across coefficients and separately across predictions.
   * Defaults to pointwise intervals.
   */
  simultaneous?: boolean | null;
  /**
   * Permutation of every coefficient label, shared across equations.
   */
  terms?: string[] | null;
}
/**
 * Model-specific fit or estimation inputs, optional prediction rows or forecast origin and local reporting settings.
 */
export interface ReportSpec {
  /**
   * Checked model-specific fit and additional inputs.
   */
  model: ReportModel;
  /**
   * Base settings, which may be reused across calls.
   */
  options?: ReportOptions | null;
  /**
   * Call-local overrides. Unspecified properties retain the base settings.
   */
  scope?: ReportOptions | null;
}
/**
 * Named statistics, rejection tails, fitted levels slopes and residuals, candidate break profiles and selected rows. Probabilities use the supplied bootstrap or a supported reference law and are absent for uncalibrated statistics. Hansen and Park test stability under cointegration.
 */
export interface ResidualCointFit {
  /**
   * Seed and settings when a bootstrap was run.
   */
  bootstrap?: CointBootstrap | null;
  /**
   * First row of the selected new regime for each minimized statistic.
   */
  break_rows: number[];
  /**
   * Distribution or simulation rule used to compute probabilities.
   */
  calibration: string;
  /**
   * True for statistics rejecting in the left tail.
   */
  lower_tail: boolean[];
  /**
   * Ordered statistics in the selected diagnostic.
   */
  names: string[];
  /**
   * Tail probabilities when calibrated. Absent entries have no supplied reference distribution.
   */
  p_values: (number | null)[];
  /**
   * Increasing candidate splits. Empty outside a shift search.
   */
  profile: CointBreak[];
  /**
   * Fitted residuals. For shift tests the selected ADF split determines the fit.
   */
  residuals: number[];
  /**
   * Fitted coefficients on levels, before any break in a shift model.
   */
  slopes: number[];
  /**
   * Raw test statistics, minimized across breaks for Gregory–Hansen.
   */
  statistics: number[];
}
/**
 * Test a levels relationship using residuals, an unknown regime shift or parameter stability.
 */
export interface ResidualCointSpec {
  /**
   * Nonnegative kernel bandwidth, below the number of retained changes.
   */
  bandwidth: number;
  /**
   * Optional block calibration under no cointegration, or stable residuals for Hansen.
   */
  bootstrap?: CointBootstrap | null;
  /**
   * Matched integrated levels, oldest first.
   */
  data: CointData;
  /**
   * HAC kernel for the Z, P and FMOLS corrections.
   */
  kernel: HacKernel;
  /**
   * Number of lagged residual changes for ADF statistics, zero for the other tests.
   */
  lags: number;
  /**
   * Deterministic terms. With Gregory–Hansen specify constant and select the trend via shift.
   */
  regression: AdfRegression;
  /**
   * Diagnostic and any break or polynomial specification.
   */
  test: CointDiagnostic;
}
/**
 * Coefficients in design order (constant first), scale in response units, fitted responses, residuals, final weights, refinement counts, covariance and standard errors. Sandwich errors assume independent observations with conditionally symmetric errors and a regular score derivative.
 */
export interface ResistantFit {
  /**
   * Fitted coefficients in the original units.
   */
  coefficients: number[];
  /**
   * Empirical score covariance sandwich in coefficient order.
   */
  covariance: number[][];
  /**
   * Estimated responses in training order.
   */
  fitted: number[];
  /**
   * Number of full refinement updates, including both S and M for MM.
   */
  iterations: number;
  /**
   * Number of observations in the original sample.
   */
  n_obs: number;
  /**
   * Coefficient labels, constant first when included.
   */
  names: string[];
  /**
   * Observed minus fitted responses.
   */
  residuals: number[];
  /**
   * Robust residual scale in response units.
   */
  scale: number;
  /**
   * Square roots of the covariance diagonal.
   */
  std_errors: number[];
  /**
   * Elemental starts surviving the two preliminary S refinements, zero for M.
   */
  usable_starts: number;
  /**
   * Final IRLS weights in `[0,1]`, zero for rejected points.
   */
  weights: number[];
}
/**
 * Fit robust regression with empirical score sandwich uncertainty.
 */
export interface ResistantSpec {
  /**
   * Include a leading constant.
   */
  intercept: boolean;
  /**
   * Positive iteration limit for each full refinement.
   */
  max_iterations: number;
  /**
   * Score, scale rule and initialization controls.
   */
  method: ResistantMethod;
  /**
   * Unique labels in slope order.
   */
  names: string[];
  /**
   * Relative change threshold in (0,1) for fitted values and scale.
   */
  tolerance: number;
  /**
   * Finite row-major slopes, excluding the implicit constant.
   */
  x: number[];
  /**
   * Finite responses in observation order.
   */
  y: number[];
}
/**
 * Reconstructed levels by variable, entity and period.
 */
export interface RestorationFit {
  /**
   * Reconstructed paths in request order.
   */
  paths: RestoredPath[];
}
/**
 * Original-scale observations covering the transformed portion of a path.
 */
export interface RestoredPath {
  /**
   * Entity for this path.
   */
  entity: string;
  /**
   * Inverted levels excluding input anchors.
   */
  levels: number[];
  /**
   * Output variable name.
   */
  name: string;
  /**
   * Consecutive periods in input order.
   */
  periods: number[];
  /**
   * Original level unit.
   */
  unit: string;
}
/**
 * Consecutive transformed paths with original-unit anchors and period labels.
 */
export interface RestorationSpec {
  /**
   * Nonempty list of paths. A variable's dates cannot overlap within an entity.
   */
  paths: RestorationPath[];
}
/**
 * Stationarity evidence, shock decay, deviation from equilibrium and stability diagnostics.
 */
export interface ReversionReport {
  /**
   * Unit-root test including finite-sample cutoffs.
   */
  adf: AdfTest;
  /**
   * Whether CUSUM rejects stability at the specified significance level.
   */
  break_detected?: boolean | null;
  /**
   * Last observed spread in the original units.
   */
  current: number;
  /**
   * OLS residual CUSUM for the stable AR(1) with an intercept.
   */
  cusum?: CusumTest | null;
  /**
   * Joint reading of ADF and KPSS at the selected cutoffs.
   */
  evidence: StationarityEvidence;
  /**
   * Half-life uncertainty in observation periods for stable, fixed-mean fits.
   */
  half_life_interval?: HalfLifeInterval | null;
  /**
   * Increment scaling on the original levels.
   */
  hurst: HurstFit;
  /**
   * Stationarity test with the corresponding deterministic terms.
   */
  kpss: KpssTest;
  /**
   * Common coverage of the interval and test cutoffs.
   */
  level: number;
  /**
   * Number of input levels, before lags.
   */
  n_obs: number;
  /**
   * Conditional AR(1) fit, omitted for trend stationarity.
   */
  reversion?: MeanReversion | null;
  /**
   * Fitted stationary standard deviation in spread units, when defined.
   */
  stationary_std?: number | null;
  /**
   * Reason that fixed-mean diagnostics are unavailable, if applicable.
   */
  unavailable?: string | null;
  /**
   * Random-walk diagnostics at the requested holding periods.
   */
  variance_ratio: VarianceRatioTest;
  /**
   * Last deviation from fitted equilibrium in stationary standard deviations.
   */
  z_score?: number | null;
}
/**
 * Jointly reported variance ratios with multiplicity correction.
 */
export interface VarianceRatioTest {
  /**
   * Number of original levels, one more than the number of increments.
   */
  n_obs: number;
  /**
   * Results in the supplied horizon order.
   */
  tests: VarianceRatio[];
}
/**
 * One overlapping variance ratio and its random-walk test.
 */
export interface VarianceRatio {
  /**
   * Holm-adjusted probability over the requested horizons.
   */
  adjusted_p_value: number;
  /**
   * Number of periods per overlapping difference.
   */
  horizon: number;
  /**
   * Unadjusted two-sided asymptotic normal probability.
   */
  p_value: number;
  /**
   * Debiased horizon variance divided by horizon times one-period variance.
   */
  ratio: number;
  /**
   * Signed heteroskedasticity-robust normal statistic against a ratio of one.
   */
  statistic: number;
}
/**
 * Lag choices, variance-ratio horizons and interval settings for a spread.
 */
export interface ReversionSpec {
  /**
   * Largest autocovariance lag in the KPSS long-run variance estimate.
   */
  bandwidth: number;
  /**
   * Holding periods at which to test variance ratios, each at least two.
   */
  horizons: number[];
  /**
   * Seed, draw count and common coverage level (0.90, 0.95 or 0.99).
   * The coverage sets the rejection thresholds even in trend mode.
   */
  interval: HalfLifeSpec;
  /**
   * Lagged changes in the ADF regression. Zero gives ordinary Dickey–Fuller.
   */
  lags: number;
  /**
   * Largest increment lag in periods for Hurst estimation, at least two.
   */
  max_lag: number;
  /**
   * Constant or linear trend. Both stationarity tests use this same choice.
   */
  regression: AdfRegression;
}
/**
 * Row-major limiting prior and filtered covariances, filtered and one-step prediction gains, innovation covariance, iteration count, relative residual and closed-loop spectral radius. Failure to converge or stabilize is an error.
 */
export interface RiccatiFit {
  /**
   * Row-major k × k same-date posterior covariance in squared state units.
   */
  filtered_covariance: number[];
  /**
   * Row-major k × m response of the current filtered state to innovations.
   */
  gain: number[];
  /**
   * Condition number of the innovation correlation matrix in spectral norm.
   */
  innovation_condition: number;
  /**
   * Row-major m × m covariance of the current measurement residual.
   */
  innovation_covariance: number[];
  /**
   * Number of Riccati map evaluations.
   */
  iterations: number;
  /**
   * Row-major k × k steady prediction covariance in squared state units.
   */
  predicted_covariance: number[];
  /**
   * Row-major k × m innovation adjustment for the next predicted state.
   */
  prediction_gain: number[];
  /**
   * Adjustment added to each measurement variance.
   */
  regularization: number;
  /**
   * Maximum absolute residual after scaling each axis by the larger
   * standard deviation from the covariance and its image.
   */
  residual: number;
  /**
   * Spectral radius of transition minus prediction gain times observation loading.
   */
  spectral_radius: number;
}
/**
 * Solve the discrete steady-state prediction covariance with a stability check.
 */
export interface RiccatiSpec {
  /**
   * Optional row-major state by measurement covariance between shocks
   * driving the next transition and the current measurement.
   */
  cross?: number[] | null;
  /**
   * Positive bound on Riccati evaluations including the final check.
   */
  max_iterations: number;
  /**
   * Nonnegative variance added to each measurement diagonal.
   */
  regularization: number;
  /**
   * The initial covariance starts iteration. Means, offsets and horizon
   * have no effect. Use all measurement rows on every date.
   */
  system: KalmanSpec;
  /**
   * Positive maximum relative fixed-point residual, strictly below one.
   */
  tolerance: number;
}
/**
 * One archived forecast issued before the target observation.
 */
export interface RiskForecast {
  /**
   * Signed lower-tail expectation at or below VaR. Supply for all
   * forecasts or omit throughout to evaluate VaR alone.
   */
  es?: number | null;
  /**
   * Period when forecasts were frozen, strictly before `period`.
   */
  issued: number;
  /**
   * Period ordinal of the realized return or P&L.
   */
  period: number;
  /**
   * Signed lower quantile in the same units as the observations.
   */
  var: number;
}
/**
 * Observation periods, forecast source, estimation window and risk confidence.
 */
export interface RiskReplaySpec {
  /**
   * Maximum Bartlett lag for the joint VaR and ES test. Defaults to zero.
   */
  bandwidth?: number;
  /**
   * Common confidence in (0.5, 1) for all forecasts.
   */
  confidence: number;
  /**
   * Grow the initial training set after each observation. False (default)
   * rolls a fixed window. External forecasts require false.
   */
  expanding?: boolean;
  /**
   * Method used for all scheduled forecasts.
   */
  model: RiskModel;
  /**
   * Consecutive period ordinals, oldest first, one per realization.
   */
  periods: number[];
  /**
   * Initial training size. At least one observation for historical estimates,
   * twelve for GARCH and zero or more for an external evaluation warm-up.
   */
  window: number;
}
/**
 * Huber regression design, iteration controls and optional pairs bootstrap settings.
 */
export interface RobustSpec {
  /**
   * Resample rows or whole clusters for coefficient uncertainty. Omit for estimates alone.
   */
  bootstrap?: BootstrapSpec | null;
  /**
   * Estimate a constant before the slopes.
   */
  intercept: boolean;
  /**
   * Positive limit on reweighted solves after initialization. Defaults to 100.
   */
  max_iterations?: number;
  /**
   * Unique nonblank predictor labels in column order, excluding any implicit intercept.
   */
  names: string[];
  /**
   * Tolerance in (0, 1) for fitted values and scale relative to the previous scale. Defaults to 1e-8.
   */
  tolerance?: number;
  /**
   * Positive clipping threshold in residual scale units. Defaults to 1.345.
   */
  tuning?: number;
}
/**
 * Moving regression window, period codes and covariance options.
 */
export interface RollingSpec {
  /**
   * HAC bandwidth below the window length. Positive b sets scale b + 1.
   */
  bandwidth: number;
  /**
   * Add a leading constant when true.
   */
  intercept: boolean;
  /**
   * Symmetric HAC kernel for the coefficient influence scores.
   */
  kernel: HacKernel;
  /**
   * Pointwise two-sided coverage probability between zero and one.
   */
  level: number;
  /**
   * Unique nonblank predictor labels in matrix column order.
   */
  names: string[];
  /**
   * Strictly increasing ordinals, or consecutive zero-based dates if omitted.
   */
  periods?: number[] | null;
  /**
   * Observations per window, strictly greater than the estimated coefficient count.
   */
  window: number;
}
/**
 * Test level or trend stationarity, ordinary and seasonal unit roots, or roots with unknown breaks using reproducible finite-sample simulation.
 */
export interface RootSpec {
  /**
   * Largest Bartlett lag in periods, required only for PP and KPSS variants.
   */
  bandwidth?: number | null;
  /**
   * Number of unknown breaks, required only for minimum LM and limited to two.
   */
  breaks?: number | null;
  /**
   * Fixed positive integer cycles per sample below the Nyquist frequency for Fourier tests.
   */
  frequency?: number | null;
  /**
   * Optional information criterion. Omit for a fixed lag order.
   */
  lag_search?: RootLagSearch | null;
  /**
   * Fixed augmentation order or largest candidate when searching. Zero for PP and KPSS.
   */
  lags: number;
  /**
   * Marginal rejection probability strictly between zero and one.
   */
  level: number;
  /**
   * Alternative to frequency. Search integer frequencies one through this limit by RSS.
   */
  max_frequency?: number | null;
  /**
   * Test family defining the null process, statistics and permitted options.
   */
  method: RootMethod;
  /**
   * Consecutive signed period codes in row order. Defaults to zero-based row indices.
   */
  periods?: number[] | null;
  /**
   * None, intercept or intercept and time trend, subject to the family's restrictions.
   */
  regression: AdfRegression;
  /**
   * HEGY cycle length in observations, from two through twelve.
   */
  season?: number | null;
  /**
   * Include season-specific intercepts in HEGY. Defaults to false.
   */
  seasonal_dummies?: boolean | null;
  /**
   * Unsigned PCG seed for the independent innovation sequence.
   */
  seed: number;
  /**
   * Type of change at each unknown break, required only for positive break counts.
   */
  shift?: RootShift | null;
  /**
   * Number of independent Gaussian null samples replaying the complete specification.
   */
  simulations: number;
  /**
   * Minimum segment length as a positive sample fraction. Defaults to 0.15 for break scans.
   */
  trim?: number | null;
  /**
   * Finite levels in common units, oldest observation first.
   */
  y: number[];
}
/**
 * Reproducible chain metadata, including attempts discarded during burn-in or thinning.
 */
export interface SamplingChain {
  /**
   * Zero-based chain identifier.
   */
  id: number;
  /**
   * Total transitions including burn-in.
   */
  iterations: number;
  /**
   * Rejected single-site volatility moves.
   */
  local_rejections: number;
  /**
   * Rejected parameter proposals in parameter order. Fixed parameters have none.
   */
  parameter_rejections: number[];
  /**
   * Failed latent-path Metropolis proposals. Exact Gaussian smoothers always return zero.
   */
  path_rejections: number;
  /**
   * Retained iterations.
   */
  retained: number;
  /**
   * Rejected Student scale updates under leverage.
   */
  scale_rejections: number;
  /**
   * Path index passed to Core’s PCG64 stream mixer. Forecasts use odd indices.
   */
  stream: number;
}
/**
 * Coefficient labels, estimates, covariance and standard errors in original units, counts by increasing cluster intersection mask and number of clipped eigenvalues.
 */
export interface SandwichFit {
  /**
   * Number of strictly negative eigenvalues replaced by zero.
   */
  clipped: number;
  /**
   * Intersection counts in ascending nonzero subset mask order, dimension zero in the low bit.
   */
  clusters: number[];
  /**
   * Least-squares estimates in original units.
   */
  coefficients: number[];
  /**
   * Covariance after any requested projection.
   */
  covariance: number[][];
  /**
   * Coefficient order on both covariance axes.
   */
  names: string[];
  /**
   * Standard errors in coefficient units.
   */
  std_errors: number[];
}
/**
 * Estimate multiway cluster or Conley spatial and space-time covariance for least squares.
 */
export interface SandwichSpec {
  /**
   * Apply CR1 separately to each cluster intersection. Unavailable for spatial HAC.
   */
  adjust?: boolean;
  /**
   * Spatial rule. Omit to cluster on all supplied grouping dimensions.
   */
  conley?: Conley | null;
  /**
   * Clip negative eigenvalues to zero before inference. Otherwise reject indefinite estimates.
   */
  project?: boolean;
  /**
   * Ordinary or weighted design, with grouping labels for multiway clustering only.
   */
  regression: CustomCovarianceSpec;
}
/**
 * Regressors derived from the Gregorian calendar for flow series.
 */
export interface SeasonalCalendar {
  /**
   * Number of days immediately preceding Easter Sunday, from one through 25.
   */
  easter_days?: number | null;
  /**
   * Include February day count less 28.25 in the period containing February.
   */
  leap_year: boolean;
  /**
   * Monday through Saturday counts minus the Sunday count, in weekday order.
   */
  trading_days: boolean;
}
/**
 * Iterative conditional innovation screening with a full refit after each inclusion.
 */
export interface SeasonalDetection {
  /**
   * Retention in (0,1) for the temporary-change candidates.
   */
  decay: number;
  /**
   * Maximum number of newly selected intervention dates.
   */
  limit: number;
  /**
   * Minimum absolute standardized innovation score, strictly positive.
   */
  threshold: number;
}
/**
 * Recombine aligned trend, seasonal, irregular and optional calendar components.
 */
export interface SeasonalReconstructionSpec {
  /**
   * Optional calendar adjustment, default zero for addition and one for multiplication.
   */
  calendar?: number[] | null;
  /**
   * Irregular component in level units or as a positive factor.
   */
  irregular: number[];
  /**
   * Addition in observed units or multiplication by positive factors.
   */
  scale: SeasonalScale;
  /**
   * Periodic component in level units or as a positive factor.
   */
  seasonal: number[];
  /**
   * Nonempty trend levels in chronological order.
   */
  trend: number[];
}
/**
 * Adjust a complete monthly or quarterly series using regression with SARIMA errors and X-11 moving averages or canonical SEATS extraction.
 */
export interface SeasonalSpec {
  /**
   * Optional calendar columns before any intervention regressors.
   */
  calendar?: SeasonalCalendar | null;
  /**
   * Information criterion minimized across candidate orders.
   */
  criterion: SarimaCriterion;
  /**
   * Optional automatic intervention search after transformation selection.
   */
  detect?: SeasonalDetection | null;
  /**
   * Optional HEGY and KPSS selection. Candidate differences then specify
   * upper bounds. Incompatible with fixed parameters.
   */
  differencing?: SarimaDifferencing | null;
  /**
   * Conditional, exact or conditional-start Gaussian estimation.
   */
  estimation: SarimaMethod;
  /**
   * Optional fixed model for one order and explicit transformation without detection.
   */
  fixed?: SarimaFixed | null;
  /**
   * Number of chronological forecasts and backcasts, at least one.
   */
  horizon: number;
  /**
   * Events in coefficient order, with unique in-sample dates.
   */
  interventions: SeasonalIntervention[];
  /**
   * Requested decomposition. An unsuccessful extraction reports a diagnostic.
   */
  method: SeasonalMethod;
  /**
   * Explicit candidates. An empty list compares the four airline submodels with
   * ordinary and seasonal differencing and zero or one MA lag in each factor.
   */
  orders: SarimaOrder[];
  /**
   * Observations per Gregorian year, either four or twelve.
   */
  period: number;
  /**
   * Also estimate on the prefix ending one year earlier, requiring five years.
   */
  revise: boolean;
  /**
   * Grid search or stepwise search from the first candidate.
   */
  search: SarimaSearch;
  /**
   * One-based quarter or month of the first observation.
   */
  start_period: number;
  /**
   * Gregorian year of the first observation.
   */
  start_year: number;
  /**
   * SARIMA constant convention on transformed data.
   */
  term: SarimaTerm;
  /**
   * Transformation of original levels before fitting.
   */
  transform: SeasonalTransform;
  /**
   * Optional X-11 controls. Omission uses symmetric 3×5 and Henderson
   * 5 quarterly or 13 monthly with no irregular downweighting.
   */
  x11?: X11Spec | null;
  /**
   * At least four years of finite consecutive levels in observation units.
   */
  y: number[];
}
/**
 * Seasonal and trend filters, endpoint treatment and irregular weighting.
 */
export interface X11Spec {
  /**
   * Use asymmetric Musgrave endpoint weights on observed data. Otherwise
   * complete the symmetric filters with regression-based predictions.
   */
  asymmetric: boolean;
  /**
   * Second span in the final 3×k seasonal average, 3, 5 or 9.
   * Omit to select using moving seasonality ratios.
   */
  seasonal_span?: number | null;
  /**
   * Lower and upper irregular standard deviation limits, positive and
   * strictly increasing. Omit to skip extreme-value weighting.
   *
   * @minItems 2
   * @maxItems 2
   */
  sigma?: [number, number] | null;
  /**
   * Final Henderson length, 5 or 7 quarterly and 9, 13 or 23 monthly.
   * Omit to select from irregular-to-trend movements.
   */
  trend_span?: number | null;
}
/**
 * Candidate names and stationary bootstrap settings for a benchmark comparison.
 */
export interface SelectionSpec {
  /**
   * Mean geometric block length in periods, from one to the number of observations.
   */
  block_length: number;
  /**
   * Distinct nonblank candidate names, in loss-column order.
   */
  names: string[];
  /**
   * Number of joint stationary-bootstrap samples. Minimum two, default 999.
   */
  replications?: number;
  /**
   * Reproducible seed for the row-index stream shared by all candidates.
   */
  seed: number;
}
/**
 * Loss differentials and a joint test of benchmark outperformance.
 */
export interface SelectionTest {
  /**
   * Mean benchmark loss minus each model's loss in input order. Positive favours the model.
   */
  differences: number[];
  /**
   * Matched consecutive observations per candidate.
   */
  n_obs: number;
  /**
   * Global upper-tail probability with a plus-one correction and ties included.
   */
  p_value: number;
  /**
   * True for candidates centred at zero under the bootstrap null, in input order.
   */
  recentered: boolean[];
  /**
   * Candidate labels, seed, expected block length and bootstrap count.
   */
  spec: SelectionSpec;
  /**
   * White's maximum mean difference times √N or Hansen's nonnegative maximum t statistic.
   */
  statistic: number;
  /**
   * Stationary-bootstrap standard errors of the mean differences for SPA, absent for White.
   */
  std_errors?: number[] | null;
}
/**
 * Impact matrix by variable and shock, centered structural shocks by date and component, whitening and unmixing matrices, criterion, method-specific inference and diagnostics for each start. Signs and permutations are conventional. Reject singular innovations and fits without a converged start.
 */
export interface SeparationFit {
  /**
   * Likelihood coefficients in optimizer coordinates, aligned with parameter names.
   */
  coefficients: number[];
  /**
   * Sampling covariance in likelihood parameter order, absent outside likelihood estimation.
   */
  covariance?: number[][] | null;
  /**
   * Likelihood covariance estimator when applicable. GMM uses its own sandwich.
   */
  covariance_method?: SeparationCovariance | null;
  /**
   * Full stage-eight moment fit including weight, sandwich and efficient Hansen test if applicable.
   */
  gmm?: MomentFit | null;
  /**
   * Contemporaneous effects in original units, variable by structural shock.
   */
  impact: number[][];
  /**
   * Sample means subtracted from the innovations.
   */
  means: number[];
  /**
   * Fitted method including any estimated marginal shapes.
   */
  method: SeparationMethod;
  /**
   * Highest moment order for GMM and cumulant methods.
   */
  moment_order?: number | null;
  /**
   * Number of input observations.
   */
  n_obs: number;
  /**
   * Variable labels in input order.
   */
  names: string[];
  /**
   * Negative summed log density, GMM criterion, squared off-diagonal loss,
   * negative squared excess-kurtosis sum for FastICA or independence discrepancy.
   */
  objective: number;
  /**
   * Likelihood parameter labels, shock-major whitened linear forms then transformed shapes.
   */
  parameters: string[];
  /**
   * Selected zero-based start, first in case of equal objective.
   */
  selected: number;
  /**
   * Fitted independent components in date by structural shock order.
   */
  shocks: number[][];
  /**
   * Diagnostics for all initial rotations.
   */
  starts: SeparationStart[];
  /**
   * Inverse impact mapping in shock by reduced-form variable order.
   */
  unmixing: number[][];
  /**
   * Pooled inverse Cholesky transform by whitened coordinate and reduced-form variable.
   */
  whitening: number[][];
}
/**
 * Outcome of one independent deterministic initialization.
 */
export interface SeparationStart {
  /**
   * True only when both estimation and requested inference succeeded.
   */
  converged: boolean;
  /**
   * Failure description when this start was discarded.
   */
  error?: string | null;
  /**
   * Number of updates on a successful run.
   */
  iterations?: number | null;
  /**
   * Minimized objective on a successful run, lower wins.
   */
  objective?: number | null;
  /**
   * Zero-based start, with identity first.
   */
  start: number;
}
/**
 * Estimate an independent-shock decomposition of fitted VAR innovations.
 */
export interface SeparationSpec {
  /**
   * Likelihood covariance only. Defaults to Hessian or sandwich for logistic pseudo-likelihood.
   */
  covariance?: SeparationCovariance | null;
  /**
   * Flat date-major innovations from a fitted VAR, at least eight rows and two to five columns.
   */
  innovations: number[];
  /**
   * Distributional, higher-moment or lagged covariance objective.
   */
  method: SeparationMethod;
  /**
   * Reduced-form labels in column order.
   */
  names: string[];
  /**
   * Deterministic rotations to evaluate, from 1 to 16 including the identity.
   */
  starts: number;
}
/**
 * Reporting frequency, Bartlett bandwidth and coverage for a paired Sharpe test.
 */
export interface SharpeSpec {
  /**
   * Largest included Bartlett HAC lag, from zero through N − 1.
   * Zero accounts only for contemporaneous dependence within a pair.
   */
  bandwidth: number;
  /**
   * Two-sided confidence level strictly between zero and one, e.g. 0.95.
   */
  level: number;
  /**
   * Positive finite observations per year. Use one to report per-period ratios.
   */
  periods_per_year: number;
}
/**
 * Paired Sharpe ratios, their difference, confidence interval and test of equality.
 */
export interface SharpeTest {
  /**
   * Maximum included Bartlett lag in observation periods.
   */
  bandwidth: number;
  /**
   * Annualized Sharpe of A minus that of B.
   */
  difference: number;
  /**
   * Two-sided confidence level for the difference.
   */
  level: number;
  /**
   * Lower confidence bound for the annualized difference.
   */
  lower: number;
  /**
   * Number of matched return periods.
   */
  n_obs: number;
  /**
   * Two-sided asymptotic normal probability under equal population Sharpe ratios.
   */
  p_value: number;
  /**
   * Observations per year used for square-root annualization.
   */
  periods_per_year: number;
  /**
   * Annualized arithmetic mean excess return divided by sample risk for A.
   */
  sharpe_a: number;
  /**
   * Annualized arithmetic mean excess return divided by sample risk for B.
   */
  sharpe_b: number;
  /**
   * Signed difference divided by its standard error.
   */
  statistic: number;
  /**
   * Paired HAC standard error in annualized Sharpe units.
   */
  std_error: number;
  /**
   * Upper confidence bound for the annualized difference.
   */
  upper: number;
}
/**
 * Admissible structural rotations of one reduced-form posterior draw.
 */
export interface ShockDraw {
  /**
   * Comparable joint structural log posterior density at each path.
   */
  log_density: number[];
  /**
   * One complete path per row, always in the same horizon, response and shock order.
   */
  responses: number[][];
}
/**
 * Chronological inputs to the historical decomposition of a specified VAR.
 */
export interface ShockHistory {
  /**
   * Optional date-by-series deterministic increments added alongside the intercept.
   */
  deterministic?: number[] | null;
  /**
   * Initial p observations flattened oldest first, with series varying fastest.
   */
  initial: number[];
  /**
   * Flat date-by-series reduced-form innovations in original units.
   */
  innovations: number[];
  /**
   * Consecutive integer ordinals of the subsequent innovation rows.
   */
  periods: number[];
}
/**
 * Pairwise dependence diagnostics on marginally standardized shocks.
 */
export interface ShockPair {
  /**
   * Mean squared joint versus product empirical CDF discrepancy.
   */
  cramer_von_mises: number;
  /**
   * Biased squared distance covariance.
   */
  distance_covariance: number;
  /**
   * First zero-based column.
   */
  first: number;
  /**
   * Biased Gaussian-kernel Hilbert–Schmidt independence criterion.
   */
  hsic: number;
  /**
   * Second zero-based column.
   */
  second: number;
}
/**
 * Named measurements of policy variables, noise variances, difference convention, subset size and VAR order.
 */
export interface ShockRecoverySpec {
  /**
   * Measure first differences of levels, with measurement noise added after differencing.
   */
  differences?: boolean;
  /**
   * Number of leads, including contemporaneous observations at lead zero.
   */
  horizon: number;
  /**
   * Positive finite population VAR lag count.
   */
  lags: number;
  /**
   * Independent observation noise variances in squared measurement units. Default zero.
   */
  measurement_variance?: number[] | null;
  /**
   * Distinct policy variable names in measurement order. Empty requests a loss diagnostic.
   */
  observables: string[];
  /**
   * Structural policy. Stationarity is required for innovations and population projections.
   */
  policy: PolicySpec;
  /**
   * Optionally rank all subsets of this cardinality. Excessive searches are rejected.
   */
  subset_size?: number | null;
}
/**
 * Impact normalization applied to an entire structural impulse path.
 */
export interface ShockScale {
  /**
   * Zero-based series measuring that shock at impact.
   */
  response: number;
  /**
   * Unique zero-based structural shock column to rescale.
   */
  shock: number;
  /**
   * Nonzero desired instantaneous response in that series' original units.
   */
  target: number;
}
/**
 * Compute structural and generalized VAR impulse responses, variance shares and historical contributions.
 */
export interface ShockSpec {
  /**
   * Angular frequency ranges in radians per period, each inside [0, π].
   */
  bands?: [number, number][];
  /**
   * Report structural and generalized impulse paths as running sums when true.
   */
  cumulative?: boolean;
  /**
   * Innovation dates for which to isolate individual event contributions.
   */
  events?: number[];
  /**
   * Optional pointwise confidence intervals for estimated systems only.
   */
  inference?: ShockInference | null;
  /**
   * Identification restrictions applied to the point estimate and every refit.
   */
  method: IdentificationMethod;
  /**
   * Optional structural normalizations. Unspecified shocks move by one standard deviation.
   */
  scales?: ShockScale[];
  /**
   * Known equations or complete observations to estimate.
   */
  source: ShockSource;
  /**
   * Variable order, lag convention, constant flag and positive horizon H.
   */
  spec: VarSpec;
}
/**
 * Permutation reference conditional on the supplied component observations.
 */
export interface ShockStatistic {
  /**
   * Permuted draws at least as extreme as the observed statistic.
   */
  exceedances: number;
  /**
   * Plus-one upper-tail probability including ties.
   */
  p_value: number;
  /**
   * Sample dependence measure, zero under exact empirical independence.
   */
  statistic: number;
}
/**
 * Coordinatewise posterior mean bounds across admissible selections, Fry–Pagan standardized median target, Inoue–Kilian highest-density joint mode and envelope of the highest-density mass. All summary paths use the input coordinate order. Conditional on supplied posterior draws and their structural density measure.
 */
export interface ShockSummaryFit {
  /**
   * Coordinatewise minimum among the highest-density joint draws.
   */
  hpd_lower: number[];
  /**
   * Coordinatewise maximum among the highest-density joint draws.
   */
  hpd_upper: number[];
  /**
   * Robust lower mean, averaging the componentwise minimum within each group.
   */
  mean_lower: number[];
  /**
   * Robust upper mean, averaging the componentwise maximum within each group.
   */
  mean_upper: number[];
  /**
   * Coordinatewise posterior median. It need not represent a single feasible model.
   */
  median: number[];
  /**
   * Fry–Pagan admissible draw nearest the median in standardized Euclidean distance.
   */
  median_target: number[];
  /**
   * Highest joint structural density path among the supplied draws.
   */
  mode: number[];
  /**
   * Zero-based group and rotation of the modal path.
   *
   * @minItems 2
   * @maxItems 2
   */
  mode_index: [number, number];
  /**
   * Number of retained highest-density draws to cover the requested mass.
   */
  retained: number;
  /**
   * Zero-based group and rotation of the median target.
   *
   * @minItems 2
   * @maxItems 2
   */
  target_index: [number, number];
}
/**
 * Summarize equally weighted posterior rotations and robust posterior mean bounds.
 */
export interface ShockSummarySpec {
  /**
   * Nonempty groups of paths and densities produced under a common structural measure.
   */
  draws: ShockDraw[];
  /**
   * Requested joint credible probability, strictly between zero and one.
   */
  level: number;
}
/**
 * Joint permutation tests for distance covariance, Gaussian-kernel independence and empirical distribution discrepancies, pairwise statistics, marginal Jarque–Bera tests and number of Gaussian nulls retained by Holm correction. Diagnostics condition on the supplied shocks without refitting the identification step.
 */
export interface ShockTestsFit {
  /**
   * Empirical CDF discrepancy integrated over the joint empirical measure.
   */
  cramer_von_mises: ShockStatistic;
  /**
   * Sum of squared distance covariances against all later columns as a block.
   */
  distance_covariance: ShockStatistic;
  /**
   * Number of nonrejections, a screening diagnostic rather than a structural rank estimate.
   */
  gaussian_count: number;
  /**
   * Joint dHSIC using a unit-bandwidth Gaussian kernel on each standardized component.
   */
  hsic: ShockStatistic;
  /**
   * Number of complete dates.
   */
  n_obs: number;
  /**
   * Component order used throughout the diagnostics.
   */
  names: string[];
  /**
   * Asymptotic Jarque–Bera tests in shock order.
   */
  normality: NormalityTest[];
  /**
   * Pairwise statistics in lexicographic order.
   */
  pairs: ShockPair[];
  /**
   * Simulated reference sample size per test.
   */
  permutations: number;
  /**
   * Zero-based component indices whose marginal Gaussian null survives Holm correction.
   */
  retained: number[];
}
/**
 * Test structural shock independence and screen marginal Gaussianity.
 */
export interface ShockTestsSpec {
  /**
   * Familywise marginal normality test size strictly between zero and one.
   */
  level: number;
  /**
   * Unique shock labels in column order.
   */
  names: string[];
  /**
   * Number of independent column permutations from 1 to 10000.
   */
  permutations: number;
  /**
   * PCG64 stream-zero seed.
   */
  seed: number;
  /**
   * Flat date-major shock matrix with at least eight rows and two to five columns.
   */
  shocks: number[];
}
/**
 * Exact smoothed means and same-date covariance blocks, draw moments in date then state order, lag-one covariance blocks ordered current state then previous state, chain diagnostics and optional paths in chain then draw order. Batch means give Monte Carlo errors and effective sample sizes. Undefined diagnostics are null.
 */
export interface SimulationSmootherFit {
  /**
   * Chain identifiers and transition counts.
   */
  chains: SamplingChain[];
  /**
   * Exact same-date smoothed covariance blocks in row-major order.
   */
  conditional_covariance: number[];
  /**
   * Exact smoothed state means in date then coordinate order.
   */
  conditional_mean: number[];
  /**
   * Sample covariance blocks of current against preceding states, from the second date,
   * row-major by current then previous coordinate. Absent with one pooled draw.
   */
  lag_covariance?: number[] | null;
  /**
   * Optional paths ordered by chain then retained iteration, date then state within a row.
   */
  paths?: number[][] | null;
  /**
   * Sample dates including entirely missing rows.
   */
  periods: number;
  /**
   * Original sampling and storage settings.
   */
  sampling: SamplingSpec;
  /**
   * State coordinates per date.
   */
  states: number;
  /**
   * Simulated state moments in date then coordinate order.
   */
  summary: DrawSummary;
}
/**
 * Draw complete conditional Gaussian state paths with the Durbin–Koopman simulation smoother.
 */
export interface SimulationSmootherSpec {
  /**
   * Complete measurement model with finite or diffuse initialization. Every diffuse
   * direction must be identified by the observed sample. Forecast dates are excluded.
   */
  model: LinearStateSpec;
  /**
   * Chain schedule and draw storage.
   */
  sampling: SamplingSpec;
}
/**
 * Fit simulated moments under common random numbers.
 */
export interface SmmSpec {
  /**
   * Additional leading periods simulated and discarded before averaging.
   */
  burn_in: number;
  /**
   * Fixed finite innovations, one per period including burn-in, instead of a seed.
   */
  innovations?: number[] | null;
  /**
   * Observations, transforms and either identity or two-step weighting.
   */
  model: MomentSpec;
  /**
   * PCG64 stream-zero standard normal seed, mutually exclusive with innovations.
   */
  seed?: number | null;
  /**
   * Positive number of simulated periods retained after burn-in.
   */
  simulation_length: number;
}
/**
 * Regime coefficients ordered by intercept and newest lag first, driver locations in input units, speed, weights, fitted levels, residuals, linearity and sequential tests, numerical diagnostics and optional recursive bootstrap forecast bands. Model selection uses the common fitted rows. Undefined auxiliary regressions and non-convergence fail the request.
 */
export interface SmoothTransitionFit {
  /**
   * Coefficients of equations weighted by one minus G and by G, respectively.
   *
   * @minItems 2
   * @maxItems 2
   */
  coefficients: [number[], number[]];
  /**
   * Self-exciting delay in periods, absent for an external transition variable.
   */
  delay?: number | null;
  /**
   * Sample standard deviation used to scale the driver.
   */
  driver_sd: number;
  /**
   * Fitted family, resolving any automatic choice.
   */
  family: TransitionFamily;
  /**
   * Zero-based first fitted date.
   */
  first: number;
  /**
   * Conditional fitted levels, oldest first.
   */
  fitted: number[];
  /**
   * Recursive forecast bands when requested.
   */
  forecast?: RegimeForecast | null;
  /**
   * Profile residual sum of squares at the best initial grid node.
   */
  grid_rss: number;
  /**
   * Accepted BFGS iterations for the nonlinear parameters.
   */
  iterations: number;
  /**
   * Joint F version of the third-order test.
   */
  joint: TransitionTest;
  /**
   * Third-order Taylor LM statistic with three times the lag count degrees of freedom.
   */
  lm3: number;
  /**
   * Asymptotic chi-square upper tail of LM3.
   */
  lm3_p_value: number;
  /**
   * One location or two ordered locations in original driver units.
   */
  locations: number[];
  /**
   * Number of fitted dates.
   */
  n_obs: number;
  /**
   * Linear null residual sum of squares.
   */
  null_rss: number;
  /**
   * Family recommended by the sequential tests, independent of a fixed request.
   */
  recommended: TransitionFamily;
  /**
   * Observed minus fitted levels.
   */
  residuals: number[];
  /**
   * Residual sum of squares.
   */
  rss: number;
  /**
   * Conditional tests adding linear, quadratic and cubic terms in that order.
   *
   * @minItems 3
   * @maxItems 3
   */
  sequential: [TransitionTest, TransitionTest, TransitionTest];
  /**
   * Positive speed on the standardized driver, bounded between 0.01 and 100.
   */
  speed: number;
  /**
   * Homoskedastic Gauss-Newton standard errors for both coefficient vectors,
   * speed, then locations. Absent for boundary fits or a rank-deficient Jacobian.
   */
  standard_errors?: number[] | null;
  /**
   * Intercept and newest lag first.
   */
  terms: string[];
  /**
   * Transition weights G at the fitted dates.
   */
  weights: number[];
}
/**
 * Nested auxiliary regression F test for a block of Taylor terms.
 */
export interface TransitionTest {
  /**
   * Numerator and denominator degrees of freedom.
   *
   * @minItems 2
   * @maxItems 2
   */
  df: [number, number];
  /**
   * Upper F tail under the corresponding conditional null.
   */
  p_value: number;
  /**
   * F ratio of incremental to residual mean square.
   */
  statistic: number;
}
/**
 * Fit a profiled smooth-transition autoregression and run third-order linearity and family-selection tests.
 */
export interface SmoothTransitionSpec {
  /**
   * Positive delay in periods, default one. Omit for an external driver.
   */
  delay?: number | null;
  /**
   * Finite transition variable for every date. Omit for a self-exciting model.
   */
  driver?: number[] | null;
  /**
   * Transition family or automatic selection by sequential tests.
   */
  family?: TransitionFamily;
  /**
   * Optional residual bootstrap predictions. Supply future_driver for
   * every forecast date when fitting an external transition variable.
   */
  forecast?: RegimeForecastSpec | null;
  /**
   * Initial grid size per axis, 3 to 20 inclusive. Defaults to seven.
   */
  grid?: number;
  /**
   * Positive autoregressive order, common to both equations.
   */
  lags: number;
  /**
   * Consecutive finite levels, oldest first.
   */
  y: number[];
}
/**
 * Continuous basket with selected subsets, search counts and fitted variance shares at every size.
 */
export interface SparseFit {
  /**
   * Subsets evaluated at each size from two through the requested cap.
   */
  evaluated: number[];
  /**
   * Unrestricted fitted variance share, a lower bound for every subset.
   */
  lower_bound: number;
  /**
   * Fitted variance share for each support size from two to the requested cap.
   */
  path: number[];
  /**
   * Search method used at every size.
   */
  search: SparseSearch;
  /**
   * Final selected names in column order for exhaustive search or order of inclusion for forward search.
   */
  selected: string[];
  /**
   * Selected names at each size, aligned with path. Exhaustive subsets need not be nested.
   */
  supports: string[][];
  /**
   * Full column-order weights, zero outside the subset, largest magnitude normalized to +1.
   */
  weights: number[];
}
/**
 * One nonzero technical coefficient in supplier-by-purchaser orientation.
 */
export interface SparseIoEdge {
  /**
   * Zero-based column in the sector order.
   */
  purchaser: number;
  /**
   * Zero-based row in the sector order.
   */
  supplier: number;
  /**
   * Positive intermediate input per unit of purchaser output, in common table units.
   */
  value: number;
}
/**
 * Selected production requirements, residuals and workspace diagnostics.
 */
export interface SparseIoFit {
  /**
   * Maximum number of right-hand sides solved together.
   */
  block_size: number;
  /**
   * Shock indices in request order.
   */
  columns: number[];
  /**
   * True when grouped responses were computed using adjoint indicator solves.
   */
  dual_aggregation: boolean;
  /**
   * Conservative storage charge for LU rows and entries, in bytes.
   */
  factor_bytes: number;
  /**
   * Stored combined LU entries including the diagonal.
   */
  factor_nonzeros: number;
  /**
   * Entries created during elimination beyond the pattern of I−A.
   */
  fill_nonzeros: number;
  /**
   * Group axis in first appearance order.
   */
  groups: string[];
  /**
   * Maximum absolute equation error per solved right-hand side, by group
   * for adjoint aggregation and by requested column otherwise.
   */
  residuals: number[];
  /**
   * Sector axis in input order.
   */
  sectors: string[];
  /**
   * Sums of sector responses by requested column then group.
   */
  totals: number[][];
  /**
   * Whether the requested inverse is the price dual.
   */
  transpose: boolean;
  /**
   * Unit response by requested column then affected sector. Empty for aggregate-only requests.
   */
  values: number[][];
  /**
   * Conservative live workspace charge including host copies, in bytes.
   */
  workspace_bytes: number;
}
/**
 * Sparse technical coefficients, requested inverse columns and optional aggregation groups.
 */
export interface SparseIoSpec {
  /**
   * Omit individual sector values, retaining sums by group.
   */
  aggregate_only: boolean;
  /**
   * Positive upper bound on simultaneously solved right-hand sides.
   */
  block_size: number;
  /**
   * Distinct nonzero entries of the nonnegative technical matrix A.
   */
  coefficients: SparseIoEdge[];
  /**
   * Distinct zero-based columns to return in request order. Omit for all columns.
   */
  columns?: number[] | null;
  /**
   * Nonblank group label per output sector. Omit for the single group "total".
   */
  groups?: string[] | null;
  /**
   * Unique nonblank sector labels in coefficient and solution order.
   */
  sectors: string[];
  /**
   * Solve the price dual (I−A)ᵀ instead of the demand system I−A.
   */
  transpose: boolean;
}
/**
 * Column labels, subset size and exhaustive or forward continuous search.
 */
export interface SparseSpec {
  /**
   * Maximum support size, from two through the column count.
   */
  max_legs: number;
  /**
   * Distinct nonempty security names in panel order.
   */
  names: string[];
  /**
   * Exact enumeration or greedy expansion from the best pair.
   */
  search: SparseSearch;
}
/**
 * Consecutive series, cosine taper, Welch segmentation and Daniell smoothing.
 */
export interface SpectrumSpec {
  /**
   * Remove the arithmetic mean separately in each segment before tapering.
   */
  demean: boolean;
  /**
   * Optional finite input series X aligned to the response Y for cross spectra.
   */
  other?: number[] | null;
  /**
   * Rows shared by consecutive segments, strictly less than segment length.
   */
  overlap: number;
  /**
   * Consecutive increasing integer dates aligned with y. Omit for consecutive rows.
   */
  periods?: number[] | null;
  /**
   * Welch segment length from three to the sample size. Omit for the full sample.
   */
  segment_length?: number | null;
  /**
   * Ordinary circular Daniell half-width in Fourier bins. The odd window must fit one segment.
   */
  smooth: number;
  /**
   * Fraction in [0, 0.5] tapered at each end. The cosine ramp covers floor(length × taper) rows.
   */
  taper: number;
  /**
   * At least three finite measurements, oldest first.
   */
  y: number[];
}
/**
 * Predictor grid, fitted responses, basis rows and coefficients in increasing basis order followed by control coefficients.
 */
export interface SplineFit {
  /**
   * Grid basis matrix without linear controls. Rows sum to one.
   */
  basis: number[][];
  /**
   * Coefficients in increasing basis order followed by control coefficients.
   */
  coefficients: number[];
  /**
   * Fitted responses in grid order, including supplied linear controls.
   */
  fitted: number[];
  /**
   * Original predictor grid.
   */
  grid: number[];
}
/**
 * Fit a clamped B-spline with optional linear controls and smoothing penalty.
 */
export interface SplineSpec {
  /**
   * Optional finite unpenalized linear controls in observation order, no constant.
   */
  controls?: number[][] | null;
  /**
   * Degree of each polynomial piece, one through five.
   */
  degree: number;
  /**
   * Nonempty finite prediction points within the observed predictor range.
   */
  grid: number[];
  /**
   * Prediction controls in grid order, required exactly when training controls are present.
   */
  grid_controls?: number[][] | null;
  /**
   * Strictly increasing interior knots in x units, possibly empty.
   */
  knots: number[];
  /**
   * Optional shrinkage or discrete roughness penalty.
   */
  penalty: SplinePenalty;
  /**
   * Finite predictor values. The observed extrema define the boundary knots.
   */
  x: number[];
  /**
   * Finite responses in predictor order.
   */
  y: number[];
}
/**
 * Training hedge, frozen weights and out-of-sample spread diagnostics.
 */
export interface SpreadStudy {
  /**
   * Pairwise training test, present for two securities only.
   */
  engle_granger?: EngleGrangerTest | null;
  /**
   * Retrospective diagnostics estimated exclusively on the holdout window.
   */
  holdout: ReversionReport;
  /**
   * Levels under the original hedge vector, after the last training period.
   */
  holdout_spread: number[];
  /**
   * Holdout levels standardized with the frozen training moments only.
   */
  holdout_z_scores: number[];
  /**
   * System training tests, present for three or more securities only.
   */
  johansen?: JohansenTest | null;
  /**
   * Fitted column order, evaluation dates, split and settings.
   */
  spec: SpreadStudySpec;
  /**
   * Arithmetic mean of training spread levels.
   */
  training_mean: number;
  /**
   * In-sample hedge values in spread units, before centering.
   */
  training_spread: number[];
  /**
   * Population standard deviation of training spread levels.
   */
  training_std: number;
  /**
   * Hedge vector in input column order, fixed for the entire study.
   */
  weights: number[];
}
/**
 * Prespecified hedge training and holdout windows for one spread.
 */
export interface SpreadStudySpec {
  /**
   * Two to twelve distinct security labels in matrix order. The first is the dependent
   * leg of a two-security fit.
   */
  names: string[];
  /**
   * Consecutive, increasing ordinals aligned to matrix rows.
   */
  periods: number[];
  /**
   * Holdout diagnostics with a constant. Lagged changes also set the
   * training Engle–Granger lags or Johansen order minus one.
   */
  report: ReversionSpec;
  /**
   * Last training period inclusive. Holdout begins one period later.
   */
  train_end: number;
  /**
   * Fixed hedge vector in column order, one finite weight per security with a
   * nonzero first entry, such as `[1.0, -1.37]` for the first leg less 1.37
   * times the second. Omit to estimate the hedge on the training window. The
   * training tests are always those of the estimated hedge, so a fixed vector
   * can be read against them.
   */
  weights?: number[] | null;
}
/**
 * First periods of new regimes, BIC path, recursive CUSUM and squared paths, upper-tail Andrews and score scans, optional fixed-date Chow, and conservative projected date sets conditional on a fixed break count. Simulated probabilities assume independent Gaussian errors of common variance and fixed regressors. Factor estimates use the entire vintage and suppress historical alarms.
 */
export interface StabilityFit {
  /**
   * Per-test nominal size and joint date-set error bound.
   */
  alpha: number;
  /**
   * Andrews F statistics for all-coefficient changes.
   */
  andrews: StabilityScan;
  /**
   * Optional fixed-date classical Chow test.
   */
  chow?: ChowTest | null;
  /**
   * Number of changes assumed for the date sets, zero if BIC found none.
   */
  confidence_breaks: number;
  /**
   * Cumulative recursive residuals divided by their sample standard
   * deviation and the square root of their count.
   */
  cusum_path: number[];
  /**
   * Largest absolute deviation of squared_path from elapsed fraction r.
   */
  cusum_squared: StabilityTest;
  /**
   * Simultaneous projections in chronological order, empty at zero changes.
   */
  date_sets: BreakDateSet[];
  /**
   * Estimated BIC-segment sensitivities to each smoothed factor in model order.
   */
  factor_loadings?: number[][] | null;
  /**
   * Smoothed monthly scores by period and factor if an archive was supplied.
   */
  factor_scores?: number[][] | null;
  /**
   * BIC-optimal segment estimates, OLS CUSUM and single-split diagnostics.
   * Historical monitoring is suppressed for smoothed-factor regressions.
   */
  fit: BreaksFit;
  /**
   * There is no lag search. Predictor columns are taken as supplied.
   */
  lag_search: string;
  /**
   * Twice the profiled Gaussian log-likelihood gain at each split.
   */
  likelihood_ratio: StabilityScan;
  /**
   * Null restrictions shared by the stability tests.
   */
  null: string;
  /**
   * Optimal partitions in order from zero through the maximum count.
   */
  partitions: BreakPartition[];
  /**
   * Chronological periods available at the specified cutoff.
   */
  periods: number[];
  /**
   * Largest absolute CUSUM divided by the linear boundary 1 + 2r.
   */
  recursive_cusum: StabilityTest;
  /**
   * Periods following the initial full-rank estimation block.
   */
  recursive_periods: number[];
  /**
   * Standardized one-step recursive forecast errors, in response units.
   */
  recursive_residuals: number[];
  /**
   * Reference laws, empirical calibration and date-set construction.
   */
  reference: string;
  /**
   * Number of null draws used in each simulated comparison.
   */
  replications: number;
  /**
   * First new-regime period for each admissible split.
   */
  scan_periods: number[];
  /**
   * Restricted Gaussian score statistics for the same change dates.
   */
  score: StabilityScan;
  /**
   * PCG seed for reproducibility.
   */
  seed: number;
  /**
   * Cumulative fraction of total recursive residual energy.
   */
  squared_path: number[];
  /**
   * Direction of rejection for the reported test statistics.
   */
  tail: string;
  /**
   * Intercept then the supplied regressors and any appended factors.
   */
  terms: string[];
  /**
   * Unweighted double maximum of the optimized F statistic across counts.
   */
  udmax: number;
  /**
   * Upper tail bound accounting for the search over counts and partitions.
   */
  udmax_p_upper_bound: number;
  /**
   * Conditional inference and calibration limitations.
   */
  warnings: string[];
}
/**
 * Test a coefficient break at an unknown date over the trimmed dates.
 */
export interface StabilityScan {
  /**
   * Equally weighted arithmetic mean over dates.
   */
  average: StabilityTest;
  /**
   * Log of the average of the exponential of half each statistic.
   */
  exponential: StabilityTest;
  /**
   * First new-regime period for the earliest maximizer.
   */
  peak_period: number;
  /**
   * Maximum over dates.
   */
  supremum: StabilityTest;
  /**
   * Statistic at each candidate in scan_periods order.
   */
  values: number[];
}
/**
 * Upper-tail Monte Carlo test under a stable classical regression.
 */
export interface StabilityTest {
  /**
   * Simulated upper critical value for strict exceedance. Null when the
   * requested significance is below the minimum attainable probability.
   */
  critical?: number | null;
  /**
   * Inclusive upper tail with one added to the exceedances and draw count.
   */
  p_value: number;
  /**
   * Observed dimensionless statistic.
   */
  statistic: number;
}
/**
 * Test regression stability and date multiple shifts with finite-sample conditional confidence sets.
 */
export interface StabilitySpec {
  /**
   * Assumed true break count for joint date inference, between one and
   * max_breaks. Omit to display sets at the BIC count without selection correction.
   */
  confidence_breaks?: number | null;
  /**
   * Dated first-release outcomes, predictors, trimming, significance level
   * and Gaussian null simulation settings. Always includes a fitted constant.
   */
  data: BreaksSpec;
  /**
   * Optional monthly factor archive. Append smoothed scores in model order.
   * The factor grid and cutoff must match the visible sample. Inference
   * treats the fitted factors as fixed, so use a separate outcome series.
   */
  factors?: DynamicFactorSpec | null;
  /**
   * Optional prespecified first period of a new regime for a Chow test.
   */
  known_period?: number | null;
}
/**
 * Extract block principal components with rank diagnostics and optional panel forecasts.
 */
export interface StaticFactorSpec {
  /**
   * Nonempty partition defining the order of the resulting factor axes.
   */
  blocks: FactorBlock[];
  /**
   * Optional joint dynamics and projection to the panel.
   */
  forecast?: FactorForecast | null;
  /**
   * Distinct series names in column order.
   */
  names: string[];
  /**
   * Divide centered series by sample standard deviations before PCA.
   */
  standardize: boolean;
  /**
   * Equally spaced finite observations, date by series, oldest first.
   */
  x: number[][];
}
/**
 * Linear fit with transformed residuals, original source rows per estimate row and applicable variance components or absorption diagnostics. First differences and absorbed regressions omit a constant.
 */
export interface StaticPanelFit {
  /**
   * Projection diagnostics for categorical absorption only.
   */
  absorption?: CategoricalAbsorption | null;
  /**
   * Variance estimates for random and correlated random effects only.
   */
  components?: SwamyArora | null;
  /**
   * Linear regression in transformed coordinates. For random and Mundlak
   * effects the first explicit column is the quasi-demeaned constant.
   */
  fit: LinearFit;
  /**
   * Transformation applied to the data.
   */
  method: StaticPanelMethod;
  /**
   * Original zero-based rows per residual. Between means list entire groups,
   * differences list earlier then later rows, other fits list the outcome row.
   */
  source_rows: number[][];
}
/**
 * Unbalanced Swamy–Arora estimates using the weighted between projection.
 */
export interface SwamyArora {
  /**
   * Entity identifiers in ascending order.
   */
  entities: number[];
  /**
   * Entity intercept variance in squared response units, floored at zero.
   */
  entity_variance: number;
  /**
   * Fraction of each entity mean removed, in the order of the reported entities.
   */
  theta: number[];
  /**
   * Whether the untruncated entity component was negative.
   */
  truncated: boolean;
  /**
   * Idiosyncratic variance in squared response units, using within residual degrees of freedom.
   */
  within_variance: number;
}
/**
 * Estimate a static panel regression by transformation or categorical absorption.
 */
export interface StaticPanelSpec {
  /**
   * Classical by default, or entity or entity-period CR0 or CR1.
   * Between regressions have no time dimension for clustering.
   */
  covariance?: Covariance | null;
  /**
   * Aligned observations and slope labels.
   */
  data: StaticPanelData;
  /**
   * For absorption only, one aligned code vector per categorical dimension.
   * Include entity and period codes explicitly if those effects are desired.
   */
  effects?: number[][];
  /**
   * Two-sided interval coverage, strictly between zero and one.
   */
  level: number;
  /**
   * Regression transformation, including its intercept convention.
   */
  method: StaticPanelMethod;
}
/**
 * Parameter, latent log variance, conditional variance and predictive moments, standardized residuals and lag-one diagnostics. Retained rows run by chain then draw with parameters in prior order, log variance by date and future returns by horizon. Chain summaries give proposal failures. Batch-mean Monte Carlo errors, effective sample sizes and classical between-chain diagnostics are null when unavailable.
 */
export interface StochasticVolatilityFit {
  /**
   * Per-chain transition and rejection counts.
   */
  chains: SamplingChain[];
  /**
   * Optional rows in chain then draw order. Each row concatenates parameters,
   * log variances in sample order and future returns from one through horizon.
   */
  draws?: number[][] | null;
  /**
   * Posterior parameter moments on the original, constrained scales.
   */
  estimates: DrawSummary;
  /**
   * Number of future returns per draw.
   */
  horizon: number;
  /**
   * Natural logarithm of conditional variance by observation.
   */
  log_variance: DrawSummary;
  /**
   * Parameter order used by estimates, draws and rejection counts.
   */
  parameters: string[];
  /**
   * Number of observations.
   */
  periods: number;
  /**
   * Future observation moments in horizon order, absent at horizon zero.
   */
  predictive?: DrawSummary | null;
  /**
   * Parameter prior and fixed values in the supplied units.
   */
  prior: VolatilityPrior;
  /**
   * Lag-one correlation of standardized residuals, absent for a constant or single observation.
   */
  residual_acf?: number | null;
  /**
   * Posterior mean of observations divided by their conditional standard deviations.
   */
  residuals: number[];
  /**
   * Original sampling and storage settings.
   */
  sampling: SamplingSpec;
  /**
   * Lag-one correlation of squared standardized residuals, absent if undefined.
   */
  squared_acf?: number | null;
  /**
   * Conditional variance in squared observation units, averaged after exponentiation.
   */
  variance: DrawSummary;
}
/**
 * Independent normal priors on unconstrained parameters. Centers are given in model units.
 */
export interface VolatilityPrior {
  /**
   * Correlation of the Gaussian observation driver with the next log variance shock, in (−1,1).
   */
  leverage: number;
  /**
   * Long-run mean of the natural logarithm of conditional variance.
   */
  mean: number;
  /**
   * Student degrees of freedom above two. Omit for Gaussian observations.
   */
  nu?: number | null;
  /**
   * Stationary autoregression coefficient strictly between −1 and 1.
   */
  persistence: number;
  /**
   * Positive standard deviation of a log variance innovation.
   */
  sigma: number;
  /**
   * Prior standard deviations for mean, atanh(persistence), log(sigma), atanh(leverage)
   * and, for Student innovations only, log(nu − 2). A zero fixes that parameter.
   */
  widths: number[];
}
/**
 * Fit stationary Gaussian or Student-t stochastic volatility with leverage and simulate future shocks.
 */
export interface StochasticVolatilitySpec {
  /**
   * Future returns per draw, starting one observation ahead. Zero disables forecasts.
   */
  horizon: number;
  /**
   * Stationary parameter centers, shock law and independent transformed prior scales.
   */
  prior: VolatilityPrior;
  /**
   * Chain schedule and draw storage.
   */
  sampling: SamplingSpec;
  /**
   * Nonempty complete residual series in consistent units. Zero observations are allowed.
   */
  y: number[];
}
/**
 * Horizon-major impulse matrices in response by shock order with conditional HAC uncertainty, direct forecasts in original units, historical contributions and unexplained remainder, and raw and delete-one bias-corrected forecast error variance shares. Unsupported horizons carry reasons. The correction is unconstrained.
 */
export interface StructuralProjectionFit {
  /**
   * Zero-shock direct forecasts in data units, by future step then series.
   * Impact regression forecasts step one. Unsupported steps are absent.
   */
  forecasts: (number[] | null)[];
  /**
   * Finite distributed-lag contributions by retained date, series and shock.
   */
  history: number[][][];
  /**
   * Ordered horizons starting at zero, with contribution and inference matrices.
   */
  impulses: ProjectionImpulse[];
  /**
   * Input labels in response and shock order.
   */
  names: string[];
  /**
   * True when the fit identifies the innovations by recursive VAR decomposition.
   */
  recursive: boolean;
  /**
   * Actual observations less the identified contributions, by retained date and series.
   * Includes presample history, omitted horizons, controls and unexplained variation.
   */
  remainder: number[][];
  /**
   * Direct forecasts plus convolution with the supplied scenario in the same order.
   */
  scenario_forecasts: (number[] | null)[];
  /**
   * Shock observations after the first lag block, by date then shock.
   */
  shocks: number[][];
}
/**
 * Fit a multi-shock local projection system and decompose forecasts and history.
 */
export interface StructuralProjectionSpec {
  /**
   * Bartlett HAC lag in periods used at all horizons.
   */
  bandwidth: number;
  /**
   * Finite observations by series, equally spaced and oldest first.
   */
  data: number[][];
  /**
   * Positive order for the auxiliary VAR and the LP lag controls.
   */
  lags: number;
  /**
   * Fractional two-sided coverage strictly between zero and one.
   */
  level: number;
  /**
   * Last response horizon in periods, including impact at zero.
   */
  max_horizon: number;
  /**
   * Unique series labels in response and shock order.
   */
  names: string[];
  /**
   * Future shocks at steps one through max_horizon plus one, in shock order.
   * Defaults to an all-zero path.
   */
  scenario?: number[][] | null;
  /**
   * Structural shocks for each row after lag trimming, one column per series.
   * Omit for standardized recursive shocks from the auxiliary VAR.
   */
  shocks?: number[][] | null;
}
/**
 * Portable bytes, typed study records, manifests, replication recipes and differences.
 */
export interface StudyArchiveFit {
  /**
   * Complete archive on pack only. Reads return an empty array.
   */
  bytes: number[];
  /**
   * Changed or unexpected inputs.
   */
  differences: StudyDifference[];
  /**
   * Fixed replay recipes that never interpolate untrusted text.
   */
  examples: StudyRecipes;
  /**
   * Canonical compact JSON manifest.
   */
  json: string;
  /**
   * Directory keys in stored order.
   */
  keys: string[];
  /**
   * Validated, typed manifest of the reference archive.
   */
  manifest: StudyManifest;
  /**
   * Missing input locations, reported separately from unequal values.
   */
  missing: string[];
  /**
   * Selected records in requested order, empty outside read operations.
   */
  records: StudyRecord[];
  /**
   * TOML representation of the same metadata.
   */
  toml: string;
}
/**
 * A difference at a specific location in the study.
 */
export interface StudyDifference {
  /**
   * Supplied value in compact JSON.
   */
  actual: string;
  /**
   * Reference value in compact JSON.
   */
  expected: string;
  /**
   * Changed field name.
   */
  field: string;
  /**
   * Key, source or study-level location.
   */
  location: string;
}
/**
 * Portable recipes for replaying a study saved as study.fqs.
 */
export interface StudyRecipes {
  /**
   * Python script using finstack_quant.econ.
   */
  python: string;
  /**
   * Rust application using finstack-quant-econ.
   */
  rust: string;
  /**
   * ECMAScript module for an HTTP-served Quant WASM application.
   */
  wasm: string;
}
/**
 * Versioned provenance manifest and ordered key directory.
 */
export interface StudyManifest {
  /**
   * True if each block uses an independent zlib stream.
   */
  compressed: boolean;
  /**
   * External dependencies and function identities.
   */
  dependencies: StudyDependency[];
  /**
   * Logical and physical directory entries in original study order.
   */
  members: StudyMember[];
  /**
   * User-assigned study name.
   */
  name: string;
  /**
   * Exact econometrics crate release required for replay.
   */
  quant_version: string;
  /**
   * Fingerprints of external source files.
   */
  sources: StudyFingerprint[];
  /**
   * Optional user-supplied timestamp.
   */
  timestamp?: string | null;
  /**
   * Native Quant archive version.
   */
  version: number;
}
/**
 * External software or function used by the study author.
 */
export interface StudyDependency {
  /**
   * True for user functions executed outside Quant.
   */
  external_function?: boolean;
  /**
   * Unique software or function identifier.
   */
  name: string;
  /**
   * Lowercase hexadecimal SHA-256 of the dependency source.
   */
  sha256: string;
  /**
   * Pinned release or revision identifier.
   */
  version: string;
}
/**
 * A payload's address and integrity checks relative to the payload area.
 */
export interface StudyMember {
  /**
   * Logical request description.
   */
  descriptor: StudyDescriptor;
  /**
   * Exact uncompressed byte count.
   */
  expanded: number;
  /**
   * Exact stored byte count.
   */
  length: number;
  /**
   * Byte position from the end of the manifest.
   */
  offset: number;
  /**
   * SHA-256 of the uncompressed canonical record.
   */
  sha256: string;
  /**
   * SHA-256 of the stored block, checked even on inspection.
   */
  stored_sha256: string;
}
/**
 * Counts, order, options and content fingerprints for one operation.
 */
export interface StudyDescriptor {
  /**
   * True for completed validated production operations.
   */
  completed: boolean;
  /**
   * SHA-256 of the data portion of the request.
   */
  data_sha256: string;
  /**
   * Named user functions, all declared externally.
   */
  functions: string[];
  /**
   * Unique directory key.
   */
  key: string;
  /**
   * Closed payload type.
   */
  method: StudyMethod;
  /**
   * Revision of this family's replay contract.
   */
  method_version: number;
  /**
   * Input column or structural variable order.
   */
  order: string[];
  /**
   * Random stream seed in decimal notation when used.
   */
  seed?: string | null;
  /**
   * Compact JSON representation of the estimation or replay options.
   */
  settings: string;
  /**
   * Source dimensions in operation-specific order, including retained draws when applicable.
   */
  shape: number[];
  /**
   * SHA-256 of the complete typed request excluding its directory key.
   */
  specification_sha256: string;
}
/**
 * Identity of a source outside the archive.
 */
export interface StudyFingerprint {
  /**
   * External source identifier.
   */
  name: string;
  /**
   * Lowercase hexadecimal SHA-256 of the supplied bytes.
   */
  sha256: string;
}
/**
 * A selected input and its validated result.
 */
export interface StudyRecord {
  /**
   * Original typed request including its key.
   */
  entry: StudyEntry;
  /**
   * Reconstructed result in the same family.
   */
  result: StudyResult;
}
/**
 * One named component in an ordered study.
 */
export interface StudyEntry {
  /**
   * User functions used externally in preparing inputs. Every label must
   * reference a declared external function dependency. No code is loaded.
   */
  functions?: string[];
  /**
   * Full inputs for the production operation.
   */
  input: StudyInput;
  /**
   * Unique ASCII identifier up to 128 bytes using letters, digits, underscore, hyphen and dot.
   */
  key: string;
}
/**
 * External source supplied for fingerprinting, never interpreted or embedded.
 */
export interface StudySource {
  /**
   * Exact source or data file content.
   */
  bytes: number[];
  /**
   * Unique source identifier.
   */
  name: string;
}
/**
 * Risk counts, survival and cause-specific cumulative probabilities by period.
 */
export interface SurvivalFit {
  /**
   * Inclusive calendar quarter cutoff.
   */
  as_of: number;
  /**
   * Counts immediately before each quarter's exits.
   */
  at_risk: number[];
  /**
   * Cause order used throughout the result.
   */
  causes: ExitCause[];
  /**
   * Right censorings at the close, after exits.
   */
  censored: number[];
  /**
   * Probabilities conditional on survival to the earliest observed age.
   */
  curve: SurvivalPoint[];
  /**
   * Number of histories without any known outcomes at the cutoff.
   */
  pending: number;
  /**
   * Population of the observed risk sets.
   */
  population: RiskPopulation;
}
/**
 * Regimes enumerate ordered real Schur blocks, preserving conjugate pairs. Each contains AR and MA matrices, impact, innovation covariance and autocovariances of the AR-filtered observations, two-sided shocks after trimming, root moduli and boundary-adjusted log likelihood. Selected is the zero-based minimum objective index. Gaussian data cannot generally identify the regime. Shocks have zero initial stable and terminal explosive states. Likelihood uses the large-sample Jacobian.
 */
export interface SvarmaFit {
  /**
   * Rows used for each score, after AR conditioning and endpoint trimming.
   */
  n_obs: number;
  /**
   * Total number of spectral-factor starts evaluated.
   */
  regime_count: number;
  /**
   * All estimated systems, in binary mask order with the supplied or estimated pilot first.
   */
  regimes: SvarmaRegime[];
  /**
   * Index of the lowest objective, retaining the first exact tie. This is a score ranking only.
   */
  selected: number;
}
/**
 * Estimated representation reached from one specific subset of root flips.
 */
export interface SvarmaRegime {
  /**
   * AR coefficient matrices with lags in increasing order.
   */
  ar: number[][][];
  /**
   * Autocovariances of the AR-filtered process at lags zero through q, current variables in rows.
   */
  autocovariances: number[][][];
  /**
   * Moduli of inverse-filter eigenvalues, reciprocals of finite MA zero moduli.
   */
  companion_moduli: number[];
  /**
   * Reduced innovation covariance HHᵀ.
   */
  covariance: number[][];
  /**
   * Zero-based real Schur block indices flipped in the pilot, with complex pairs indivisible.
   */
  flipped_blocks: number[];
  /**
   * Structural impact matrix in input units per unit shock.
   */
  impact: number[][];
  /**
   * BFGS updates, zero for fixed parameters.
   */
  iterations: number;
  /**
   * Total log likelihood with the two-sided Jacobian. Logistic for pseudo-likelihood, Student otherwise.
   */
  log_likelihood: number;
  /**
   * MA coefficients with positive sign and unit contemporaneous term.
   */
  ma: number[][][];
  /**
   * Mean negative log likelihood or squared norm of the GMM moment means.
   */
  objective: number;
  /**
   * Estimated classification based on the final MA roots.
   */
  regime: SvarmaClass;
  /**
   * Structural shocks by retained time then component. Sign and order depend on the supplied orientation.
   */
  shocks: number[][];
  /**
   * Number of explosive directions, counting conjugate pairs twice.
   */
  unstable: number;
}
/**
 * Compare strong structural VARMA representations across reciprocal moving-average roots.
 */
export interface SvarmaSpec {
  /**
   * AR matrices by increasing lag starting at one, equation rows by variable. Empty for VMA.
   */
  ar: number[][][];
  /**
   * Common Student degrees of freedom above two, also used for ancillary Student scores.
   */
  degrees_of_freedom: number;
  /**
   * Nonsingular contemporaneous loading of independent unit-variance shocks, variable by shock.
   */
  impact: number[][];
  /**
   * Nonempty MA matrices in increasing lag order, equation rows by reduced shock.
   */
  ma: number[][][];
  /**
   * Positive upper bound on the number of root subsets, counting conjugate pairs once.
   */
  max_regimes: number;
  /**
   * Fit method. AR and MA supply orders only for GMM, starting coefficients for likelihood.
   */
  method: SvarmaMethod;
  /**
   * Positive exclusion band below one on the distance of companion moduli from unity.
   */
  root_tolerance: number;
  /**
   * Rows discarded at each endpoint after conditioning on initial AR lags.
   */
  trim: number;
  /**
   * Complete centered observations, chronological rows by variable. No implicit deterministic terms.
   */
  y: number[][];
}
/**
 * The fitted system, permanent shock count, impact and long-run effects by response and shock, history with recovered shocks, initial conditions, deterministic terms, contributions by shock and reconstructed levels on row-major dates starting at zero after the lag window, level responses at horizons zero through H and variance shares at horizons one through H by response and shock. Custom identification reports one admissible seeded rotation and rejects conflicting restrictions.
 */
export interface SvecFit {
  /**
   * Forecast error variance fractions at horizons one through H, by
   * horizon, response and shock.
   */
  fevd: number[][][];
  /**
   * Historical shock recovery, contributions and reconstruction, dated from
   * zero at the first observation after the level lag window.
   */
  history: ShockAccounting;
  /**
   * Impact matrix by response then unit-variance structural shock.
   */
  impact: number[][];
  /**
   * Infinite-horizon level response by variable and shock.
   */
  long_run: number[][];
  /**
   * Identification rule including supplied exclusions and any seed.
   */
  method: SvecMethod;
  /**
   * Number of leading permanent columns, the series count minus rank.
   */
  permanent: number;
  /**
   * Level responses from impact through the horizon by date, response and shock.
   */
  responses: number[][][];
  /**
   * Underlying reduced-form estimates and rank decision.
   */
  system: VecmSystemFit;
}
/**
 * A structural zero on impact or in the long-run level response.
 */
export interface SvecZero {
  /**
   * Zero-based response index.
   */
  equation: number;
  /**
   * True for a long-run zero, false for an impact zero.
   */
  long_run: boolean;
  /**
   * Zero-based shock index with common trends first.
   */
  shock: number;
}
/**
 * Estimation, tests and level conversion under the selected rank.
 */
export interface VecmSystemFit {
  /**
   * Adjustment columns by response equation.
   */
  alpha: number[][];
  /**
   * Relation columns by series, with any restricted deterministic row last.
   */
  beta: number[][];
  /**
   * Innovation cross-products divided by the retained observation count.
   */
  covariance: number[][];
  /**
   * Descending unrestricted squared canonical correlations.
   */
  eigenvalues: number[];
  /**
   * Forecast levels by future date from the converted level system, absent if unstable.
   */
  forecasts?: number[][] | null;
  /**
   * Conditional short-run and joint predictive exclusions, absent for empty hypotheses.
   */
  granger: VecmGrangerTest[];
  /**
   * Equation intercepts including any contribution from a restricted constant.
   */
  intercept: number[];
  /**
   * Level VAR coefficients by equation then lag then series, excluding deterministic terms.
   */
  level_coefficients: number[][];
  /**
   * Sequential five-percent maximum eigenvalue decision.
   */
  max_eigen_rank: number;
  /**
   * Number of retained rows after trimming the first p dates.
   */
  n_obs: number;
  /**
   * Ordered labels of the identity rows of beta.
   */
  normalization: string[];
  /**
   * Product alpha beta transpose on stochastic levels, response by predictor.
   */
  pi: number[][];
  /**
   * Orthogonal projector onto the cointegrating space including restricted terms.
   */
  projection: number[][];
  /**
   * Retained rank used for the model.
   */
  rank: number;
  /**
   * Innovations in chronological order, one row per retained date.
   */
  residuals: number[][];
  /**
   * Joint likelihood ratio against the unrestricted model at the same rank.
   */
  restrictions?: VecmRestrictionTest | null;
  /**
   * One row per response, then lag-major changes starting at lag one.
   */
  short_run: number[][];
  /**
   * Trace and maximum eigenvalue evidence at each null rank.
   */
  tests: VecmRankTest[];
  /**
   * Sequential five-percent trace decision.
   */
  trace_rank: number;
  /**
   * Largest root modulus after removing the common unit roots.
   */
  transitory_radius: number;
  /**
   * Trend coefficients per period, with time one at the first level observation.
   */
  trend: number[];
  /**
   * Reason forecasts could not be produced.
   */
  unavailable?: string | null;
  /**
   * Tests that one adjustment row vanishes, each against the unrestricted
   * model at the chosen rank. Empty at zero and full rank.
   */
  weak_exogeneity: VecmRestrictionTest[];
}
/**
 * Conditional predictive exclusion in an error-correction equation.
 */
export interface VecmGrangerTest {
  /**
   * Zero-based predictor index.
   */
  cause: number;
  /**
   * Degrees of freedom in the unrestricted conditional equation.
   */
  df_den: number;
  /**
   * Number of independent exclusions.
   */
  df_num: number;
  /**
   * Whether the test includes exclusion of the predictor's lagged level.
   */
  long_run: boolean;
  /**
   * Upper-tail F reference probability.
   */
  p_value: number;
  /**
   * Zero-based response equation index.
   */
  response: number;
  /**
   * Homoskedastic F statistic, conditional on the selected beta space.
   */
  statistic: number;
}
/**
 * Likelihood ratio for homogeneous adjustment or relation restrictions.
 */
export interface VecmRestrictionTest {
  /**
   * Number of independent excluded parameters.
   */
  df: number;
  /**
   * Upper-tail probability under the asymptotic chi-square law.
   */
  p_value: number;
  /**
   * Twice the maximized log likelihood loss at the selected rank.
   */
  statistic: number;
}
/**
 * Sequential evidence against one null rank in an unrestricted Gaussian system.
 */
export interface VecmRankTest {
  /**
   * Likelihood ratio against the next higher rank.
   */
  max_eigen: number;
  /**
   * Upper five-percent maximum eigenvalue critical value.
   */
  max_eigen_critical: number;
  /**
   * Null rank, in ascending order starting at zero.
   */
  rank: number;
  /**
   * Likelihood ratio against full rank.
   */
  trace: number;
  /**
   * Upper five-percent trace critical value.
   */
  trace_critical: number;
}
/**
 * Identify permanent and transitory innovations from a fitted cointegrated system.
 */
export interface SvecSpec {
  /**
   * Structural identification rule inside the shock spaces.
   */
  method: SvecMethod;
  /**
   * Reduced-rank specification. The horizon also determines the last impulse response.
   */
  system: VecmSystemSpec;
}
/**
 * Gaussian system with optional joint column-space restrictions.
 */
export interface VecmSystemSpec {
  /**
   * Full-column-rank basis A in alpha = A phi, one row per equation.
   * Omit for unrestricted adjustment. A zero row imposes weak exogeneity.
   */
  alpha_basis?: number[][] | null;
  /**
   * Full-column-rank basis H in beta = H psi, one row per series followed
   * by the restricted deterministic term, if any. Omit for unrestricted beta.
   */
  beta_basis?: number[][] | null;
  /**
   * Deterministic terms and critical value family.
   */
  case: JohansenCase;
  /**
   * Number of future dates, zero for estimation only.
   */
  horizon: number;
  /**
   * Positive autoregressive order in levels, one more than the number of lagged changes.
   */
  lags: number;
  /**
   * Complete equally spaced levels, oldest date first, one row per date.
   */
  levels: number[][];
  /**
   * Distinct column labels for two to twelve series, up to eleven in cases II and IV.
   */
  names: string[];
  /**
   * Ordered labels of the rows of beta to set to identity, empty for automatic pivoting.
   */
  normalization?: string[];
  /**
   * Fixed rank or a sequential rule applied before any restrictions.
   */
  rank: VecmRank;
}
/**
 * Conditional predictive distribution request after the last observation.
 */
export interface SwitchingForecast {
  /**
   * Positive number of periods to simulate.
   */
  horizon: number;
  /**
   * Equal-tail central interval coverage strictly between zero and one.
   */
  level: number;
  /**
   * Path count, unsigned seed and optional retention of every path.
   */
  simulation: SimulationSpec;
  /**
   * Known future predictor rows in chronological order, flattened by row.
   */
  x: number[];
}
/**
 * Filter, smooth, fit and forecast a Gaussian Markov switching regression or centered autoregression.
 */
export interface SwitchingSpec {
  /**
   * Optional prediction from the end of all observed rows.
   */
  forecast?: SwitchingForecast | null;
  /**
   * Prior probabilities for the first input row, only with fixed parameters.
   * The default is the unique stationary distribution.
   */
  initial?: number[] | null;
  /**
   * Lag count p. Each lagged deviation uses that date's own state.
   */
  lags: number;
  /**
   * Unique exogenous variable labels excluding the automatic intercept.
   */
  names: string[];
  /**
   * Supply known equations to evaluate, otherwise estimate from the training rows.
   */
  parameters?: SwitchingParameters | null;
  /**
   * Optional consecutive period ordinals, defaulting to zero-based row positions.
   */
  periods?: number[] | null;
  /**
   * Number K of hidden states, at least two.
   */
  regimes: number;
  /**
   * Separate AR parameters by current state when true. Requires positive lags.
   */
  switching_ar: boolean;
  /**
   * Separate innovation variances by current state when true.
   */
  switching_variance: boolean;
  /**
   * Training row count including conditioning observations. Defaults to all rows.
   */
  train_rows?: number | null;
  /**
   * Complete chronological predictor rows, flattened with predictor varying fastest.
   */
  x: number[];
  /**
   * Finite outcomes in chronological order, including the p conditioning observations.
   */
  y: number[];
}
/**
 * A structural regression in the system's common row order.
 */
export interface SystemEquation {
  /**
   * Unique equation label.
   */
  name: string;
  /**
   * Unique regressor labels in the order of columns of `x`.
   */
  names: string[];
  /**
   * Full-column-rank design, observation by term. Include any constant explicitly.
   */
  x: number[][];
  /**
   * Dependent variable in the supplied measurement units, one value per row.
   */
  y: number[];
}
/**
 * Equation-major coefficients in supplied units, model covariance, standard errors, structural fitted values and residuals, McElroy R squared and convergence details. Error covariances divide by the row count. Gaussian log likelihood is available for SUR only.
 */
export interface SystemFit {
  /**
   * Structural coefficients in original outcome units per unit of regressor.
   */
  coefficients: number[];
  /**
   * Joint model-based coefficient covariance including cross-equation blocks.
   */
  covariance: number[][];
  /**
   * Equation labels in stacking order.
   */
  equations: string[];
  /**
   * Final error covariance across equations, uncentered with divisor N.
   */
  error_covariance: number[][];
  /**
   * Structural predictions by equation then observation, using the original regressors.
   */
  fitted: number[][];
  /**
   * Completed GLS updates excluding the equation-wise pilot.
   */
  iterations: number;
  /**
   * Gaussian log likelihood at the final SUR estimates. Absent for 3SLS.
   */
  log_likelihood?: number | null;
  /**
   * McElroy system R² with final error weights. Absent if all outcomes are constant.
   */
  mcelroy_r_squared?: number | null;
  /**
   * Estimator applied to the supplied equations.
   */
  method: SystemMethod;
  /**
   * Infinity norm of the last coefficient step divided by max(1, previous infinity norm).
   */
  relative_change: number;
  /**
   * Outcome minus structural prediction by equation then observation.
   */
  residuals: number[][];
  /**
   * Equality constraints imposed during every GLS solve.
   */
  restrictions: SystemRestriction[];
  /**
   * Common row identifiers in estimation order.
   */
  rows: string[];
  /**
   * Model-based standard errors accounting for any linear constraints.
   */
  std_errors: number[];
  /**
   * Regressor labels for each equation in stacking order.
   */
  terms: string[][];
  /**
   * Structural error covariance used to weight the last GLS solve, with divisor N.
   */
  weight_covariance: number[][];
}
/**
 * A single linear equality imposed on the joint SUR solve.
 */
export interface SystemRestriction {
  /**
   * Required value of the linear combination.
   */
  target: number;
  /**
   * Linear combination in equation order, then term order, in original coefficient units.
   */
  weights: number[];
}
/**
 * The estimate contains common slopes in original units, issuer-robust covariance, differenced residuals, serial tests and a Hansen test for overidentified two-step fits. Also returns level residuals, instrument metadata and any projection loadings.
 */
export interface SystemGmmFit {
  /**
   * Selected estimate and diagnostics. Rows and serial tests refer to differences only.
   */
  estimate: DynamicPanelFit;
  /**
   * Level errors in retained date order, empty for difference GMM.
   */
  level_residuals: number[];
  /**
   * Raw lag columns by retained components, including column normalization.
   * Multiply the original lag matrix by this matrix to reproduce the scores.
   */
  loadings?: number[][] | null;
  /**
   * Instrument order before reduction, lag columns followed by control columns.
   */
  raw_instruments: PanelInstrument[];
  /**
   * Whether the reported two-step covariance includes the finite-sample correction.
   */
  windmeijer: boolean;
}
/**
 * Estimate first-order dynamic panels by difference or system GMM.
 */
export interface SystemGmmSpec {
  /**
   * Pool dates by lag within each equation instead of using date-specific moments.
   */
  collapse: boolean;
  /**
   * Number of leading uncentered principal components of unit-norm lag columns
   * to retain after pooling. Null keeps every moment. Controls remain separate.
   */
  components?: number | null;
  /**
   * Level observations, lag window and one- or two-step estimation choice.
   */
  panel: DynamicPanelSpec;
  /**
   * Add levels instrumented by the lagged first difference on each retained date.
   */
  system: boolean;
  /**
   * Apply Windmeijer's covariance correction. Requires two-step estimation.
   */
  windmeijer: boolean;
}
/**
 * Fit seemingly unrelated regressions or projected-design three-stage least squares on common rows.
 */
export interface SystemSpec {
  /**
   * At least two regressions. Order determines every stacked coefficient index.
   */
  equations: SystemEquation[];
  /**
   * For 3SLS only, one shared matrix or one per equation, observation by instrument.
   * Include all exogenous regressors, including any constant. Defaults to empty.
   */
  instruments?: number[][][];
  /**
   * Positive budget for iterated SUR updates after the OLS pilot, default 100.
   */
  max_iterations?: number;
  /**
   * Defaults to a single SUR update.
   */
  method?: SystemMethod;
  /**
   * Independent equalities for either SUR method. Default is unrestricted.
   */
  restrictions?: SystemRestriction[];
  /**
   * Unique observation identifiers shared by every equation and instrument block.
   */
  rows: string[];
  /**
   * Relative coefficient tolerance for iterated SUR in (0, 1), default 1e-8.
   */
  tolerance?: number;
}
/**
 * Full-rank trimmed cutoff cell with both robust tests at that split.
 */
export interface ThresholdCell {
  /**
   * Membership of this entire cell in the confidence set for the selected delay.
   */
  accepted?: boolean | null;
  /**
   * Inclusive left endpoint in driver units.
   */
  cutoff: number;
  /**
   * SETAR delay in periods, absent for an external driver.
   */
  delay?: number | null;
  /**
   * HC0 statistic using common linear-model residuals.
   */
  lm: number;
  /**
   * Scaled likelihood ratio conditional on the selected delay, absent at other delays.
   */
  lr?: number | null;
  /**
   * Exclusive right endpoint in driver units.
   */
  next_cutoff: number;
  /**
   * Residual sum of squares.
   */
  rss: number;
  /**
   * HC0 statistic using unrestricted regime residuals.
   */
  wald: number;
}
/**
 * Selected threshold, regime coefficients and fit diagnostics.
 */
export interface ThresholdFit {
  /**
   * Full-rank splits evaluated across all delays.
   */
  candidates: number;
  /**
   * Estimated coefficients for the lower and upper regimes in original units.
   *
   * @minItems 2
   * @maxItems 2
   */
  coefficients: [number[], number[]];
  /**
   * Count in each regime, lower first.
   *
   * @minItems 2
   * @maxItems 2
   */
  counts: [number, number];
  /**
   * Largest observed driver value in the lower regime, in driver units.
   */
  cutoff: number;
  /**
   * Selected delay in periods for SETAR, absent for an external driver.
   */
  delay?: number | null;
  /**
   * Zero-based first fitted date after the common lag and delay history.
   */
  first: number;
  /**
   * Sum of squared residuals in squared outcome units.
   */
  rss: number;
  /**
   * Regime indicator at each fitted date, zero for driver at or below cutoff.
   */
  states: number[];
  /**
   * Intercept, exogenous variables, then lagged outcomes from newest to oldest.
   */
  terms: string[];
}
/**
 * Ordered outcomes and threshold design, with lag and trimming constraints to preserve regime support.
 */
export interface ThresholdSpec {
  /**
   * Distinct positive outcome delays for SETAR. Empty with an external driver.
   */
  delays: number[];
  /**
   * One known threshold variable per date. If absent, use past outcomes.
   */
  driver?: number[] | null;
  /**
   * Number of outcome lags in both regimes, zero for a static regression.
   */
  lags: number;
  /**
   * Predictor labels in column order without the intercept or lag terms.
   */
  names: string[];
  /**
   * Minimum fraction of fitted dates in each regime, strictly between zero and one half.
   */
  trim: number;
  /**
   * Finite row-major predictors, one row per date including lag history.
   */
  x: number[];
  /**
   * Consecutive finite outcomes in chronological order.
   */
  y: number[];
}
/**
 * Least-squares fit on the common lag and delay sample, residuals, robust supremum LM and Wald tests with Gaussian multiplier probabilities, and the inverted profile likelihood-ratio confidence set conditional on the selected delay. Low states include the cutoff. The profile preserves disconnected accepted cells. Forecasts use fixed parameters and centered regime residual draws.
 */
export interface ThresholdTestFit {
  /**
   * Hansen asymptotic critical value on the scaled LR scale.
   */
  critical: number;
  /**
   * Selected least squares fit with regime memberships.
   */
  fit: ThresholdFit;
  /**
   * Estimated conditional means in chronological order.
   */
  fitted: number[];
  /**
   * Forecast bands when requested.
   */
  forecast?: RegimeForecast | null;
  /**
   * Inclusive add-one upper-tail multiplier probability for the supremum LM.
   */
  lm_p_value: number;
  /**
   * Dates in the common estimation window.
   */
  n_obs: number;
  /**
   * Pooled linear regression residual sum of squares.
   */
  null_rss: number;
  /**
   * Admissible splits in ascending delay and cutoff order. The union of
   * cells with accepted equal to true is the conditional confidence set.
   */
  profile: ThresholdCell[];
  /**
   * Chronological outcome minus conditional mean.
   */
  residuals: number[];
  /**
   * Supremum robust Lagrange multiplier statistic.
   */
  sup_lm: number;
  /**
   * Supremum robust Wald statistic.
   */
  sup_wald: number;
  /**
   * Estimated variance ratio dividing the profile LR, or one without a bandwidth.
   */
  variance_ratio: number;
  /**
   * Inclusive add-one upper-tail multiplier probability for the supremum Wald.
   */
  wald_p_value: number;
}
/**
 * Fit a trimmed threshold regression or SETAR and test linearity over every admissible split.
 */
export interface ThresholdTestSpec {
  /**
   * Positive Gaussian kernel bandwidth in driver units for heteroskedastic LR scaling.
   * Omit to assume constant innovation variance for confidence sets.
   */
  bandwidth?: number | null;
  /**
   * Optional recursive simulations conditional on known future exogenous
   * predictors and any external driver, one row per forecast period.
   */
  forecast?: RegimeForecastSpec | null;
  /**
   * Confidence probability for likelihood-ratio inversion, default 0.95.
   */
  level?: number;
  /**
   * Trim, lag order, observations and full candidate delay set.
   */
  model: ThresholdSpec;
  /**
   * Positive number of common Gaussian multiplier paths.
   */
  replications: number;
  /**
   * PCG seed from zero through 2^53 - 1.
   */
  seed: number;
}
/**
 * Evaluate a stable linear filter and its output spectrum under white noise.
 */
export interface TransferSpec {
  /**
   * Stable feedback coefficients in lag order starting at one. Empty for a finite filter.
   */
  ar: number[];
  /**
   * Strictly increasing Fourier frequencies in cycles per observation from zero through 0.5.
   */
  frequency: number[];
  /**
   * Nonempty finite input weights in lag order, starting with impact.
   */
  numerator: number[];
  /**
   * Positive finite input variance in squared input units per observation.
   */
  variance: number;
}
/**
 * One addition to a dated innovation, in the model's declared shock units.
 */
export interface TransitionShock {
  /**
   * First date on which this addition is known, no later than impact.
   */
  announced: number;
  /**
   * Zero-based impact date strictly inside the path horizon.
   */
  date: number;
  /**
   * Label on the model's innovation axis.
   */
  shock: string;
  /**
   * Signed increment. Additions on the same date accumulate.
   */
  value: number;
}
/**
 * Dated shocks and information, terminal conditions and occasionally binding constraints.
 */
export interface TransitionSpec {
  /**
   * Equation-variable pairs, empty for unconstrained perfect foresight.
   */
  bounds?: TransitionBound[];
  /**
   * Optional nonlinear starting levels, by date then variable. Defaults to steady state.
   */
  guess?: number[][] | null;
  /**
   * Positive number of solved dates. Excludes the two boundary dates.
   */
  horizon: number;
  /**
   * Lag immediately before date zero, in model levels. Defaults to steady state.
   */
  initial?: number[] | null;
  /**
   * Maximum Newton updates or regime solves per information vintage, default 100.
   */
  max_iterations?: number;
  /**
   * Choice of first-order regime switching or nonlinear transition.
   */
  method: TransitionMethod;
  /**
   * Checked model supplying the reference steady state and local derivatives.
   */
  model: StructuralModelSpec;
  /**
   * Required consecutive slack periods ending at the last date, default one
   * under OccBin and zero otherwise. OccBin requires at least one.
   */
  return_to_slack?: number | null;
  /**
   * Innovations with explicit information dates. Omission means no shocks.
   */
  shocks?: TransitionShock[];
  /**
   * Fixed lead after the last date. Omission uses the stable slack policy
   * under OccBin and the steady state under nonlinear methods.
   */
  terminal?: number[] | null;
  /**
   * Absolute tolerance on equation, feasibility and complementarity errors.
   */
  tolerance?: number;
}
/**
 * Gaussian random walks centered initially on the training fit.
 */
export interface TvpDrift {
  /**
   * Positive prior standard deviation at the first post-training date, in parameter units.
   */
  initial_sd: number;
  /**
   * Optional inverse-Wishart degrees of freedom, strictly greater than
   * block dimension plus one. Its prior mean is innovation_sd² times
   * identity. Null fixes the process covariance at that matrix.
   */
  innovation_df?: number | null;
  /**
   * Positive standard deviation of each subsequent one-period parameter increment.
   */
  innovation_sd: number;
}
/**
 * Estimate a time-varying parameter VAR with optional stochastic covariance.
 */
export interface TvpVarSpec {
  /**
   * Number of initial sweeps discarded before thinning.
   */
  burn_in: number;
  /**
   * Coefficient drift prior. Null fixes each slope and intercept at its training value.
   */
  coefficients?: TvpDrift | null;
  /**
   * Positive number of candidate paths after burn-in and thinning, before stability selection.
   */
  draws: number;
  /**
   * Series in recursive order, positive lag order, intercept and positive horizon.
   */
  model: VarSpec;
  /**
   * Strictly increasing zero-based input row indices after training for impulse responses.
   */
  response_dates: number[];
  /**
   * Retain complete eligible draws in addition to posterior means and quantiles.
   */
  retain_draws: boolean;
  /**
   * Reproducible unsigned seed for independent parameter and prediction streams.
   */
  seed: number;
  /**
   * Eligibility rule for retained draws. Future simulated states are unrestricted.
   */
  stability: TvpStability;
  /**
   * Positive number of sweeps between candidate paths.
   */
  thin: number;
  /**
   * Number of initial rows used only for the OLS training fit and lag conditioning.
   */
  training: number;
  /**
   * Stochastic covariance prior. Null fixes the entire training covariance.
   */
  volatility?: TvpVolatility | null;
  /**
   * Finite equally spaced observations flattened by date then series, oldest first.
   */
  x: number[];
}
/**
 * Stationary log structural variances and optional drifting recursive loadings.
 */
export interface TvpVolatility {
  /**
   * Random walks for the regressions of innovations on earlier innovations
   * in shock order. Null fixes these loadings at training values.
   */
  loading_drift?: TvpDrift | null;
  /**
   * AR(1) coefficient strictly between minus one and one. Each series reverts
   * to the log of its recursive innovation variance from training.
   */
  persistence: number;
  /**
   * Positive per-period standard deviation of independent log variance shocks.
   */
  sigma: number;
  /**
   * Optional inverse-chi-square degrees of freedom above two for each
   * log variance innovation variance, with prior mean sigma². Null fixes sigma.
   */
  sigma_df?: number | null;
}
/**
 * Unit zero-coupon claims at x = h = 0 with future shocks still priced.
 */
export interface UtilityCurve {
  /**
   * Annualized physical expected average of the future one-period log rates.
   */
  expected_rates: number[];
  /**
   * Prices today in units of the payoff currency for maturities 1 through periods.
   */
  prices: number[];
  /**
   * Yield less expected average short rate, in annual decimal units.
   */
  term_premia: number[];
  /**
   * Continuously compounded annual decimal yields in increasing maturity order.
   */
  yields: number[];
}
/**
 * Continuation values, stochastic discount factors, real and nominal prices and premia.
 */
export interface UtilityFit {
  /**
   * Certainty equivalents of next V divided by current C, in the same state order.
   */
  certainty_equivalents: number[];
  /**
   * Steady-state V/C when all future shocks are disabled.
   */
  deterministic_value: number;
  /**
   * Increasing grid of expected growth deviations x.
   */
  growth_grid: number[];
  /**
   * Number of simultaneous log value updates completed.
   */
  iterations: number;
  /**
   * Joint quadrature outcomes at x = h = 0, inflation varying fastest.
   */
  kernel: UtilityKernel[];
  /**
   * One-period conditional asset moments at the risky steady state.
   */
  moments: UtilityMoments;
  /**
   * Claims paying one unit of currency at maturity.
   */
  nominal: UtilityCurve;
  /**
   * Maximum absolute relative bond recursion error over both grids and all maturities.
   */
  pricing_residual: number;
  /**
   * Claims paying one unit of consumption at maturity.
   */
  real: UtilityCurve;
  /**
   * Maximum absolute log utility fixed-point discrepancy on the grid.
   */
  residual: number;
  /**
   * V/C at x = h = 0 when agents price future uncertainty.
   */
  risky_value: number;
  /**
   * Normalized continuation values V/C, flattened with x varying fastest.
   */
  values: number[];
  /**
   * Increasing grid of volatility indices h.
   */
  volatility_grid: number[];
}
/**
 * A Gaussian quadrature outcome at the risky steady state, before weighting.
 */
export interface UtilityKernel {
  /**
   * Standard-normal innovation to realized consumption growth.
   */
  growth: number;
  /**
   * Independent standard-normal inflation innovation.
   */
  inflation: number;
  /**
   * Standard-normal innovation to expected growth.
   */
  news: number;
  /**
   * Real discount factor divided by gross inflation.
   */
  nominal: number;
  /**
   * Real one-period stochastic discount factor.
   */
  real: number;
  /**
   * Standard-normal log volatility innovation, zero for constant volatility.
   */
  volatility: number;
  /**
   * Joint physical probability of the four nodes.
   */
  weight: number;
}
/**
 * Conditional one-period moments at the risky steady state, without annualization.
 */
export interface UtilityMoments {
  /**
   * Expected simple return less the real risk-free rate.
   */
  equity_premium: number;
  /**
   * Price of gross consumption growth raised to leverage.
   */
  equity_price: number;
  /**
   * Expected simple real return on that one-period claim.
   */
  equity_return: number;
  /**
   * Population standard deviation of the simple equity return.
   */
  equity_std: number;
  /**
   * Standard deviation of the real discount factor divided by its mean.
   */
  hansen_jagannathan_bound: number;
  /**
   * Simple real risk-free rate in decimal units.
   */
  risk_free: number;
  /**
   * Expected real stochastic discount factor.
   */
  sdf_mean: number;
  /**
   * Population standard deviation of the real stochastic discount factor.
   */
  sdf_std: number;
  /**
   * One-period equity premium divided by its standard deviation, absent at zero risk.
   */
  sharpe_ratio?: number | null;
}
/**
 * Growth, inflation and risk preferences with quadrature nodes and maturity horizon.
 */
export interface UtilitySpec {
  /**
   * Positive number of periods per year for continuously compounded yield quotes.
   */
  annualization: number;
  /**
   * Subjective discount factor per period, strictly between zero and one.
   */
  discount: number;
  /**
   * Positive elasticity of intertemporal substitution. One gives a log time aggregator.
   */
  elasticity: number;
  /**
   * Odd number of x nodes, at least three with news and exactly one without.
   */
  growth_points: number;
  /**
   * Nonnegative baseline standard deviation of transitory log consumption growth.
   */
  growth_volatility: number;
  /**
   * Mean log price growth per period at x = 0.
   */
  inflation: number;
  /**
   * Signed log inflation response to a unit transitory growth shock z.
   */
  inflation_growth: number;
  /**
   * Signed loading on the expected growth deviation x.
   */
  inflation_loading: number;
  /**
   * Signed log inflation response to a unit growth news shock e.
   */
  inflation_news: number;
  /**
   * Nonnegative standard deviation of independent log inflation shocks.
   */
  inflation_volatility: number;
  /**
   * Exponent on gross consumption growth in the one-period real equity payoff.
   */
  leverage: number;
  /**
   * Positive maximum number of value updates before reporting nonconvergence.
   */
  max_iterations: number;
  /**
   * Mean log consumption growth per period when x is zero.
   */
  mean_growth: number;
  /**
   * Nonnegative baseline innovation standard deviation of x.
   */
  news_volatility: number;
  /**
   * Positive maximum maturity in model periods, including all shorter maturities.
   */
  periods: number;
  /**
   * Persistence of expected growth deviation x, strictly between −1 and 1.
   */
  persistence: number;
  /**
   * Standard-normal Gauss–Hermite order per shock, one of 5, 7, 10, 15, 20.
   */
  quadrature: number;
  /**
   * Positive relative risk aversion. One gives geometric certainty equivalents.
   */
  risk_aversion: number;
  /**
   * Positive absolute tolerance on the maximum log utility recursion residual.
   */
  tolerance: number;
  /**
   * Optional persistent volatility process. Omit for constant standard deviations.
   */
  volatility?: UtilityVolatility | null;
}
/**
 * AR(1) volatility index h. The standard deviations of both growth shocks
 * are multiplied by exp(tanh(h)), retaining finite Gaussian growth moments.
 */
export interface UtilityVolatility {
  /**
   * Positive per-period standard deviation of the independent index innovation.
   */
  innovation: number;
  /**
   * One-period autoregressive coefficient of h, strictly between −1 and 1.
   */
  persistence: number;
  /**
   * Odd number of evenly spaced volatility nodes, at least three.
   */
  points: number;
}
/**
 * Nine value-chain components, sector contributions and participation shares.
 */
export interface ValueChainFit {
  /**
   * Export industries in input order. Each row reconciles to sector exports.
   */
  by_sector: ValueChainSector[];
  /**
   * Domestic content divided by gross exports.
   */
  dc_share?: number | null;
  /**
   * Domestic content of exports, including returned value and term six.
   */
  domestic_content: number;
  /**
   * Domestic value absorbed abroad, terms one through three.
   */
  dva: number;
  /**
   * Exporting region selected by the caller.
   */
  exporter: string;
  /**
   * Foreign value added, terms seven and eight.
   */
  fva: number;
  /**
   * Intermediate and final exports of this region.
   */
  gross_exports: number;
  /**
   * Table units, valuation basis, source and reporting year.
   */
  metadata: IoMetadata;
  /**
   * Sum of forward and backward participation shares. Can exceed one.
   */
  participation?: number | null;
  /**
   * Pure double counting, terms six and nine.
   */
  pdc: number;
  /**
   * Domestic value returning for local absorption, terms four and five.
   */
  rdv: number;
  /**
   * KWW terms in equation (36) order. Domestic exports of finals, inputs
   * absorbed by the importer and inputs absorbed by third regions, then
   * domestic content returning via final and intermediate imports, domestic
   * double counting, foreign value in final and intermediate exports, and
   * foreign double counting.
   *
   * @minItems 9
   * @maxItems 9
   */
  terms: [number, number, number, number, number, number, number, number, number];
  /**
   * Domestic value absorbed abroad divided by gross exports.
   */
  vax_ratio?: number | null;
  /**
   * Backward vertical specialization, foreign content including term nine.
   */
  vs: number;
  /**
   * Forward specialization, domestic content embodied in other regions' exports.
   */
  vs1: number;
  /**
   * Forward specialization divided by gross exports.
   */
  vs1_share?: number | null;
  /**
   * Backward specialization divided by gross exports.
   */
  vs_share?: number | null;
  /**
   * Cross-border sales summed over all regions.
   */
  world_exports: number;
}
/**
 * Contributions in table units for a single exporting industry.
 */
export interface ValueChainSector {
  /**
   * Domestic content including returned and repeated domestic value.
   */
  domestic_content: number;
  /**
   * Domestic value added absorbed abroad.
   */
  dva: number;
  /**
   * Foreign value added excluding foreign double counting.
   */
  fva: number;
  /**
   * Cross-border intermediate and final sales.
   */
  gross_exports: number;
  /**
   * Industry label within the selected exporting region.
   */
  industry: string;
  /**
   * Domestic and foreign pure double counting.
   */
  pdc: number;
  /**
   * Domestic value added returned for home absorption.
   */
  rdv: number;
  /**
   * Contributions to the nine terms in the order of [`ValueChainFit::terms`].
   *
   * @minItems 9
   * @maxItems 9
   */
  terms: [number, number, number, number, number, number, number, number, number];
  /**
   * Foreign content of these exports, including foreign double counting.
   */
  vs: number;
  /**
   * Home value first crossing the border here and embodied in foreign exports.
   */
  vs1: number;
}
/**
 * Multi-region supply and use flows and the exporter to decompose.
 */
export interface ValueChainSpec {
  /**
   * Exact production region label. A region with zero exports is allowed.
   */
  exporter: string;
  /**
   * Supplier rows, purchaser columns and final sales by destination and use.
   */
  table: RegionalTable;
}
/**
 * OLS fit and common-window lag scores, Gaussian likelihood, corrected innovation covariance, companion roots, residual diagnostics and requested paths. Bootstrap uses centered joint innovations and bias-corrected refits. Conditions use fixed fitted coefficients and Gaussian shocks. Paths follow step then series order and report accepted simulations. Infeasible targets and exhausted simulation budgets raise errors.
 */
export interface VarAnalysisFit {
  /**
   * Requested residual-bootstrap predictions with parameter uncertainty.
   */
  bootstrap?: VarBootstrap | null;
  /**
   * One system Gaussian log likelihood per candidate order on the common sample.
   */
  candidate_log_likelihoods: number[];
  /**
   * Companion transition in original units, most recent lag first, without deterministic terms.
   */
  companion: number[];
  /**
   * Requested conditional forecast with fixed coefficients.
   */
  conditional?: VarConditionalPath | null;
  /**
   * Innovation cross-products divided by residual degrees of freedom, in squared series units.
   */
  corrected_covariance: number[];
  /**
   * Shared regression rows, constant first if included, then lag and series.
   */
  design: number[];
  /**
   * Last innovation lag included in the dependence test.
   */
  diagnostic_lags: number;
  /**
   * Fixed-order equations, innovations, ML covariance, forecasts, stability and Granger tests.
   */
  fit: VarFit;
  /**
   * Sum of reduced-form responses, response by innovation, absent for unstable systems.
   */
  long_run_multiplier?: number[] | null;
  /**
   * Joint Jarque–Bera test of Gaussian shocks in the specified Cholesky order.
   */
  normality: VarDiagnostic;
  /**
   * Adjusted multivariate portmanteau test of no residual autocorrelation.
   */
  portmanteau: VarDiagnostic;
  /**
   * Per-equation observations less regressors, including any constant.
   */
  residual_df: number;
  /**
   * Zero-based original observation indices for fitted rows, innovations and design.
   */
  retained_rows: number[];
  /**
   * Real and imaginary parts of each companion eigenvalue, descending by modulus.
   */
  roots: [number, number][];
  /**
   * Common-window information criteria up to the fixed fitted order.
   */
  selection: LagSelection;
}
/**
 * Pointwise forecast intervals with parameter and future innovation uncertainty.
 */
export interface VarBootstrap {
  /**
   * Number of complete paths used for the summaries.
   */
  accepted: number;
  /**
   * Estimated coefficient bias, equation first in the same order as the VAR coefficients.
   */
  bias: number[];
  /**
   * Bias-corrected coefficients used for second-stage data generation.
   */
  coefficients: number[];
  /**
   * Successful paths in attempted order, each flattened by step then series, if requested.
   */
  draws?: number[][] | null;
  /**
   * Equal-tail lower R7 empirical quantile, step then series.
   */
  lower: number[];
  /**
   * Simulation average in original units, step then series.
   */
  mean: number[];
  /**
   * Number of nonsingular pilot refits entering the bias estimate.
   */
  pilot_accepted: number;
  /**
   * Forecast under the corrected coefficients and zero future innovations, step then series.
   */
  point: number[];
  /**
   * Settings including both attempted draw counts and the joint seed.
   */
  spec: VarBootstrapSpec;
  /**
   * Unstable second-stage fits retained for finite-horizon forecasts without adjustment.
   */
  unstable_refits: number;
  /**
   * Equal-tail upper R7 empirical quantile, step then series.
   */
  upper: number[];
}
/**
 * Controls for two-stage predictive residual resampling.
 */
export interface VarBootstrapSpec {
  /**
   * Central interval coverage as a fraction strictly between zero and one.
   */
  level: number;
  /**
   * First-stage refits for estimating coefficient bias, at least two.
   */
  pilot: number;
  /**
   * Seed, second-stage attempts and optional retention of complete predictions.
   */
  simulation: SimulationSpec;
}
/**
 * Gaussian conditioning results, with simulation moments for range constraints.
 */
export interface VarConditionalPath {
  /**
   * Proposals satisfying every restriction.
   */
  accepted: number;
  /**
   * Gaussian proposals attempted, zero for an analytic-only request.
   */
  attempted: number;
  /**
   * Full covariance on two stacked step-series axes, row-major.
   */
  covariance: number[];
  /**
   * Accepted paths in proposal order, if requested. Each path uses the mean's layout.
   */
  draws?: number[][] | null;
  /**
   * Number of linearly independent hard restrictions.
   */
  hard_rank: number;
  /**
   * Forecast means, step one through H then series.
   */
  mean: number[];
  /**
   * Mean combination minus its nearest admissible value, zero inside a range.
   */
  residuals: number[];
  /**
   * True for accepted-draw moments. Pure equality constraints give analytic moments.
   */
  simulated_moments: boolean;
  /**
   * Restricted linear combinations of the forecast mean, in input order.
   */
  values: number[];
}
/**
 * Upper-tail chi-squared diagnostic for the full system.
 */
export interface VarDiagnostic {
  /**
   * Reference degrees of freedom.
   */
  df: number;
  /**
   * Nominal asymptotic upper-tail probability.
   */
  p_value: number;
  /**
   * Observed nonnegative statistic.
   */
  statistic: number;
}
/**
 * Estimate an unrestricted VAR with system diagnostics and optional predictive paths.
 */
export interface VarAnalysisSpec {
  /**
   * Optional bias-corrected prediction intervals from refitting the VAR.
   */
  bootstrap?: VarBootstrapSpec | null;
  /**
   * Optional restrictions on the fixed-parameter Gaussian forecast, separate from the bootstrap.
   */
  conditions?: VarConditions | null;
  /**
   * Last portmanteau lag, greater than the fitted lag order and below the innovation count.
   */
  diagnostic_lags: number;
  /**
   * Column labels, lag order, intercept choice and forecast horizon.
   */
  model: VarSpec;
  /**
   * Complete equally spaced rows, oldest first, flattened by date then series.
   */
  x: number[];
}
/**
 * Joint fixed-parameter guidance on the stacked future observations.
 */
export interface VarConditions {
  /**
   * Nonempty list of equalities or intervals in original forecast units.
   */
  restrictions: VarRestriction[];
  /**
   * Optional Gaussian proposal budget, seed and draw retention. Required with any range.
   */
  simulation?: SimulationSpec | null;
}
/**
 * One linear forecast restriction in weighted series units.
 */
export interface VarRestriction {
  /**
   * Inclusive lower bound, absent for no lower limit.
   */
  lower?: number | null;
  /**
   * Inclusive upper bound, absent for no upper limit. Equal endpoints fix the linear combination.
   */
  upper?: number | null;
  /**
   * Finite nonzero loading vector over steps one through H, then series.
   */
  weights: number[];
}
/**
 * Variance-scaling evidence for one horizon.
 */
export interface VarianceHorizon {
  /**
   * Date of the first usable difference at this horizon.
   */
  first_response: number;
  /**
   * Periods per overlapping difference.
   */
  horizon: number;
  /**
   * Two-sided normal probability for the homoskedastic statistic.
   */
  p_value: number;
  /**
   * Debiased sample variance ratio of q-period to one-period changes.
   */
  ratio: number;
  /**
   * Unadjusted two-sided normal probability for the robust statistic.
   */
  robust_p_value: number;
  /**
   * Heteroskedasticity-robust Lo–MacKinlay statistic.
   */
  robust_statistic: number;
  /**
   * Homoskedastic Lo–MacKinlay statistic.
   */
  statistic: number;
  /**
   * Optional simulated absolute robust statistic test with drift refitted in each draw.
   */
  wild_test?: SimulatedTail | null;
  /**
   * Wright tests in R1, R2, S1, S2 order.
   */
  wright: WrightRatio[];
}
/**
 * One of the four rank or sign tests at a specified horizon.
 */
export interface WrightRatio {
  /**
   * Sum of squared overlapping score sums divided by q times the score sum of squares.
   */
  ratio: number;
  /**
   * Score type and critical-value source.
   */
  score: WrightScore;
  /**
   * Signed standardized departure of the score ratio from one.
   */
  statistic: number;
  /**
   * Conditional permutation or random-sign inference on the absolute statistic.
   */
  test: SimulatedTail;
}
/**
 * Separation of two diagonal variance profiles.
 */
export interface VariancePair {
  /**
   * Number of independent log-ratio contrasts under the Wald null.
   */
  df?: number | null;
  /**
   * Euclidean profile distance divided by the larger norm or one, whichever is larger.
   */
  distance: number;
  /**
   * Whether the profiles differ by more than the supplied numerical tolerance.
   */
  distinct: boolean;
  /**
   * First zero-based shock index.
   */
  first: number;
  /**
   * Asymptotic upper chi-square probability conditional on the estimated directions.
   */
  p_value?: number | null;
  /**
   * Second zero-based shock index.
   */
  second: number;
  /**
   * Gaussian Wald statistic for a common variance ratio across hard regimes, when defined.
   */
  statistic?: number | null;
}
/**
 * Estimated proxy paths in drivers where applicable, pooled unit-variance structural shocks, impact and whitening matrices, joint diagonalization residual, per-component moment profiles, pairwise separation diagnostics and an identified flag. Equal variance profiles leave directions unresolved. Gaussian variance-ratio tests apply to external regimes only.
 */
export interface VarianceShiftFit {
  /**
   * Estimated driver paths by date, if a proxy was fitted. Two smoothed state probabilities
   * for Markov switching, or one log variance for GARCH or stochastic volatility.
   */
  drivers?: number[][] | null;
  /**
   * True only when every pair has numerically distinct profiles.
   */
  identified: boolean;
  /**
   * Contemporaneous effects in variable by shock order.
   */
  impact: number[][];
  /**
   * Number of joint Jacobi sweeps.
   */
  iterations: number;
  /**
   * Sample means subtracted before whitening.
   */
  means: number[];
  /**
   * Moment labels in profile column order.
   */
  moments: string[];
  /**
   * Number of innovation rows before lag trimming.
   */
  n_obs: number;
  /**
   * Reduced-form series order.
   */
  names: string[];
  /**
   * Pairwise numerical and conditional statistical evidence.
   */
  pairs: VariancePair[];
  /**
   * Shock by moment diagonal entries. Regime profiles are normalized by pooled variances.
   */
  profiles: number[][];
  /**
   * Sum of squared off-diagonal elements across moment matrices.
   */
  residual: number;
  /**
   * Structural innovations with pooled unit variance, date by shock.
   */
  shocks: number[][];
  /**
   * Pooled inverse Cholesky transform, whitened coordinate by variable.
   */
  whitening: number[][];
}
/**
 * Identify structural shock directions from changes in innovation variances.
 */
export interface VarianceShiftSpec {
  /**
   * Flat row-major fitted innovations, at least eight rows and two to five columns.
   */
  innovations: number[];
  /**
   * Variance variation used to identify shock directions.
   */
  method: VarianceShiftMethod;
  /**
   * Unique reduced-form labels in column order.
   */
  names: string[];
  /**
   * Relative separation threshold in (0,1) for declaring two profiles distinct.
   */
  tolerance: number;
}
/**
 * Ordered overlapping debiased variance ratios with homoskedastic and robust two-sided normal tests, both Chow–Denning maximum absolute tests with Sidak calibration, and Wright rank, normal-score and sign tests. Simulated absolute-statistic probabilities use inclusive add-one tails. Rank permutations condition on observed ties. Optional wild results include joint and horizon-specific tests.
 */
export interface VarianceTestsFit {
  /**
   * Maximum absolute homoskedastic test across supplied horizons.
   */
  chow_denning: number;
  /**
   * Asymptotic joint probability from the studentized maximum modulus bound.
   */
  chow_denning_p_value: number;
  /**
   * Asymptotic reference distributions for individual and joint tests.
   */
  critical_source: string;
  /**
   * Drift convention for variance ratios.
   */
  deterministic: string;
  /**
   * Date of the first level.
   */
  first: number;
  /**
   * Shared Šidák critical value for both maximum tests.
   */
  joint_critical: number;
  /**
   * Optional wild calibration of the maximum absolute robust statistic.
   */
  joint_wild_test?: SimulatedTail | null;
  /**
   * Horizon selection convention.
   */
  lag_selection: string;
  /**
   * Last level and common final response date.
   */
  last: number;
  /**
   * Critical probability for individual and joint thresholds.
   */
  level: number;
  /**
   * Original level count, one greater than the number of increments.
   */
  n_obs: number;
  /**
   * Critical absolute statistic for each individual Lo–MacKinlay test.
   */
  normal_critical: number;
  /**
   * Variance-scaling null. Wright tests make additional exchangeability or sign assumptions.
   */
  null: string;
  /**
   * Number of replications per simulated null.
   */
  replications: number;
  /**
   * Maximum absolute robust test across supplied horizons.
   */
  robust_chow_denning: number;
  /**
   * Corresponding asymptotic joint probability for the robust statistic.
   */
  robust_chow_denning_p_value: number;
  /**
   * Seed for rank permutations, signs and wild multipliers on independent PCG64 streams.
   */
  seed: number;
  /**
   * Two-sided tests at each horizon, maximum absolute statistics for joint tests.
   */
  tail: string;
  /**
   * Horizon results in supplied order.
   */
  tests: VarianceHorizon[];
  /**
   * Optional Kim multiplier distribution.
   */
  wild?: VarianceWild | null;
}
/**
 * Test random-walk scaling jointly and by horizon using Lo–MacKinlay, Chow–Denning and Wright statistics.
 */
export interface VarianceTestsSpec {
  /**
   * Signed date of the first level, increasing one unit per observation. Defaults to zero.
   */
  first?: number;
  /**
   * Distinct holding periods in [2, number of increments), preserving input order.
   */
  horizons: number[];
  /**
   * Upper critical probability in (0, B / (B+1)], default 0.95.
   */
  level?: number;
  /**
   * Number B of simulated paths for each simulated law, at least two.
   */
  replications: number;
  /**
   * PCG64 seed from zero through 2^53 − 1.
   */
  seed: number;
  /**
   * Optional Kim bootstrap of the heteroskedasticity-robust statistics.
   */
  wild?: VarianceWild | null;
  /**
   * Equally spaced levels in chronological order. Use log prices for log returns.
   */
  y: number[];
}
/**
 * Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts.
 */
export interface VecmFit {
  /**
   * Adjustment matrix alpha, flattened by equation then relation.
   */
  adjustment: number[];
  /**
   * Maximum-likelihood residual covariance, row-major with divisor n_obs.
   */
  covariance: number[];
  /**
   * Future levels by horizon then series in original units if supported.
   */
  forecasts?: number[] | null;
  /**
   * Intercept per change equation in original units, zero when excluded.
   */
  intercept: number[];
  /**
   * Number of relations imposed at estimation.
   */
  rank: number;
  /**
   * Rank tests and directions. The first rank vectors give the rows of beta transpose.
   */
  relation: JohansenTest;
  /**
   * Innovation rows by date then series after dropping p initial observations.
   */
  residuals: number[];
  /**
   * Coefficients on lagged changes by equation, lag 1 through p − 1, then series.
   */
  short_run: number[];
  /**
   * Radius of the spread and lagged-change dynamics excluding the common unit roots.
   */
  transitory_radius: number;
  /**
   * Linear time coefficient per equation, with time one at the first level observation.
   */
  trend: number[];
  /**
   * Reason the forecast is withheld, if any.
   */
  unavailable?: string | null;
}
/**
 * Consecutive labelled series in levels, lag order, cointegrating rank and forecast horizon in periods.
 */
export interface VecmSpec {
  /**
   * Number of periods to project, zero for estimation only.
   */
  horizon: number;
  /**
   * Consecutive equally spaced levels, one row per date (oldest first) with
   * one value per series in `system.names` order.
   */
  levels: number[][];
  /**
   * Prespecified number of cointegrating relations, strictly between zero and the series count.
   */
  rank: number;
  /**
   * Column names, positive levels order p and unrestricted deterministic terms.
   */
  system: JohansenSpec;
}
/**
 * Gaussian C-vine partial correlations and conditional target probabilities.
 */
export interface VineFit {
  /**
   * Partial correlations in tree order. Row i contains edges from root i
   * to columns i+1 onward, conditional on columns before i.
   */
  correlations: number[][];
  /**
   * Conditional probabilities for the last column, starting at the first held-out row.
   */
  probabilities: number[];
}
/**
 * Ordered columns, training cutoff, conditional pair families and fixed Student t degrees of freedom when requested.
 */
export interface VineSpec {
  /**
   * Distinct labels in root order, target last.
   */
  names: string[];
  /**
   * Edge-specific family assignments or a shared candidate set.
   */
  selection: VineSelection;
  /**
   * Common fixed Student t degrees of freedom, greater than two. Required
   * exactly when Student t is requested. Omit for other families.
   */
  student_df?: number | null;
  /**
   * Formation prefix length, greater than column count and leaving a holdout.
   */
  training: number;
}
/**
 * Monthly source IDs in row order, interpolation and carry dates, training quarters, fitted coefficients, exclusions and the median estimate in target units, null without eligible equations.
 */
export interface VintageBridgeFit {
  /**
   * Inclusive publication day.
   */
  cutoff: number;
  /**
   * Individual equations in indicator order, including failures.
   */
  equations: PairwiseBridge[];
  /**
   * First monthly ordinal represented.
   */
  first_month: number;
  /**
   * Target quarter's closing month.
   */
  month: number;
  /**
   * Target and indicator column order.
   */
  names: string[];
  /**
   * Raw sum of squares penalty applied to each slope.
   */
  ridge: number;
  /**
   * Original source IDs by month then column, null for missing or imputed cells.
   */
  source_ids: (string | null)[];
  /**
   * Median in quarterly target units, absent if every equation was excluded.
   */
  value?: number | null;
}
/**
 * Estimate a quarterly target from lagged monthly indicators visible at one publication cutoff.
 */
export interface VintageBridgeSpec {
  /**
   * Maximum number of trailing months filled from the final visible indicator.
   */
  carry: number;
  /**
   * Inclusive publication cutoff in days since 1970-01-01.
   */
  cutoff: number;
  /**
   * First included monthly ordinal, with month zero the first month of a quarter.
   */
  first_month: number;
  /**
   * Linearly interpolate internal indicator gaps between visible observations.
   */
  interpolate: boolean;
  /**
   * One nonnegative month lag from quarter close per indicator, in series order.
   */
  lags: number[];
  /**
   * Required matched historical quarters per indicator, at least three.
   */
  min_history: number;
  /**
   * Closing month of the unpublished quarter, congruent to two modulo three.
   */
  month: number;
  /**
   * Unsorted original observations and revisions with publication days.
   */
  releases: FactorRelease[];
  /**
   * Nonnegative raw sum-of-squares penalty per squared slope, intercept exempt.
   */
  ridge: number;
  /**
   * Quarterly target first, then one or more monthly indicators.
   */
  series: FactorSeries[];
}
/**
 * Linear restrictions and their target values in coefficient order.
 */
export interface WaldSpec {
  /**
   * One independent row of R per hypothesis, with one entry per fitted coefficient.
   */
  restrictions: number[][];
  /**
   * Right-hand side r in the same order and units as the linear combinations.
   */
  targets: number[];
}
/**
 * One-way clustered OLS design, coefficient grid and wild multiplier schedule.
 */
export interface WildClusterSpec {
  /**
   * Signed group identifier per row, with at least two distinct groups.
   */
  clusters: number[];
  /**
   * At least two draws for fixed schedules, one code per ascending cluster ID.
   * Leave empty for exact or seeded schedules. Reuse the schedule across all nulls.
   */
  draws?: number[][];
  /**
   * Add a leading constant named `intercept`.
   */
  intercept: boolean;
  /**
   * Confidence level strictly between zero and one.
   */
  level: number;
  /**
   * Distinct slope names in predictor order, excluding the optional constant.
   */
  names: string[];
  /**
   * Nonempty strictly increasing candidate values in coefficient units.
   */
  nulls: number[];
  /**
   * Number of simulated draws, at least two. Omit for exact or fixed schedules.
   */
  replications?: number | null;
  /**
   * Impose each null in the residual fit (WCR), or reuse OLS residuals (WCU).
   */
  restricted: boolean;
  /**
   * Unsigned PCG64 seed for simulated Rademacher or Webb draws. Supply only with replications.
   */
  seed?: number | null;
  /**
   * Exact coefficient name to test, including the constant if fitted.
   */
  term: string;
  /**
   * Enumerate signs, replay supplied codes or sample multipliers with replacement.
   */
  weights: WildWeights;
}
/**
 * CR1 wild cluster tail counts, probabilities and grid membership.
 */
export interface WildClusterTest {
  /**
   * Grid membership where the p-value exceeds one minus the level. No interpolation.
   */
  accepted: boolean[];
  /**
   * Number of independent groups.
   */
  cluster_count: number;
  /**
   * Unrestricted OLS coefficient.
   */
  estimate: number;
  /**
   * Counts of absolute bootstrap statistics at least as extreme, including ties.
   */
  exceedances: number[];
  /**
   * Requested coverage fraction.
   */
  level: number;
  /**
   * Tested values in coefficient units.
   */
  nulls: number[];
  /**
   * Empirical two-sided tail fractions without a pseudocount.
   */
  p_values: number[];
  /**
   * Number of equally weighted draws per candidate.
   */
  replications: number;
  /**
   * Whether each pilot imposed the candidate restriction.
   */
  restricted: boolean;
  /**
   * PCG64 seed for simulated schedules, absent for enumeration or fixed codes.
   */
  seed?: number | null;
  /**
   * Observed signed t statistics.
   */
  statistics: number[];
  /**
   * One-way CR1 standard error in coefficient units.
   */
  std_error: number;
  /**
   * Tested coefficient label.
   */
  term: string;
  /**
   * Inference limitations from the original clustered regression.
   */
  warnings: string[];
  /**
   * Multiplier law and enumeration policy.
   */
  weights: WildWeights;
}
