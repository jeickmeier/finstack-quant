//! Local and finite responses in CES production networks. Differentiate
//! the price equations and revenue clearing twice at fixed nominal GDP.
use super::equilibrium::{Calibration, NetworkAdjustment, NetworkFit, NetworkSpec};
use super::{
    ces::edges,
    sparse_io::{SparseIoEdge, sparse_solve},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::log,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector, Dyn, linalg::LU};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Compare local derivatives and solved equilibria along a common log-shock direction.
/// The scales set reporting points along that direction. The central check
/// uses a separate step and always evaluates both signs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IncidenceSpec {
    /// Network calibration and log changes in productivity, endowments and markups.
    pub network: NetworkSpec,
    /// Nonempty list of finite multipliers in reporting order. Negative
    /// multipliers reverse all log changes together.
    pub scales: Vec<f64>,
    /// Request price and wage Jacobians, output gradient and two full Hessians.
    /// False retains directional responses and their central checks.
    pub full: bool,
    /// Positive central-difference displacement with finite square at least machine epsilon.
    pub step: f64,
}

/// One point on a proportional shock path, relative to the unshocked benchmark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IncidenceCurve {
    /// Multiplier applied to every supplied log shock.
    pub scale: f64,
    /// Linear approximation to the log real GDP change at this scale.
    pub linear: f64,
    /// Second-order log real GDP change including the linear term.
    pub quadratic: f64,
    /// Log real GDP change from solving the scaled counterfactual equilibrium.
    pub exact: f64,
}

/// Aggregation and wedge diagnostics. Primitive order is sector log productivity,
/// factor log endowments and sector log markups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IncidenceFit {
    /// Producing sector labels in table order.
    pub sectors: Vec<String>,
    /// Factor order for wage responses and the endowment block of the derivatives.
    pub factors: Vec<String>,
    /// Negative flows removed once from the shared benchmark before calibration.
    pub adjustments: Vec<NetworkAdjustment>,
    /// Gross sector sales divided by nominal GDP.
    pub revenue_domar: Vec<f64>,
    /// Final expenditure shares propagated through cost shares.
    pub cost_domar: Vec<f64>,
    /// Cost-weighted primary input exposure by factor.
    pub factor_weights: Vec<f64>,
    /// Log price derivatives by sector along the supplied shock direction.
    pub goods_incidence: Vec<f64>,
    /// Log wage derivatives by factor along the supplied shock direction.
    pub factor_incidence: Vec<f64>,
    /// Directional changes in sales as fractions of GDP.
    pub sales_incidence: Vec<f64>,
    /// Each sector’s log productivity shock weighted by its cost exposure.
    pub technology: Vec<f64>,
    /// Each factor’s log supply shock weighted by its cost exposure.
    pub supply: Vec<f64>,
    /// Negative log markup contributions weighted by cost exposure.
    pub markup_effects: Vec<f64>,
    /// Negative log factor payment changes weighted by cost exposure.
    pub factor_effects: Vec<f64>,
    /// Direct technology and factor supply terms at benchmark cost weights.
    pub hulten: f64,
    /// Sum of markup and factor-payment contributions.
    pub allocative: f64,
    /// Implicit first derivative of log real GDP along the requested direction.
    pub linear: f64,
    /// Implicit second derivative along that direction.
    pub curvature: f64,
    /// Second-order log real GDP response at unit shock scale.
    pub quadratic: f64,
    /// Solved log real GDP change at unit shock scale.
    pub exact: f64,
    /// Centered first difference from independent equilibrium solutions.
    pub central_linear: f64,
    /// Centered second difference from independent equilibrium solutions.
    pub central_curvature: f64,
    /// Observed benchmark real GDP in table units.
    pub observed_output: f64,
    /// Real GDP after removing all benchmark markups at fixed resources.
    pub efficient_output: f64,
    /// Log efficient minus log observed output.
    pub output_gap: f64,
    /// Negative half of the efficient-point curvature along benchmark log wedges.
    pub harberger: f64,
    /// Log output curvature at observed markups in the benchmark log wedge direction.
    pub observed_wedge_curvature: f64,
    /// Log output derivative at observed markups toward unit markups.
    pub removal_linear: f64,
    /// Shock comparisons in supplied scale order.
    pub curves: Vec<IncidenceCurve>,
    /// Log real GDP gradient in primitive order when full is requested.
    pub gradient: Option<Vec<f64>>,
    /// Symmetric Hessian of log real GDP in primitive order, absent unless full is requested.
    pub full_hessian: Option<Vec<Vec<f64>>>,
    /// Central second differences in analytical Hessian order, absent unless full is requested.
    pub central_hessian: Option<Vec<Vec<f64>>>,
    /// Log price Jacobian, sectors by primitives, when full is requested.
    pub price_jacobian: Option<Vec<Vec<f64>>>,
    /// Log wage Jacobian, factors by primitives, when full is requested.
    pub wage_jacobian: Option<Vec<Vec<f64>>>,
}

