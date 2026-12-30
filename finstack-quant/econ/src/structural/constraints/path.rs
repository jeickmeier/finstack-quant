//! Piecewise linear regimes follow Guerrieri and Iacoviello (2015).
//! Nonlinear paths use a semismooth Newton step on the natural residual
//! `x − proj_[l,u](x − F)`, with unconstrained equation rows left intact.

use super::{band::Band, types::*};
use crate::{
    PolicySpec, SteadyStateFit, check_finite, check_work, check_workspace, max_abs, solve_policy,
    steady_state, structural::model::CompiledModel,
};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

struct Pair {
    equation: usize,
    variable: usize,
    lower: f64,
    upper: f64,
}

impl Pair {
    fn side(&self, x: f64, residual: f64) -> i8 {
        if residual >= x - self.lower {
            -1
        } else if residual <= x - self.upper {
            1
        } else {
            0
        }
    }

    fn gap(&self, x: f64) -> f64 {
        (x - self.lower).min(self.upper - x)
    }

    fn projected(&self, x: f64, f: f64, side: i8) -> f64 {
        match side {
            -1 => x - self.lower,
            1 => x - self.upper,
            _ => f,
        }
    }
}

struct Problem<'a> {
    spec: &'a TransitionSpec,
    steady: SteadyStateFit,
    compiled: CompiledModel,
    pairs: Vec<Pair>,
    policy: Option<Vec<f64>>,
    slack: usize,
    work: Cell<usize>,
    per_date: usize,
}

fn find(names: &[String], label: &str) -> Result<usize> {
    names
        .iter()
        .position(|s| s == label)
        .ok_or_else(|| Error::Validation(format!("unknown transition symbol {label}")))
}

fn domain(spec: &TransitionSpec, x: &[f64]) -> Result<()> {
    if x.len() != spec.model.variables.len() {
        return Err(invalid(
            "transition levels must match the model variable axis",
        ));
    }
    for (v, &value) in spec.model.variables.iter().zip(x) {
        if !value.is_finite()
            || v.lower.is_some_and(|l| value <= l)
            || v.upper.is_some_and(|u| value >= u)
        {
            return Err(Error::Validation(format!(
                "transition level outside the strict domain of {}",
                v.name
            )));
        }
    }
    Ok(())
}

