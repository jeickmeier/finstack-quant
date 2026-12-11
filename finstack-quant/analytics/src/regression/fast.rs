use super::svd::{ACCEPTANCE_TOLERANCE, LeastSquaresFit};
use nalgebra::DMatrix;

const FAST_MIN_ABS: f64 = 1.0e-80;
const FAST_MAX_ABS: f64 = 1.0e80;
const FAST_BETA_CONTRIB_MIN_REL: f64 = 1.0e-8;
const FAST_CHOL_MIN_DIAG_SQ: f64 = 1.0e-6;

#[inline]
fn dot_slices(a: &[f64], b: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let mut chunks_a = a.chunks_exact(4);
    let mut chunks_b = b.chunks_exact(4);
    for (ca, cb) in chunks_a.by_ref().zip(chunks_b.by_ref()) {
        s0 += ca[0] * cb[0];
        s1 += ca[1] * cb[1];
        s2 += ca[2] * cb[2];
        s3 += ca[3] * cb[3];
    }
    let mut rem = 0.0_f64;
    for (&x, &y) in chunks_a.remainder().iter().zip(chunks_b.remainder()) {
        rem += x * y;
    }
    (s0 + s1) + (s2 + s3) + rem
}

#[inline]
fn norm_sq_and_max(a: &[f64]) -> (f64, f64) {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let mut max_abs = 0.0_f64;
    let mut chunks = a.chunks_exact(4);
    for c in chunks.by_ref() {
        s0 += c[0] * c[0];
        s1 += c[1] * c[1];
        s2 += c[2] * c[2];
        s3 += c[3] * c[3];
        max_abs = max_abs
            .max(c[0].abs())
            .max(c[1].abs())
            .max(c[2].abs())
            .max(c[3].abs());
    }
    let mut rem = 0.0_f64;
    for &x in chunks.remainder() {
        rem += x * x;
        max_abs = max_abs.max(x.abs());
    }
    ((s0 + s1) + (s2 + s3) + rem, max_abs)
}

#[inline]
fn sum_norm_sq_max(a: &[f64]) -> (f64, f64, f64) {
    let mut sum0 = 0.0_f64;
    let mut sum1 = 0.0_f64;
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let mut max_abs = 0.0_f64;
    let mut chunks = a.chunks_exact(4);
    for c in chunks.by_ref() {
        sum0 += c[0] + c[1];
        sum1 += c[2] + c[3];
        s0 += c[0] * c[0];
        s1 += c[1] * c[1];
        s2 += c[2] * c[2];
        s3 += c[3] * c[3];
        max_abs = max_abs
            .max(c[0].abs())
            .max(c[1].abs())
            .max(c[2].abs())
            .max(c[3].abs());
    }
    let mut rem_sum = 0.0_f64;
    let mut rem_sq = 0.0_f64;
    for &x in chunks.remainder() {
        rem_sum += x;
        rem_sq += x * x;
        max_abs = max_abs.max(x.abs());
    }
    (
        sum0 + sum1 + rem_sum,
        (s0 + s1) + (s2 + s3) + rem_sq,
        max_abs,
    )
}

struct FastChol {
    p: usize,
    col_norms: Vec<f64>,
    l: Vec<f64>,
}

impl FastChol {
    fn from_gram(col_norms: Vec<f64>, xtx: &[f64]) -> Option<Self> {
        let p = col_norms.len();
        if p == 0 {
            return None;
        }
        let min_col_norm = col_norms.iter().copied().fold(f64::INFINITY, f64::min);
        let max_col_norm = col_norms.iter().copied().fold(0.0_f64, f64::max);
        if !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&min_col_norm)
            || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_col_norm)
            || max_col_norm > 1.0e6 * min_col_norm
        {
            return None;
        }
        let mut l = vec![0.0_f64; p * p];
        for i in 0..p {
            for j in 0..=i {
                let mut sum = if i == j {
                    1.0
                } else {
                    xtx[i * p + j] / (col_norms[i] * col_norms[j])
                };
                for k in 0..j {
                    sum -= l[i * p + k] * l[j * p + k];
                }
                if i == j {
                    if !sum.is_finite() || sum < FAST_CHOL_MIN_DIAG_SQ {
                        return None;
                    }
                    l[i * p + i] = sum.sqrt();
                } else {
                    let val = sum / l[j * p + j];
                    if !val.is_finite() {
                        return None;
                    }
                    l[i * p + j] = val;
                }
            }
        }
        Some(Self { p, col_norms, l })
    }

    fn forward_solve_scaled(&self, xt_v: &[f64]) -> Option<Vec<f64>> {
        let mut u = vec![0.0_f64; self.p];
        for i in 0..self.p {
            let mut sum = xt_v[i] / self.col_norms[i];
            let row = i * self.p;
            for (&lij, &uj) in self.l[row..row + i].iter().zip(&u[..i]) {
                sum -= lij * uj;
            }
            let diag = self.l[row + i];
            if diag == 0.0 || !diag.is_finite() {
                return None;
            }
            let val = sum / diag;
            if !val.is_finite() {
                return None;
            }
            u[i] = val;
        }
        Some(u)
    }

    fn back_solve_upper(&self, rhs: &[f64]) -> Option<Vec<f64>> {
        let mut c = vec![0.0_f64; self.p];
        for i in (0..self.p).rev() {
            let mut sum = rhs[i];
            for (j, &cj) in c.iter().enumerate().skip(i + 1) {
                sum -= self.l[j * self.p + i] * cj;
            }
            let diag = self.l[i * self.p + i];
            if diag == 0.0 || !diag.is_finite() {
                return None;
            }
            let val = sum / diag;
            if !val.is_finite() {
                return None;
            }
            c[i] = val;
        }
        Some(c)
    }

    fn solve_from_xt(&self, xt_v: &[f64]) -> Option<Vec<f64>> {
        let u = self.forward_solve_scaled(xt_v)?;
        let z = self.back_solve_upper(&u)?;
        let mut beta = Vec::with_capacity(self.p);
        for (&zi, &cn) in z.iter().zip(&self.col_norms) {
            let val = zi / cn;
            if !val.is_finite() {
                return None;
            }
            beta.push(val);
        }
        Some(beta)
    }

    fn q_tr_mul_design(&self, design: &DMatrix<f64>, v: &[f64]) -> Option<Vec<f64>> {
        let mut xt_v = Vec::with_capacity(self.p);
        for j in 0..self.p {
            xt_v.push(dot_slices(design.column(j).as_slice(), v));
        }
        self.forward_solve_scaled(&xt_v)
    }
}