fn failure(msg: &str) -> Error {
    Error::Computation(format!("Network incidence: {msg}"))
}
fn sum(x: &[f64]) -> Result<f64> {
    neumaier_sum(x.iter().copied())
}
fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| x * y).collect()
}

// Pairs are input index and cost share. Factors follow all goods.
type Row = Vec<(usize, f64)>;
struct System<'a> {
    spec: &'a NetworkSpec,
    state: &'a NetworkFit,
    rows: Vec<Row>,
    sales: Vec<f64>,
    factors: Vec<f64>,
    costs: Vec<SparseIoEdge>,
    revenues: Vec<SparseIoEdge>,
    calibration: &'a Calibration,
}

struct Tangent {
    z: Vec<f64>,
    sales: Vec<f64>,
    excess: Vec<f64>,
}

struct Response {
    tangent: Tangent,
    linear: f64,
    curvature: f64,
}

impl<'a> System<'a> {
    fn new(spec: &'a NetworkSpec, state: &'a NetworkFit, calibration: &'a Calibration) -> Self {
        let rows: Vec<Row> = state
            .cost_shares
            .iter()
            .map(|row| {
                row.iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, v)| *v > 0.)
                    .collect()
            })
            .collect();

        Self {
            spec,
            state,
            rows,
            sales: state.sales.iter().map(|s| s / state.nominal_gdp).collect(),
            factors: state
                .factor_payments
                .iter()
                .map(|s| s / state.nominal_gdp)
                .collect(),
            costs: edges(&state.cost_shares, None),
            revenues: edges(&state.cost_shares, Some(&state.markups)),
            calibration,
        }
    }
    // The shared sparse solver stores suppliers on rows. Price equations
    // use its transpose and sales equations use the primal orientation.
    fn propagate(&self, b: &[f64], transpose: bool, revenue: bool) -> Result<Vec<f64>> {
        let links = if revenue { &self.revenues } else { &self.costs };
        sparse_solve(
            b.len(),
            links,
            b,
            transpose,
            &self.calibration.work,
            self.calibration.reserved(self.spec),
        )
    }

    // For each nest return the price curvature and first and second log
    // share derivatives with respect to a linear path in input log prices.
    fn nest(&self, i: usize, z: &[f64]) -> (f64, Vec<(f64, f64)>) {
        let n = self.rows.len();
        let row = &self.rows[i];
        let outer = 1. - self.spec.elasticity.as_ref().map_or(1., |e| e[i]);
        let inner = 1.
            - self
                .spec
                .intermediate_elasticity
                .as_ref()
                .map_or(1., |e| e[i]);
        let mean: f64 = row.iter().map(|&(j, a)| a * z[j]).sum();
        let group = if self.spec.intermediate_elasticity.is_some() {
            row.iter().take_while(|(j, _)| *j < n).count()
        } else {
            0
        };
        let mass: f64 = row[..group].iter().map(|(_, a)| a).sum();
        let mid = if group > 0 {
            row[..group].iter().map(|&(j, a)| a * z[j]).sum::<f64>() / mass
        } else {
            0.
        };
        let mid2 = if group > 0 {
            inner
                * row[..group]
                    .iter()
                    .map(|&(j, a)| a * (z[j] - mid) * (z[j] - mid))
                    .sum::<f64>()
                / mass
        } else {
            0.
        };
        let curvature = mass * (mid2 + outer * (mid - mean) * (mid - mean))
            + outer
                * row[group..]
                    .iter()
                    .map(|&(j, a)| a * (z[j] - mean) * (z[j] - mean))
                    .sum::<f64>();
        let terms = row
            .iter()
            .enumerate()
            .map(|(l, &(j, _))| {
                if l < group {
                    (
                        outer * (mid - mean) + inner * (z[j] - mid),
                        outer * (mid2 - curvature) - inner * mid2,
                    )
                } else {
                    (outer * (z[j] - mean), -outer * curvature)
                }
            })
            .collect();
        (curvature, terms)
    }
    // Solve goods prices and revenue clearing conditional on log wages.
    // The exogenous flow term includes factor-market supply with negative sign.
    fn conditional(&self, price: &[f64], flow: &[f64], w: &[f64]) -> Result<Tangent> {
        let n = self.rows.len();
        self.calibration.charge(self.costs.len() + n * w.len())?;
        let mut rhs = price.to_vec();
        for (i, row) in self.rows.iter().enumerate() {
            for &(j, a) in row {
                if j >= n {
                    rhs[i] += a * w[j - n];
                }
            }
        }
        let mut z = self.propagate(&rhs, true, false)?;
        z.extend_from_slice(w);
        let b = &self.state.household_shares;
        let average = scaled_dot(b, &z[..n])?;
        let mut demand = flow.to_vec();
        for (i, row) in self.rows.iter().enumerate() {
            demand[i] += b[i] * (1. - self.spec.household_elasticity) * (z[i] - average);
            let (_, terms) = self.nest(i, &z);
            for (&(j, a), (g, _)) in row.iter().zip(terms) {
                demand[j] += self.sales[i] * a * g / self.state.markups[i];
            }
        }
        let sales = self.propagate(&demand[..n], false, true)?;
        let mut excess = demand[n..].to_vec();
        for (i, row) in self.rows.iter().enumerate() {
            for &(j, a) in row {
                if j >= n {
                    excess[j - n] += sales[i] * a / self.state.markups[i];
                }
            }
        }
        for (j, v) in excess.iter_mut().enumerate() {
            *v -= self.factors[j] * w[j];
        }
        check_finite(&excess)?;
        Ok(Tangent { z, sales, excess })
    }

    fn jacobian(&self) -> Result<LU<f64, Dyn, Dyn>> {
        let k = self.factors.len();
        let n = self.rows.len();
        self.calibration.charge(k.saturating_pow(3))?;
        let mut jac = DMatrix::zeros(k, k);
        let mut w = vec![0.; k];
        for j in 0..k {
            w[j] = 1.;
            let t = self.conditional(&vec![0.; n], &vec![0.; n + k], &w)?;
            jac.column_mut(j).copy_from_slice(&t.excess);
            w[j] = 0.;
        }
        Ok(jac.lu())
    }
    fn solve(&self, jac: &LU<f64, Dyn, Dyn>, price: &[f64], flow: &[f64]) -> Result<Tangent> {
        self.calibration
            .charge(self.factors.len().saturating_pow(2))?;
        let f = self.conditional(price, flow, &vec![0.; self.factors.len()])?;
        let w = jac
            .solve(&(-DVector::from_vec(f.excess)))
            .ok_or_else(|| failure("singular factor incidence"))?;
        let result = self.conditional(price, flow, w.as_slice())?;
        if crate::max_abs(&result.excess) > 1e-8 * (1. + crate::max_abs(flow)) {
            return Err(failure("unresolved factor incidence"));
        }
        Ok(result)
    }

    fn response(&self, jac: &LU<f64, Dyn, Dyn>, x: &[f64]) -> Result<Response> {
        let n = self.rows.len();
        let k = self.factors.len();
        let e = &x[n..n + k];
        let m = &x[n + k..];
        let mut price = vec![0.; n];
        let mut flow = vec![0.; n + k];
        for (i, row) in self.rows.iter().enumerate() {
            price[i] = m[i] - x[i];
            for &(j, a) in row {
                flow[j] -= self.sales[i] * a * m[i] / self.state.markups[i];
            }
        }
        for j in 0..k {
            flow[n + j] -= self.factors[j] * e[j];
        }
        let tangent = self.solve(jac, &price, &flow)?;
        let p = &tangent.z[..n];
        let b = &self.state.household_shares;
        let linear = -scaled_dot(b, p)?;
        let h = 1. - self.spec.household_elasticity;
        let hh = h * neumaier_sum(
            b.iter()
                .zip(p)
                .map(|(a, v)| a * (v + linear) * (v + linear)),
        )?;
        flow.fill(0.);
        for (i, row) in self.rows.iter().enumerate() {
            let (c, terms) = self.nest(i, &tangent.z);
            price[i] = c;
            flow[i] += b[i] * h * (h * (p[i] + linear) * (p[i] + linear) - hh);
            for (&(j, a), (g, g2)) in row.iter().zip(terms) {
                let r = g - m[i];
                flow[j] += a * (2. * tangent.sales[i] * r + self.sales[i] * (r * r + g2))
                    / self.state.markups[i];
            }
        }
        for j in 0..k {
            let r = tangent.z[n + j] + e[j];
            flow[n + j] -= self.factors[j] * r * r;
        }
        let second = self.solve(jac, &price, &flow)?;
        let curvature = -scaled_dot(b, &second.z[..n])? - hh;
        check_finite(&[linear, curvature])?;
        Ok(Response {
            tangent,
            linear,
            curvature,
        })
    }
}

