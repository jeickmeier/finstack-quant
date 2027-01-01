// Generated from the finstack-quant-curve_fit JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as _common from '../_common.js';

export type {
  DateWire,
} from '../_common.js';

/**
 * Basis of a spline term.
 */
export type Basis = "natural_cubic";
/**
 * How rows are grouped into cohorts.
 *
 * Results, diagnostics and published rows follow the declared order in
 * every mode.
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
       * Name of the string column holding each row's cohort.
       */
      column: string;
      /**
       * Declared cohorts in output order: nonempty, unique, each nonempty.
       * A value in the data that is not declared is an error.
       */
      levels: string[];
      mode: "joint";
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
    }
  | {
      /**
       * What the solver did.
       */
      failure: SolveFailure;
      status: "solve_failed";
    };
/**
 * An identifiability check a cohort can fail.
 */
export type IdentifiabilityCheck = "distinct_x" | "pivot" | "knots";
/**
 * What the solver of a constrained fit did when it gave no fit.
 */
export type SolveFailure = "stopped" | "row_outside_tolerance";
/**
 * Which point of the high side meets which point of the low side.
 */
export type Pairing = "same" | "consecutive";
/**
 * Where the points of a grid come from.
 */
export type GridPoints =
  | {
      kind: "fixed";
      /**
       * The points, in the units of the spline's `x` column: finite,
       * strictly increasing, at least one, and at least two under the
       * `consecutive` pairing. A point outside a side's supported range
       * is read at the nearer end of that range.
       */
      values: number[];
    }
  | {
      kind: "stepped";
      /**
       * Which span of the two sides' supported ranges the points cover.
       * A constant side has no range, and the span is then the other
       * side's range.
       */
      over: GridSpan;
      /**
       * Distance between generated points, in the units of the spline's
       * `x` column; finite and positive.
       */
      step: number;
    };
/**
 * The span of `x` a stepped grid covers.
 */
export type GridSpan = "overlap" | "union";
/**
 * One side of a comparison.
 */
export type Side =
  | {
      /**
       * Label of the cohort: a declared level, or the pooled label.
       */
      cohort: string;
      /**
       * One entry for every categorical term of the spec, in any order.
       * Nothing is defaulted: a term left out is an error.
       */
      effects: TemplateEffect[];
      kind: "row";
    }
  | {
      kind: "constant";
      /**
       * The number, on the fitting scale; finite.
       */
      value: number;
    };
/**
 * How one categorical term enters a hypothetical observation.
 */
export type TemplateEffect =
  | {
      kind: "average";
      /**
       * Name of the categorical term.
       */
      term: string;
    }
  | {
      kind: "level";
      /**
       * The level, as it appears in the term's column; nonempty.
       */
      level: string;
      /**
       * Name of the categorical term.
       */
      term: string;
    }
  | {
      kind: "mix";
      /**
       * Share of each level: finite, not negative, summing to one
       * within `1e-9`. At least one level.
       */
      shares: {
        [k: string]: number;
      };
      /**
       * Name of the categorical term.
       */
      term: string;
    };
/**
 * How the difference of a comparison relates to its gap.
 */
export type Relation = "ge" | "eq";
/**
 * Whether a fit was held to a comparison.
 */
export type ConstraintOutcome =
  | {
      status: "enforced";
    }
  | {
      /**
       * Why it gave no rows.
       */
      reason: SkipReason;
      status: "skipped";
    };
/**
 * Why a comparison gave no rows.
 */
export type SkipReason = "cohort_not_fitted" | "unseen_level" | "empty_grid";
/**
 * One constraint on the fitted curves.
 */