fn fast_chol_decompose(design: &DMatrix<f64>) -> Option<FastChol> {
    let (n, p) = design.shape();
    if p == 0 || n < p {
        return None;
    }
    let mut col_norms = Vec::with_capacity(p);
    let mut xtx = vec![0.0_f64; p * p];
    let dslice = design.as_slice();
    for i in 0..p {
        let col_i = &dslice[i * n..(i + 1) * n];
        let (norm_sq, max_abs) = norm_sq_and_max(col_i);
        if max_abs == 0.0 || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_abs) {
            return None;
        }
        let col_norm = norm_sq.sqrt();
        if !col_norm.is_finite() || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&col_norm) {
            return None;
        }
        col_norms.push(col_norm);
        xtx[i * p + i] = norm_sq;
        for j in 0..i {
            let col_j = &dslice[j * n..(j + 1) * n];
            xtx[i * p + j] = dot_slices(col_i, col_j);
        }
    }
    FastChol::from_gram(col_norms, &xtx)
}

struct FastQr {
    col_norms: Vec<f64>,
    qr: nalgebra::linalg::QR<f64, nalgebra::Dyn, nalgebra::Dyn>,
    r: DMatrix<f64>,
}

fn solve_upper_triangular(r: &DMatrix<f64>, rhs: &[f64]) -> Option<Vec<f64>> {
    let p = rhs.len();
    let mut x = vec![0.0_f64; p];
    for i in (0..p).rev() {
        let mut sum = rhs[i];
        for j in (i + 1)..p {
            sum -= r[(i, j)] * x[j];
        }
        let diag = r[(i, i)];
        if diag == 0.0 || !diag.is_finite() {
            return None;
        }
        let val = sum / diag;
        if !val.is_finite() {
            return None;
        }
        x[i] = val;
    }
    Some(x)
}

fn fast_qr_decompose(design: &DMatrix<f64>) -> Option<FastQr> {
    let (n, p) = design.shape();
    if p == 0 || n < p {
        return None;
    }
    let mut col_norms = Vec::with_capacity(p);
    for col in design.column_iter() {
        let mut max_abs = 0.0_f64;
        let mut norm_sq = 0.0_f64;
        for &v in col.iter() {
            let av = v.abs();
            if av > max_abs {
                max_abs = av;
            }
            norm_sq += v * v;
        }
        if max_abs == 0.0 || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_abs) {
            return None;
        }
        let col_norm = norm_sq.sqrt();
        if !col_norm.is_finite() || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&col_norm) {
            return None;
        }
        col_norms.push(col_norm);
    }

    let min_col_norm = col_norms.iter().copied().fold(f64::INFINITY, f64::min);
    let max_col_norm = col_norms.iter().copied().fold(0.0_f64, f64::max);
    if max_col_norm > 1.0e6 * min_col_norm {
        return None;
    }

    let mut z = design.clone();
    for (mut col, &col_norm) in z.column_iter_mut().zip(&col_norms) {
        let inv = 1.0 / col_norm;
        if !inv.is_normal() {
            return None;
        }
        for v in col.iter_mut() {
            *v *= inv;
        }
    }

    let qr = z.qr();
    let r = qr.r();
    let svd = r.clone().try_svd(false, false, 5.0 * f64::EPSILON, 1000)?;
    let sigma_max = svd.singular_values.iter().copied().fold(0.0_f64, f64::max);
    let sigma_min = svd
        .singular_values
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    if !sigma_max.is_finite()
        || !sigma_min.is_finite()
        || sigma_max <= 0.0
        || sigma_min <= 1.0e-8 * sigma_max
    {
        return None;
    }
    Some(FastQr { col_norms, qr, r })
}

fn mat_vec_mul_into(design: &DMatrix<f64>, beta: &[f64], out: &mut [f64]) {
    out.fill(0.0);
    for (m, &bm) in beta.iter().enumerate() {
        if bm == 0.0 {
            continue;
        }
        let col = design.column(m);
        for (dst, &x) in out.iter_mut().zip(col.iter()) {
            *dst += bm * x;
        }
    }
}

fn vec_norm(values: &[f64]) -> f64 {
    let mut sum = 0.0_f64;
    for &v in values {
        sum += v * v;
    }
    sum.sqrt()
}

fn try_fast_chol_svd_fit(design: &DMatrix<f64>, targets: &DMatrix<f64>) -> Option<LeastSquaresFit> {
    let (n, p) = design.shape();
    let fast = fast_chol_decompose(design)?;
    for j in 0..targets.ncols() {
        let max_abs = targets
            .column(j)
            .iter()
            .map(|v| v.abs())
            .fold(0.0_f64, f64::max);
        if max_abs != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_abs) {
            return None;
        }
    }

    let mut coefficients = DMatrix::zeros(p, targets.ncols());
    let mut fitted = DMatrix::zeros(n, targets.ncols());
    let mut target_scales = Vec::with_capacity(targets.ncols());
    let mut res_buf = vec![0.0_f64; n];
    let mut fitted_buf = vec![0.0_f64; n];

    for j in 0..targets.ncols() {
        let col = targets.column(j);
        let col_slice = col.as_slice();
        let (norm_sq, scale) = norm_sq_and_max(col_slice);
        if scale <= 0.0 {
            target_scales.push(1.0);
            continue;
        }
        let target_norm = norm_sq.sqrt();

        let mut xt_v = Vec::with_capacity(p);
        for m in 0..p {
            xt_v.push(dot_slices(design.column(m).as_slice(), col_slice));
        }
        let mut beta = fast.solve_from_xt(&xt_v)?;

        mat_vec_mul_into(design, &beta, &mut fitted_buf);
        for ((dst, &y), &f) in res_buf.iter_mut().zip(col_slice).zip(&fitted_buf) {
            *dst = y - f;
        }
        for (m, dst) in xt_v.iter_mut().enumerate() {
            *dst = dot_slices(design.column(m).as_slice(), &res_buf);
        }
        let delta_beta = fast.solve_from_xt(&xt_v)?;
        for (b, db) in beta.iter_mut().zip(delta_beta) {
            *b += db;
            if !b.is_finite() {
                return None;
            }
        }

        mat_vec_mul_into(design, &beta, &mut fitted_buf);
        if fitted_buf.iter().any(|f| !f.is_finite()) {
            return None;
        }

        for (m, &bm) in beta.iter().enumerate() {
            if bm.abs() < FAST_MIN_ABS {
                let dcol = &design.as_slice()[m * n..(m + 1) * n];
                let mut grad = 0.0_f64;
                let mut fscale = 0.0_f64;
                for ((&x, &y), &f) in dcol.iter().zip(col_slice).zip(&fitted_buf) {
                    grad += x * (y - f);
                    fscale += x.abs() * f.abs();
                }
                if fscale == 0.0 {
                    if grad != 0.0 {
                        return None;
                    }
                } else if grad.abs() > ACCEPTANCE_TOLERANCE * fscale {
                    return None;
                }
            }
        }

        if beta
            .iter()
            .zip(&fast.col_norms)
            .any(|(&bm, &cn)| bm != 0.0 && bm.abs() * cn < FAST_BETA_CONTRIB_MIN_REL * target_norm)
        {
            return None;
        }

        for ((dst, &y), &f) in res_buf.iter_mut().zip(col_slice).zip(&fitted_buf) {
            *dst = y - f;
        }
        let proj = fast.q_tr_mul_design(design, &res_buf)?;
        let proj_norm = vec_norm(&proj);
        let bound = ACCEPTANCE_TOLERANCE * (target_norm + vec_norm(&fitted_buf));
        if !proj_norm.is_finite() || !bound.is_finite() || proj_norm > bound {
            return None;
        }

        let inv_scale = 1.0 / scale;
        if !inv_scale.is_normal() {
            return None;
        }
        for (i, &val) in beta.iter().enumerate() {
            coefficients[(i, j)] = val;
        }
        let fitted_out = fitted.column_mut(j);
        for (dst, &f) in fitted_out.into_iter().zip(&fitted_buf) {
            let scaled_f = f * inv_scale;
            if !scaled_f.is_finite() {
                return None;
            }
            *dst = scaled_f;
        }
        target_scales.push(scale);
    }

    Some(LeastSquaresFit {
        coefficients,
        fitted,
        target_scales,
    })
}