impl<'a> Problem<'a> {
    fn new(spec: &'a TransitionSpec) -> Result<Self> {
        controls(spec.tolerance, spec.max_iterations)?;
        let linear = spec.method == TransitionMethod::OccBin;
        let slack = spec.return_to_slack.unwrap_or(usize::from(linear));
        let n = spec.model.variables.len();
        let h = spec.horizon;
        let k = spec.model.shocks.len();
        let b = spec.bounds.len();
        if n == 0
            || h == 0
            || b > n
            || slack > h
            || (linear && (slack == 0 || spec.guess.is_some()))
        {
            return Err(invalid(
                "invalid transition dimensions, nonlinear guess or slack horizon",
            ));
        }
        if (spec.method == TransitionMethod::PerfectForesight && b > 0)
            || (spec.method == TransitionMethod::Complementarity && b == 0)
        {
            return Err(invalid(
                "use complementarity for nonlinear paths with equation bounds",
            ));
        }
        let path_size = h.saturating_mul(n);
        let regimes = if linear {
            h.saturating_mul(b)
                .saturating_add(96)
                .saturating_mul(spec.max_iterations)
                .div_ceil(8)
        } else {
            0
        };
        // Banded factor and pivot fill, live and trial paths, vintages, host
        // copies, derivatives, and exact cycle detection (no hash collisions).
        let storage = path_size
            .saturating_mul(n.saturating_mul(6).saturating_add(96))
            .saturating_add(h.saturating_mul(k).saturating_mul(6))
            .saturating_add(spec.shocks.len().saturating_mul(64))
            .saturating_add(
                spec.bounds
                    .iter()
                    .map(|b| b.equation.len().saturating_add(b.variable.len()))
                    .fold(0usize, usize::saturating_add),
            )
            .saturating_add(regimes);
        check_workspace(storage)?;
        if let Some(levels) = &spec.initial {
            domain(spec, levels)?;
        }
        if let Some(levels) = &spec.terminal {
            domain(spec, levels)?;
        }
        if let Some(guess) = &spec.guess {
            if guess.len() != h {
                return Err(invalid("transition guess must span the entire horizon"));
            }
            for row in guess {
                domain(spec, row)?;
            }
        }
        let steady = steady_state(&spec.model)?;
        check_workspace(storage.saturating_add(steady.workspace_bytes.div_ceil(8)))?;
        let mut pairs = Vec::with_capacity(b);
        let mut used_rows = BTreeSet::new();
        let mut used_vars = BTreeSet::new();
        for bound in &spec.bounds {
            limits(bound.lower, bound.upper)?;
            let equation = find(&steady.equations, &bound.equation)?;
            let variable = find(&steady.variables, &bound.variable)?;
            if !used_rows.insert(equation) || !used_vars.insert(variable) {
                return Err(invalid(
                    "variables and equations may each appear in at most one transition pair",
                ));
            }
            let pair = Pair {
                equation,
                variable,
                lower: bound.lower.unwrap_or(f64::NEG_INFINITY),
                upper: bound.upper.unwrap_or(f64::INFINITY),
            };
            if linear && pair.gap(steady.levels[variable]) <= spec.tolerance {
                return Err(invalid("OccBin requires a strictly slack steady state"));
            }
            pairs.push(pair);
        }
        let policy = if linear && spec.terminal.is_none() {
            let fit = solve_policy(&PolicySpec::new(spec.model.clone()))?;
            if !fit.stationary || !fit.unique {
                return Err(invalid(
                    "an implicit OccBin boundary requires a unique stationary policy",
                ));
            }
            Some(
                fit.transition
                    .ok_or_else(|| failure("missing slack transition matrix"))?,
            )
        } else {
            None
        };
        let compiled = CompiledModel::new(&spec.model)?;
        let ops = steady
            .rows
            .iter()
            .map(|row| row.operations)
            .fold(0usize, usize::saturating_add);
        let per_date = n
            .saturating_mul(n.saturating_mul(4).saturating_add(k))
            .saturating_add(if linear {
                0
            } else {
                ops.saturating_mul(3 * n + k + 1)
            });
        Ok(Self {
            spec,
            steady,
            compiled,
            pairs,
            policy,
            slack,
            work: Cell::new(0),
            per_date,
        })
    }

    fn spend(&self, cost: usize) -> Result<()> {
        self.work.set(self.work.get().saturating_add(cost));
        check_work(self.work.get(), "stacked transition")
    }

    fn terminal(&self, last: &[f64]) -> Result<Vec<f64>> {
        if let Some(policy) = &self.policy {
            let ss = &self.steady.levels;
            let levels = policy
                .chunks_exact(ss.len())
                .zip(ss)
                .map(|(row, level)| {
                    neumaier_sum(
                        std::iter::once(*level)
                            .chain(row.iter().zip(last).zip(ss).map(|((a, x), s)| a * (x - s))),
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(levels)
        } else {
            Ok(self
                .spec
                .terminal
                .as_ref()
                .unwrap_or(&self.steady.levels)
                .clone())
        }
    }
}

struct Window<'a, 'b> {
    problem: &'a Problem<'b>,
    initial: &'a [f64],
    shocks: &'a [Vec<f64>],
}

struct Datum<'a> {
    lag: &'a [f64],
    now: &'a [f64],
    lead: &'a [f64],
    shock: &'a [f64],
}

struct Blocks<'a> {
    lag: &'a [f64],
    current: &'a [f64],
    lead: &'a [f64],
}

impl Datum<'_> {
    fn linear(&self, s: &SteadyStateFit) -> Result<Vec<f64>> {
        let n = s.levels.len();
        let k = s.shocks.len();
        (0..n)
            .map(|i| {
                let terms = (0..n).flat_map(|j| {
                    [
                        s.lag[i * n + j] * (self.lag[j] - s.levels[j]),
                        s.current[i * n + j] * (self.now[j] - s.levels[j]),
                        s.lead[i * n + j] * (self.lead[j] - s.levels[j]),
                    ]
                });
                neumaier_sum(
                    std::iter::once(s.residuals[i]).chain(terms).chain(
                        self.shock
                            .iter()
                            .enumerate()
                            .map(|(j, e)| s.innovation[i * k + j] * e),
                    ),
                )
            })
            .collect()
    }
}

