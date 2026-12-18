"""
Linear algebra utilities: Cholesky decomposition and triangular solves.

Correlation-matrix validation lives in
:func:`finstack_quant.models.correlation.validate_correlation_matrix`.

Matrix inputs accept nested ``Sequence[Sequence[float]]``, two-dimensional
numeric ``numpy.ndarray`` arrays, ``pandas.DataFrame``, ``polars.DataFrame``,
or Arrow tables. NumPy inputs use logical row and column order for
C-contiguous, Fortran-contiguous, transposed and strided layouts; vectors
accept sequences, 1-D NumPy arrays, ``pandas.Series``, and ``polars.Series``.

Examples
--------
>>> from finstack_quant.core.math import linalg
>>> linalg.apply_lower_triangular([[2.0, 0.0], [1.0, 3.0]], [1.0, 2.0])
[2.0, 7.0]

"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant.core import FinstackError

MatrixInput = Sequence[Sequence[float]] | npt.NDArray[Any] | pd.DataFrame | pl.DataFrame | Any
VectorInput = Sequence[float] | npt.NDArray[Any] | pd.Series | pl.Series | Any

__all__ = [
    "CholeskyError",
    "apply_lower_triangular",
    "apply_lower_triangular_many",
    "cholesky_decomposition",
    "cholesky_solve",
    "ledoit_wolf_shrinkage",
    "symmetric_eigen",
]

class CholeskyError(FinstackError):
    """
    Cholesky and symmetric-eigen input validation failure.

    Raised when the input matrix is asymmetric, has mismatched dimensions, or
    contains non-finite entries. Inherits from ``FinstackError`` and
    ``ValueError``. Factorization failures on symmetric matrices (not
    positive-definite or numerically singular) raise ``RuntimeError``.

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> str(linalg.CholeskyError("matrix is not symmetric"))
    'matrix is not symmetric'

    """

    ...

def apply_lower_triangular(l: MatrixInput, z: VectorInput) -> list[float]:
    """
    Apply a lower-triangular factor L to a vector z, returning ``L z``.

    This is the Cholesky "apply" step that turns independent standard
    normals into correlated normals: if ``A = L L^T`` and ``z ~ N(0, I)``,
    then ``L z ~ N(0, A)``.

    Parameters
    ----------
    l : Sequence[Sequence[float]] or numpy.ndarray or DataFrame or Arrow table
        Square lower-triangular factor L, typically the output of
        ``cholesky_decomposition``. Only the lower triangle is read; the
        upper triangle is assumed zero and ignored.
    z : Sequence[float] or numpy.ndarray or Series
        Vector to transform, of the same length as L's dimension,
        typically independent standard-normal draws.

    Returns
    -------
    list[float]
        The product ``L z``, in the same variable order as ``z``.

    Raises
    ------
    TypeError
        If ``l`` or ``z`` is not a numeric sequence/array or contains ``bool`` values.
    ValueError
        If ``l`` is not a square nested list / 2-D array, or ``z``'s
        length does not match L's dimension (core dimension-mismatch
        errors map to plain ``ValueError``, not ``CholeskyError``).

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> linalg.apply_lower_triangular([[2.0, 0.0], [1.0, 3.0]], [1.0, 2.0])
    [2.0, 7.0]

    """
    ...

def apply_lower_triangular_many(
    l: MatrixInput,
    z: MatrixInput,
) -> npt.NDArray[np.float64]:
    """Apply one lower-triangular factor to rows of independent draws.

    Parameters
    ----------
    l : array-like or DataFrame
        A square factor in row-major order. Only its lower triangle is read.
    z : array-like or DataFrame
        Draw matrix of shape ``(n_draws, n_variables)``. Each row contains one
        finite observation per variable in factor order.

    Returns
    -------
    numpy.ndarray
        Float64 transformed draws with the original shape and row order.

    Raises
    ------
    TypeError
        If an input contains Boolean or non-numeric elements.
    ValueError
        If the factor or draws have incompatible shapes or non-finite data.
    RuntimeError
        If a transformed value overflows.

    Examples
    --------
    >>> from finstack_quant.core.math.linalg import apply_lower_triangular_many
    >>> apply_lower_triangular_many([[2.0, 0.0], [1.0, 3.0]], [[1.0, 2.0], [-1.0, 1.0]]).tolist()
    [[2.0, 7.0], [-2.0, 2.0]]
    """
    ...

def cholesky_decomposition(
    matrix: MatrixInput,
) -> list[list[float]]:
    """
    Compute the Cholesky decomposition L of a symmetric positive-definite
    matrix such that A = L L^T.

    Rust normalizes the matrix before factorization and restores the
    factor's units afterwards. Numerical singularity is measured relative
    to the square root of the largest input diagonal magnitude. Uniformly
    scaling A by a positive constant scales L by its square root.

    Parameters
    ----------
    matrix : Sequence[Sequence[float]] or numpy.ndarray or DataFrame or Arrow table
        Finite symmetric positive-definite square matrix in logical row
        and column order; NumPy strides do not change that ordering.

    Returns
    -------
    list[list[float]]
        Lower-triangular factor L in the original variable order, with its
        scale restored so that A = L L^T.

    Raises
    ------
    CholeskyError
        If the matrix is not symmetric, has mismatched dimensions, or contains
        non-finite entries. This exception is a ``ValueError`` subclass.
    RuntimeError
        If a symmetric matrix is not positive-definite or is numerically singular.
    TypeError
        If ``matrix`` is not a numeric sequence/array or contains ``bool`` values.
    ValueError
        If the input is not a square matrix.

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     linalg.cholesky_decomposition([[4.0, 2.0], [2.0, 3.0]]),
    ...     [[2.0, 0.0], [1.0, 1.4142135623730951]],
    ...     rtol=0,
    ...     atol=1e-12,
    ... )

    """
    ...

def cholesky_solve(chol: MatrixInput, b: VectorInput) -> list[float]:
    """
    Solve a symmetric positive-definite linear system A x = b given
    the Cholesky factor L of A (where A = L L^T).

    The singularity threshold is relative to the largest factor diagonal.
    Uniformly scaling A and b preserves x when L is scaled by the square
    root of the same positive constant.

    Parameters
    ----------
    chol : Sequence[Sequence[float]] or numpy.ndarray or DataFrame or Arrow table
        Square Cholesky factor L; its consumed lower triangle must be
        finite. The unused upper triangle is ignored. NumPy inputs use
        logical row and column order regardless of strides.
    b : Sequence[float] or numpy.ndarray or Series
        Finite right-hand side vector with one value per factor row.

    Returns
    -------
    list[float]
        Solution vector x.

    Raises
    ------
    ValueError
        On dimension mismatch, a non-square factor, a diagonal too close
        to zero relative to the largest diagonal magnitude, non-finite
        lower-triangle or right-hand-side entries, or a non-finite
        substitution result (including overflow). ``CholeskyError`` is
        reserved for ``cholesky_decomposition``.
    TypeError
        If ``b`` contains values that cannot be converted to float.

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     linalg.cholesky_solve([[2.0, 0.0], [1.0, 1.4142135623730951]], [6.0, 5.0]), [1.0, 1.0], rtol=0, atol=1e-12
    ... )

    """
    ...

def symmetric_eigen(
    matrix: MatrixInput,
) -> tuple[list[float], list[list[float]]]:
    """
    Symmetric eigendecomposition of a square matrix.

    Parameters
    ----------
    matrix : Sequence[Sequence[float]] or numpy.ndarray or DataFrame or Arrow table
        Finite symmetric square matrix in logical row and column order.

    Returns
    -------
    tuple[list[float], list[list[float]]]
        ``(eigenvalues, eigenvectors)`` where ``eigenvectors[i][k]`` is
        the ``i``-th component of the ``k``-th eigenvector (eigenvectors
        are the columns). Eigenvalues are not sorted. Every returned
        eigenvalue and eigenvector entry is finite.

    Raises
    ------
    CholeskyError
        If the matrix is not symmetric within relative tolerance or contains
        non-finite entries.
    TypeError
        If ``matrix`` is not a numeric sequence/array or contains ``bool`` values.
    ValueError
        If the input is not a square nested list / 2-D array.
    RuntimeError
        If the decomposition exceeds 1,000 total QR iterations or an eigenvalue
        or eigenvector entry is non-finite, including overflow from finite input.

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> values, _ = linalg.symmetric_eigen([[2.0, 0.0], [0.0, 5.0]])
    >>> assert len(values) == 2
    >>> assert abs(min(values) - 2.0) < 1e-12
    >>> assert abs(max(values) - 5.0) < 1e-12

    """
    ...

def ledoit_wolf_shrinkage(
    observations: MatrixInput,
) -> tuple[list[list[float]], float]:
    """
    Ledoit-Wolf (2004) shrinkage of a sample covariance toward a scaled identity.

    Columns are demeaned and the sample covariance uses the divisor ``t``.
    Centered observations are normalized before computing second and
    fourth moments, then covariance units are restored. Uniformly rescaling
    all observations preserves the shrinkage intensity and rescales
    covariance by the square of that factor.

    Parameters
    ----------
    observations : Sequence[Sequence[float]] or numpy.ndarray or DataFrame or Arrow table
        ``t x n`` matrix: ``t`` observations (rows) of ``n`` variables
        (columns), ``t >= 2``, ``n >= 1``; every entry must be finite. Use
        comparable units across columns because the target pools their
        variances.

    Returns
    -------
    tuple[list[list[float]], float]
        ``(covariance, shrinkage)``: the ``n x n`` shrunk covariance
        ``delta * mu * I + (1 - delta) * S`` and the estimated intensity
        ``delta`` in ``[0, 1]``. The covariance is unannualized and restored
        to squared observation units. Constant observations produce a zero
        covariance matrix and zero intensity.

    Raises
    ------
    TypeError
        If ``observations`` is not a numeric sequence/array or contains ``bool`` values.
    ValueError
        If ``t < 2``, ``n == 0``, rows are ragged, or any entry is
        non-finite.
    RuntimeError
        If the estimated intensity or a covariance entry cannot be resolved in the representable range.

    Examples
    --------
    >>> from finstack_quant.core.math import linalg
    >>> cov, delta = linalg.ledoit_wolf_shrinkage([[1.0, 1.0], [-1.0, -1.0], [2.0, -2.0], [-2.0, 2.0]])
    >>> assert abs(delta - 0.9444444444444444) < 1e-12

    """
    ...