/// Output of the zero-matrix-allocation fast OLS path for [`crate::multi_factor::multi_factor_greeks`].
pub(crate) struct FastMultiFactorFit {
    /// Intercept coefficient for shifted responses `(returns - origin)`.
    pub intercept: f64,
    /// Factor slope coefficients matching factor slice order.
    pub betas: Vec<f64>,
    /// Maximum absolute shifted response (`target_scales[0]`).
    pub response_scale: f64,
    /// Scaled total centered response norm.
    pub total_norm: f64,
    /// Scaled residual norm.
    pub residual_norm: f64,
    /// Scaled explained deviation norm.
    pub explained_norm: f64,
}

#[inline]
fn eval_multi_factor_fitted_into(b0: f64, betas: &[f64], factors: &[&[f64]], fitted: &mut [f64]) {
    let k = factors.len();
    if k == 3 {
        let b1 = betas[0];
        let b2 = betas[1];
        let b3 = betas[2];
        let f1 = factors[0];
        let f2 = factors[1];
        let f3 = factors[2];
        for (((dst, &x1), &x2), &x3) in fitted.iter_mut().zip(f1).zip(f2).zip(f3) {
            *dst = b0 + b1 * x1 + b2 * x2 + b3 * x3;
        }
    } else {
        fitted.fill(b0);
        for (&bm, &factor) in betas.iter().zip(factors) {
            if bm == 0.0 {
                continue;
            }
            for (dst, &x) in fitted.iter_mut().zip(factor) {
                *dst += bm * x;
            }
        }
    }
}

/// Solve well-conditioned multi-factor OLS directly over factor slices via Cholesky-QR.
pub(crate) fn try_fast_multi_factor_fit(
    returns: &[f64],
    factors: &[&[f64]],
    origin: f64,
) -> Option<FastMultiFactorFit> {
    let n = returns.len();
    let k = factors.len();
    let p = k.checked_add(1)?;
    if k == 0 || n < p {
        return None;
    }
    if k == 3 {
        return try_fast_multi_factor_fit_k3(returns, factors[0], factors[1], factors[2], origin);
    }

    let (y_sum_raw, y_norm_sq_raw, y_max_raw) = sum_norm_sq_max(returns);
    if y_max_raw != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&y_max_raw) {
        return None;
    }
    let (scale, target_norm_sq, y_sum) = if origin == 0.0 {
        (y_max_raw, y_norm_sq_raw, y_sum_raw)
    } else {
        let mut s = 0.0_f64;
        let mut nsq = 0.0_f64;
        let mut max_a = 0.0_f64;
        for &r in returns {
            let v = r - origin;
            s += v;
            nsq += v * v;
            max_a = max_a.max(v.abs());
        }
        if max_a != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_a) {
            return None;
        }
        (max_a, nsq, s)
    };
    if scale <= 0.0 {
        return None;
    }
    let inv_scale = 1.0 / scale;
    if !inv_scale.is_normal() {
        return None;
    }
    let target_norm = target_norm_sq.sqrt();
    if !target_norm.is_finite() {
        return None;
    }

    let mut col_norms = Vec::with_capacity(p);
    let mut xtx = vec![0.0_f64; p * p];
    let mut xt_y = vec![0.0_f64; p];

    let n_f = n as f64;
    let intercept_norm = n_f.sqrt();
    if !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&intercept_norm) {
        return None;
    }
    col_norms.push(intercept_norm);
    xtx[0] = n_f;
    xt_y[0] = y_sum;

    for i in 0..k {
        let col = i + 1;
        let fi = factors[i];
        let (f_sum, f_norm_sq, f_max) = sum_norm_sq_max(fi);
        if f_max == 0.0 || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&f_max) {
            return None;
        }
        let col_norm = f_norm_sq.sqrt();
        if !col_norm.is_finite() || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&col_norm) {
            return None;
        }
        col_norms.push(col_norm);
        xtx[col * p] = f_sum;
        xtx[col * p + col] = f_norm_sq;
        for j in 0..i {
            xtx[col * p + (j + 1)] = dot_slices(fi, factors[j]);
        }
        xt_y[col] = dot_slices(fi, returns) - origin * f_sum;
    }

    let fast = FastChol::from_gram(col_norms, &xtx)?;
    let mut beta = fast.solve_from_xt(&xt_y)?;

    let mut buf = vec![0.0_f64; n];
    eval_multi_factor_fitted_into(beta[0], &beta[1..], factors, &mut buf);

    let mut res_sum = 0.0_f64;
    for (dst, &r) in buf.iter_mut().zip(returns) {
        let res = (r - origin) - *dst;
        *dst = res;
        res_sum += res;
    }
    let mut xt_res = Vec::with_capacity(p);
    xt_res.push(res_sum);
    for &fi in factors {
        xt_res.push(dot_slices(fi, &buf));
    }
    let delta_beta = fast.solve_from_xt(&xt_res)?;
    for (b, db) in beta.iter_mut().zip(delta_beta) {
        *b += db;
        if !b.is_finite() {
            return None;
        }
    }

    eval_multi_factor_fitted_into(beta[0], &beta[1..], factors, &mut buf);
    if buf.iter().any(|f| !f.is_finite()) {
        return None;
    }

    // Check stationarity for zero or tiny coefficients, and relative contribution.
    for (m, &bm) in beta.iter().enumerate() {
        if bm.abs() < FAST_MIN_ABS {
            let mut grad = 0.0_f64;
            let mut fscale = 0.0_f64;
            if m == 0 {
                for (&r, &f) in returns.iter().zip(&buf) {
                    grad += (r - origin) - f;
                    fscale += f.abs();
                }
            } else {
                for ((&x, &r), &f) in factors[m - 1].iter().zip(returns).zip(&buf) {
                    grad += x * ((r - origin) - f);
                    fscale += x.abs() * f.abs();
                }
            }
            if fscale == 0.0 {
                if grad != 0.0 {
                    return None;
                }
            } else if grad.abs() > ACCEPTANCE_TOLERANCE * fscale {
                return None;
            }
        }
    }
    if beta
        .iter()
        .zip(&fast.col_norms)
        .any(|(&bm, &cn)| bm != 0.0 && bm.abs() * cn < FAST_BETA_CONTRIB_MIN_REL * target_norm)
    {
        return None;
    }

    let fitted_norm = vec_norm(&buf);
    let mut sum_scaled_y = 0.0_f64;
    for &r in returns {
        sum_scaled_y += (r - origin) * inv_scale;
    }
    let mean_scaled_y = sum_scaled_y / n_f;
    let mut total_sq = 0.0_f64;
    let mut res_sq = 0.0_f64;
    let mut exp_sq = 0.0_f64;
    let mut res_sum = 0.0_f64;
    for (dst, &r) in buf.iter_mut().zip(returns) {
        let f = *dst;
        let y = r - origin;
        let res = y - f;
        *dst = res;
        res_sum += res;
        let norm_y = y * inv_scale;
        let norm_f = f * inv_scale;
        let c = norm_y - mean_scaled_y;
        let rn = norm_y - norm_f;
        let e = norm_f - mean_scaled_y;
        total_sq += c * c;
        res_sq += rn * rn;
        exp_sq += e * e;
    }
    xt_res.clear();
    xt_res.push(res_sum);
    for &fi in factors {
        xt_res.push(dot_slices(fi, &buf));
    }
    let proj = fast.forward_solve_scaled(&xt_res)?;
    let proj_norm = vec_norm(&proj);
    let bound = ACCEPTANCE_TOLERANCE * (target_norm + fitted_norm);
    if !proj_norm.is_finite() || !bound.is_finite() || proj_norm > bound {
        return None;
    }

    Some(FastMultiFactorFit {
        intercept: beta[0],
        betas: beta[1..].to_vec(),
        response_scale: scale,
        total_norm: total_sq.sqrt(),
        residual_norm: res_sq.sqrt(),
        explained_norm: exp_sq.sqrt(),
    })
}

