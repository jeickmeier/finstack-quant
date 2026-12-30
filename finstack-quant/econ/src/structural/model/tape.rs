//! A topologically ordered scalar graph. Differentiating a graph gives
//! another graph, so derivatives of agent conditions reuse the same engine.
use super::invalid;
use finstack_quant_core::{
    Result,
    math::elementary::{exp, log, pow},
};

#[derive(Clone, Copy)]
pub(super) enum Node {
    Number(f64),
    Input(usize),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Pow(usize, f64),
    Log(usize),
    Exp(usize),
}
use Node::*;

impl Node {
    fn remap(self, mut f: impl FnMut(usize) -> usize) -> Self {
        match self {
            Add(a, b) => Add(f(a), f(b)),
            Sub(a, b) => Sub(f(a), f(b)),
            Mul(a, b) => Mul(f(a), f(b)),
            Pow(a, p) => Pow(f(a), p),
            Log(a) => Log(f(a)),
            Exp(a) => Exp(f(a)),
            other => other,
        }
    }
}
#[derive(Default)]
pub(super) struct Tape(Vec<Node>);

impl Tape {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
    pub(super) fn push(&mut self, node: Node) -> Result<usize> {
        // Keep the largest temporary graph (including symbolic partials)
        // bounded even for nested information sets and quadrature rules.
        crate::check_workspace(self.len().saturating_add(1).saturating_mul(128))?;
        self.0.push(node);
        Ok(self.len() - 1)
    }
    pub(super) fn inputs(&self) -> Vec<usize> {
        let mut inputs: Vec<_> = self
            .0
            .iter()
            .filter_map(|node| match node {
                Input(i) => Some(*i),
                _ => None,
            })
            .collect();
        inputs.sort_unstable();
        inputs.dedup();
        inputs
    }
    // Keep every domain-sensitive operation that can already be checked
    // before t+1 is observed. Remap known inputs to [lag,current,shock].
    // A separate complete tape is needed only for nonlinearities that
    // actually consume the next realization.
    pub(super) fn path_checks(self, n: usize) -> (Option<Self>, Option<Self>) {
        let mut slots = Vec::with_capacity(self.len());
        let mut now = Vec::new();
        let mut present = false;
        let mut future = false;
        for &node in &self.0 {
            let mut known = true;
            let reduced = match node {
                Input(i) if (2 * n..3 * n).contains(&i) => {
                    known = false;
                    node
                }
                Input(i) if i >= 3 * n => Input(i - n),
                _ => node.remap(|i| {
                    if let Some(slot) = slots[i] {
                        slot
                    } else {
                        known = false;
                        0
                    }
                }),
            };
            if matches!(node, Log(_) | Exp(_) | Pow(_, _)) {
                present |= known;
                future |= !known;
            }
            slots.push(known.then_some(now.len()));
            if known {
                now.push(reduced);
            }
        }
        (present.then_some(Self(now)), future.then_some(self))
    }
    // Retain only ancestors of a root, in the original evaluation order.
    pub(super) fn extract(&self, root: usize) -> Self {
        let mut used = vec![false; root + 1];
        used[root] = true;
        for i in (0..=root).rev() {
            if used[i] {
                self.0[i].remap(|a| {
                    used[a] = true;
                    a
                });
            }
        }
        let mut slots = vec![0; root + 1];
        let mut nodes = Vec::new();
        for (i, keep) in used.into_iter().enumerate() {
            if keep {
                slots[i] = nodes.len();
                nodes.push(self.0[i].remap(|a| slots[a]));
            }
        }
        Self(nodes)
    }
    pub(super) fn append(
        &mut self,
        source: &Self,
        mut input: impl FnMut(usize) -> Result<Node>,
    ) -> Result<usize> {
        let offset = self.len();
        for &node in &source.0 {
            let next = match node {
                Input(i) => input(i)?,
                _ => node.remap(|a| a + offset),
            };
            self.push(next)?;
        }
        Ok(self.len() - 1)
    }
    pub(super) fn average(
        &mut self,
        root: usize,
        weights: &[f64],
        replace: impl Fn(usize, usize) -> Node,
    ) -> Result<usize> {
        let source = self.extract(root);
        crate::check_workspace(
            source
                .len()
                .saturating_add(3)
                .saturating_mul(weights.len())
                .saturating_mul(128),
        )?;
        let mut sum = self.push(Number(0.))?;
        for (r, &w) in weights.iter().enumerate() {
            let term = self.append(&source, |i| Ok(replace(r, i)))?;
            let weight = self.push(Number(w))?;
            let scaled = self.push(Mul(weight, term))?;
            sum = self.push(Add(sum, scaled))?;
        }
        Ok(sum)
    }
    // Forward symbolic chain rule with structural zero elimination. Pruning
    // before a timing shift avoids shifting unrelated dated references.
    pub(super) fn partial(&self, axis: usize) -> Result<Self> {
        let mut graph = Self(self.0.clone());
        let zero = graph.push(Number(0.))?;
        let one = graph.push(Number(1.))?;
        let mut ds = Vec::with_capacity(self.len());
        for (i, &node) in self.0.iter().enumerate() {
            let d = match node {
                Input(j) if j == axis => one,
                Input(_) | Number(_) | Pow(_, 0.) => zero,
                Add(a, b) | Sub(a, b) if ds[a] == zero && ds[b] == zero => zero,
                Add(a, b) => graph.push(Add(ds[a], ds[b]))?,
                Sub(a, b) => graph.push(Sub(ds[a], ds[b]))?,
                Mul(a, b) => {
                    let l = if ds[a] == zero {
                        zero
                    } else {
                        graph.push(Mul(ds[a], b))?
                    };
                    let r = if ds[b] == zero {
                        zero
                    } else {
                        graph.push(Mul(a, ds[b]))?
                    };
                    if l == zero {
                        r
                    } else if r == zero {
                        l
                    } else {
                        graph.push(Add(l, r))?
                    }
                }
                Log(a) | Exp(a) | Pow(a, _) if ds[a] == zero => zero,
                Pow(a, 1.) => ds[a],
                Pow(a, p) => {
                    let factor = graph.push(Number(p))?;
                    let lower = graph.push(Pow(a, p - 1.))?;
                    let slope = graph.push(Mul(factor, lower))?;
                    graph.push(Mul(ds[a], slope))?
                }
                Log(a) => {
                    let inverse = graph.push(Pow(a, -1.))?;
                    graph.push(Mul(ds[a], inverse))?
                }
                Exp(a) => graph.push(Mul(ds[a], i))?,
            };
            ds.push(d)
        }
        Ok(graph.extract(ds[self.len() - 1]))
    }
    // A single reverse sweep yields every first partial. The adjoint is
    // accumulated, since symbolic derivatives can share intermediate nodes.
    pub(super) fn run(&self, x: &[f64], gradient: Option<&mut [f64]>) -> Result<f64> {
        let mut values: Vec<f64> = Vec::with_capacity(self.len());
        for (i, &node) in self.0.iter().enumerate() {
            let v = match node {
                Input(a) => x[a],
                Number(v) => v,
                Add(a, b) => values[a] + values[b],
                Sub(a, b) => values[a] - values[b],
                Mul(a, b) => values[a] * values[b],
                Log(a) => log(values[a]),
                Exp(a) => exp(values[a]),
                Pow(a, p) => pow(values[a], p),
            };
            if !v.is_finite() {
                return Err(invalid(format!("undefined operation at instruction {i}")));
            }
            values.push(v);
        }
        let last = self.len() - 1;
        if let Some(out) = gradient {
            let mut adj = vec![0.; self.len()];
            adj[last] = 1.;
            for (i, &node) in self.0.iter().enumerate().rev() {
                let w = adj[i];
                match node {
                    Input(a) => out[a] += w,
                    Number(_) | Pow(_, 0.) => {}
                    Add(a, b) => {
                        adj[a] += w;
                        adj[b] += w;
                    }
                    Sub(a, b) => {
                        adj[a] += w;
                        adj[b] -= w;
                    }
                    Mul(a, b) => {
                        adj[a] += w * values[b];
                        adj[b] += w * values[a];
                    }
                    Log(a) => adj[a] += w / values[a],
                    Exp(a) => adj[a] += w * values[i],
                    Pow(a, p) => adj[a] += w * p * pow(values[a], p - 1.),
                }
            }
            crate::check_finite(&*out)?;
            crate::check_finite(&adj)?;
        }
        Ok(values[last])
    }
}
