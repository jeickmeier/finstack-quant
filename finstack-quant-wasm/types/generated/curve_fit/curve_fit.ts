// Generated from the finstack-quant-curve_fit JSON schemas by scripts/generate-contract-types.mjs. Do not edit.

/**
 * Basis of a spline term.
 */
export type Basis = "natural_cubic";
/**
 * How rows are grouped into cohorts.
 *
 * Every cohort is fitted on its own. Results, diagnostics and published
 * rows follow the declared order.
 */
export type Cohort =
  | {
      /**
       * Name of the string column holding each row's cohort.
       */
      column: string;
      /**
       * Declared cohorts in output order: nonempty, unique, each nonempty.
       * A value in the data that is not declared is an error.
       */
      levels: string[];
      mode: "independent";
    }
  | {
      /**
       * Name the single cohort takes in every output; nonempty.
       */
      label: string;
      mode: "pooled";
    };
/**
 * How a cohort's fit ended.
 */
export type Outcome =
  | {
      status: "converged";
    }
  | {
      status: "not_converged";
    }
  | {
      /**
       * The identifiability check that failed.
       */
      check: IdentifiabilityCheck;
      status: "unidentified";
    }
  | {
      status: "no_data";
    };
/**
 * An identifiability check a cohort can fail.
 */
export type IdentifiabilityCheck = "distinct_x" | "pivot";
/**
 * Value of one hyperparameter: finite and not negative. Zero switches the
 * penalty off.
 */
export type Hyperparameter =
  | {
      scalar: number;
    }
  | {
      per_cohort: {
        [k: string]: number;
      };
    };
/**
 * Loss applied to residuals on the fitting scale.
 */
export type Loss =
  | {
      kind: "squared";
    }
  | {
      /**
       * Number of reweighted solves after which the scale is frozen. Zero
       * takes the scale from the squared-loss residuals and never updates
       * it. Must be below `control.max_iterations`. The fit depends on
       * it, so it is part of the model.
       */
      burn_in: number;
      /**
       * Smallest threshold, on the fitting scale; finite and positive.
       */
      floor: number;
      kind: "huber";
      /**
       * Threshold as a multiple of the residual scale; finite and
       * positive.
       */
      multiple: number;
    };
/**
 * Transform of the response from the published scale to the fitting scale.
 */
export type Transform = "identity";
/**
 * Exact schema marker of a persisted [`ModelSpec`].
 */
export type ModelSpecSchema = "finstack_quant.curve_fit_spec/1";
/**
 * One additive component of the prediction.
 */
export type Term =
  | {
      /**
       * The spline basis.
       */
      basis: Basis;
      kind: "spline";
      /**
       * Where the knots come from.
       */
      knots: Knots;
      /**
       * Term name, unique within the spec.
       */
      name: string;
      /**
       * Penalties on this term; only `curvature` applies to a spline.
       */
      penalties: Penalty[];
      /**
       * Name of the numeric column the curve is a function of.
       */
      x: string;
    }
  | {
      /**
       * Name of the string column holding each row's level.
       */
      column: string;
      kind: "categorical";
      /**
       * Term name, unique within the spec.
       */
      name: string;
      /**
       * Penalties on this term; only `ridge` applies to a categorical.
       */
      penalties: Penalty[];
      /**
       * What a level absent from a cohort's training rows means at
       * prediction and serving.
       */
      unseen: Unseen;
    };
/**
 * A quadratic penalty on one term's coefficients.
 *
 * A penalty weight is not scale-free: the data term scales with the
 * observation weights, and the curvature penalty integrates over `x`, so a
 * weight chosen for one weight scheme and one unit of `x` is wrong for
 * another.
 */
export type Penalty =
  | {
      kind: "curvature";
      /**
       * Key of the hyperparameter in `search` that weights this penalty.
       */
      weight: string;
    }
  | {
      kind: "ridge";
      /**
       * Key of the hyperparameter in `search` that weights this penalty.
       */
      weight: string;
    };
/**
 * What a categorical level absent from a cohort's training rows means.
 */
export type Unseen = "error" | "zero";
/**
 * How the weight column becomes observation weights.
 *
 * Either scheme is applied per cohort.
 */
export type Weights =
  | {
      /**
       * Name of the numeric column of strictly positive weights.
       */
      column: string;
      kind: "raw";
    }
  | {
      /**
       * Name of the numeric column of strictly positive weights.
       */
      column: string;
      kind: "effective_sample_size";
    };