fn try_fast_multi_factor_fit_k3(
    returns: &[f64],
    f0: &[f64],
    f1: &[f64],
    f2: &[f64],
    origin: f64,
) -> Option<FastMultiFactorFit> {
    let n = returns.len();
    let mut y_sum = 0.0_f64;
    let mut y_norm_sq = 0.0_f64;
    let mut y_max = 0.0_f64;
    let mut f0_sum = 0.0_f64;
    let mut f1_sum = 0.0_f64;
    let mut f2_sum = 0.0_f64;
    let mut f0_sq = 0.0_f64;
    let mut f1_sq = 0.0_f64;
    let mut f2_sq = 0.0_f64;
    let mut f0_max = 0.0_f64;
    let mut f1_max = 0.0_f64;
    let mut f2_max = 0.0_f64;
    let mut f0_f1 = 0.0_f64;
    let mut f0_f2 = 0.0_f64;
    let mut f1_f2 = 0.0_f64;
    let mut f0_y = 0.0_f64;
    let mut f1_y = 0.0_f64;
    let mut f2_y = 0.0_f64;

    for (((&r, &x0), &x1), &x2) in returns.iter().zip(f0).zip(f1).zip(f2) {
        let y = r - origin;
        y_sum += y;
        y_norm_sq += y * y;
        y_max = y_max.max(y.abs());

        f0_sum += x0;
        f1_sum += x1;
        f2_sum += x2;
        f0_sq += x0 * x0;
        f1_sq += x1 * x1;
        f2_sq += x2 * x2;
        f0_max = f0_max.max(x0.abs());
        f1_max = f1_max.max(x1.abs());
        f2_max = f2_max.max(x2.abs());

        f0_f1 += x0 * x1;
        f0_f2 += x0 * x2;
        f1_f2 += x1 * x2;

        f0_y += x0 * y;
        f1_y += x1 * y;
        f2_y += x2 * y;
    }

    if y_max <= 0.0
        || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&y_max)
        || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&f0_max)
        || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&f1_max)
        || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&f2_max)
    {
        return None;
    }
    let inv_scale = 1.0 / y_max;
    if !inv_scale.is_normal() {
        return None;
    }
    let target_norm = y_norm_sq.sqrt();
    if !target_norm.is_finite() {
        return None;
    }

    let n_f = n as f64;
    let col_norms = vec![n_f.sqrt(), f0_sq.sqrt(), f1_sq.sqrt(), f2_sq.sqrt()];
    if col_norms
        .iter()
        .any(|&cn| !cn.is_finite() || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&cn))
    {
        return None;
    }
    #[rustfmt::skip]
    let xtx = [
        n_f,    0.0,   0.0,   0.0,
        f0_sum, f0_sq, 0.0,   0.0,
        f1_sum, f0_f1, f1_sq, 0.0,
        f2_sum, f0_f2, f1_f2, f2_sq,
    ];
    let fast = FastChol::from_gram(col_norms, &xtx)?;
    let mut beta = fast.solve_from_xt(&[y_sum, f0_y, f1_y, f2_y])?;

    let (b0, b1, b2, b3) = (beta[0], beta[1], beta[2], beta[3]);
    let mut rs0 = 0.0_f64;
    let mut rs1 = 0.0_f64;
    let mut rs2 = 0.0_f64;
    let mut rs3 = 0.0_f64;
    for (((&r, &x0), &x1), &x2) in returns.iter().zip(f0).zip(f1).zip(f2) {
        let res = (r - origin) - (b0 + b1 * x0 + b2 * x1 + b3 * x2);
        rs0 += res;
        rs1 += x0 * res;
        rs2 += x1 * res;
        rs3 += x2 * res;
    }
    let delta_beta = fast.solve_from_xt(&[rs0, rs1, rs2, rs3])?;
    for (b, db) in beta.iter_mut().zip(delta_beta) {
        *b += db;
        if !b.is_finite() {
            return None;
        }
    }
    if beta.iter().any(|&bm| bm.abs() < FAST_MIN_ABS) {
        return None;
    }
    if beta
        .iter()
        .zip(&fast.col_norms)
        .any(|(&bm, &cn)| bm * bm != 0.0 && bm.abs() * cn < FAST_BETA_CONTRIB_MIN_REL * target_norm)
    {
        return None;
    }

    let (b0, b1, b2, b3) = (beta[0], beta[1], beta[2], beta[3]);
    let mean_scaled_y = (y_sum * inv_scale) / n_f;
    let mut fitted_sq = 0.0_f64;
    let mut total_sq = 0.0_f64;
    let mut res_sq = 0.0_f64;
    let mut exp_sq = 0.0_f64;
    let mut rs0 = 0.0_f64;
    let mut rs1 = 0.0_f64;
    let mut rs2 = 0.0_f64;
    let mut rs3 = 0.0_f64;
    for (((&r, &x0), &x1), &x2) in returns.iter().zip(f0).zip(f1).zip(f2) {
        let y = r - origin;
        let f = b0 + b1 * x0 + b2 * x1 + b3 * x2;
        let res = y - f;
        rs0 += res;
        rs1 += x0 * res;
        rs2 += x1 * res;
        rs3 += x2 * res;
        fitted_sq += f * f;
        let norm_y = y * inv_scale;
        let norm_f = f * inv_scale;
        let c = norm_y - mean_scaled_y;
        let rn = norm_y - norm_f;
        let e = norm_f - mean_scaled_y;
        total_sq += c * c;
        res_sq += rn * rn;
        exp_sq += e * e;
    }
    if !fitted_sq.is_finite() {
        return None;
    }
    let proj = fast.forward_solve_scaled(&[rs0, rs1, rs2, rs3])?;
    let proj_norm = vec_norm(&proj);
    let bound = ACCEPTANCE_TOLERANCE * (target_norm + fitted_sq.sqrt());
    if !proj_norm.is_finite() || !bound.is_finite() || proj_norm > bound {
        return None;
    }

    Some(FastMultiFactorFit {
        intercept: b0,
        betas: vec![b1, b2, b3],
        response_scale: y_max,
        total_norm: total_sq.sqrt(),
        residual_norm: res_sq.sqrt(),
        explained_norm: exp_sq.sqrt(),
    })
}