// Reuse the benchmark coefficients even when removing all distortions.
struct Path<'a> {
    calibration: &'a Calibration,
    request: NetworkSpec,
    base: f64,
}
impl Path<'_> {
    fn at(&mut self, x: &[f64], scale: f64) -> Result<NetworkFit> {
        let n = self.calibration.sectors.len();
        let k = self.calibration.factors.len();
        let shift = |v: &[f64]| Some(v.iter().map(|a| scale * a).collect());
        self.request.productivity = shift(&x[..n]);
        self.request.endowments = shift(&x[n..n + k]);
        self.request.markup_shocks = shift(&x[n + k..]);
        self.calibration.solve(&self.request)
    }
    fn output(&mut self, x: &[f64], scale: f64) -> Result<f64> {
        let state = self.at(x, scale)?;
        crate::ensure_finite_computation(
            log(state.real_gdp / self.base),
            "nonfinite real output response",
        )
    }
    fn central(&mut self, x: &[f64], step: f64) -> Result<(f64, f64)> {
        // A loose scenario tolerance can accept the unperturbed prices and
        // wages at both signs. Resolve the smaller second-order displacement
        // where feasible, without relaxing a stricter caller tolerance.
        let tolerance = self.request.tolerance;
        let target = (1e-6 * step * step).clamp(64. * f64::EPSILON, 1e-13);
        self.request.tolerance = tolerance.min(target);
        let up = self.output(x, step)?;
        let down = self.output(x, -step)?;
        self.request.tolerance = tolerance;
        let first = (up - down) / (2. * step);
        let second = (up + down) / (step * step);
        check_finite(&[first, second])?;
        Ok((first, second))
    }
}

