//! Fixed-mass Hamiltonian transitions and Hoffman-Gelman slice NUTS.
//!
//! Each transition targets the transformed posterior. Chain diagnostics use
//! all transitions for movement and divergences, while predictive and evidence
//! calculations consume the retained states even when raw draws are omitted.
use super::{
    density::{Problem, invalid},
    evidence::Evidence,
    types::*,
};
use crate::{check_workspace, posterior::Summary};
use finstack_quant_core::{
    Result,
    math::{
        elementary::log,
        random::{Pcg64Rng, path_stream},
    },
};
use nalgebra::DVector;

type Vector = DVector<f64>;

#[derive(Clone)]
struct Point {
    z: Vector,
    log_density: f64,
}
impl Problem<'_> {
    fn point(&self, z: Vector) -> Result<Point> {
        let x = self.decode(z.as_slice());
        let log_density = self.likelihood(&x)? + self.prior(&x) + self.jacobian(&x);
        if !log_density.is_finite() {
            return Err(invalid("nonfinite posterior density"));
        }
        Ok(Point { z, log_density })
    }

    fn gradient(&self, z: &Vector) -> Result<Vector> {
        let mut g = Vector::zeros(z.len());
        for i in 0..z.len() {
            let step = 1e-5 * z[i].abs().max(1.);
            let mut proposal = z.clone();
            proposal[i] = z[i] + step;
            let plus = self.point(proposal.clone())?.log_density;
            proposal[i] = z[i] - step;
            g[i] = (plus - self.point(proposal)?.log_density) / (2. * step);
        }
        Ok(g)
    }
}
#[derive(Clone)]
struct Position {
    point: Point,
    momentum: Vector,
}
impl Position {
    fn joint(&self) -> f64 {
        self.point.log_density - 0.5 * self.momentum.norm_squared()
    }
    fn leapfrog(&mut self, problem: &Problem<'_>, step: f64) -> Result<()> {
        self.momentum += problem.gradient(&self.point.z)? * (0.5 * step);
        self.point = problem.point(&self.point.z + &self.momentum * step)?;
        self.momentum += problem.gradient(&self.point.z)? * (0.5 * step);
        Ok(())
    }
}
struct Tree {
    left: Position,
    right: Position,
    selected: Point,
    count: usize,
    stop: bool,
    divergent: bool,
}
impl Tree {
    fn start(position: Position) -> Self {
        Self {
            left: position.clone(),
            right: position.clone(),
            selected: position.point,
            count: 1,
            stop: false,
            divergent: false,
        }
    }
    fn end(&self, forward: bool) -> &Position {
        if forward { &self.right } else { &self.left }
    }
    fn merge(&mut self, next: Self, forward: bool, outer: bool, rng: &mut Pcg64Rng) {
        // Progressive sampling uses n_new/n_old at the top level and
        // n_new/(n_old+n_new) when constructing a balanced subtree.
        let divisor = if outer {
            self.count
        } else {
            self.count + next.count
        };
        if !next.stop && next.count > 0 && rng.uniform() * (divisor as f64) < next.count as f64 {
            self.selected = next.selected;
        }
        self.count += next.count;
        self.divergent |= next.divergent;
        if forward {
            self.right = next.right;
        } else {
            self.left = next.left;
        }
        let span = &self.right.point.z - &self.left.point.z;
        self.stop =
            next.stop || span.dot(&self.left.momentum) < 0. || span.dot(&self.right.momentum) < 0.;
    }
}

