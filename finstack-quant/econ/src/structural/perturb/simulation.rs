//! Pruned policy paths and paired impulses for [`crate::perturbation()`]. A baseline
//! and its shocked counterpart share the same standard innovations. Only the second
//! path receives the extra impact innovation.

use super::{PerturbationFit, PerturbationSpec, PrunedPolicy};
use crate::{check_finite, check_workspace, structural::dynamics::flat};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::rows_of,
        random::{Pcg64Rng, path_stream},
        summation::NeumaierAccumulator,
    },
};

/// Solve and simulate a pruned stochastic policy with Gaussian innovations.
///
/// # Arguments
///
/// * `spec` - [`crate::PerturbationSpec`]. Use a unique first-order policy with at least
///   one shock. Choose Taylor degree two or three, a nonnegative common innovation scale
///   and positive path and date counts. Supply initial deviations in variable order or
///   omit them to start at steady state. The impulse has one entry per declared shock in
///   standard deviations. Optional standardized draws replace seeded draws in path,
///   date, shock order. Both paths share those draws and only the shocked path receives
///   the extra impulse on date zero.
///
/// # Returns
///
/// A [`crate::PerturbationFit`] with ordered Taylor coefficients, the first baseline
/// path by degree and a date-by-variable impulse averaged over all pairs. Stationary
/// moments are omitted for a nonstationary law.
///
/// # Errors
///
/// Rejects missing or nonunique first-order policies, unresolved coefficient
/// recursions, invalid axes or scales, infeasible levels, undefined model
/// expressions on realized paths and excessive work.
///
/// # References
///
/// - Schmitt-Grohé and Uribe (2001 draft), [Solving Dynamic General Equilibrium
///   Models Using a Second-Order Approximation to the Policy
///   Function](https://faculty.wcas.northwestern.edu/lchrist/papers/perturbation.pdf).
///   Derives the second-order expansion. This implementation also supports cubic
///   terms and pruned simulations.
///
/// # Examples
///
/// Use the scalar policy example to isolate the impact impulse. Providing zero
/// baseline draws makes this a deterministic comparison of two paths.
///
/// ```
/// use finstack_quant_core::schema::find_schema_artifact;
/// use finstack_quant_econ::{PerturbationSpec, perturbation, schema::ARTIFACTS};
///
/// let document = find_schema_artifact(ARTIFACTS, "policy_spec.schema.json")?.generate()?;
/// let fit = perturbation(&PerturbationSpec {
///     policy: serde_json::from_value(document["examples"][0].clone())?,
///     order: 3, scale: 1.0, initial: None, impulse: vec![1.0],
///     horizon: 3, paths: 1, seed: 42, innovations: Some(vec![0.0, 0.0, 0.0]),
/// })?;
/// assert_eq!(fit.response.len(), 3);
/// assert_eq!(fit.paths, 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn perturbation(spec: &PerturbationSpec) -> Result<PerturbationFit> {
    if !matches!(spec.order, 2 | 3) || spec.paths == 0 || spec.horizon == 0 {
        return Err(Error::Validation(
            "Use perturbation order two or three and positive paths and horizon".into(),
        ));
    }
    let mut policy = PrunedPolicy::new(&spec.policy, spec.order, spec.scale)?;
    let n = policy.levels.len();
    let k = policy.shocks.len();
    let h = spec.horizon;
    let steps = h.saturating_mul(spec.paths);
    let step = policy.domain.work.saturating_add(n.saturating_mul(
        3 * n + 2 * k + 2 * policy.terms.pairs.len() + policy.terms.triples.len() + 8,
    ));
    policy
        .budget
        .charge(steps.saturating_mul(step).saturating_mul(2))?;
    check_workspace(
        h.saturating_mul(8 * n + 20)
            .saturating_add(policy.domain.workspace)
            .saturating_add(steps.saturating_mul(k))
            .saturating_add(
                (n + 8)
                    .saturating_mul(policy.terms.pairs.len() + policy.terms.triples.len())
                    .saturating_mul(3),
            ),
    )?;
    if spec.impulse.len() != k {
        return Err(Error::Validation(
            "Impulse needs one entry per shock".into(),
        ));
    }
    check_finite(&spec.impulse)?;
    if let Some(draws) = &spec.innovations {
        if draws.len() != steps * k {
            return Err(Error::Validation(
                "Supply one draw per path, date and innovation".into(),
            ));
        }
        check_finite(draws)?;
    }
    let zero = vec![0.; n];
    let initial = policy.initial(spec.initial.as_deref().unwrap_or(&zero))?;
    let (mean, covariance) = match policy.moments()? {
        Some((m, v)) => (Some(m), Some(rows_of(&v))),
        None => (None, None),
    };
    let mut first = Vec::with_capacity(h);
    let mut second = Vec::with_capacity(h);
    let mut third = Vec::with_capacity(h);
    let mut simulation = Vec::with_capacity(h);
    let mut sums = vec![NeumaierAccumulator::new(); h * n];
    let mut draws = vec![0.; k];
    for path in 0..spec.paths {
        let mut rng = Pcg64Rng::new(u64::from(spec.seed), path_stream(path as u64));
        let mut base = initial.clone();
        let mut shocked = initial.clone();
        for (date, row) in sums.chunks_exact_mut(n).enumerate() {
            if let Some(all) = &spec.innovations {
                let offset = (path * h + date) * k;
                draws.copy_from_slice(&all[offset..offset + k]);
            } else {
                for x in &mut draws {
                    *x = rng.normal(0., 1.)?;
                }
            }
            let levels = policy.advance(&mut base, &draws)?;
            if path == 0 {
                first.push(base.first.as_slice().to_vec());
                second.push(base.second.as_slice().to_vec());
                third.push(base.third.as_slice().to_vec());
                simulation.push(levels);
            }
            if date == 0 {
                for (x, &v) in draws.iter_mut().zip(&spec.impulse) {
                    *x += v;
                }
            }
            policy.advance(&mut shocked, &draws)?;
            for (i, total) in row.iter_mut().enumerate() {
                // Difference within each degree before adding the levels.
                total.add(shocked.first[i] - base.first[i])?;
                total.add(shocked.second[i] - base.second[i])?;
                total.add(shocked.third[i] - base.third[i])?;
            }
        }
    }
    let response = sums
        .chunks_exact(n)
        .map(|row| {
            row.iter()
                .map(|sum| Ok(sum.get_total()? / spec.paths as f64))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let terms = policy.terms;
    Ok(PerturbationFit {
        variables: policy.variables,
        shocks: policy.shocks,
        levels: policy.levels,
        order: policy.order,
        scale: spec.scale,
        transition: flat(&policy.p),
        impact: flat(&policy.b),
        quadratic_terms: terms.pairs,
        cubic_terms: terms.triples,
        quadratic: rows_of(&terms.quadratic),
        cubic: rows_of(&terms.cubic),
        risk: terms.risk.as_slice().to_vec(),
        risk_slope: rows_of(&terms.slope),
        mean,
        covariance,
        first,
        second,
        third,
        simulation,
        response,
        paths: spec.paths,
        residual: terms.residual,
    })
}