struct Evaluation {
    raw: Vec<f64>,
    residual: Vec<f64>,
    terminal: Vec<f64>,
    sides: Vec<i8>,
    band: Option<Band>,
}

struct Plan {
    x: Vec<f64>,
    values: Evaluation,
    iterations: usize,
}

impl Window<'_, '_> {
    fn evaluate(&self, x: &[f64], regimes: Option<&[i8]>, derivatives: bool) -> Result<Evaluation> {
        let p = self.problem;
        let s = &p.steady;
        let n = s.levels.len();
        let h = self.shocks.len();
        p.spend(h.saturating_mul(p.per_date))?;
        if derivatives && p.policy.is_some() {
            p.spend(n.saturating_pow(3))?;
        }
        let mut band = derivatives.then(|| Band::new(h * n, n));
        let terminal = p.terminal(&x[x.len() - n..])?;
        let mut raw = Vec::with_capacity(x.len());
        let mut residual = Vec::with_capacity(x.len());
        let mut sides = Vec::with_capacity(h * p.pairs.len());
        for (t, shock) in self.shocks.iter().enumerate() {
            let base = t * n;
            let point = Datum {
                lag: if t == 0 {
                    self.initial
                } else {
                    &x[base - n..base]
                },
                now: &x[base..base + n],
                lead: if t + 1 == h {
                    &terminal
                } else {
                    &x[base + n..base + 2 * n]
                },
                shock,
            };
            let mut rows = vec![None; n];
            let nonlinear;
            let blocks = if p.spec.method == TransitionMethod::OccBin {
                raw.extend(point.linear(s)?);
                Some(Blocks {
                    lag: &s.lag,
                    current: &s.current,
                    lead: &s.lead,
                })
            } else {
                domain(p.spec, point.now)?;
                if derivatives {
                    nonlinear =
                        p.compiled
                            .jacobian(point.lag, point.now, point.lead, point.shock)?;
                    raw.extend_from_slice(&nonlinear.residuals);
                    Some(Blocks {
                        lag: &nonlinear.lag,
                        current: &nonlinear.current,
                        lead: &nonlinear.lead,
                    })
                } else {
                    raw.extend(p.compiled.evaluate(
                        point.lag,
                        point.now,
                        point.lead,
                        point.shock,
                    )?);
                    None
                }
            };
            residual.extend_from_slice(&raw[base..]);
            for pair in &p.pairs {
                let y = point.now[pair.variable];
                let i = base + pair.equation;
                let side = regimes.map_or_else(|| pair.side(y, raw[i]), |known| known[sides.len()]);
                sides.push(side);
                if side != 0 {
                    residual[i] = pair.projected(y, raw[i], side);
                    rows[pair.equation] = Some(pair.variable);
                }
            }
            if let (Some(a), Some(d)) = (&mut band, blocks) {
                for (i, binding) in rows.iter().enumerate() {
                    if let Some(j) = binding {
                        a.add(base + i, base + j, 1.);
                        continue;
                    }
                    for j in 0..n {
                        let ij = i * n + j;
                        if t > 0 {
                            a.add(base + i, base + j - n, d.lag[ij]);
                        }
                        a.add(base + i, base + j, d.current[ij]);
                        if t + 1 < h {
                            a.add(base + i, base + j + n, d.lead[ij]);
                        } else if let Some(policy) = &p.policy {
                            for k in 0..n {
                                a.add(base + i, base + k, d.lead[ij] * policy[j * n + k]);
                            }
                        }
                    }
                }
            }
        }
        check_finite(&raw)?;
        check_finite(&residual)?;
        Ok(Evaluation {
            raw,
            residual,
            terminal,
            sides,
            band,
        })
    }