struct Slice<'a> {
    problem: &'a Problem<'a>,
    log_u: f64,
    initial: f64,
    step: f64,
}
impl Slice<'_> {
    fn build(&self, position: &Position, depth: usize, forward: bool, rng: &mut Pcg64Rng) -> Tree {
        if depth == 0 {
            let mut next = position.clone();
            let step = if forward { self.step } else { -self.step };
            let failed = next.leapfrog(self.problem, step).is_err();
            let joint = next.joint();
            let mut tree = Tree::start(next);
            tree.count = usize::from(self.log_u <= joint);
            tree.divergent = failed || !joint.is_finite() || self.initial - joint > 1000.;
            tree.stop = tree.divergent;
            return tree;
        }
        let mut tree = self.build(position, depth - 1, forward, rng);
        if !tree.stop {
            let next = self.build(tree.end(forward), depth - 1, forward, rng);
            tree.merge(next, forward, false, rng);
        }
        tree
    }
}
fn transition(
    problem: &Problem<'_>,
    options: &ModelSampler,
    current: &Point,
    rng: &mut Pcg64Rng,
) -> Result<(Point, bool)> {
    let noise = Vector::from_vec(
        (0..current.z.len())
            .map(|_| rng.normal(0., 1.))
            .collect::<Result<_>>()?,
    );
    let step = options.step_size;
    let log_u = log(rng.uniform().max(f64::MIN_POSITIVE));
    let mut pos = Position {
        point: current.clone(),
        momentum: noise,
    };
    let initial = pos.joint();
    let result = match options.kernel {
        ModelKernel::RandomWalk => {
            let candidate = problem.point(&current.z + pos.momentum * step);
            match candidate {
                Ok(p) if p.log_density - current.log_density > log_u => (p, false),
                _ => (current.clone(), false),
            }
        }
        ModelKernel::Hmc { steps } => {
            for _ in 0..steps {
                if pos.leapfrog(problem, step).is_err() {
                    return Ok((current.clone(), true));
                }
            }
            let delta = pos.joint() - initial;
            if delta.is_finite() && delta > log_u {
                (pos.point, false)
            } else {
                (current.clone(), !delta.is_finite() || delta < -1000.)
            }
        }
        ModelKernel::Nuts { max_depth } => {
            let slice = Slice {
                problem,
                log_u: log_u + initial,
                initial,
                step,
            };
            let mut tree = Tree::start(pos);
            for depth in 0..max_depth {
                let forward = rng.uniform() < 0.5;
                let next = slice.build(tree.end(forward), depth, forward, rng);
                tree.merge(next, forward, true, rng);
                if tree.stop {
                    break;
                }
            }
            (tree.selected, tree.divergent)
        }
    };
    Ok(result)
}

pub(super) fn sample(
    problem: &Problem<'_>,
    values: &[f64],
    options: &ModelSampler,
    laplace: Option<f64>,
) -> Result<ModelPosterior> {
    let p = values.len();
    let s = &options.sampling;
    if options.step_size <= 0. || !options.step_size.is_finite() {
        return Err(invalid("invalid MCMC proposal scale"));
    }
    let simulations = match options.kernel {
        ModelKernel::RandomWalk => 1,
        ModelKernel::Hmc { steps } if (1..=1024).contains(&steps) => steps * (4 * p + 1),
        ModelKernel::Nuts { max_depth } if (1..=10).contains(&max_depth) => {
            ((1 << max_depth) - 1) * (4 * p + 1)
        }
        _ => return Err(invalid("invalid HMC steps or NUTS depth")),
    };
    let count = s.chains.saturating_mul(s.draws);
    let storage = count.saturating_mul(6 * p + 24);
    check_workspace(storage)?;
    s.prepare(
        p,
        storage,
        problem.sample.work.saturating_mul(simulations + 5),
    )?;
    let mut statistics = Summary::new(s, p);
    let mut draws = s.retain.then(|| Vec::with_capacity(count));
    let mut move_rate = Vec::new();
    let mut divergences = Vec::new();
    let initial = problem.point(Vector::from_vec(problem.encode(values)))?;
    let mut evidence = Evidence::default();
    let iterations = s.burn_in + s.draws * s.thin;
    for chain in 0..s.chains {
        let mut rng = Pcg64Rng::new(u64::from(s.seed), path_stream(2 * chain as u64));
        let mut reference = Pcg64Rng::new(u64::from(s.seed), path_stream(2 * chain as u64 + 1));
        let mut point = initial.clone();
        let mut moved = 0;
        let mut failures = 0;
        for step in 1..=iterations {
            let (next, divergent) = transition(problem, options, &point, &mut rng)?;
            moved += usize::from(next.z != point.z);
            failures += usize::from(divergent);
            point = next;
            if s.keep(step) {
                let x = problem.decode(point.z.as_slice());
                statistics.push(&x)?;
                evidence.record(problem, &x, &point.z, point.log_density, &mut reference)?;
                if let Some(rows) = &mut draws {
                    rows.push(x);
                }
            }
        }
        move_rate.push(moved as f64 / iterations as f64);
        divergences.push(failures);
    }
    let mut result = ModelPosterior {
        summary: statistics.finish()?,
        draws,
        move_rate,
        divergences,
        prior_feasible: 0.,
        prior_overlap: 0.,
        prior_predictive: None,
        posterior_predictive: 0.,
        bridge: None,
        geweke: None,
        warnings: vec![],
    };
    evidence.finish(&mut result, laplace)?;
    Ok(result)
}