fn matrices(
    system: &System<'_>,
    jac: &LU<f64, Dyn, Dyn>,
    path: &mut Path<'_>,
    step: f64,
    fit: &mut IncidenceFit,
) -> Result<()> {
    let n = system.rows.len();
    let k = system.factors.len();
    let d = 2 * n + k;
    let mut x = vec![0.; d];
    let mut prices = vec![vec![0.; d]; n];
    let mut wages = vec![vec![0.; d]; k];
    let mut hessian = vec![vec![0.; d]; d];
    let mut numeric = hessian.clone();
    let mut gradient = Vec::with_capacity(d);
    for i in 0..d {
        x[i] = 1.;
        let r = system.response(jac, &x)?;
        gradient.push(r.linear);
        for (row, &v) in prices.iter_mut().chain(&mut wages).zip(&r.tangent.z) {
            row[i] = v;
        }
        hessian[i][i] = r.curvature;
        numeric[i][i] = path.central(&x, step)?.1;
        x[i] = 0.;
    }
    for i in 0..d {
        x[i] = 1.;
        for j in 0..i {
            x[j] = 1.;
            let joint = system.response(jac, &x)?.curvature;
            let mixed = 0.5 * (joint - hessian[i][i] - hessian[j][j]);
            hessian[i][j] = mixed;
            hessian[j][i] = mixed;
            let same = path.central(&x, step)?.1;
            x[j] = -1.;
            let opposite = path.central(&x, step)?.1;
            let estimate = 0.25 * (same - opposite);
            numeric[i][j] = estimate;
            numeric[j][i] = estimate;
            x[j] = 0.;
        }
        x[i] = 0.;
    }
    check_finite(hessian.iter().flatten().chain(numeric.iter().flatten()))?;
    fit.full_hessian = Some(hessian);
    fit.central_hessian = Some(numeric);
    fit.gradient = Some(gradient);
    fit.price_jacobian = Some(prices);
    fit.wage_jacobian = Some(wages);
    Ok(())
}