export type ConstraintSpec =
  | {
      /**
       * The difference `high - low` asked for, on the fitting scale; finite.
       * Zero asks for an order with no margin.
       */
      gap: number;
      /**
       * The points the comparison is made at.
       */
      grid: Grid;
      /**
       * The side that must not be smaller.
       */
      high: Side;
      kind: "compare";
      /**
       * The side that must not be larger.
       */
      low: Side;
      /**
       * Name of the constraint, unique among the spec's constraints. Errors
       * and diagnostics report it.
       */
      name: string;
      /**
       * Whether the difference is at least the gap or equal to it.
       */
      relation: Relation;
    }
  | {
      /**
       * Cohorts in the order asked for, the one with the lowest values
       * first: declared, distinct, at least one. `cohort.levels` is an
       * output order and says nothing here.
       */
      across: string[];
      /**
       * The difference asked for at every step of the ladder, on the fitting
       * scale; finite.
       */
      gap: number;
      /**
       * The points every comparison is made at.
       */
      grid: Grid;
      kind: "ordered_ladder";
      /**
       * Name of the constraint, unique among the spec's constraints. Every
       * comparison the ladder stands for carries it.
       */
      name: string;
      /**
       * How every other categorical term enters both sides of every
       * comparison: one entry for each categorical term but the one `within`
       * names, in any order.
       */
      others: TemplateEffect[];
      /**
       * The categorical term ordered inside each cohort, with its levels;
       * `null` for an order across cohorts only. The key itself is required.
       */
      within: OrderedLevels | null;
    };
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
 * Where a spline's knots come from.
 */
