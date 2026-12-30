use super::{CholeskyPolicy, InversePolicy, MatrixDiagnosticsFit, MatrixDiagnosticsSpec};
use crate::{check_finite, check_work, check_workspace, map_core_numeric, max_abs};
use finstack_quant_core::{
    Error, Result,
    math::linalg::{
        BoundedSvd, RankCutoff, SvdOptions, cholesky_decomposition, cholesky_pivoted, rows_of,
    },
};
use nalgebra::DMatrix;

type Matrix = DMatrix<f64>;

fn validate(spec: &MatrixDiagnosticsSpec) -> Result<(usize, usize, usize)> {
    let m = spec.matrix.len();
    let n = spec.matrix.first().map_or(0, Vec::len);
    if n == 0 || spec.matrix.iter().any(|row| row.len() != n) {
        return Err(Error::Validation(
            "matrix diagnostics require nonempty equal-length rows".into(),
        ));
    }
    if m != n
        && (spec.rhs.is_some()
            || spec.cholesky.is_some()
            || matches!(
                spec.inverse,
                Some(InversePolicy::Ridge(_) | InversePolicy::Strict)
            ))
    {
        return Err(Error::Validation(
            "solve, ordinary inverse and Cholesky require a square matrix".into(),
        ));
    }
    if spec.rhs.as_ref().is_some_and(|v| v.len() != m) {
        return Err(Error::Validation(
            "matrix right-hand side needs one value per row".into(),
        ));
    }
    if spec.relative_cutoff.is_some_and(|x| !(x > 0. && x < 1.)) {
        return Err(Error::Validation(
            "relative matrix cutoff must be in (0,1)".into(),
        ));
    }
    let size = m.saturating_mul(n);
    let large = m.max(n);
    let checks = if spec.inverse.is_some() {
        large.saturating_pow(2)
    } else {
        0
    };
    let elements = 24usize
        .saturating_mul(size)
        .saturating_add(12usize.saturating_mul(checks))
        .saturating_add(32usize.saturating_mul(large));
    check_workspace(elements)?;
    check_work(
        size.saturating_mul(m.min(n))
            .saturating_mul(64)
            .saturating_add(checks.saturating_mul(m.min(n)).saturating_mul(16)),
        "matrix diagnostics",
    )?;
    check_finite(
        spec.matrix
            .iter()
            .flatten()
            .chain(spec.rhs.iter().flatten()),
    )?;
    Ok((m, n, elements * size_of::<f64>()))
}

fn decompose(matrix: &Matrix) -> Result<BoundedSvd> {
    BoundedSvd::compute(matrix.clone(), SvdOptions::thin())
        .map_err(|e| map_core_numeric("matrix diagnostics SVD", e))
}

fn strict(svd: &BoundedSvd, policy: RankCutoff, operation: &str) -> Result<()> {
    let rank = svd.rank(policy);
    if rank < svd.ncols() {
        return Err(Error::Validation(format!(
            "matrix {operation} is singular at the selected cutoff (rank {rank} of {})",
            svd.ncols()
        )));
    }
    Ok(())
}

fn shifted(a: &Matrix, amount: f64, name: &str) -> Result<Matrix> {
    if !amount.is_finite() || amount <= 0. {
        return Err(Error::Validation(format!(
            "matrix {name} must be finite and strictly positive"
        )));
    }
    let mut b = a.clone();
    for i in 0..a.nrows() {
        b[(i, i)] += amount;
        if !b[(i, i)].is_finite() || b[(i, i)] <= a[(i, i)] {
            return Err(Error::Computation(format!(
                "matrix {name} is not representable at diagonal {i}"
            )));
        }
    }
    Ok(b)
}

// Max-entry relative discrepancy. Against a zero target use absolute error.
// Inspect each subtraction before reduction so a NaN cannot disappear in max.
fn discrepancy(actual: &Matrix, target: &Matrix) -> Result<f64> {
    let mut error = 0.0_f64;
    for (x, y) in actual.iter().zip(target) {
        let difference = (x - y).abs();
        if !difference.is_finite() {
            return Err(Error::Computation(
                "matrix product or discrepancy overflowed".into(),
            ));
        }
        error = error.max(difference);
    }
    let scale = max_abs(target.as_slice());
    Ok(if scale > 0. { error / scale } else { error })
}

fn qualify(error: f64, operation: &str) -> Result<f64> {
    if error > 1e-8 || !error.is_finite() {
        return Err(Error::Computation(format!(
            "matrix {operation} discrepancy {error} exceeds 1e-8"
        )));
    }
    Ok(error)
}

fn penrose(a: &Matrix, x: &Matrix, svd: &BoundedSvd, rank: usize) -> Result<f64> {
    // Test the operator that was requested. A deliberate cutoff changes the
    // matrix to its retained part. The omitted spectral share is reported.
    let retained = if rank == a.nrows().min(a.ncols()) {
        a.clone()
    } else if rank == 0 {
        Matrix::zeros(a.nrows(), a.ncols())
    } else {
        let vectors = svd
            .v_t()
            .ok_or_else(|| Error::Computation("missing right singular vectors".into()))?
            .rows(0, rank);
        (a * vectors.transpose()) * vectors
    };
    let ax = &retained * x;
    let xa = x * &retained;
    let errors = [
        discrepancy(&(&ax * &retained), &retained)?,
        discrepancy(&(&xa * x), x)?,
        discrepancy(&ax, &ax.transpose())?,
        discrepancy(&xa, &xa.transpose())?,
    ];
    Ok(errors.into_iter().fold(0., f64::max))
}

