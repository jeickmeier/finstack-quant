//! Row-major matrix assembly shared by the linear algebra benches.

/// Build an `n` by `n` symmetric matrix from its lower triangle.
///
/// `entry(i, j)` is called once for every `j <= i`, row by row.
pub fn symmetric(n: usize, mut entry: impl FnMut(usize, usize) -> f64) -> Vec<f64> {
    let mut matrix = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let value = entry(i, j);
            matrix[i * n + j] = value;
            matrix[j * n + i] = value;
        }
    }
    matrix
}