    fn step(&self, mut state: Evaluation) -> Result<Vec<f64>> {
        let n = self.problem.steady.levels.len();
        self.problem.spend(
            state
                .residual
                .len()
                .saturating_mul(n.saturating_pow(2))
                .saturating_mul(10),
        )?;
        let matrix = state
            .band
            .take()
            .ok_or_else(|| failure("missing transition Jacobian"))?;
        matrix.solve(state.residual.into_iter().map(|v| -v).collect())
    }

    fn occbin(&self) -> Result<Plan> {
        let p = self.problem;
        let h = self.shocks.len();
        let reference = p.steady.levels.repeat(h);
        let mut sides = vec![0; h * p.pairs.len()];
        let mut history = BTreeSet::new();
        for iterations in 1..=p.spec.max_iterations {
            if !history.insert(sides.clone()) {
                return Err(failure("cycle in OccBin binding dates"));
            }
            let step = self.step(self.evaluate(&reference, Some(&sides), true)?)?;
            let x = reference
                .iter()
                .zip(step)
                .map(|(a, d)| a + d)
                .collect::<Vec<_>>();
            check_finite(&x)?;
            let values = self.evaluate(&x, None, false)?;
            if max_abs(&values.residual) <= p.spec.tolerance {
                return Ok(Plan {
                    x,
                    values,
                    iterations,
                });
            }
            sides = values.sides;
        }
        Err(failure("OccBin exhausted its regime iteration budget"))
    }

    fn nonlinear(&self) -> Result<Plan> {
        let p = self.problem;
        let h = self.shocks.len();
        let mut x = if let Some(guess) = &p.spec.guess {
            guess[guess.len() - h..].iter().flatten().copied().collect()
        } else {
            p.steady.levels.repeat(h)
        };
        for iterations in 0..=p.spec.max_iterations {
            let values = self.evaluate(&x, None, true)?;
            let norm = max_abs(&values.residual);
            if norm <= p.spec.tolerance {
                return Ok(Plan {
                    x,
                    values,
                    iterations,
                });
            }
            if iterations == p.spec.max_iterations {
                break;
            }
            let step = self.step(values)?;
            let mut scale = 1.;
            let mut accepted = false;
            for _ in 0..40 {
                let trial = x
                    .iter()
                    .zip(&step)
                    .map(|(v, d)| v + scale * d)
                    .collect::<Vec<_>>();
                let evaluation = self.evaluate(&trial, None, false);
                self.problem.spend(0)?;
                if let Ok(next) = evaluation
                    && max_abs(&next.residual) <= (1. - 1e-4 * scale) * norm
                {
                    x = trial;
                    accepted = true;
                    break;
                }
                scale *= 0.5;
            }
            if !accepted {
                return Err(failure("semismooth transition step failed descent"));
            }
        }
        Err(failure("stacked transition did not satisfy its equations"))
    }
}

