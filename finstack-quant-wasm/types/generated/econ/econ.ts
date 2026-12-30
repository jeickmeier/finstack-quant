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
export type BellmanMethod = "value_iteration" | "policy_iteration";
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
 * Count likelihood with a log link.
 */
export type CountModel = "poisson" | "nb2";
/**
 * Compact kernels for local cutoff regressions.
 */
export type CutoffKernel = "triangular" | "uniform" | "epanechnikov";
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
 * Which links to attenuate when measuring hypothetical extraction losses.
 */
export type ExtractionMode = "complete" | "backward" | "forward" | "partial";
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
 * How a series measures the monthly common factors, newest month first.
 */
export type FactorAggregation = "monthly" | "stock" | "sum" | "average" | "growth";
/**
 * Terminal event for a traded security. The issuer may continue to trade other instruments.
 */
export type SignalExitKind = "default" | "delisting";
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
 * Position relative to the mean backward and forward linkage among active sectors.
 */
export type Linkage = "key" | "backward" | "forward" | "independent" | "inactive";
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
 * Screen complete post-training parameter paths using frozen-date companion roots.
 */
export type TvpStability = "all" | "terminal" | "every_date";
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
   */
  final_demand: number[];
  /**
   * Nonnegative gross output per sector.
   */
  output: number[];
  /**
   * Primary inputs, subtracted from gross output to set intermediate purchases.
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
   * Balanced matrix with unchanged structural zeros.
   */
  transactions: number[][];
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
   * Choose simultaneous value updates or Howard policy iteration.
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
   * Provenance and units when available.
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
 * Fixed-effects estimates, covariance and panel support diagnostics.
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
 * Signed real and imaginary weights, absolute gain and phase in radians for each frequency. Phase is unavailable at transfer zeros. Symmetric negative responses carry phase pi.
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
 * Selected row-major impact factor, admissible factors and orthogonal rotations, unit shock scales, response envelopes from zero through H in horizon, response, shock order, restriction rejection counts, structural system coefficients, maximum share or proxy relevance and confidence sets where applicable. Sampled envelopes describe the retained draws only. Only the target column is identified by a single proxy or maximum-share criterion.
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
 * Instrumental-variable estimates, covariance and first-stage diagnostics.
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
 * Log odds coefficients, event probabilities, log likelihood and optional standard errors.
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
 * Training means and scales, loadings, scores, residuals and retained variance.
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
 * Responses in outcome units per shock unit and dependence-aware inference by horizon.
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
 * Conditional quantile coefficients, fitted values and solver diagnostics.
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
 * State estimates, transition probabilities and separate filtered and retrospective probabilities.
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
 * Coverage, breach independence and joint expected-shortfall calibration diagnostics.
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
 * Dated risk forecasts, evaluation sample and coverage diagnostics.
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
 * Huber coefficients, final observation weights, residual scale and optional uncertainty.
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
 * Time-indexed coefficient estimates and pointwise intervals by regression window.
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
 * Fit or evaluate a multiplicative seasonal ARIMA with optional level regressors and forecast restored levels.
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
 * Components, reconstructed original values and adjusted levels with seasonality and calendar effects removed.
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
 * Fitted SARIMA and selection details, dated effects and preadjusted series, chronological forecasts and backcasts, actual method and components on the original scale. Logs use multiplicative factors and median predictions. Calendar and seasonality are removed from adjusted values. Revision differences use full minus earlier adjusted values. Failed extraction returns a diagnostic without substituted components. X-11 diagnostics give actual spans, selection ratios and observation weights.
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
 * One-sided Fourier powers, optional cross spectrum, phase, gain and coherence.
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
 * Ranks and spectra by block, scores by date, original-unit loadings by series, reconstructed levels and residuals. Optional forecasts include pointwise intervals and recursive panel responses to score innovations.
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
 * Model parameters, training likelihood and diagnostics, modeled periods, predicted, filtered and smoothed probabilities by date and state, the next state prior and optional simulated forecast summaries in outcome units. The smoother conditions on all rows. Estimated labels ascend by the regression mean at training-average predictors. Fixed labels follow supplied order. Retained draws are replication by horizon.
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
 * Training parameters, smoothed posterior means by date, stability frequencies, recursive responses and FEVD at requested dates, conditional forecasts with terminal parameters frozen, predictive summaries with future shocks and state variation, retention counts and optional paths. Response axes are horizon from zero, response and shock. An empty stability selection fails.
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
 * Conditional variance and volatility predictions at each forecast horizon.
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
