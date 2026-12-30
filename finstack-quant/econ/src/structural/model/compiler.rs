//! Resolve symbols and lower postfix expressions to differentiable programs.
//!
//! Dated variable columns come first, followed by contemporaneous shocks.
//! Agent payoffs use the same symbol table as explicit equations. Their
//! marginal conditions must fit the one-lag, current and one-lead window.

use super::{
    declarations::*,
    tape::{Node::*, Tape},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
enum Symbol {
    Variable(usize),
    Shock(usize),
    Parameter(f64),
    Grid(usize),
    Information(usize),
}
pub(super) struct Compiler<'a> {
    model: &'a ModelSpec,
    symbols: BTreeMap<&'a str, Symbol>,
    n: usize,
    width: usize,
}

pub(super) fn feasible(name: &str, v: f64, l: Option<f64>, h: Option<f64>) -> Result<()> {
    if !v.is_finite()
        || l.is_some_and(|x| !x.is_finite() || v <= x)
        || h.is_some_and(|x| !x.is_finite() || v >= x)
    {
        Err(invalid(format!("{name} is outside its open domain")))
    } else {
        Ok(())
    }
}
fn linked_error(model: &ModelSpec, name: &str, error: Error) -> Error {
    let refers = |op: &ModelOp| matches!(op,ModelOp::Current(s)|ModelOp::Lag(s)|ModelOp::Lead(s)|ModelOp::Parameter(s) if s==name);
    for eq in model
        .equations
        .iter()
        .chain(model.blocks.iter().flat_map(|b| &b.equations))
        .chain(model.agents.iter().flat_map(|a| &a.laws))
    {
        if eq.residual.iter().any(refers) {
            return invalid(format!("{}: {error}", eq.label));
        }
    }
    for a in &model.agents {
        if a.objective.iter().chain(&a.information_cost).any(refers) {
            return invalid(format!("{}.objective: {error}", a.name));
        }
    }
    error
}
fn distribution(weights: &[f64], len: usize) -> Result<()> {
    if len == 0
        || len != weights.len()
        || weights.iter().any(|&x| !x.is_finite() || x <= 0.)
        || (neumaier_sum(weights.iter().copied())? - 1.).abs() > 1e-12
    {
        return Err(invalid(
            "probability weights must be positive and sum to one",
        ));
    }
    Ok(())
}
impl<'a> Compiler<'a> {
    pub(super) fn new(model: &'a ModelSpec) -> Result<Self> {
        let n = model.variables.len();
        let width = 3 * n + model.shocks.len();
        let mut symbols = BTreeMap::new();
        let mut add = |name: &'a str, symbol| -> Result<()> {
            if name.trim().is_empty()
                || name.trim() != name
                || symbols.insert(name, symbol).is_some()
            {
                return Err(invalid(format!("duplicate or malformed symbol {name:?}")));
            }
            Ok(())
        };
        for (i, v) in model.variables.iter().enumerate() {
            feasible(&v.name, v.initial, v.lower, v.upper)
                .map_err(|e| linked_error(model, &v.name, e))?;
            if !(v.scale > 0. && v.scale.is_finite()) {
                return Err(invalid(format!("invalid scale for {}", v.name)));
            }
            add(&v.name, Symbol::Variable(i))?;
        }
        for (i, s) in model.shocks.iter().enumerate() {
            add(s, Symbol::Shock(3 * n + i))?;
        }
        for p in &model.parameters {
            feasible(&p.name, p.value, p.lower, p.upper)
                .map_err(|e| linked_error(model, &p.name, e))?;
            add(&p.name, Symbol::Parameter(p.value))?;
        }
        for (i, g) in model.grids.iter().enumerate() {
            add(&g.name, Symbol::Grid(i))?;
            distribution(&g.weights, g.points.len())?;
            check_finite(&g.points)?;
            if g.points.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(invalid(format!("unordered grid {}", g.name)));
            }
        }
        for (i, s) in model.information.iter().enumerate() {
            if s.name == "public" {
                return Err(invalid("public information is reserved"));
            }
            add(&s.name, Symbol::Information(i))?;
            crate::check_names(&s.hidden, false)?;
            distribution(&s.weights, s.outcomes.len())?;
            for row in &s.outcomes {
                if row.len() != s.hidden.len() || row.is_empty() {
                    return Err(invalid("malformed information set outcomes"));
                }
                check_finite(row)?;
            }
        }
        let compiler = Self {
            model,
            symbols,
            n,
            width,
        };
        for s in &model.information {
            for h in &s.hidden {
                compiler.shock(h)?;
            }
        }
        Ok(compiler)
    }
    fn variable(&self, s: &str) -> Result<usize> {
        match self.symbols.get(s) {
            Some(Symbol::Variable(i)) => Ok(*i),
            _ => Err(invalid(format!("unknown variable or timing conflict {s}"))),
        }
    }
    fn shock(&self, s: &str) -> Result<usize> {
        match self.symbols.get(s) {
            Some(Symbol::Shock(i)) => Ok(*i),
            _ => Err(invalid(format!("unknown shock or timing conflict {s}"))),
        }
    }
    fn grid(&self, s: &str) -> Result<usize> {
        match self.symbols.get(s) {
            Some(Symbol::Grid(i)) => Ok(*i),
            _ => Err(invalid(format!("unknown grid {s}"))),
        }
    }
    fn expect(&self, tape: &mut Tape, root: usize, name: &str) -> Result<usize> {
        if name == "public" {
            return Ok(root);
        }
        let Some(Symbol::Information(i)) = self.symbols.get(name) else {
            return Err(invalid(format!("unknown information set {name}")));
        };
        let s = &self.model.information[*i];
        let map = s
            .hidden
            .iter()
            .enumerate()
            .map(|(j, h)| Ok((self.shock(h)?, j)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        tape.average(root, &s.weights, |r, i| {
            map.get(&i).map_or(Input(i), |&j| Number(s.outcomes[r][j]))
        })
    }
    pub(super) fn lower(&self, ops: &[ModelOp]) -> Result<Tape> {
        use ModelOp as Op;
        let mut tape = Tape::default();
        let mut stack = Vec::new();
        let mut work = 0usize;
        for (pos, op) in ops.iter().enumerate() {
            let mut pop = || {
                stack
                    .pop()
                    .ok_or_else(|| invalid(format!("missing operand at token {pos}")))
            };
            let node = match op {
                Op::Constant(x) if x.is_finite() => Number(*x),
                Op::Parameter(s) => match self.symbols.get(s.as_str()) {
                    Some(Symbol::Parameter(x)) => Number(*x),
                    _ => return Err(invalid(format!("unknown parameter {s}"))),
                },
                Op::Current(s) => Input(self.n + self.variable(s)?),
                Op::Lag(s) => Input(self.variable(s)?),
                Op::Lead(s) => Input(2 * self.n + self.variable(s)?),
                Op::Shock(s) => Input(self.shock(s)?),
                Op::Point(s) => Input(self.width + self.grid(s)?),
                Op::Log => Log(pop()?),
                Op::Exp => Exp(pop()?),
                Op::Pow(p) if p.is_finite() => Pow(pop()?, *p),
                Op::Neg => Mul(pop()?, tape.push(Number(-1.))?),
                Op::Add | Op::Sub | Op::Mul | Op::Div => {
                    let b = pop()?;
                    let a = pop()?;
                    match op {
                        Op::Add => Add(a, b),
                        Op::Sub => Sub(a, b),
                        Op::Mul => Mul(a, b),
                        _ => Mul(a, tape.push(Pow(b, -1.))?),
                    }
                }
                Op::Integrate(s) | Op::Expect(s) => {
                    let root = pop()?;
                    work = work.saturating_add(tape.len());
                    check_work(work, "conditional expectations")?;
                    let value = if matches!(op, Op::Expect(_)) {
                        self.expect(&mut tape, root, s)?
                    } else {
                        let i = self.grid(s)?;
                        let grid = &self.model.grids[i];
                        tape.average(root, &grid.weights, |r, j| {
                            if j == self.width + i {
                                Number(grid.points[r])
                            } else {
                                Input(j)
                            }
                        })?
                    };
                    stack.push(value);
                    continue;
                }
                _ => return Err(invalid(format!("nonfinite constant at token {pos}"))),
            };
            stack.push(tape.push(node)?);
        }
        if stack.len() != 1 {
            return Err(invalid("formula must yield exactly one scalar"));
        }
        let out = tape.extract(stack[0]);
        if out.inputs().iter().any(|&j| j >= self.width) {
            return Err(invalid("unintegrated grid point"));
        }
        Ok(out)
    }
    pub(super) fn objective(&self, agent: &ModelAgent) -> Result<Tape> {
        if !(agent.discount > 0. && agent.discount <= 1.) || agent.controls.is_empty() {
            return Err(invalid("an agent needs controls and discount in (0,1]"));
        }
        let mut payoff = self.lower(&agent.objective)?;
        if !agent.information_cost.is_empty() {
            let root = payoff.len() - 1;
            let cost = payoff.append(&self.lower(&agent.information_cost)?, |i| Ok(Input(i)))?;
            payoff.push(Sub(root, cost))?;
        }
        check_work(
            payoff
                .len()
                .saturating_mul(agent.controls.len())
                .saturating_mul(12),
            "optimality conditions",
        )?;
        Ok(payoff)
    }
    pub(super) fn condition(
        &self,
        agent: &ModelAgent,
        payoff: &Tape,
        control: &str,
    ) -> Result<Tape> {
        let i = self.variable(control)?;
        let mut tape = Tape::default();
        // Keep the objective domain in the checked graph even if its
        // derivative with respect to this control drops a term.
        let raw = tape.append(payoff, |j| Ok(Input(j)))?;
        let zero = tape.push(Number(0.))?;
        let mut root = tape.push(Mul(zero, raw))?;
        let inputs = payoff.inputs();
        let mut active = false;
        for (date, weight) in [(0, agent.discount), (1, 1.), (2, agent.discount.recip())] {
            let axis = date * self.n + i;
            if !inputs.contains(&axis) {
                continue;
            }
            active = true;
            let marginal = payoff.partial(axis)?;
            let term = tape.append(&marginal, |j| {
                if date == 1 {
                    return Ok(Input(j));
                }
                let shifted = (j + self.n).checked_sub(date * self.n);
                if j >= 3 * self.n || shifted.is_none_or(|v| v >= 3 * self.n) {
                    return Err(invalid(format!(
                        "timing conflict shifting marginal payoff of {control}"
                    )));
                }
                Ok(Input(shifted.ok_or_else(|| invalid("invalid date"))?))
            })?;
            let beta = tape.push(Number(weight))?;
            let discounted = tape.push(Mul(beta, term))?;
            root = tape.push(Add(root, discounted))?;
        }
        if !active {
            return Err(invalid(format!("absent control {control}")));
        }
        let root = self.expect(
            &mut tape,
            root,
            agent.information.as_deref().unwrap_or("public"),
        )?;
        Ok(tape.extract(root))
    }
}

// Stable Kahn ordering, preserving declaration order among ready blocks.
pub(super) fn blocks(model: &ModelSpec) -> Result<Vec<&ModelBlock>> {
    let n = model.blocks.len();
    check_workspace(n.saturating_mul(64))?;
    let names: BTreeMap<_, _> = model
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();
    if names.len() != n || names.keys().any(|name| name.trim().is_empty()) {
        return Err(invalid("duplicate or empty block name"));
    }
    let mut counts = Vec::new();
    let mut users = vec![Vec::new(); n];
    let mut ready = BTreeSet::new();
    for (i, b) in model.blocks.iter().enumerate() {
        crate::check_names(&b.requires, false)?;
        if b.requires.is_empty() {
            ready.insert(i);
        }
        counts.push(b.requires.len());
        for dep in &b.requires {
            let j = names
                .get(dep.as_str())
                .ok_or_else(|| invalid(format!("unknown dependency {dep} of block {}", b.name)))?;
            users[*j].push(i);
        }
    }
    let mut result = Vec::with_capacity(n);
    while let Some(i) = ready.pop_first() {
        result.push(&model.blocks[i]);
        for &j in &users[i] {
            counts[j] -= 1;
            if counts[j] == 0 {
                ready.insert(j);
            }
        }
    }
    if result.len() != n {
        return Err(invalid("cyclic block dependency"));
    }
    Ok(result)
}