impl Problem<'_> {
    fn output(&self) -> TransitionFit {
        TransitionFit {
            method: self.spec.method,
            variables: self.steady.variables.clone(),
            equations: self.steady.equations.clone(),
            shocks: self.steady.shocks.clone(),
            dates: (0..self.spec.horizon).collect(),
            vintages: Vec::new(),
            innovations: vec![vec![0.; self.steady.shocks.len()]; self.spec.horizon],
            path: Vec::new(),
            leads: Vec::new(),
            residuals: Vec::new(),
            adjusted_residuals: Vec::new(),
            bounds: self.spec.bounds.clone(),
            lower_multipliers: Vec::new(),
            upper_multipliers: Vec::new(),
            active_dates: vec![vec![]; self.pairs.len()],
            terminal: vec![],
            terminal_error: 0.,
            terminal_distance: 0.,
            complementarity_error: 0.,
            max_error: 0.,
            iterations: 0,
        }
    }

    fn record(&self, fit: &mut TransitionFit, plan: Plan, origin: usize, end: usize) -> Result<()> {
        let n = self.steady.levels.len();
        let tol = self.spec.tolerance;
        let values = plan.values;
        fit.iterations += plan.iterations;
        fit.max_error = fit.max_error.max(max_abs(&values.residual));
        // Test the boundary equation explicitly before accepting a forecast.
        domain(self.spec, &values.terminal)?;
        let last = &plan.x[plan.x.len() - n..];
        for (j, &lead) in values.terminal.iter().enumerate() {
            let distance = lead - self.steady.levels[j];
            let error = if let Some(a) = &self.policy {
                neumaier_sum(
                    std::iter::once(distance).chain(
                        last.iter()
                            .zip(&self.steady.levels)
                            .enumerate()
                            .map(|(k, (x, s))| -a[j * n + k] * (x - s)),
                    ),
                )?
            } else {
                lead - self.spec.terminal.as_ref().unwrap_or(&self.steady.levels)[j]
            };
            fit.terminal_error = fit.terminal_error.max(error.abs());
            if !distance.is_finite() {
                return Err(failure("nonfinite terminal departure"));
            }
            fit.terminal_distance = fit.terminal_distance.max(distance.abs());
        }
        if self.slack > 0
            && self
                .pairs
                .iter()
                .any(|b| b.gap(values.terminal[b.variable]) <= tol)
        {
            return Err(failure(
                "binding terminal boundary truncates the return to slack",
            ));
        }
        for (t, levels) in plan.x.chunks_exact(n).enumerate() {
            domain(self.spec, levels)?;
            let date = origin + t;
            let raw = &values.raw[t * n..(t + 1) * n];
            let mut adjusted = raw.to_vec();
            let mut lower = vec![0.; self.pairs.len()];
            let mut upper = vec![0.; self.pairs.len()];
            for (j, b) in self.pairs.iter().enumerate() {
                let y = levels[b.variable];
                let f = raw[b.equation];
                let gap = b.gap(y);
                let side = values.sides[t * self.pairs.len() + j];
                if side < 0 {
                    lower[j] = f.max(0.);
                }
                if side > 0 {
                    upper[j] = (-f).max(0.);
                }
                adjusted[b.equation] += upper[j] - lower[j];
                let product = if side < 0 {
                    lower[j] * (y - b.lower)
                } else if side > 0 {
                    upper[j] * (b.upper - y)
                } else {
                    0.
                };
                if !product.is_finite() {
                    return Err(failure("nonfinite complementary slackness product"));
                }
                fit.complementarity_error = fit.complementarity_error.max(-gap).max(product.abs());
                if gap <= tol {
                    if date >= self.spec.horizon - self.slack {
                        return Err(failure("horizon truncates the required return to slack"));
                    }
                    if date < end {
                        fit.active_dates[j].push(date);
                    }
                }
            }
            fit.max_error = fit.max_error.max(max_abs(&adjusted));
            if date < end {
                fit.vintages.push(origin);
                fit.path.push(levels.to_vec());
                fit.leads.push(if date + 1 == self.spec.horizon {
                    values.terminal.clone()
                } else {
                    plan.x[(t + 1) * n..(t + 2) * n].to_vec()
                });
                fit.residuals.push(raw.to_vec());
                fit.adjusted_residuals.push(adjusted);
                fit.lower_multipliers.push(lower);
                fit.upper_multipliers.push(upper);
            }
        }
        fit.terminal = values.terminal;
        fit.max_error = fit
            .max_error
            .max(fit.terminal_error)
            .max(fit.complementarity_error);
        if fit.max_error > tol {
            return Err(failure(
                "transition failed terminal, equation or complementarity checks",
            ));
        }
        Ok(())
    }
}