export type Knots =
  | {
      kind: "fixed";
      /**
       * Knot positions in the units of the spline's `x` column: finite,
       * strictly increasing, at least three.
       */
      values: number[];
    }
  | {
      /**
       * Candidate knot positions in the units of the spline's `x`
       * column: finite, strictly increasing, at least three.
       */
      candidates: number[];
      kind: "support";
      /**
       * Fewest training rows of a cohort a candidate's cell must hold
       * for the cohort to keep the candidate. At least one.
       */
      min_count: number;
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
 * Where hyperparameters take their values.
 */
export type Search = {
  kind: "fixed";
  /**
   * Value of each hyperparameter, by the key penalties name. Every
   * key a penalty names must be present, and no other.
   */
  values: {
    [k: string]: Hyperparameter;
  };
};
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
       * Whether each cohort has its own curve or all cohorts share one.
       * Each cohort is evaluated on its own supported range either way.
       */
      scope: Scope;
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
       * Whether each cohort has its own effects or all cohorts share one
       * set.
       */
      scope: Scope;
      /**
       * What a level absent from the term's training rows means at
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
 * Whether a term's coefficients belong to one cohort or to all of them.
 */
export type Scope = "per_cohort" | "shared";
/**
 * What predicting or serving a categorical level absent from the term's
 * training rows means: a cohort's rows under scope `per_cohort`, the rows of
 * every fitted cohort under scope `shared`. A constraint that names such a
 * level is skipped under either policy.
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
 * Exact schema marker of a persisted [`PublishedCurve`].
 */
export type PublishedCurveSchema = "finstack_quant.curve_fit_published_curve/1";

/**
 * The tabulated curve of one converged cohort.
 */
export interface CohortCurve {
  /**
   * Every level's effect in every categorical term, in term order and
   * then in level order. The levels of a term are those its training
   * rows held: the cohort's own rows, or the rows of every fitted cohort
   * for a `shared` term, whose effects each cohort repeats so that it is
   * served on its own.
   */
  effects: Effect[];
  /**
   * The base curve at its nodes, `x` strictly ascending: every knot of
   * the cohort (under `support` knots, the candidates it kept), plus each
   * range end that is not within `1e-6` of the node span of a node
   * already present. A node outside `[x_min, x_max]` is an interpolation
   * node only; the curve is never served there.
   */
  nodes: CurvePoint[];
  /**
   * Largest `x` among the cohort's training rows; the curve is flat above
   * it.
   */
  x_max: number;
  /**
   * Smallest `x` among the cohort's training rows. Serving clamps `x` to
   * `[x_min, x_max]`, so the curve is flat below it.
   */
  x_min: number;
}
/**
 * The effect of one level of one categorical term in one cohort.
 */
export interface Effect {
  /**
   * The level, as it appeared in the term's column.
   */
  level: string;
  /**
   * Name of the categorical term.
   */
  term: string;
  /**
   * The level's offset from the base curve, on the fitting scale. Under
   * the identity transform that is the response's own unit.
   */
  value: number;
}
/**
 * One node of a tabulated base curve.
 */
export interface CurvePoint {
  /**
   * The base curve at the node, in the response's own units: the value
   * at the weighted-average mix of the rows each categorical term was
   * fitted on (the cohort's own, or every fitted cohort's for a `shared`
   * term).
   */
  value: number;
  /**
   * Position of the node, in the units of the spline's `x` column.
   */
  x: number;
}
/**
 * What a fit recorded about one cohort.
 */
export interface CohortSummary {
  /**
   * Number of constraint rows that bind at the fit of the cohort's
   * problem: its own fit, or the one fit of a joint spec, whose cohorts
   * all report the same count. `degrees_of_freedom` does not subtract
   * them, so it overstates the freedom of a fit this count is not zero
   * for. Zero when the spec has no constraint. Present only for a
   * converged cohort.
   */
  binding_rows?: number | null;
  /**
   * The cohort's label: a declared level, or the pooled label.
   */
  cohort: string;
  /**
   * Effective degrees of freedom `trace((H'WH + P)^-1 H'WH)`, with `W` the
   * observation weights times the final robustness weights. In a joint
   * fit it is the part of that trace on the cohort's own coefficients;
   * the coefficients of shared terms are counted in
   * [`Diagnostics::shared_degrees_of_freedom`]. Present only for a
   * converged cohort.
   */
  degrees_of_freedom?: number | null;
  /**
   * Kish effective sample size `(sum w)^2 / sum w^2` of the cohort's
   * weights; zero for a cohort with no rows.
   */
  effective_sample_size: number;
  /**
   * Number of reweighted solves run. Zero under squared loss, and for a
   * cohort that was not solved. The cohorts of a joint fit share one
   * solve and report its count.
   */
  iterations: number;
  /**
   * The knots the cohort's rows give its spline, ascending and in the
   * units of the spline's `x` column: the spec's `fixed` knots as they
   * are, or the `support` candidates the rows support. Under `support`
   * knots a list of fewer than three is the outcome `unidentified` with
   * the check `knots`, and says which candidates were kept. Empty for a
   * cohort with no rows.
   */
  knots: number[];
  /**
   * Smallest value of the served base curve over the check grid, in the
   * response's own units. The grid cuts every interval between two
   * neighboring nodes of the tabulated curve into eight equal steps. A
   * negative value flags a curve that goes below zero. Present only for
   * a converged cohort.
   */
  min_curve_value?: number | null;
  /**
   * Smallest Cholesky pivot of the penalized matrix, scaled to a unit
   * diagonal and eliminated with diagonal pivoting, over every solve of
   * the cohort. For an unidentified cohort it is the pivot that failed,
   * which is negative when the factorization met a negative diagonal.
   * The cohorts of a joint fit share one matrix and report its pivot.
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
   * Largest absolute difference over the same check grid between the
   * served base curve, interpolated through the published nodes, and the
   * fitted one, in the response's own units. For the natural cubic basis
   * the tabulation is exact, so this is rounding error. Present only for
   * a converged cohort.
   */
  tabulation_error?: number | null;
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
 * One comparison: over the grid, `high - low` is at least `gap`, or equal
 * to it.
 *
 * ```text
 * pairing same:          value(high, x_j)   - value(low, x_j)  >= gap
 * pairing consecutive:   value(high, x_j+1) - value(low, x_j)  >= gap
 * ```
 *
 * A side's value is on the fitting scale and is what the fit serves: the
 * spline is clamped to the supported range of the side's own cohort.
 */
export interface Comparison {
  /**
   * The difference `high - low` asked for, on the fitting scale; finite.
   * Zero asks for an order with no margin.
   */
  gap: number;
  /**
   * The points the comparison is made at.
   */
  grid: Grid;
  /**
   * The side that must not be smaller.
   */
  high: Side;
  /**
   * The side that must not be larger.
   */
  low: Side;
  /**
   * Name of the constraint, unique among the spec's constraints. Errors
   * and diagnostics report it.
   */
  name: string;
  /**
   * Whether the difference is at least the gap or equal to it.
   */
  relation: Relation;
}
/**
 * The points a comparison is made at.
 */
export interface Grid {
  /**
   * Name of the spline's `x` column, which states the units the points
   * are in. It must be the column the spec's spline term reads.
   */
  column: string;
  /**
   * Which point of the high side meets which point of the low side.
   */
  pairing: Pairing;
  /**
   * Where the points come from.
   */
  points: GridPoints;
}
/**
 * One grid row of a comparison at the fit.
 */
export interface ConstraintRow {
  /**
   * Whether the row binds: its slack is within
   * `control.feasibility_tolerance` of zero, and the row involves at
   * least one coefficient. A row both of whose sides are read at the
   * same clamped point of the same curve involves none and never binds.
   */
  binding: boolean;
  /**
   * Where the high side is read, in the units of the spline's `x`
   * column.
   */
  high_x: number;
  /**
   * Where the low side is read. Equal to `high_x` under the `same`
   * pairing, and the grid point before it under `consecutive`.
   */
  low_x: number;
  /**
   * Lagrange multiplier of the row at the weights of the final solve:
   * the rate at which the fit's objective falls as the gap is relaxed.
   * Zero for a row that does not bind. Not unique when rows that bind
   * depend on one another, which a grid denser than the spline produces
   * as a matter of course; the fitted curves and the slacks are unique
   * all the same.
   */
  multiplier: number;
  /**
   * `high - low - gap` at the fit, on the fitting scale: not below minus
   * `control.feasibility_tolerance` under `ge`, and within it of zero
   * under `eq`.
   */
  slack: number;
}
/**
 * The levels of one categorical term in the order a ladder asks for.
 */
export interface OrderedLevels {
  /**
   * Its levels, the one with the lowest values first: nonempty, distinct,
   * at least one. A categorical's levels sort lexicographically, which
   * says nothing here.
   */
  levels: string[];
  /**
   * Name of the categorical term.
   */
  term: string;
}
/**
 * What one comparison of the spec's constraints came to.
 */
export interface ConstraintSummary {
  /**
   * The comparison: a declared one, or one of those a ladder stands for,
   * which carries the ladder's name.
   */
  comparison: Comparison;
  /**
   * Largest amount by which the served curves miss the comparison, on
   * the fitting scale, and zero when it is met wherever it is measured.
   *
   * Under `ge` it is how far `high - low` falls short of the gap on a
   * finer grid: the comparison's own points and both ends of each side's
   * supported range, which span the union of the two ranges, with every
   * interval between them cut into eight equal steps. The fit holds the
   * comparison at its own grid points only, so this is what the grid
   * misses: between its points, and from its ends to the ends of the
   * union. Under the `consecutive` pairing the finer points are compared
   * neighbor to neighbor with an eighth of the gap, which is the grid's
   * own requirement only when the gap is zero or the finer points are
   * the eighths of the grid's own intervals.
   *
   * Under `eq` it is how far `high - low` is from the gap at the
   * comparison's own grid points. The solver checks feasibility at the
   * fitted coefficients. Rounding when tabulating and interpolating
   * the published nodes can make this diagnostic differ from the
   * largest absolute row slack, even beyond the solver tolerance.
   *
   * Absent when the comparison was skipped.
   */
  max_violation?: number | null;
  /**
   * Whether the fit was held to it.
   */
  outcome: ConstraintOutcome;
  /**
   * One entry per grid row, in grid order. Empty when the comparison was
   * skipped.
   */
  rows: ConstraintRow[];
}
/**
 * One point to read from a published curve: a cohort, a position and the levels to add.
 */
export interface CurveQuery {
  /**
   * Label of the cohort to read: a declared level, or the pooled label.
   */
  cohort: string;
  /**
   * Level of each categorical term to add, keyed by term name. A term the
   * map omits contributes zero, which is the cohort's weighted-average
   * mix, so an empty map asks for the base curve.
   */
  levels: {
    [k: string]: string;
  };
  /**
   * Where to read the curve, in the units of the spline's `x` column. It
   * is clamped to the cohort's supported range.
   */
  x: number;
}
/**
 * Per-cohort outcomes and diagnostics of a curve fit.
 */
export interface Diagnostics {
  /**
   * One summary per declared cohort, in the order the spec declares them.
   */
  cohorts: CohortSummary[];
  /**
   * One summary per plain comparison of the spec's constraints, in
   * declared order, with each ladder replaced by the comparisons it
   * stands for. Empty when the spec has no constraint.
   */
  constraints: ConstraintSummary[];
  /**
   * The part of a joint fit's effective degrees of freedom that lies on
   * the coefficients of its `shared` terms, which no cohort owns. The
   * cohorts' own `degrees_of_freedom` and this number add up to the trace
   * of the joint fit. Zero when no term is shared. Present only for a
   * joint fit that converged.
   */
  shared_degrees_of_freedom?: number | null;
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
   * Orders, bounds and pins the fitted curves are held to, on the
   * fitting scale. An empty list means none, and the fit is then the
   * unconstrained one.
   */
  constraints: ConstraintSpec[];
  /**
   * Tolerances, iteration budget and identifiability threshold.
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
   * How far a constraint row may be from satisfied, on the fitting
   * scale: an inequality holds when its slack is no less than minus this
   * tolerance, an equality when its slack is within it of zero, and a
   * row binds when its slack is within it of zero. Finite and positive.
   * Required even when the spec has no constraints.
   *
   * It is an absolute amount in the response's fitting units, not a
   * fraction of anything, and it cannot sit below the rounding of the
   * fitted values themselves: a solve that cannot bring every row within
   * it ends its cohorts with the outcome `solve_failed`. That is reached
   * when the coefficients are large and the problem is close to the pivot
   * threshold; `1e-9` against coefficients near `4e5` is a dozen units
   * in the last place.
   */
  feasibility_tolerance: number;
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
 * One declared cohort of a [`PublishedCurve`].
 */
export interface PublishedCohort {
  /**
   * The cohort's curve; present exactly when the outcome is `converged`.
   */
  curve?: CohortCurve | null;
  /**
   * What the fit recorded about the cohort; `summary.cohort` is its
   * label.
   */
  summary: CohortSummary;
}
/**
 * What one comparison of the spec's constraints came to at the fit a
 * [`PublishedCurve`] holds.
 *
 * It is the comparison's entry in the fit's
 * [`Diagnostics`](crate::Diagnostics) without its grid rows: a reader of
 * the stored curve learns which comparisons the curves were held to and
 * which were skipped, and why.
 */
export interface PublishedConstraint {
  /**
   * The comparison: a declared one, or one of those a ladder stands for,
   * which carries the ladder's name.
   */
  comparison: Comparison;
  /**
   * Largest amount by which the served curves miss the comparison, on
   * the fitting scale, as
   * [`ConstraintSummary::max_violation`](crate::ConstraintSummary::max_violation)
   * measures it: on a finer grid over the union of the two ranges under
   * `ge`, and at the comparison's own points under `eq`. Present exactly
   * when the outcome is `enforced`.
   */
  max_violation?: number | null;
  /**
   * Whether the fit was held to it.
   */
  outcome: ConstraintOutcome;
}
/**
 * The curves of one fit as served and stored, with the spec that produced them.
 */
export interface PublishedCurve {
  /**
   * Date of the fitted universe, as an ISO `YYYY-MM-DD` string on the
   * wire. It is a label: the toolkit does no date arithmetic.
   */
  as_of: _common.DateWire;
  /**
   * One entry per declared cohort, in the order the spec declares them.
   */
  cohorts: PublishedCohort[];
  /**
   * Whether the fit was held to each comparison of the spec's
   * constraints: one entry per plain comparison, in declared order, with
   * each ladder replaced by the comparisons it stands for. Empty when
   * the spec has no constraint.
   */
  constraints: PublishedConstraint[];
  /**
   * Contract marker; always
   * `"finstack_quant.curve_fit_published_curve/1"`.
   */
  schema: PublishedCurveSchema;
  /**
   * The part of a joint fit's effective degrees of freedom on the
   * coefficients of its `shared` terms, as
   * [`Diagnostics::shared_degrees_of_freedom`](crate::Diagnostics::shared_degrees_of_freedom)
   * reports it. Present exactly when the cohort mode is `joint` and the
   * fit converged.
   */
  shared_degrees_of_freedom?: number | null;
  /**
   * The spec the curves were fitted from. Serving reads the response
   * transform, the unit label and each term's `unseen` policy from it.
   */
  spec: ModelSpec;
}
