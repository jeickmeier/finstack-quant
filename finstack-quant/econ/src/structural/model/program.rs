//! Compile declarations to checked rows, share them across path evaluations,
//! and expand symmetric higher derivatives only when requested.
use super::{
    compiler::{Compiler, blocks, feasible},
    declarations::*,
    tape::Tape,
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::Result;
use std::collections::BTreeSet;

pub(crate) struct ModelJacobian {
    pub(crate) residuals: Vec<f64>,
    pub(crate) lag: Vec<f64>,
    pub(crate) current: Vec<f64>,
    pub(crate) lead: Vec<f64>,
    pub(crate) innovation: Vec<f64>,
}
pub(crate) struct CompiledModel {
    variables: Vec<ModelVariable>,
    width: usize,
    programs: Vec<Tape>,
    pub(super) labels: Vec<String>,
    pub(super) rows: Vec<ModelRow>,
    pub(super) scales: Vec<f64>,
    pub(super) workspace: usize,
}

/// Feasibility checks for approximate policies. A realized residual need
/// not vanish because equilibrium equations may hold in expectation.
pub(crate) struct PathDomain {
    variables: Vec<ModelVariable>,
    present: Vec<(String, Tape)>,
    future: Vec<(String, Tape)>,
    pub(crate) work: usize,
    pub(crate) workspace: usize,
}

impl PathDomain {
    pub(crate) fn needs_inputs(&self) -> bool {
        !self.present.is_empty() || !self.future.is_empty()
    }
    pub(crate) fn levels(&self, levels: &[f64]) -> Result<()> {
        for (v, &x) in self.variables.iter().zip(levels) {
            feasible(&v.name, x, v.lower, v.upper)?;
        }
        Ok(())
    }

    fn check(rows: &[(String, Tape)], point: &[f64]) -> Result<()> {
        for (label, row) in rows {
            row.run(point, None)
                .map_err(|err| invalid(format!("{label}: {err}")))?;
        }
        Ok(())
    }

    // Conditional on the actual sampled continuation, validate t−1 lead
    // expressions. Never invent a terminal lead to complete a finite path.
    pub(crate) fn advance(
        &self,
        history: &mut Vec<f64>,
        lag: &[f64],
        current: &[f64],
        shock: &[f64],
    ) -> Result<()> {
        self.levels(current)?;
        if !self.present.is_empty() {
            Self::check(&self.present, &[lag, current, shock].concat())?;
        }
        if !self.future.is_empty() {
            if !history.is_empty() {
                let (older, previous) = history.split_at(lag.len());
                Self::check(&self.future, &[older, lag, current, previous].concat())?;
            }
            history.clear();
            history.reserve_exact(lag.len() + shock.len());
            history.extend_from_slice(lag);
            history.extend_from_slice(shock);
        }
        Ok(())
    }
}
fn formula_cost(ops: &[ModelOp]) -> usize {
    ops.iter().fold(0usize, |a, op| {
        let bytes = match op {
            ModelOp::Parameter(s)
            | ModelOp::Lag(s)
            | ModelOp::Current(s)
            | ModelOp::Lead(s)
            | ModelOp::Shock(s)
            | ModelOp::Point(s)
            | ModelOp::Integrate(s)
            | ModelOp::Expect(s) => s.len(),
            _ => 0,
        };
        a.saturating_add(32).saturating_add(bytes)
    })
}
fn reserve(spec: &ModelSpec) -> Result<usize> {
    let n = spec.variables.len();
    let q = spec.shocks.len();
    let d = n.saturating_mul(3).saturating_add(q);
    let mut size = n
        .saturating_mul(d)
        .saturating_mul(48)
        .saturating_add(d.saturating_mul(96));
    let mut add = |v: usize| size = size.saturating_add(v);
    for s in spec
        .variables
        .iter()
        .map(|v| &v.name)
        .chain(&spec.shocks)
        .chain(spec.parameters.iter().map(|p| &p.name))
    {
        add(s.len().saturating_add(64));
    }
    for g in &spec.grids {
        add(g.name.len().saturating_add(64));
        add(g.points.len().saturating_mul(8));
    }
    for s in &spec.information {
        add(s.name.len().saturating_add(64));
        for h in &s.hidden {
            add(h.len().saturating_add(64));
        }
        for r in &s.outcomes {
            add(r.len().saturating_mul(4).saturating_add(32));
        }
    }
    for b in &spec.blocks {
        add(b.name.len().saturating_add(64));
        for dep in &b.requires {
            add(dep.len().saturating_add(32));
        }
    }
    for a in &spec.agents {
        add(a
            .name
            .len()
            .saturating_add(64)
            .saturating_mul(a.controls.len().saturating_add(1)));
        for c in &a.controls {
            add(c.len().saturating_add(32));
        }
        add(formula_cost(&a.objective));
        add(formula_cost(&a.information_cost));
    }
    for e in spec
        .equations
        .iter()
        .chain(spec.blocks.iter().flat_map(|b| &b.equations))
        .chain(spec.agents.iter().flat_map(|a| &a.laws))
    {
        add(e.label.len().saturating_add(64));
        add(e.source.as_ref().map_or(0, String::len));
        add(formula_cost(&e.residual));
    }
    check_workspace(size)?;
    Ok(size)
}
impl CompiledModel {
    pub(crate) fn path_domain(self) -> PathDomain {
        let mut present = Vec::new();
        let mut future = Vec::new();
        for (label, row) in self.labels.into_iter().zip(self.programs) {
            let (now, next) = row.path_checks(self.variables.len());
            if let Some(tape) = now {
                present.push((label.clone(), tape));
            }
            if let Some(tape) = next {
                future.push((label, tape));
            }
        }
        let work = present
            .iter()
            .chain(&future)
            .fold(self.width, |sum, (_, row)| sum.saturating_add(row.len()));
        PathDomain {
            variables: self.variables,
            present,
            future,
            work,
            workspace: self.workspace,
        }
    }
    /// Resolve symbols and validate all equation declarations.
    ///
    /// # Arguments
    ///
    /// * `spec` - Structural symbols, equation graph, and agent conditions.
    pub(crate) fn new(spec: &ModelSpec) -> Result<Self> {
        let n = spec.variables.len();
        if n == 0
            || spec.max_iterations == 0
            || !(spec.tolerance.is_finite() && spec.tolerance > 0.)
        {
            return Err(invalid(
                "variables and positive finite solver controls required",
            ));
        }
        let workspace = reserve(spec)?;
        let width = 3 * n + spec.shocks.len();
        let compiler = Compiler::new(spec)?;
        let mut result = Self {
            variables: spec.variables.clone(),
            width,
            programs: Vec::new(),
            labels: vec![],
            rows: vec![],
            scales: vec![],
            workspace,
        };
        for (i, e) in spec.equations.iter().enumerate() {
            result.equation(&compiler, e, format!("equations[{i}]"))?;
        }
        for b in blocks(spec)? {
            for (i, e) in b.equations.iter().enumerate() {
                result.equation(&compiler, e, format!("blocks[{}].equations[{i}]", b.name))?;
            }
        }
        let mut controlled = BTreeSet::new();
        let mut names = BTreeSet::new();
        for a in &spec.agents {
            if a.name.trim().is_empty() || !names.insert(a.name.as_str()) {
                return Err(invalid("empty or duplicate agent name"));
            }
            let objective = compiler
                .objective(a)
                .map_err(|e| invalid(format!("agent {}: {e}", a.name)))?;
            for control in &a.controls {
                if !controlled.insert(control) {
                    return Err(invalid(format!(
                        "multiple optimization conditions for {control}"
                    )));
                }
                let label = format!("{}.foc.{control}", a.name);
                let tape = compiler
                    .condition(a, &objective, control)
                    .map_err(|e| invalid(format!("{label}: {e}")))?;
                result.insert(
                    &label,
                    format!("agents[{}].objective", a.name),
                    ModelRole::Optimality,
                    1.,
                    tape,
                )?;
            }
            for (i, e) in a.laws.iter().enumerate() {
                result.equation(&compiler, e, format!("agents[{}].laws[{i}]", a.name))?;
            }
        }
        crate::check_names(&result.labels, false)?;
        if result.labels.len() != n {
            return Err(invalid(format!(
                "{n} unknowns require {n} equations, got {:?}",
                result.labels
            )));
        }
        Ok(result)
    }
    fn insert(
        &mut self,
        label: &str,
        source: String,
        role: ModelRole,
        scale: f64,
        tape: Tape,
    ) -> Result<()> {
        if self.labels.len() >= self.variables.len() {
            return Err(invalid(format!("excess equation {label}")));
        }
        if !(scale.is_finite() && scale > 0.) || source.trim().is_empty() {
            return Err(invalid(format!("invalid scale or source for {label}")));
        }
        self.workspace = self
            .workspace
            .saturating_add(tape.len().saturating_mul(32))
            .saturating_add(source.len());
        check_workspace(self.workspace)?;
        self.rows.push(ModelRow {
            source,
            role,
            inputs: tape.inputs(),
            operations: tape.len(),
        });
        self.labels.push(label.into());
        self.scales.push(scale);
        self.programs.push(tape);
        Ok(())
    }
    fn equation(&mut self, c: &Compiler<'_>, e: &ModelEquation, source: String) -> Result<()> {
        let tape = c
            .lower(&e.residual)
            .map_err(|err| invalid(format!("{}: {err}", e.label)))?;
        self.insert(
            &e.label,
            e.source.clone().unwrap_or(source),
            e.role,
            e.scale,
            tape,
        )
    }
    fn point(
        &self,
        lag: &[f64],
        current: &[f64],
        lead: &[f64],
        innovation: &[f64],
    ) -> Result<Vec<f64>> {
        let n = self.variables.len();
        if innovation.len() != self.width - 3 * n {
            return Err(invalid("wrong innovation axis"));
        }
        for levels in [lag, current, lead] {
            if levels.len() != n {
                return Err(invalid("wrong variable axis"));
            }
            for (v, &x) in self.variables.iter().zip(levels) {
                feasible(&v.name, x, v.lower, v.upper)?;
            }
        }
        check_finite(innovation)?;
        Ok([lag, current, lead, innovation].concat())
    }
    /// Evaluate raw residuals in compiled equation order.
    ///
    /// # Arguments
    ///
    /// * `lag` - Previous levels in variable order.
    /// * `current` - Current levels in variable order.
    /// * `lead` - Supplied continuation levels in variable order.
    /// * `innovation` - Signed realizations in shock order.
    pub(crate) fn evaluate(
        &self,
        lag: &[f64],
        current: &[f64],
        lead: &[f64],
        innovation: &[f64],
    ) -> Result<Vec<f64>> {
        let point = self.point(lag, current, lead, innovation)?;
        self.programs
            .iter()
            .zip(&self.labels)
            .map(|(row, label)| {
                row.run(&point, None)
                    .map_err(|e| invalid(format!("{label}: {e}")))
            })
            .collect()
    }
    /// Evaluate raw residuals and all four dated derivative blocks.
    ///
    /// # Arguments
    ///
    /// * `lag` - Previous levels in variable order.
    /// * `current` - Current levels in variable order.
    /// * `lead` - Supplied continuation levels in variable order.
    /// * `innovation` - Signed realizations in shock order.
    pub(crate) fn jacobian(
        &self,
        lag: &[f64],
        current: &[f64],
        lead: &[f64],
        innovation: &[f64],
    ) -> Result<ModelJacobian> {
        let x = self.point(lag, current, lead, innovation)?;
        let n = self.variables.len();
        let mut fit = ModelJacobian {
            residuals: Vec::with_capacity(n),
            lag: Vec::with_capacity(n * n),
            current: Vec::with_capacity(n * n),
            lead: Vec::with_capacity(n * n),
            innovation: Vec::with_capacity(n * innovation.len()),
        };
        let mut gradient = vec![0.; self.width];
        for (row, label) in self.programs.iter().zip(&self.labels) {
            gradient.fill(0.);
            fit.residuals.push(
                row.run(&x, Some(&mut gradient))
                    .map_err(|e| invalid(format!("{label}: {e}")))?,
            );
            fit.lag.extend_from_slice(&gradient[..n]);
            fit.current.extend_from_slice(&gradient[n..2 * n]);
            fit.lead.extend_from_slice(&gradient[2 * n..3 * n]);
            fit.innovation.extend_from_slice(&gradient[3 * n..]);
        }
        Ok(fit)
    }
}

/// Expand symmetric raw derivatives, without factorials. A reverse sweep
/// of one symbolic partial yields an entire Hessian row.
///
/// # Arguments
///
/// * `model` - Dated residual declarations, using model axis order.
/// * `levels` - Equilibrium values in variable order, repeated at each date.
/// * `order` - Two for Hessians, three to include third derivatives.
pub(crate) fn tensors(
    model: &ModelSpec,
    levels: &[f64],
    order: usize,
) -> Result<(Vec<f64>, Vec<f64>)> {
    if !(2..=3).contains(&order) {
        return Err(invalid("derivative order must be two or three"));
    }
    let system = CompiledModel::new(model)?;
    let n = system.variables.len();
    let d = system.width;
    let x = system.point(levels, levels, levels, &vec![0.; model.shocks.len()])?;
    let second = n.saturating_mul(d.saturating_pow(2));
    let third = if order == 3 {
        second.saturating_mul(d)
    } else {
        0
    };
    let mut work = 0usize;
    let mut scratch = 0usize;
    for r in &system.rows {
        let inputs = r.inputs.len();
        let terms = if order == 3 {
            inputs.saturating_mul(inputs).saturating_mul(25)
        } else {
            inputs.saturating_mul(5)
        };
        work = work.saturating_add(terms.saturating_mul(r.operations.saturating_add(d)));
        scratch = scratch.max(r.operations.saturating_mul(512));
    }
    check_workspace(
        system
            .workspace
            .saturating_add(scratch)
            .saturating_add(second.saturating_add(third).saturating_mul(4)),
    )?;
    check_work(work, "model derivative tensors")?;
    let mut h = vec![0.; second];
    let mut t = vec![0.; third];
    let mut gradient = vec![0.; d];
    for (r, row) in system.programs.iter().enumerate() {
        row.run(&x, None)?;
        for (a, &i) in system.rows[r].inputs.iter().enumerate() {
            let first = row.partial(i)?;
            gradient.fill(0.);
            first.run(&x, Some(&mut gradient))?;
            for (b, &j) in system.rows[r].inputs.iter().enumerate().skip(a) {
                h[(r * d + i) * d + j] = gradient[j];
                h[(r * d + j) * d + i] = gradient[j];
                if order == 3 {
                    let mut g = vec![0.; d];
                    first.partial(j)?.run(&x, Some(&mut g))?;
                    for &k in &system.rows[r].inputs[b..] {
                        for [u, v, w] in [
                            [i, j, k],
                            [i, k, j],
                            [j, i, k],
                            [j, k, i],
                            [k, i, j],
                            [k, j, i],
                        ] {
                            t[((r * d + u) * d + v) * d + w] = g[k];
                        }
                    }
                }
            }
        }
    }
    Ok((h, t))
}

/// Compute a scalar objective, its gradient and its row-major Hessian.
///
/// # Arguments
///
/// * `variables` - Names of the decision coordinates.
/// * `values` - Finite candidate levels in declaration order.
/// * `formula` - Current-period objective in postfix form.
pub(crate) fn evaluate_objective(
    variables: &[String],
    values: &[f64],
    formula: &[ModelOp],
) -> Result<(f64, Vec<f64>, Vec<f64>)> {
    let n = variables.len();
    if n == 0
        || values.len() != n
        || formula.iter().any(|op| {
            !matches!(
                op,
                ModelOp::Current(_)
                    | ModelOp::Constant(_)
                    | ModelOp::Exp
                    | ModelOp::Log
                    | ModelOp::Neg
                    | ModelOp::Pow(_)
                    | ModelOp::Add
                    | ModelOp::Sub
                    | ModelOp::Mul
                    | ModelOp::Div
            )
        })
    {
        return Err(invalid(
            "objective requires current variables and scalar operations",
        ));
    }
    check_workspace(
        n.saturating_pow(2)
            .saturating_mul(8)
            .saturating_add(formula_cost(formula)),
    )?;
    let spec = ModelSpec {
        variables: variables
            .iter()
            .zip(values)
            .map(|(s, &x)| ModelVariable {
                name: s.clone(),
                initial: x,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let tape = Compiler::new(&spec)?.lower(formula)?;
    check_work(
        tape.len()
            .saturating_add(n)
            .saturating_mul(n)
            .saturating_mul(8),
        "objective derivatives",
    )?;
    let x = values.repeat(3);
    let mut g = vec![0.; 3 * n];
    let f = tape.run(&x, Some(&mut g))?;
    let mut h = vec![0.; n * n];
    for i in tape.inputs() {
        let mut row = vec![0.; 3 * n];
        tape.partial(i)?.run(&x, Some(&mut row))?;
        h[(i - n) * n..(i - n + 1) * n].copy_from_slice(&row[n..2 * n]);
    }
    Ok((f, g[n..2 * n].to_vec(), h))
}