pub(super) fn try_fast_svd_fit(
    design: &DMatrix<f64>,
    targets: &DMatrix<f64>,
) -> Option<LeastSquaresFit> {
    if let Some(fast) = try_fast_chol_svd_fit(design, targets) {
        return Some(fast);
    }
    let (n, p) = design.shape();
    let fast = fast_qr_decompose(design)?;
    for j in 0..targets.ncols() {
        let max_abs = targets
            .column(j)
            .iter()
            .map(|v| v.abs())
            .fold(0.0_f64, f64::max);
        if max_abs != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&max_abs) {
            return None;
        }
    }

    let mut coefficients = DMatrix::zeros(p, targets.ncols());
    let mut fitted = DMatrix::zeros(n, targets.ncols());
    let mut target_scales = Vec::with_capacity(targets.ncols());
    let mut rhs = DMatrix::zeros(n, 1);
    let mut fitted_buf = vec![0.0_f64; n];

    for j in 0..targets.ncols() {
        let col = targets.column(j);
        let col_slice = col.as_slice();
        let scale = col_slice.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
        if scale <= 0.0 {
            target_scales.push(1.0);
            continue;
        }

        rhs.as_mut_slice().copy_from_slice(col_slice);
        fast.qr.q_tr_mul(&mut rhs);
        let z_coeff = solve_upper_triangular(&fast.r, &rhs.as_slice()[..p])?;
        let mut beta: Vec<f64> = z_coeff
            .iter()
            .zip(&fast.col_norms)
            .map(|(&c, &cn)| c / cn)
            .collect();
        if beta.iter().any(|b| !b.is_finite()) {
            return None;
        }

        mat_vec_mul_into(design, &beta, &mut fitted_buf);

        // One step of iterative refinement in ordinary precision.
        for ((dst, &y), &f) in rhs
            .as_mut_slice()
            .iter_mut()
            .zip(col_slice)
            .zip(&fitted_buf)
        {
            *dst = y - f;
        }
        fast.qr.q_tr_mul(&mut rhs);
        let delta_z = solve_upper_triangular(&fast.r, &rhs.as_slice()[..p])?;
        for ((b, &dz), &cn) in beta.iter_mut().zip(&delta_z).zip(&fast.col_norms) {
            *b += dz / cn;
        }
        if beta.iter().any(|b| !b.is_finite()) {
            return None;
        }

        mat_vec_mul_into(design, &beta, &mut fitted_buf);
        if fitted_buf.iter().any(|f| !f.is_finite()) {
            return None;
        }

        // Check underflow/stationarity for zero or tiny coefficients.
        for (m, &bm) in beta.iter().enumerate() {
            if bm.abs() < FAST_MIN_ABS {
                let dcol = design.column(m);
                let mut grad = 0.0_f64;
                let mut fscale = 0.0_f64;
                for ((&x, &y), &f) in dcol.iter().zip(col_slice).zip(&fitted_buf) {
                    grad += x * (y - f);
                    fscale += x.abs() * f.abs();
                }
                if fscale == 0.0 {
                    if grad != 0.0 {
                        return None;
                    }
                } else if grad.abs() > ACCEPTANCE_TOLERANCE * fscale {
                    return None;
                }
            }
        }

        // Ensure every nonzero coefficient's contribution is well above target roundoff.
        let target_norm = vec_norm(col_slice);
        if beta
            .iter()
            .zip(&fast.col_norms)
            .any(|(&bm, &cn)| bm != 0.0 && bm.abs() * cn < FAST_BETA_CONTRIB_MIN_REL * target_norm)
        {
            return None;
        }

        // Check OLS projection optimality.
        for ((dst, &y), &f) in rhs
            .as_mut_slice()
            .iter_mut()
            .zip(col_slice)
            .zip(&fitted_buf)
        {
            *dst = y - f;
        }
        fast.qr.q_tr_mul(&mut rhs);
        let proj_norm = vec_norm(&rhs.as_slice()[..p]);
        let bound = ACCEPTANCE_TOLERANCE * (target_norm + vec_norm(&fitted_buf));
        if !proj_norm.is_finite() || !bound.is_finite() || proj_norm > bound {
            return None;
        }

        let inv_scale = 1.0 / scale;
        if !inv_scale.is_normal() {
            return None;
        }
        for (i, &val) in beta.iter().enumerate() {
            coefficients[(i, j)] = val;
        }
        let fitted_out = fitted.column_mut(j);
        for (dst, &f) in fitted_out.into_iter().zip(&fitted_buf) {
            let scaled_f = f * inv_scale;
            if !scaled_f.is_finite() {
                return None;
            }
            *dst = scaled_f;
        }
        target_scales.push(scale);
    }

    Some(LeastSquaresFit {
        coefficients,
        fitted,
        target_scales,
    })
}