/**
 * What a fit recorded about one cohort.
 */
export interface CohortSummary {
  /**
   * The cohort's label: a declared level, or the pooled label.
   */
  cohort: string;
  /**
   * Effective degrees of freedom `trace((H'WH + P)^-1 H'WH)`, with `W` the
   * observation weights times the final robustness weights. Present only
   * for a converged cohort.
   */
  degrees_of_freedom?: number | null;
  /**
   * Kish effective sample size `(sum w)^2 / sum w^2` of the cohort's
   * weights; zero for a cohort with no rows.
   */
  effective_sample_size: number;
  /**
   * Number of reweighted solves run. Zero under squared loss, and for a
   * cohort that was not solved.
   */
  iterations: number;
  /**
   * Smallest Cholesky pivot of the penalized matrix, scaled to a unit
   * diagonal and eliminated with diagonal pivoting, over every solve of
   * the cohort. For an unidentified cohort it is the pivot that failed,
   * which is negative when the factorization met a negative diagonal.
   * Absent for a cohort that was not solved.
   */
  min_pivot?: number | null;
  /**
   * Number of training rows in the cohort.
   */
  observations: number;
  /**
   * How the cohort's fit ended.
   */
  outcome: Outcome;
  /**
   * Residual scale the Huber threshold was last set from, on the fitting
   * scale: 1.4826 times the weighted median absolute deviation. Absent
   * under squared loss and for a cohort whose first solve was rejected.
   */
  scale?: number | null;
  /**
   * Huber threshold `max(floor, multiple * scale)` on the fitting scale.
   * Absent whenever `scale` is.
   */
  threshold?: number | null;
  /**
   * Sum of the weight column over the cohort's rows, as given.
   */
  weight_sum: number;
}
/**
 * Per-cohort outcomes and diagnostics of a curve fit.
 */
export interface Diagnostics {
  /**
   * One summary per declared cohort, in the order the spec declares them.
   */
  cohorts: CohortSummary[];
}
/**
 * Where a spline's knots come from.
 */
export interface Knots {
  kind: "fixed";
  /**
   * Knot positions in the units of the spline's `x` column: finite,
   * strictly increasing, at least three.
   */
  values: number[];
}
/**
 * Declarative specification of a penalized additive curve fit.
 */
export interface ModelSpec {
  /**
   * How rows are grouped into cohorts, and the order results follow.
   */
  cohort: Cohort;
  /**
   * Tolerance, iteration budget and identifiability threshold.
   */
  control: SolveControl;
  /**
   * The loss applied to residuals on the fitting scale.
   */
  loss: Loss;
  /**
   * The response column, its transform and its unit label.
   */
  response: ResponseSpec;
  /**
   * Contract marker; always `"finstack_quant.curve_fit_spec/1"`.
   */
  schema: ModelSpecSchema;
  /**
   * Where every hyperparameter a penalty names takes its value.
   */
  search: Search;
  /**
   * Additive terms. Exactly one is a spline, which carries the level.
   */
  terms: Term[];
  /**
   * How the weight column becomes observation weights.
   */
  weights: Weights;
}
/**
 * Numerical controls of a fit. None has a default.
 */
export interface SolveControl {
  /**
   * Largest number of reweighted solves; at least one.
   */
  max_iterations: number;
  /**
   * Smallest Cholesky pivot accepted for the penalized matrix, after it
   * is scaled to a unit diagonal and with its coefficients eliminated in
   * the order of diagonal pivoting. A cohort below it is reported as
   * unidentified. Strictly between zero and one.
   */
  min_pivot: number;
  /**
   * Convergence tolerance of the reweighting loop: the largest absolute
   * coefficient change relative to the largest absolute coefficient.
   * Strictly between zero and one.
   */
  tolerance: number;
}
/**
 * The response column and the scale it is fitted on.
 */
export interface ResponseSpec {
  /**
   * Name of the numeric column holding the response.
   */
  column: string;
  /**
   * Transform from the published scale to the fitting scale.
   */
  transform: Transform;
  /**
   * Caller-declared unit label, carried to the outputs unchanged. The
   * toolkit never converts units.
   */
  unit: string;
}
/**
 * Where hyperparameters take their values.
 */
export interface Search {
  kind: "fixed";
  /**
   * Value of each hyperparameter, by the key penalties name. Every
   * key a penalty names must be present, and no other.
   */
  values: {
    [k: string]: Hyperparameter;
  };
}