/// Compute production-network incidence, real output curvature and the efficient output gap.
///
/// Solve the price and market-clearing derivatives analytically. The optional
/// full Hessian also evaluates independent central equilibrium perturbations.
/// Central checks tighten market clearing to at most 1e-13. Their curvature
/// estimates amplify roundoff by the inverse squared displacement.
/// Removing markups holds technology and physical factor supplies fixed.
///
/// # Arguments
///
/// * `spec` - [`crate::IncidenceSpec`] sets the benchmark and log shock direction
///   using the conventions of [`crate::network_equilibrium()`]. Supply a
///   nonempty sequence of finite scales. Each multiplies all productivity,
///   endowment and markup log changes together, with zero representing
///   the benchmark and one the specified shock. Set `step` to a positive
///   displacement for central differences. Enable `full` to compute
///   derivatives for each primitive as well as the directional response.
///
/// # Returns
///
/// An [`IncidenceFit`] with directional log responses at unit scale,
/// comparisons at each requested scale, and an efficient benchmark at
/// unchanged resources. Full derivatives and their central Hessian check
/// are absent when `full` is false. The directional checks remain available.
///
/// # References
///
/// * Baqaee and Farhi (2017), [The Macroeconomic Impact of Microeconomic
///   Shocks: Beyond Hulten’s Theorem](https://www.nber.org/papers/w23145),
///   for nonlinear aggregation in efficient economies.
/// * Baqaee and Farhi (2017), [Productivity and Misallocation in General
///   Equilibrium](https://www.nber.org/papers/w24007), for distorted economies.
///   The comparison here removes markups while holding physical supplies fixed.
///
/// # Errors
///
/// Rejects inconsistent dimensions, invalid calibrations or shocks, singular
/// factor incidence, failed clearing, inadequate precision and excessive work.
pub fn incidence(spec: &IncidenceSpec) -> Result<IncidenceFit> {
    if spec.scales.is_empty()
        || !(spec.step * spec.step).is_finite()
        || spec.step <= 0.
        || spec.step * spec.step < f64::EPSILON
    {
        return Err(Error::Validation(
            "Incidence requires scales and a positive, numerically resolved step".into(),
        ));
    }
    // Match the sparse IO wire budget of 128 bytes per scalar including
    // host copies. Each scale has an input and four fields in its result.
    const WIRE_WORDS: usize = 128 / size_of::<f64>();
    let curve_words = spec.scales.len().saturating_mul(5 * WIRE_WORDS);
    check_workspace(curve_words)?;
    check_finite(&spec.scales)?;
    let net = &spec.network;
    let mut calibration = Calibration::new(net)?;
    let n = calibration.sectors.len();
    let k = calibration.factors.len();
    let d = 2 * n + k;
    let extra = if spec.full { d.saturating_pow(2) } else { 0 };
    let runs = spec
        .scales
        .len()
        .saturating_add(5)
        .saturating_add(extra.saturating_mul(2));
    // Two derivative systems can coexist (benchmark and efficient). Allow
    // row/edge capacity, factor Jacobians, one additional resident fit and
    // its history. The two Hessians and stacked response matrix each have
    // at most d² entries. Keep this reservation live in every nested solve.
    calibration.workspace = calibration
        .workspace
        .saturating_add((n + k).saturating_pow(2).saturating_mul(40))
        .saturating_add((n + k).saturating_mul(256))
        .saturating_add(calibration.fit_labels.saturating_mul(2))
        .saturating_add(net.max_iterations.saturating_add(1).saturating_mul(12))
        .saturating_add(extra.saturating_mul(3 * WIRE_WORDS))
        .saturating_add(curve_words);
    check_workspace(calibration.workspace)?;
    check_work(
        (n + k)
            .saturating_pow(2)
            .saturating_mul(runs)
            .saturating_add(k.saturating_pow(3)),
        "incidence scenarios",
    )?;
    let exact_output = calibration.solve(net)?.real_gdp;
    // Calibration owns the benchmark. Perturb only the shocks and controls.
    let trial = NetworkSpec {
        solver: net.solver,
        max_iterations: net.max_iterations,
        tolerance: net.tolerance,
        ..Default::default()
    };
    let base = calibration.solve(&trial)?;
    let exact = log(exact_output / base.real_gdp);
    let mut path = Path {
        calibration: &calibration,
        request: trial,
        base: base.real_gdp,
    };
    let mut direction = vec![0.; d];
    if let Some(a) = &net.productivity {
        direction[..n].copy_from_slice(a);
    }
    if let Some(e) = &net.endowments {
        direction[n..n + k].copy_from_slice(e);
    }
    if let Some(m) = &net.markup_shocks {
        direction[n + k..].copy_from_slice(m);
    }
    let system = System::new(net, &base, &calibration);
    if spec.full {
        // Each basis vector and distinct pair needs eight sparse solves.
        // Even before fill, each must read, factor and verify every edge.
        // This cheap lower bound avoids entering a provably oversized sweep.
        let directions = d.saturating_mul(d + 1) / 2;
        check_work(
            directions
                .saturating_mul(8 * 3)
                .saturating_mul(system.costs.len()),
            "incidence derivative solves",
        )?;
    }
    let jac = system.jacobian()?;
    let response = system.response(&jac, &direction)?;
    let cost_domar = system.propagate(&base.household_shares, false, false)?;
    let mut factor_weights = vec![0.; k];
    for (i, row) in system.rows.iter().enumerate() {
        for &(j, a) in row {
            if j >= n {
                factor_weights[j - n] += cost_domar[i] * a;
            }
        }
    }
    let technology = product(&cost_domar, &direction[..n]);
    let supply = product(&factor_weights, &direction[n..n + k]);
    let markup_effects: Vec<_> = cost_domar
        .iter()
        .zip(&direction[n + k..])
        .map(|(a, x)| -a * x)
        .collect();
    let factor_effects: Vec<_> = (0..k)
        .map(|j| -factor_weights[j] * (response.tangent.z[n + j] + direction[n + j]))
        .collect();
    let hulten = sum(&technology)? + sum(&supply)?;
    let allocative = sum(&markup_effects)? + sum(&factor_effects)?;
    let linear = response.linear;
    let curvature = response.curvature;
    if (linear - hulten - allocative).abs()
        > 1e-8 * (1. + linear.abs() + hulten.abs() + allocative.abs())
    {
        return Err(failure("decomposition does not reconcile"));
    }
    let (central_linear, central_curvature) = path.central(&direction, spec.step)?;
    let mut wedge = vec![0.; d];
    for (v, m) in wedge[n + k..].iter_mut().zip(&base.markups) {
        *v = log(*m);
    }
    let removal = system.response(&jac, &wedge)?;
    let (efficient_output, harberger) = {
        let efficient = path.at(&wedge, -1.)?;
        let frontier = System::new(net, &efficient, &calibration);
        let loss = -0.5 * frontier.response(&frontier.jacobian()?, &wedge)?.curvature;
        (efficient.real_gdp, loss)
    };
    let output_gap = log(efficient_output / base.real_gdp);
    let mut curves = Vec::with_capacity(spec.scales.len());
    for &scale in &spec.scales {
        let point = IncidenceCurve {
            scale,
            linear: scale * linear,
            quadratic: scale * (linear + 0.5 * scale * curvature),
            exact: path.output(&direction, scale)?,
        };
        check_finite(&[point.linear, point.quadratic])?;
        curves.push(point);
    }
    check_finite(&[
        exact,
        hulten,
        allocative,
        output_gap,
        harberger,
        linear + 0.5 * curvature,
    ])?;
    let mut fit = IncidenceFit {
        sectors: base.sectors.clone(),
        factors: base.factors.clone(),
        adjustments: base.adjustments.clone(),
        revenue_domar: system.sales.clone(),
        cost_domar,
        factor_weights,
        goods_incidence: response.tangent.z[..n].to_vec(),
        factor_incidence: response.tangent.z[n..].to_vec(),
        sales_incidence: response.tangent.sales,
        technology,
        supply,
        markup_effects,
        factor_effects,
        hulten,
        allocative,
        linear,
        curvature,
        quadratic: linear + 0.5 * curvature,
        exact,
        central_linear,
        central_curvature,
        observed_output: base.real_gdp,
        efficient_output,
        output_gap,
        harberger,
        observed_wedge_curvature: removal.curvature,
        removal_linear: -removal.linear,
        curves,
        gradient: None,
        full_hessian: None,
        central_hessian: None,
        price_jacobian: None,
        wage_jacobian: None,
    };
    if spec.full {
        matrices(&system, &jac, &mut path, spec.step, &mut fit)?;
    }
    Ok(fit)
}