fn fast_equality(weights: &[f64], target: &[f64], fitted: &[f64]) -> (bool, f64) {
    let mut acc_diff = 0.0_f64;
    let mut comp = 0.0_f64;
    let mut gross = 0.0_f64;
    for ((&w, &r), &y) in weights.iter().zip(target).zip(fitted) {
        let wr = w * r;
        let wy = w * y;
        let d = wr - wy;
        let t = acc_diff + d;
        comp += if acc_diff.abs() >= d.abs() {
            (acc_diff - t) + d
        } else {
            (d - t) + acc_diff
        };
        acc_diff = t;
        gross += wr.abs() + wy.abs();
    }
    let delta = acc_diff + comp;
    (
        delta.is_finite() && gross.is_finite() && delta.abs() <= ACCEPTANCE_TOLERANCE * gross,
        delta,
    )
}

#[inline]
fn row_dot(row: &[f64], beta: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut ra = row.chunks_exact(4);
    let mut ba = beta.chunks_exact(4);
    for (rc, bc) in ra.by_ref().zip(ba.by_ref()) {
        s0 += rc[0] * bc[0] + rc[1] * bc[1];
        s1 += rc[2] * bc[2] + rc[3] * bc[3];
    }
    let mut rem = 0.0_f64;
    for (&x, &b) in ra.remainder().iter().zip(ba.remainder()) {
        rem += x * b;
    }
    s0 + s1 + rem
}

