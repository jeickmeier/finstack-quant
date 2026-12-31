"""
Credit migration: rating scales, transition matrices, generators, and CTMC simulation.

Examples
--------
>>> from finstack_quant.models.credit import migration
>>> migration.RatingScale.custom(["A", "D"], "D").labels()
['A', 'D']

"""

from __future__ import annotations

from typing import Any

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

__all__ = [
    "GeneratorMatrix",
    "MigrationSimulator",
    "RatingPath",
    "RatingPaths",
    "RatingScale",
    "TransitionMatrix",
    "project",
]

class RatingScale(_FactoryOnly):
    """
    Ordinal rating scale (highest grade first) with an optional absorbing
    default state.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> (scale.n_states, scale.index_of("A"), scale.default_state(), scale.labels())
    (2, 0, 1, ['A', 'D'])

    """

    @staticmethod
    def standard() -> RatingScale:
        """
        The standard whole-letter scale (AAA .. CCC, D), highest grade first.

        Returns
        -------
        RatingScale
            Eight-state scale with ``D`` absorbing.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> migration.RatingScale.standard().labels()[0]
        'AAA'
        """
        ...

    @staticmethod
    def standard_with_nr() -> RatingScale:
        """
        The standard scale with an explicit not-rated state appended.

        Returns
        -------
        RatingScale
            Standard scale plus ``NR``.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> migration.RatingScale.standard_with_nr().labels()[-2]
        'NR'
        """
        ...

    @staticmethod
    def notched() -> RatingScale:
        """
        A notched scale (AA+/AA/AA-, ...) rather than whole grades.

        Returns
        -------
        RatingScale
            Notched scale with ``D`` absorbing.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> "AA+" in migration.RatingScale.notched().labels()
        True
        """
        ...

    @staticmethod
    def custom(labels: list[str], default_label: str | None) -> RatingScale:
        """
        Build a rating scale with an absorbing default state.

        Parameters
        ----------
        labels : list[str]
            At least two distinct labels, highest grade first.
        default_label : str or None
            Absorbing state label. Pass ``None`` to designate no default.

        Returns
        -------
        RatingScale
            Custom scale.

        Raises
        ------
        ValueError
            For fewer than two labels or duplicates.
        KeyError
            If ``default_label`` is absent from the scale.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> migration.RatingScale.custom(["A", "B", "D"], "D").default_state()
        2
        """
        ...

    @property
    def n_states(self) -> int:
        """
        Number of rating states in the scale.

        Returns
        -------
        int
            Number of rating states in the scale.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def index_of(self, label: str) -> int | None:
        """
        Index of a label in the scale.

        Parameters
        ----------
        label : str
            Rating label to look up.

        Returns
        -------
        int | None
            Zero-based state index, or ``None`` if absent.

        Notes
        -----
        This method does not raise.
        """
        ...

    def index_of_required(self, label: str) -> int:
        """
        Index of a label in the scale, raising if absent.

        Parameters
        ----------
        label : str
            Rating label to look up.

        Returns
        -------
        int
            Zero-based state index.

        Raises
        ------
        KeyError
            If ``label`` is not in the scale.
        """
        ...

    def label_of(self, index: int) -> str | None:
        """
        Label at a state index.

        Parameters
        ----------
        index : int
            Zero-based state index.

        Returns
        -------
        str | None
            Label, or ``None`` when ``index`` is out of range.

        Notes
        -----
        This method does not raise.
        """
        ...

    def default_state(self) -> int | None:
        """
        Index of the default state.

        Returns
        -------
        int | None
            Zero-based index, or ``None`` if the scale has no default state.

        Notes
        -----
        This method does not raise.
        """
        ...

    def labels(self) -> list[str]:
        """
        Rating labels, highest grade first.

        Returns
        -------
        list[str]
            Labels in scale order.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RatingScale:
        """
        Deserialize a ``RatingScale`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        RatingScale
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``RatingScale`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.RatingScale.standard()
        >>> migration.RatingScale.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __len__(self) -> int:
        """
        Number of rating states.

        Returns
        -------
        int
            Same as :attr:`n_states`.

        Notes
        -----
        This method does not raise.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class TransitionMatrix:
    """
    Row-stochastic rating transition matrix over a horizon in years.

    Rows are origin states and columns destination states in ``scale``
    order.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> matrix = migration.TransitionMatrix(scale, [[0.9, 0.1], [0.0, 1.0]], 1.0)
    >>> (matrix.probability("A", "D"), matrix.horizon, matrix.n_states)
    (0.1, 1.0, 2)

    """

    def __init__(self, scale: RatingScale, data: list[float] | list[list[float]] | Any, horizon: float) -> None:
        """
        Build a transition matrix.

        Parameters
        ----------
        scale : RatingScale
            Rating scale defining row/column order.
        data : list[float] | list[list[float]] | numpy.ndarray | DataFrame
            Probabilities, row-major flat (``n * n`` values), nested rows,
            a 2-D array, or a pandas, Polars or Arrow table. A table that
            names its rows or columns must name them in ``scale`` order;
            default positions (0, 1, ...) count as unnamed.
        horizon : float
            Horizon the probabilities cover, in finite nonnegative years.

        Raises
        ------
        ValueError
            If the dimension does not match the scale, a table is labelled in
            another order than the scale, a row does not sum to one, an entry
            is outside ``[0, 1]``, the default state is not absorbing, or the
            horizon is invalid.
        """
        ...

    @staticmethod
    def from_labeled(
        row_labels: list[str],
        column_labels: list[str],
        data: list[float] | list[list[float]] | Any,
        horizon: float,
        scale: RatingScale,
    ) -> TransitionMatrix:
        """
        Build a matrix whose origin and destination labels agree exactly in order.

        Parameters
        ----------
        row_labels : list[str]
            Ordered origin labels, one per row.
        column_labels : list[str]
            Ordered destination labels; must equal ``row_labels`` exactly.
        data : list[float] | list[list[float]] | numpy.ndarray | DataFrame
            Flat row-major decimal probabilities or square rows; each row sums to one.
            A table that names its rows or columns must name them in the order of
            ``row_labels`` and ``column_labels``.
        horizon : float
            Positive finite time horizon in years covered by the probabilities.
        scale : RatingScale
            Required state ordering whose labels must match both label vectors.
            WASM accepts this scale as JSON text or a plain object.

        Returns
        -------
        TransitionMatrix
            Validated matrix preserving the supplied label and probability order.

        Raises
        ------
        ValueError
            If label orders differ, including those of a labelled table, ordered
            labels are invalid, matrix dimensions or probabilities are invalid,
            the designated default state is not absorbing, or the horizon is
            negative or non-finite.
        TypeError
            If labels or probability data cannot be converted to the required types.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> matrix = migration.TransitionMatrix.from_labeled(
        ...     ["A", "D"], ["A", "D"], [[0.9, 0.1], [0.0, 1.0]], 1.0, migration.RatingScale.custom(["A", "D"], "D")
        ... )
        >>> matrix.probability("A", "D")
        0.1
        """
        ...

    @staticmethod
    def from_dataframe(
        df: pandas.DataFrame | pl.DataFrame | Any,
        horizon: float,
        scale: RatingScale,
    ) -> TransitionMatrix:
        """
        Build a transition matrix from a labelled square DataFrame or Arrow table.

        Parameters
        ----------
        df : pandas.DataFrame | polars.DataFrame | Any
            Square pandas frame whose index (origins) and columns (destinations)
            carry the same labels in scale order, or a Polars/Arrow table
            whose all-numeric column names (or leading label column plus numeric
            destination columns) match in scale order.
        horizon : float
            Horizon in finite nonnegative years.
        scale : RatingScale
            Explicit state order and default designation for both axes.

        Returns
        -------
        TransitionMatrix
            Validated matrix.

        Raises
        ------
        ValueError
            If index and columns differ in labels or order, either differs from
            an explicit scale, or the matrix is invalid for the scale.

        Examples
        --------
        >>> import pandas
        >>> from finstack_quant.models.credit import migration
        >>> df = pandas.DataFrame([[0.9, 0.1], [0.0, 1.0]], index=["A", "D"], columns=["A", "D"])
        >>> migration.TransitionMatrix.from_dataframe(
        ...     df, 1.0, migration.RatingScale.custom(["A", "D"], "D")
        ... ).probability("A", "D")
        0.1
        """
        ...

    def probability(self, from_: str, to: str) -> float:
        """
        Transition probability between labelled states.

        Parameters
        ----------
        from_ : str
            Origin state label.
        to : str
            Destination state label.

        Returns
        -------
        float
            Probability over the matrix horizon.

        Raises
        ------
        KeyError
            For an unknown label.
        """
        ...

    def probability_by_index(self, from_: int, to: int) -> float:
        """
        Transition probability between state indices.

        Parameters
        ----------
        from_ : int
            Origin state index.
        to : int
            Destination state index.

        Returns
        -------
        float
            Probability over the matrix horizon.

        Raises
        ------
        ValueError
            If an index is outside the rating scale.
        """
        ...

    def row(self, from_: str) -> list[float]:
        """
        One row of transition probabilities, indexed by destination state.

        Parameters
        ----------
        from_ : str
            Origin state label.

        Returns
        -------
        list[float]
            Probabilities in scale order.

        Raises
        ------
        KeyError
            For an unknown label.
        """
        ...

    def compose(self, other: TransitionMatrix) -> TransitionMatrix:
        """
        Compose with another matrix on the same scale: ``P(s + t) = P(s) @ P(t)``.

        Parameters
        ----------
        other : TransitionMatrix
            Matrix over the same rating scale.

        Returns
        -------
        TransitionMatrix
            Composed matrix with horizon ``self.horizon + other.horizon``.

        Raises
        ------
        ValueError
            If the scales differ.
        """
        ...

    def to_rows(self) -> list[list[float]]:
        """
        Row-major copy of the underlying matrix.

        Returns
        -------
        list[list[float]]
            Nested rows in scale order.

        Notes
        -----
        This method does not raise.
        """
        ...

    def default_probabilities(self) -> list[float] | None:
        """
        Probability of reaching the default state per origin state.

        Returns
        -------
        list[float] | None
            One value per origin state, or ``None`` when the scale has no
            default state.

        Notes
        -----
        This method does not raise.
        """
        ...

    @property
    def terminal_counts(self) -> list[list[int]] | None:
        """
        Terminal counts by origin and destination.

        Returns
        -------
        list[list[int]] | None
            Terminal counts by origin and destination, absent outside a freshly simulated matrix.

        Notes
        -----
        Reading the stored value does not raise.
        """
        ...
    @property
    def paths_per_state(self) -> int | None:
        """
        Number of sampled paths per starting state.

        Returns
        -------
        int | None
            Number of sampled paths per starting state, absent outside a freshly simulated matrix.

        Notes
        -----
        Reading the stored value does not raise.
        """
        ...
    @property
    def seed(self) -> int | None:
        """
        PCG64 seed used for this sample.

        Returns
        -------
        int | None
            PCG64 seed used for this sample, absent outside a freshly simulated matrix.

        Notes
        -----
        Reading the stored value does not raise.
        """
        ...
    @property
    def stream(self) -> int | None:
        """
        PCG64 stream selector used for this sample.

        Returns
        -------
        int | None
            PCG64 stream selector used for this sample, absent outside a freshly simulated matrix.

        Notes
        -----
        Reading the stored value does not raise.
        """
        ...
    @property
    def work_budget(self) -> int | None:
        """
        Maximum number of path starts and attempted holding draws.

        Returns
        -------
        int | None
            Maximum number of path starts and attempted holding draws, absent outside a freshly simulated matrix.

        Notes
        -----
        Reading the stored value does not raise.
        """
        ...
    @property
    def row_correction(self) -> float | None:
        """
        Read the largest L1 adjustment of any row during computation.

        Returns
        -------
        float | None
            Largest L1 adjustment of any row during computation, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def horizon(self) -> float:
        """
        Horizon this matrix covers, in years.

        Returns
        -------
        float
            Horizon this matrix covers, in years.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def n_states(self) -> int:
        """
        Number of rating states in the scale.

        Returns
        -------
        int
            Number of rating states in the scale.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def scale(self) -> RatingScale:
        """
        The rating scale defining row/column order.

        Returns
        -------
        migration.RatingScale
            The rating scale defining row/column order.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export the labelled transition matrix as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Table with leading ``from_state`` column followed by one float64 column per destination label.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the transition matrix as a square pandas ``DataFrame`` indexed by origin label.

        Returns
        -------
        pandas.DataFrame
            Square frame (index = origin, columns = destination).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the labelled transition matrix as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Frame with leading ``from_state`` column followed by destination columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the labelled transition matrix as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Table with leading ``from_state`` column followed by destination columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> TransitionMatrix:
        """
        Deserialize a ``TransitionMatrix`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        TransitionMatrix
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``TransitionMatrix`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.TransitionMatrix(migration.RatingScale.custom(["A", "D"], "D"), [0.9, 0.1, 0.0, 1.0], 1.0)
        >>> migration.TransitionMatrix.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class GeneratorMatrix:
    """
    Annualized continuous-time Markov generator ``Q`` (rows sum to zero,
    non-negative off-diagonals) over a rating scale.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> gen = migration.GeneratorMatrix(scale, [[-0.1, 0.1], [0.0, 0.0]])
    >>> (gen.intensity("A", "D"), gen.exit_rate("A"), gen.n_states)
    (0.1, 0.1, 2)

    """

    def __init__(self, scale: RatingScale, data: list[float] | list[list[float]] | Any) -> None:
        """
        Build a generator matrix.

        Parameters
        ----------
        scale : RatingScale
            Rating scale defining row/column order.
        data : list[float] | list[list[float]] | numpy.ndarray | DataFrame
            Intensities per year, row-major flat, nested rows, a 2-D array,
            or a pandas, Polars or Arrow table. A table that names its rows
            or columns must name them in ``scale`` order; default positions
            (0, 1, ...) count as unnamed.

        Raises
        ------
        ValueError
            If the dimension does not match the scale, a table is labelled in
            another order than the scale, a row does not sum to zero, an
            off-diagonal is negative, or the default state is not absorbing.
        """
        ...

    @staticmethod
    def from_transition_matrix(
        p: TransitionMatrix,
        mode: str,
        max_correction: float,
        max_residual: float,
    ) -> GeneratorMatrix:
        """
        Fit an annual generator by a checked principal matrix logarithm.

        Parameters
        ----------
        p : TransitionMatrix
            Admitted source probabilities over a positive duration in years.
        mode : str
            Select "strict_principal" to reject negative intensities or
            "diagonal_adjustment" to permit clipping and default-row repair.
        max_correction : float
            Inclusive finite nonnegative limit on the dimensionless infinity norm of TQ minus log(P).
        max_residual : float
            Inclusive limit in [0,2] on the infinity norm of the source-horizon probability discrepancy.

        Returns
        -------
        GeneratorMatrix
            Annual generator with in-sample diagnostics. Only the generator is serialized.

        Raises
        ------
        ValueError
            For invalid mode, budgets or source duration.
        RuntimeError
            For unsupported spectra or a fit exceeding either budget.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> scale = migration.RatingScale.custom(["A", "D"], "D")
        >>> p = migration.TransitionMatrix(scale, [0.9, 0.1, 0.0, 1.0], 1.0)
        >>> generator = migration.GeneratorMatrix.from_transition_matrix(p, "strict_principal", 1e-12, 1e-12)
        >>> # A two-state chain with 90% annual survival has an exact generator.
        >>> assert abs(generator.intensity("A", "D") - 0.10536051565782628) < 1e-12
        >>> assert generator.residual is not None and generator.residual < 1e-12
        >>> migration.GeneratorMatrix.from_transition_matrix(p, "diagonal_adjustment", 1e-6, 1e-6).n_states
        2
        """
        ...

    def intensity(self, from_: str, to: str) -> float:
        """
        Off-diagonal generator intensity (per year) between labelled states.

        Parameters
        ----------
        from_ : str
            Origin state label.
        to : str
            Destination state label.

        Returns
        -------
        float
            Annualized intensity.

        Raises
        ------
        KeyError
            For an unknown label.
        """
        ...

    def exit_rate(self, state: str) -> float:
        """
        Total intensity of leaving a state (the negated diagonal entry).

        Parameters
        ----------
        state : str
            State label.

        Returns
        -------
        float
            Annualized exit intensity.

        Raises
        ------
        KeyError
            For an unknown label.
        """
        ...

    def to_rows(self) -> list[list[float]]:
        """
        Row-major copy of the underlying matrix.

        Returns
        -------
        list[list[float]]
            Nested rows in scale order.

        Notes
        -----
        This method does not raise.
        """
        ...

    @property
    def n_states(self) -> int:
        """
        Number of rating states in the scale.

        Returns
        -------
        int
            Number of rating states in the scale.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def scale(self) -> RatingScale:
        """
        The rating scale defining row/column order.

        Returns
        -------
        migration.RatingScale
            The rating scale defining row/column order.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def mode(self) -> str | None:
        """
        Read the selected fit policy.

        Returns
        -------
        str | None
            Selected fit policy, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def source_horizon(self) -> float | None:
        """
        Read the source transition duration in years.

        Returns
        -------
        float | None
            Source transition duration in years, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def max_correction(self) -> float | None:
        """
        Read the declared upper limit for the full dimensionless change from log(P) to TQ.

        Returns
        -------
        float | None
            Declared upper limit for the full dimensionless change from log(P) to TQ, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def max_residual(self) -> float | None:
        """
        Read the declared upper limit for the source-horizon projection residual.

        Returns
        -------
        float | None
            Declared upper limit for the source-horizon projection residual, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def correction(self) -> float | None:
        """
        Read the measured maximum absolute row sum of the change from log(P) to TQ.

        Returns
        -------
        float | None
            Measured maximum absolute row sum of the change from log(P) to TQ, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def residual(self) -> float | None:
        """
        Read the measured maximum absolute row sum of the source-horizon probability discrepancy.

        Returns
        -------
        float | None
            Measured maximum absolute row sum of the source-horizon probability discrepancy, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def removed_mass(self) -> float | None:
        """
        Read the negative off-diagonal mass removed from the principal logarithm.

        Returns
        -------
        float | None
            Negative off-diagonal mass removed from the principal logarithm, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def projection_correction(self) -> float | None:
        """
        Read the largest L1 change in any projected row during fitting.

        Returns
        -------
        float | None
            Largest L1 change in any projected row during fitting, absent on direct construction or bare wire restore.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export the labelled generator matrix as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Table with leading ``from_state`` column followed by one float64 column per destination label.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the generator matrix as a square pandas ``DataFrame`` indexed by origin label.

        Returns
        -------
        pandas.DataFrame
            Square frame (index = origin, columns = destination).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the labelled generator matrix as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Frame with leading ``from_state`` column followed by destination columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the labelled generator matrix as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Table with leading ``from_state`` column followed by destination columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> GeneratorMatrix:
        """
        Deserialize a ``GeneratorMatrix`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        GeneratorMatrix
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``GeneratorMatrix`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.GeneratorMatrix(migration.RatingScale.custom(["A", "D"], "D"), [-0.1, 0.1, 0.0, 0.0])
        >>> migration.GeneratorMatrix.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class RatingPath(_FactoryOnly):
    """
    One simulated rating trajectory recorded as ``(time, new_state)`` transitions.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> gen = migration.GeneratorMatrix(scale, [-0.25, 0.25, 0.0, 0.0])
    >>> path = migration.MigrationSimulator(gen, 3.0).simulate(0, 1, 42, 0, 10000)[0]
    >>> (path.label_at(0.0), path.horizon)
    ('A', 3.0)

    """

    def state_at(self, t: float) -> int:
        """
        Rating state index occupied at time ``t`` (right-continuous at jumps).

        Parameters
        ----------
        t : float
            Time in years within ``[0, horizon]``.

        Returns
        -------
        int
            Zero-based state index.

        Raises
        ------
        ValueError
            If time is nonfinite or outside this path.
        """
        ...

    def label_at(self, t: float) -> str:
        """
        Rating label occupied at time ``t``.

        Parameters
        ----------
        t : float
            Time in years within ``[0, horizon]``.

        Returns
        -------
        str
            Rating label.

        Raises
        ------
        ValueError
            If time is nonfinite or outside this path.
        """
        ...

    def defaulted(self) -> bool:
        """
        Whether the path reached the default state.

        Returns
        -------
        bool
            ``True`` when the absorbing default state was entered.

        Notes
        -----
        This method does not raise.
        """
        ...

    def default_time(self) -> float | None:
        """
        Time of default in years.

        Returns
        -------
        float | None
            Default time, or ``None`` if the path never defaulted.

        Notes
        -----
        This method does not raise.
        """
        ...

    def n_transitions(self) -> int:
        """
        Number of recorded transitions, including the initial ``(0.0, s0)`` entry.

        Returns
        -------
        int
            Transition count.

        Notes
        -----
        This method does not raise.
        """
        ...

    def transitions(self) -> list[tuple[float, int]]:
        """
        Every ``(time, new_state)`` event on the path.

        Returns
        -------
        list[tuple[float, int]]
            Events in time order; the first is always ``(0.0, initial_state)``.

        Notes
        -----
        This method does not raise.
        """
        ...

    @property
    def horizon(self) -> float:
        """
        Simulation horizon in years.

        Returns
        -------
        float
            Simulation horizon in years.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def scale(self) -> RatingScale:
        """
        The rating scale the state indices refer to.

        Returns
        -------
        migration.RatingScale
            The rating scale the state indices refer to.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> RatingPath:
        """
        Deserialize a ``RatingPath`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        RatingPath
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``RatingPath`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.MigrationSimulator(
        ...     migration.GeneratorMatrix(migration.RatingScale.custom(["A", "D"], "D"), [-0.25, 0.25, 0.0, 0.0]), 3.0
        ... ).simulate(0, 1, 42, 0, 10000)[0]
        >>> migration.RatingPath.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class RatingPaths(_FactoryOnly):
    """
    Collection of simulated rating paths from ``MigrationSimulator.simulate``.

    Indexable like a list of :class:`RatingPath`; ``to_pandas()`` / ``to_arrow()`` gives
    one long table over all transitions.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> gen = migration.GeneratorMatrix(scale, [-0.25, 0.25, 0.0, 0.0])
    >>> paths = migration.MigrationSimulator(gen, 3.0).simulate(0, 8, 42, 0, 10000)
    >>> # NumPy PCG64 with raw PCG seeding (42, stream 0) with the midpoint holding law gives six defaults.
    >>> (len(paths), paths.default_frequency)
    (8, 0.75)

    """

    @property
    def paths(self) -> list[RatingPath]:
        """
        The paths as a list of ``RatingPath``.

        Returns
        -------
        list[migration.RatingPath]
            The paths as a list of ``RatingPath``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def default_frequency(self) -> float | None:
        """
        Fraction of paths that reached the default state.

        Returns
        -------
        float | None
            Conditional default frequency, unavailable for empty input or no designated default.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export simulated rating transitions as a long :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Long table with ``path`` (int), ``time`` (float, years), ``state`` (int), and
            ``label`` (str), ordered by path then time.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export simulated rating transitions as a long pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Long frame with ``path`` (int), ``time`` (float, years), ``state`` (int), and
            ``label`` (str), ordered by path then time.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export simulated rating transitions as a long Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Long frame with ``path`` (int), ``time`` (float, years), ``state`` (int), and
            ``label`` (str), ordered by path then time.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export simulated rating transitions as a long ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Long table with ``path`` (int), ``time`` (float, years), ``state`` (int), and
            ``label`` (str), ordered by path then time.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> RatingPaths:
        """
        Deserialize a ``RatingPaths`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        RatingPaths
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``RatingPaths`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.MigrationSimulator(
        ...     migration.GeneratorMatrix(migration.RatingScale.custom(["A", "D"], "D"), [-0.25, 0.25, 0.0, 0.0]), 3.0
        ... ).simulate(0, 2, 42, 0, 10000)
        >>> migration.RatingPaths.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __len__(self) -> int:
        """
        Number of paths.

        Returns
        -------
        int
            Path count.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __getitem__(self, index: int) -> RatingPath:
        """
        Path at ``index`` (negative indices count from the end).

        Parameters
        ----------
        index : int
            Zero-based path index.

        Returns
        -------
        RatingPath
            The selected path.

        Raises
        ------
        IndexError
            If ``index`` is out of range.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class MigrationSimulator:
    """
    Gillespie CTMC simulator over a generator matrix and horizon.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["A", "D"], "D")
    >>> gen = migration.GeneratorMatrix(scale, [-0.25, 0.25, 0.0, 0.0])
    >>> sim = migration.MigrationSimulator(gen, 3.0)
    >>> (sim.horizon, len(sim.simulate(0, 4, 7, 0, 10000)))
    (3.0, 4)

    """

    def __init__(self, generator: GeneratorMatrix, horizon: float) -> None:
        """
        Build a simulator.

        Parameters
        ----------
        generator : GeneratorMatrix
            Annualized generator to simulate under.
        horizon : float
            Simulation horizon in finite nonnegative years.

        Raises
        ------
        ValueError
            If ``horizon`` is negative or non-finite.
        """
        ...

    def simulate(self, initial_state: int, n_paths: int, seed: int, stream: int, work_budget: int) -> RatingPaths:
        """
        Simulate rating paths from ``initial_state``.

        Paths are generated with the canonical ``Pcg64`` RNG seeded from
        ``seed`` and ``stream``. Replay requires identical inputs and target mathematics. The GIL is
        released during simulation.

        Parameters
        ----------
        initial_state : int
            Starting state index in the generator's scale.
        n_paths : int
            Number of paths (> 0).
        seed : int
            Unsigned 64-bit seed for the PCG64 generator.
        stream : int
            Unsigned 64-bit stream selector shared by all paths in this call.
        work_budget : int
            Positive unsigned 64-bit limit on path starts plus holding draws, including censored draws.

        Returns
        -------
        RatingPaths
            Simulated paths.

        Raises
        ------
        ValueError
            If the state index, path count or budget is invalid.
        RuntimeError
            If the work budget is exhausted or a jump cannot be represented.
        """
        ...

    def simulated_transition_matrix(
        self, n_paths_per_state: int, seed: int, stream: int, work_budget: int
    ) -> TransitionMatrix:
        """
        Build an empirical transition matrix by simulating from every state.

        Parameters
        ----------
        n_paths_per_state : int
            Paths simulated from each origin state (> 0).
        seed : int
            Unsigned 64-bit seed for the PCG64 generator.
        stream : int
            Unsigned 64-bit stream selector shared by all paths in this call.
        work_budget : int
            Positive unsigned 64-bit limit on path starts plus holding draws, including censored draws.

        Returns
        -------
        TransitionMatrix
            Empirical matrix over the simulator horizon.

        Raises
        ------
        ValueError
            If the path count or budget is invalid.
        RuntimeError
            If work is exhausted, a jump is unrepresentable or frequencies fail validation.
        """
        ...

    @property
    def horizon(self) -> float:
        """
        Simulation horizon in years.

        Returns
        -------
        float
            Simulation horizon in years.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def generator(self) -> GeneratorMatrix:
        """
        The generator matrix simulated under.

        Returns
        -------
        migration.GeneratorMatrix
            The generator matrix simulated under.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> MigrationSimulator:
        """
        Deserialize a ``MigrationSimulator`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        MigrationSimulator
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``MigrationSimulator`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import migration
        >>> value = migration.MigrationSimulator(
        ...     migration.GeneratorMatrix(migration.RatingScale.custom(["A", "D"], "D"), [-0.25, 0.25, 0.0, 0.0]), 3.0
        ... )
        >>> migration.MigrationSimulator.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

def project(generator: GeneratorMatrix, t: float) -> TransitionMatrix:
    """
    Project a generator to a transition matrix: ``P(t) = exp(Q * t)``.

    Parameters
    ----------
    generator : GeneratorMatrix
        Continuous-time generator with non-negative off-diagonals and rows
        summing to zero.
    t : float
        Horizon in years; must be non-negative.

    Returns
    -------
    TransitionMatrix
        Row-stochastic migration probabilities over ``t`` years.

    Raises
    ------
    ValueError
        If ``t`` is negative or the projection does not produce a valid
        row-stochastic matrix.

    Sources
    -------
    Israel, Rosenthal & Wei (2001), *Mathematical Finance* 11(2), 245-265.

    Examples
    --------
    >>> from finstack_quant.models.credit import migration
    >>> scale = migration.RatingScale.custom(["AAA", "D"], "D")
    >>> gen = migration.GeneratorMatrix(scale, [-0.01, 0.01, 0.0, 0.0])
    >>> assert abs(migration.project(gen, 5.0).probability("AAA", "D") - 0.04877057549928599) < 1e-12

    """
    ...