fn inverse(
    a: &Matrix,
    svd: &BoundedSvd,
    policy: InversePolicy,
    out: &mut MatrixDiagnosticsFit,
) -> Result<()> {
    let cutoff = RankCutoff::Relative(out.relative_cutoff);
    let shifted_matrix;
    let shifted_svd;
    let (target, factor) = if let InversePolicy::Ridge(shift) = policy {
        shifted_matrix = shifted(a, shift, "ridge")?;
        shifted_svd = decompose(&shifted_matrix)?;
        out.ridge = shift;
        (&shifted_matrix, &shifted_svd)
    } else {
        (a, svd)
    };
    if policy != InversePolicy::Pseudo {
        strict(factor, cutoff, "inverse")?;
    }
    let identity = Matrix::identity(out.rows, out.rows);
    let x = factor
        .solve(&identity, factor.cutoff(cutoff))
        .map_err(|e| map_core_numeric("matrix inverse", e))?;
    let residual = if policy == InversePolicy::Pseudo {
        if let Some(&discarded) = out.singular_values.get(out.rank)
            && out.singular_values[0] > 0.
        {
            out.truncation = discarded / out.singular_values[0];
        }
        penrose(target, &x, factor, out.rank)?
    } else {
        discrepancy(&(target * &x), &identity)?.max(discrepancy(&(&x * target), &identity)?)
    };
    out.inverse_residual = Some(qualify(residual, "inverse")?);
    out.inverse = Some(rows_of(&x));
    Ok(())
}

fn cholesky(a: &Matrix, policy: CholeskyPolicy, out: &mut MatrixDiagnosticsFit) -> Result<()> {
    let n = a.nrows();
    let adjusted;
    let target = if let CholeskyPolicy::Jitter(amount) = policy {
        adjusted = shifted(a, amount, "jitter")?;
        out.jitter = amount;
        &adjusted
    } else {
        a
    };
    let values = target.transpose();
    let (l, order, rank) = if policy == CholeskyPolicy::Pivoted {
        let factor = cholesky_pivoted(values.as_slice(), n)
            .map_err(|e| map_core_numeric("pivoted matrix Cholesky", e.into()))?;
        (factor.factor, factor.order, factor.rank)
    } else {
        let lower = cholesky_decomposition(values.as_slice(), n)
            .map_err(|e| map_core_numeric("matrix Cholesky", e.into()))?;
        (lower, (0..n).collect(), n)
    };
    let lower = Matrix::from_row_slice(n, n, &l);
    let permuted = Matrix::from_fn(n, n, |i, j| target[(order[i], order[j])]);
    let residual = discrepancy(&(&lower * lower.transpose()), &permuted)?;
    out.cholesky_residual = Some(qualify(residual, "Cholesky")?);
    out.cholesky_rank = Some(rank);
    out.order = Some(order);
    out.cholesky = Some(rows_of(&lower));
    Ok(())
}

/// Diagnose a matrix and check explicitly requested solves and factorizations.
///
/// # Arguments
///
/// * `spec` - Nonempty finite rectangular rows, optional relative cutoff
///   and optional operations. A right-hand side requires an unmodified
///   full-rank square matrix. Ridge and jitter are separate positive
///   diagonal shifts in matrix units. Neither changes the identification
///   test. Without additional options only the original spectrum is reported.
///
/// # Errors
///
/// Rejects malformed, nonfinite or oversized requests, unsupported shapes,
/// invalid shifts, singular identifying equations, failed decompositions
/// and relative max-entry discrepancies exceeding 1e−8. A zero target uses
/// an absolute discrepancy.
pub fn matrix_diagnostics(spec: &MatrixDiagnosticsSpec) -> Result<MatrixDiagnosticsFit> {
    let (rows, columns, workspace_bytes) = validate(spec)?;
    let matrix = Matrix::from_fn(rows, columns, |i, j| spec.matrix[i][j]);
    let svd = decompose(&matrix)?;
    let floor = f64::EPSILON * rows.max(columns) as f64;
    let relative_cutoff = spec.relative_cutoff.unwrap_or(floor).max(floor);
    let policy = RankCutoff::Relative(relative_cutoff);
    let rank = svd.rank(policy);
    let singular_values = svd.singular_values().to_vec();
    let condition =
        (rank == singular_values.len()).then(|| singular_values[0] / singular_values[rank - 1]);
    let mut out = MatrixDiagnosticsFit {
        rows,
        columns,
        workspace_bytes,
        rank,
        singular_values,
        relative_cutoff,
        cutoff: svd.cutoff(policy),
        condition,
        inverse_policy: spec.inverse,
        inverse: None,
        inverse_residual: None,
        ridge: 0.,
        truncation: 0.,
        cholesky_policy: spec.cholesky,
        cholesky: None,
        cholesky_rank: None,
        cholesky_residual: None,
        order: None,
        jitter: 0.,
        solution: None,
        residual: None,
    };
    if let Some(rhs) = &spec.rhs {
        strict(&svd, policy, "identifying equation")?;
        let b = Matrix::from_column_slice(rows, 1, rhs);
        let x = svd
            .solve(&b, out.cutoff)
            .map_err(|e| map_core_numeric("matrix identifying solve", e))?;
        out.residual = Some(qualify(
            discrepancy(&(&matrix * &x), &b)?,
            "identifying solve",
        )?);
        out.solution = Some(x.as_slice().to_vec());
    }
    if let Some(policy) = spec.inverse {
        inverse(&matrix, &svd, policy, &mut out)?;
    }
    if let Some(policy) = spec.cholesky {
        cholesky(&matrix, policy, &mut out)?;
    }
    Ok(out)
}