pub(super) fn try_fast_constrained_least_squares_raw(
    exposures: &[f64],
    p: usize,
    returns: &[f64],
    weights: &[f64],
) -> Option<Vec<f64>> {
    let n = returns.len();
    if p == 0 || n < p {
        return None;
    }

    let mut xtx = vec![0.0_f64; p * p];
    let mut xt_r = vec![0.0_f64; p];
    let mut xt_w = vec![0.0_f64; p];
    let mut x_max = 0.0_f64;
    let mut r_max = 0.0_f64;
    let mut w_max = 0.0_f64;
    let mut r_norm_sq = 0.0_f64;
    let mut w_norm_sq = 0.0_f64;

    if p <= 8 {
        let mut xtx_s = [0.0_f64; 64];
        let mut xtr_s = [0.0_f64; 8];
        let mut xtw_s = [0.0_f64; 8];
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            r_max = r_max.max(r.abs());
            w_max = w_max.max(w.abs());
            r_norm_sq += r * r;
            w_norm_sq += w * w;
            for i in 0..p {
                let xi = row[i];
                x_max = x_max.max(xi.abs());
                xtr_s[i] += xi * r;
                xtw_s[i] += xi * w;
                let row_off = i * p;
                for j in 0..=i {
                    xtx_s[row_off + j] += xi * row[j];
                }
            }
        }
        xtx.copy_from_slice(&xtx_s[..p * p]);
        xt_r.copy_from_slice(&xtr_s[..p]);
        xt_w.copy_from_slice(&xtw_s[..p]);
    } else {
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            r_max = r_max.max(r.abs());
            w_max = w_max.max(w.abs());
            r_norm_sq += r * r;
            w_norm_sq += w * w;
            for i in 0..p {
                let xi = row[i];
                x_max = x_max.max(xi.abs());
                xt_r[i] += xi * r;
                xt_w[i] += xi * w;
                let row_off = i * p;
                for j in 0..=i {
                    xtx[row_off + j] += xi * row[j];
                }
            }
        }
    }
    if x_max == 0.0
        || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&x_max)
        || (r_max != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&r_max))
        || (w_max != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&w_max))
    {
        return None;
    }

    let mut col_norms = Vec::with_capacity(p);
    for i in 0..p {
        let diag = xtx[i * p + i];
        let cn = diag.sqrt();
        if !cn.is_finite() || !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&cn) {
            return None;
        }
        col_norms.push(cn);
    }
    let fast = FastChol::from_gram(col_norms, &xtx)?;

    let mut beta0 = fast.solve_from_xt(&xt_r)?;
    let mut xt_res = vec![0.0_f64; p];
    if p <= 8 {
        let mut xtr_s = [0.0_f64; 8];
        for (row, &r) in exposures.chunks_exact(p).zip(returns) {
            let res = r - row_dot(row, &beta0);
            for i in 0..p {
                xtr_s[i] += row[i] * res;
            }
        }
        xt_res.copy_from_slice(&xtr_s[..p]);
    } else {
        for (row, &r) in exposures.chunks_exact(p).zip(returns) {
            let res = r - row_dot(row, &beta0);
            for (acc, &xi) in xt_res.iter_mut().zip(row) {
                *acc += xi * res;
            }
        }
    }
    let dz0 = fast.solve_from_xt(&xt_res)?;
    for (b, db) in beta0.iter_mut().zip(dz0) {
        *b += db;
        if !b.is_finite() {
            return None;
        }
    }

    let mut y0_norm_sq = 0.0_f64;
    let mut acc_diff = 0.0_f64;
    let mut comp = 0.0_f64;
    let mut gross = 0.0_f64;
    if p <= 8 {
        let mut xtr_s = [0.0_f64; 8];
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            let y = row_dot(row, &beta0);
            if !y.is_finite() {
                return None;
            }
            y0_norm_sq += y * y;
            let res = r - y;
            for i in 0..p {
                xtr_s[i] += row[i] * res;
            }
            let wr = w * r;
            let wy = w * y;
            let d = wr - wy;
            let t = acc_diff + d;
            comp += if acc_diff.abs() >= d.abs() {
                (acc_diff - t) + d
            } else {
                (d - t) + acc_diff
            };
            acc_diff = t;
            gross += wr.abs() + wy.abs();
        }
        xt_res.copy_from_slice(&xtr_s[..p]);
    } else {
        xt_res.fill(0.0);
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            let y = row_dot(row, &beta0);
            if !y.is_finite() {
                return None;
            }
            y0_norm_sq += y * y;
            let res = r - y;
            for (acc, &xi) in xt_res.iter_mut().zip(row) {
                *acc += xi * res;
            }
            let wr = w * r;
            let wy = w * y;
            let d = wr - wy;
            let t = acc_diff + d;
            comp += if acc_diff.abs() >= d.abs() {
                (acc_diff - t) + d
            } else {
                (d - t) + acc_diff
            };
            acc_diff = t;
            gross += wr.abs() + wy.abs();
        }
    }
    let q_res0 = fast.forward_solve_scaled(&xt_res)?;
    let r_norm = r_norm_sq.sqrt();
    let y0_norm = y0_norm_sq.sqrt();
    if vec_norm(&q_res0) > ACCEPTANCE_TOLERANCE * (r_norm + y0_norm) {
        return None;
    }

    let delta = acc_diff + comp;
    if !(delta.is_finite() && gross.is_finite()) {
        return None;
    }
    if delta.abs() <= ACCEPTANCE_TOLERANCE * gross {
        if beta0.iter().any(|&b| b.abs() < FAST_MIN_ABS) {
            return None;
        }
        return Some(beta0);
    }

    let h = fast.forward_solve_scaled(&xt_w)?;
    let h_norm_sq: f64 = h.iter().map(|v| v * v).sum();
    if !h_norm_sq.is_finite() || h_norm_sq <= 1.0e-16 * w_norm_sq {
        return None;
    }
    let h_norm = h_norm_sq.sqrt();
    let unit: Vec<f64> = h.iter().map(|v| v / h_norm).collect();
    let step_z = fast.back_solve_upper(&h)?;
    let scale = delta / h_norm_sq;
    let mut beta: Vec<f64> = beta0
        .iter()
        .zip(step_z.iter().zip(&fast.col_norms))
        .map(|(&b0, (&sz, &cn))| b0 + scale * (sz / cn))
        .collect();
    if beta.iter().any(|b| !b.is_finite()) {
        return None;
    }

    let mut acc_diff = 0.0_f64;
    let mut comp = 0.0_f64;
    if p <= 8 {
        let mut xtr_s = [0.0_f64; 8];
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            let f = row_dot(row, &beta);
            let res = r - f;
            for i in 0..p {
                xtr_s[i] += row[i] * res;
            }
            let d = w * r - w * f;
            let t = acc_diff + d;
            comp += if acc_diff.abs() >= d.abs() {
                (acc_diff - t) + d
            } else {
                (d - t) + acc_diff
            };
            acc_diff = t;
        }
        xt_res.copy_from_slice(&xtr_s[..p]);
    } else {
        xt_res.fill(0.0);
        for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
            let f = row_dot(row, &beta);
            let res = r - f;
            for (acc, &xi) in xt_res.iter_mut().zip(row) {
                *acc += xi * res;
            }
            let d = w * r - w * f;
            let t = acc_diff + d;
            comp += if acc_diff.abs() >= d.abs() {
                (acc_diff - t) + d
            } else {
                (d - t) + acc_diff
            };
            acc_diff = t;
        }
    }
    let q_res = fast.forward_solve_scaled(&xt_res)?;
    let w_res = acc_diff + comp;
    let h_dot_q: f64 = h.iter().zip(&q_res).map(|(a, b)| a * b).sum();
    let corr_scale = (w_res - h_dot_q) / h_norm_sq;
    let delta_c: Vec<f64> = q_res
        .iter()
        .zip(&h)
        .map(|(&q, &hi)| q + corr_scale * hi)
        .collect();
    let d_beta_z = fast.back_solve_upper(&delta_c)?;
    for ((b, &dbz), &cn) in beta.iter_mut().zip(&d_beta_z).zip(&fast.col_norms) {
        *b += dbz / cn;
    }
    if beta
        .iter()
        .any(|b| !b.is_finite() || b.abs() < FAST_MIN_ABS)
    {
        return None;
    }

    // Q_1^T X (beta - beta0) = L^T D (beta - beta0) in O(p^2).
    let mut scaled_db = Vec::with_capacity(p);
    for ((&b, &b0), &cn) in beta.iter().zip(&beta0).zip(&fast.col_norms) {
        scaled_db.push((b - b0) * cn);
    }
    let mut change_coords = Vec::with_capacity(p);
    for i in 0..p {
        let mut s = 0.0_f64;
        for (j, &sdb) in scaled_db.iter().enumerate().skip(i) {
            s += fast.l[j * p + i] * sdb;
        }
        change_coords.push(s);
    }
    let along: f64 = unit.iter().zip(&change_coords).map(|(a, b)| a * b).sum();
    let proj_c: Vec<f64> = unit.iter().map(|u| u * along).collect();
    let proj_z = fast.back_solve_upper(&proj_c)?;
    let orth_beta: Vec<f64> = beta
        .iter()
        .zip(&beta0)
        .zip(proj_z.iter().zip(&fast.col_norms))
        .map(|((&b, &b0), (&pz, &cn))| (b - b0) - pz / cn)
        .collect();

    let mut orth_sq = 0.0_f64;
    for i in 0..p {
        let obi = orth_beta[i];
        orth_sq += xtx[i * p + i] * obi * obi;
        let row_off = i * p;
        for (j, &obj) in orth_beta.iter().enumerate().take(i) {
            orth_sq += 2.0 * xtx[row_off + j] * obi * obj;
        }
    }
    let orth_sq = orth_sq.max(0.0);

    let mut fitted_norm_sq = 0.0_f64;
    let mut acc_diff = 0.0_f64;
    let mut comp = 0.0_f64;
    let mut gross = 0.0_f64;
    for (row, (&r, &w)) in exposures.chunks_exact(p).zip(returns.iter().zip(weights)) {
        let f = row_dot(row, &beta);
        if !f.is_finite() {
            return None;
        }
        fitted_norm_sq += f * f;
        let wr = w * r;
        let wy = w * f;
        let d = wr - wy;
        let a = acc_diff;
        let t = a + d;
        let v = t - a;
        comp += (a - (t - v)) + (d - v);
        acc_diff = t;
        gross += wr.abs() + wy.abs();
    }
    let final_delta = acc_diff + comp;
    if !final_delta.is_finite()
        || !gross.is_finite()
        || final_delta.abs() > ACCEPTANCE_TOLERANCE * gross
    {
        return None;
    }

    let check = orth_sq.sqrt();
    let bound = ACCEPTANCE_TOLERANCE * (r_norm + fitted_norm_sq.sqrt() + y0_norm);
    if !check.is_finite() || !bound.is_finite() || check > bound {
        return None;
    }

    Some(beta)
}