/// Solve a structural transition and replan only when new information arrives.
///
/// OccBin uses the linearized equations and switches binding rows jointly.
/// Perfect foresight and mixed complementarity use banded Newton solves on
/// the entire remaining horizon. Original equation labels determine pair
/// orientation even when variable order differs from equation order.
///
/// # Arguments
///
/// * `spec` - [`crate::TransitionSpec`]. Specify a positive number of solved dates and
///   supply any boundary vectors in model variable order, in levels. Date zero is the
///   first decision. Each shock is known from its announcement through impact, with
///   announcement no later than impact. Choose perfect foresight for an unbounded
///   nonlinear path or complementarity to pair variables with bounded equations. OccBin
///   instead linearizes around a strictly slack steady state and requires at least one
///   final slack date.
///
/// # Returns
///
/// A [`crate::TransitionFit`] with one realized row per date, the leads expected at
/// each decision and multipliers by bound. A later surprise can make the next realized
/// level differ from its earlier forecast.
///
/// # Errors
///
/// Rejects invalid axes, dates, bounds, infeasible levels, nonunique implicit
/// terminal policies, singular steps, cycling regimes and truncated paths.
///
/// # References
///
/// - Guerrieri and Iacoviello (2014), [OccBin: A Toolkit for Solving Dynamic Models
///   With Occasionally Binding Constraints
///   Easily](https://www.federalreserve.gov/econres/feds/occbin-a-toolkit-for-solving-dynamic-models-with-occasionally-binding-constraints-easily.htm).
///   The piecewise first-order method applies to
///   [`crate::TransitionMethod::OccBin`]. The complementarity option uses nonlinear
///   projected equations.
///
/// # Examples
///
/// Impose a floor on a persistent variable hit by a negative surprise. The last dates
/// allow the economy to return to the slack regime.
///
/// ```
/// use finstack_quant_econ::{ModelEquation, ModelOp::*, ModelSpec, ModelVariable,
///     TransitionBound, TransitionMethod, TransitionShock, TransitionSpec, transition_path};
///
/// let model = ModelSpec::builder()
///     .variable(ModelVariable { name: "x".into(), ..Default::default() })
///     .shock("e")
///     .equation(ModelEquation {
///         label: "law".into(),
///         residual: vec![Current("x".into()), Lag("x".into()), Constant(0.5),
///                        Mul, Sub, Shock("e".into()), Sub],
///         ..Default::default()
///     });
/// let fit = transition_path(&TransitionSpec {
///     model, method: TransitionMethod::OccBin, horizon: 3,
///     shocks: vec![TransitionShock {
///         shock: "e".into(), date: 0, announced: 0, value: -2.0,
///     }],
///     bounds: vec![TransitionBound {
///         variable: "x".into(), equation: "law".into(), lower: Some(-1.0), upper: None,
///     }],
///     ..Default::default()
/// })?;
/// assert_eq!(fit.active_dates, vec![vec![0]]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn transition_path(spec: &TransitionSpec) -> Result<TransitionFit> {
    let problem = Problem::new(spec)?;
    let mut releases = BTreeMap::<usize, Vec<(usize, usize, f64)>>::new();
    releases.entry(0).or_default();
    for event in &spec.shocks {
        if event.announced > event.date || event.date >= spec.horizon || !event.value.is_finite() {
            return Err(invalid(
                "each finite shock must be announced no later than its in-horizon impact",
            ));
        }
        let column = find(&problem.steady.shocks, &event.shock)?;
        releases
            .entry(event.announced)
            .or_default()
            .push((event.date, column, event.value));
    }
    let mut fit = problem.output();
    let mut vintages = releases.into_iter().peekable();
    while let Some((origin, events)) = vintages.next() {
        let end = vintages.peek().map_or(spec.horizon, |(t, _)| *t);
        for (date, column, value) in events {
            let entry = &mut fit.innovations[date][column];
            *entry += value;
            if !entry.is_finite() {
                return Err(invalid("innovation additions overflow"));
            }
        }
        let initial = fit
            .path
            .last()
            .or(spec.initial.as_ref())
            .unwrap_or(&problem.steady.levels);
        let window = Window {
            problem: &problem,
            initial,
            shocks: &fit.innovations[origin..],
        };
        let plan = match spec.method {
            TransitionMethod::OccBin => window.occbin()?,
            TransitionMethod::PerfectForesight | TransitionMethod::Complementarity => {
                window.nonlinear()?
            }
        };
        problem.record(&mut fit, plan, origin, end)?;
    }
    Ok(fit)
}