pub(super) fn try_fast_constrained_least_squares(
    design: &DMatrix<f64>,
    returns: &[f64],
    weights: &[f64],
) -> Option<Vec<f64>> {
    let (n, p) = design.shape();
    let r_max = returns.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let w_max = weights.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    if (r_max != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&r_max))
        || (w_max != 0.0 && !(FAST_MIN_ABS..=FAST_MAX_ABS).contains(&w_max))
    {
        return None;
    }

    let fast = fast_qr_decompose(design)?;
    let mut rhs = DMatrix::from_column_slice(n, 1, returns);
    fast.qr.q_tr_mul(&mut rhs);
    let z0 = solve_upper_triangular(&fast.r, &rhs.as_slice()[..p])?;
    let mut beta0: Vec<f64> = z0
        .iter()
        .zip(&fast.col_norms)
        .map(|(&c, &cn)| c / cn)
        .collect();
    if beta0.iter().any(|b| !b.is_finite()) {
        return None;
    }

    let mut y0 = vec![0.0_f64; n];
    mat_vec_mul_into(design, &beta0, &mut y0);

    // Refine unconstrained OLS solution once.
    for ((dst, &r), &y) in rhs.as_mut_slice().iter_mut().zip(returns).zip(&y0) {
        *dst = r - y;
    }
    fast.qr.q_tr_mul(&mut rhs);
    let dz0 = solve_upper_triangular(&fast.r, &rhs.as_slice()[..p])?;
    for ((b, &dz), &cn) in beta0.iter_mut().zip(&dz0).zip(&fast.col_norms) {
        *b += dz / cn;
    }
    if beta0.iter().any(|b| !b.is_finite()) {
        return None;
    }
    mat_vec_mul_into(design, &beta0, &mut y0);
    if y0.iter().any(|y| !y.is_finite()) {
        return None;
    }

    for ((dst, &r), &y) in rhs.as_mut_slice().iter_mut().zip(returns).zip(&y0) {
        *dst = r - y;
    }
    fast.qr.q_tr_mul(&mut rhs);
    let r_norm = vec_norm(returns);
    let y0_norm = vec_norm(&y0);
    if vec_norm(&rhs.as_slice()[..p]) > ACCEPTANCE_TOLERANCE * (r_norm + y0_norm) {
        return None;
    }

    let (satisfied, delta) = fast_equality(weights, returns, &y0);
    if satisfied {
        if beta0.iter().any(|&b| b.abs() < FAST_MIN_ABS) {
            return None;
        }
        return Some(beta0);
    }

    // Compute h = Q_1^T w.
    let mut w_rhs = DMatrix::from_column_slice(n, 1, weights);
    fast.qr.q_tr_mul(&mut w_rhs);
    let h = &w_rhs.as_slice()[..p];
    let h_norm_sq: f64 = h.iter().map(|v| v * v).sum();
    let w_norm_sq: f64 = weights.iter().map(|v| v * v).sum();
    if !h_norm_sq.is_finite() || h_norm_sq <= 1.0e-16 * w_norm_sq {
        return None;
    }
    let h_norm = h_norm_sq.sqrt();
    let unit: Vec<f64> = h.iter().map(|v| v / h_norm).collect();
    let step_z = solve_upper_triangular(&fast.r, h)?;
    let scale = delta / h_norm_sq;
    let mut beta: Vec<f64> = beta0
        .iter()
        .zip(step_z.iter().zip(&fast.col_norms))
        .map(|(&b0, (&sz, &cn))| b0 + scale * (sz / cn))
        .collect();
    if beta.iter().any(|b| !b.is_finite()) {
        return None;
    }

    let mut fitted = vec![0.0_f64; n];
    mat_vec_mul_into(design, &beta, &mut fitted);

    // One constrained refinement step.
    for ((dst, &r), &f) in rhs.as_mut_slice().iter_mut().zip(returns).zip(&fitted) {
        *dst = r - f;
    }
    fast.qr.q_tr_mul(&mut rhs);
    let q_res = &rhs.as_slice()[..p];
    let (_, w_res) = fast_equality(weights, returns, &fitted);
    let h_dot_q: f64 = h.iter().zip(q_res).map(|(a, b)| a * b).sum();
    let corr_scale = (w_res - h_dot_q) / h_norm_sq;
    let delta_c: Vec<f64> = q_res
        .iter()
        .zip(h)
        .map(|(&q, &hi)| q + corr_scale * hi)
        .collect();
    let d_beta_z = solve_upper_triangular(&fast.r, &delta_c)?;
    for ((b, &dbz), &cn) in beta.iter_mut().zip(&d_beta_z).zip(&fast.col_norms) {
        *b += dbz / cn;
    }
    if beta
        .iter()
        .any(|b| !b.is_finite() || b.abs() < FAST_MIN_ABS)
    {
        return None;
    }

    mat_vec_mul_into(design, &beta, &mut fitted);
    if fitted.iter().any(|f| !f.is_finite()) {
        return None;
    }
    if !fast_equality(weights, returns, &fitted).0 {
        return None;
    }

    // Projection optimality check matching the Scaled path.
    for ((dst, &f), &base) in rhs.as_mut_slice().iter_mut().zip(&fitted).zip(&y0) {
        *dst = f - base;
    }
    fast.qr.q_tr_mul(&mut rhs);
    let change_coords = &rhs.as_slice()[..p];
    let along: f64 = unit.iter().zip(change_coords).map(|(a, b)| a * b).sum();
    let proj_c: Vec<f64> = unit.iter().map(|u| u * along).collect();
    let proj_z = solve_upper_triangular(&fast.r, &proj_c)?;
    let proj_beta: Vec<f64> = proj_z
        .iter()
        .zip(&fast.col_norms)
        .map(|(&pz, &cn)| pz / cn)
        .collect();
    let mut projected = vec![0.0_f64; n];
    mat_vec_mul_into(design, &proj_beta, &mut projected);
    let mut orth_sq = 0.0_f64;
    for ((&f, &base), &pr) in fitted.iter().zip(&y0).zip(&projected) {
        let diff = (f - base) - pr;
        orth_sq += diff * diff;
    }
    let check = orth_sq.sqrt();
    let bound = ACCEPTANCE_TOLERANCE * (r_norm + vec_norm(&fitted) + y0_norm);
    if !check.is_finite() || !bound.is_finite() || check > bound {
        return None;
    }

    Some(beta)
}
