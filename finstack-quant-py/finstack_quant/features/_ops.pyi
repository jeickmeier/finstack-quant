"""Stub declarations mirroring ``finstack-quant-py/src/bindings/features/ops.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly

class TimeSeriesOp(_FactoryOnly):
    """
    Time-series (per-entity, backward-looking) operation selector.

    Use an ``UPPER_CASE`` class constant (``TimeSeriesOp.RETURNS``) or parse
    from its snake_case name via :meth:`from_name`. :meth:`values` lists every
    accepted name; :attr:`param_keys` lists the JSON ``params`` keys the
    operation reads (any other key is rejected).

    Examples
    --------
    >>> from finstack_quant.features import TimeSeriesOp
    >>> TimeSeriesOp.RETURNS.param_keys
    ['periods']
    >>> TimeSeriesOp.from_name("returns") == TimeSeriesOp.RETURNS
    True
    """

    RETURNS: TimeSeriesOp
    LOG_RETURNS: TimeSeriesOp
    DIFF: TimeSeriesOp
    LAG: TimeSeriesOp
    ROLLING_MEAN: TimeSeriesOp
    ROLLING_SUM: TimeSeriesOp
    ROLLING_STD: TimeSeriesOp
    ROLLING_MIN: TimeSeriesOp
    ROLLING_MAX: TimeSeriesOp
    ROLLING_ZSCORE: TimeSeriesOp
    ROLLING_ROBUST_ZSCORE: TimeSeriesOp
    ROLLING_RANK: TimeSeriesOp
    ROLLING_QUANTILE: TimeSeriesOp
    ROLLING_SKEW: TimeSeriesOp
    ROLLING_KURTOSIS: TimeSeriesOp
    ROLLING_SLOPE: TimeSeriesOp
    ROLLING_SHARPE: TimeSeriesOp
    ROLLING_WINSORIZE: TimeSeriesOp
    DRAWDOWN: TimeSeriesOp
    HAMPEL_FILTER: TimeSeriesOp
    EXPONENTIAL_DECAY_WEIGHTS: TimeSeriesOp
    EWMA_MEAN: TimeSeriesOp
    EWMA_VOL: TimeSeriesOp
    EWMA_ZSCORE: TimeSeriesOp

    @classmethod
    def from_name(cls, name: str) -> TimeSeriesOp:
        """
        Parse an operation from its snake_case name.

        Parameters
        ----------
        name : str
            Canonical operation name; see :meth:`values`.

        Returns
        -------
        TimeSeriesOp
            Matching time-series operation.

        Raises
        ------
        ValueError
            If ``name`` is not accepted; the message lists every accepted name.

        Examples
        --------
        >>> from finstack_quant.features import TimeSeriesOp
        >>> TimeSeriesOp.from_name("returns").name
        'returns'
        """
        ...

    @property
    def name(self) -> str:
        """
        Canonical snake_case operation name.

        Returns
        -------
        str
            Wire name such as ``"returns"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def param_keys(self) -> list[str]:
        """
        JSON ``params`` keys this operation reads.

        Returns
        -------
        list[str]
            Accepted parameter keys; any other key raises ``ValueError``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @staticmethod
    def values() -> list[str]:
        """
        Every accepted operation name, in declaration order.

        Returns
        -------
        list[str]
            Canonical names.

        Examples
        --------
        >>> from finstack_quant.features import TimeSeriesOp
        >>> "returns" in TimeSeriesOp.values()
        True

        Notes
        -----
        This method does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[TimeSeriesOp], str]]:
        """
        Support ``pickle`` by reconstructing the operation via ``getattr``.

        Returns
        -------
        tuple[object, tuple[type[TimeSeriesOp], str]]
            ``getattr``, followed by ``TimeSeriesOp`` and its constant name.

        Notes
        -----
        This method does not raise.
        """
        ...

class CrossSectionalOp(_FactoryOnly):
    """
    Cross-sectional (per-timestamp) operation selector.

    Use an ``UPPER_CASE`` class constant (``CrossSectionalOp.WINSORIZE``) or
    parse from its snake_case name via :meth:`from_name`. :meth:`values` lists
    every accepted name; :attr:`param_keys` lists the JSON ``params`` keys the
    operation reads (any other key is rejected).

    Examples
    --------
    >>> from finstack_quant.features import CrossSectionalOp
    >>> CrossSectionalOp.WINSORIZE.param_keys
    ['lower', 'upper']
    >>> CrossSectionalOp.from_name("winsorize") == CrossSectionalOp.WINSORIZE
    True
    """

    ZSCORE: CrossSectionalOp
    RANK: CrossSectionalOp
    PERCENTILE_RANK: CrossSectionalOp
    QUANTILE_BUCKET: CrossSectionalOp
    DEMEAN: CrossSectionalOp
    ROBUST_ZSCORE: CrossSectionalOp
    MINMAX_SCALE: CrossSectionalOp
    CLIP: CrossSectionalOp
    CLIP_BY_SIGMA: CrossSectionalOp
    NORMAL_SCORE_TRANSFORM: CrossSectionalOp
    LONG_SHORT_WEIGHTS: CrossSectionalOp
    CAP_WEIGHTS: CrossSectionalOp
    FILL_MISSING: CrossSectionalOp
    IS_FINITE: CrossSectionalOp
    NAN_MASK: CrossSectionalOp
    WINSORIZE: CrossSectionalOp

    @classmethod
    def from_name(cls, name: str) -> CrossSectionalOp:
        """
        Parse an operation from its snake_case name.

        Parameters
        ----------
        name : str
            Canonical operation name; see :meth:`values`.

        Returns
        -------
        CrossSectionalOp
            Matching cross-sectional operation.

        Raises
        ------
        ValueError
            If ``name`` is not accepted; the message lists every accepted name.

        Examples
        --------
        >>> from finstack_quant.features import CrossSectionalOp
        >>> CrossSectionalOp.from_name("winsorize").name
        'winsorize'
        """
        ...

    @property
    def name(self) -> str:
        """
        Canonical snake_case operation name.

        Returns
        -------
        str
            Wire name such as ``"winsorize"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def param_keys(self) -> list[str]:
        """
        JSON ``params`` keys this operation reads.

        Returns
        -------
        list[str]
            Accepted parameter keys; any other key raises ``ValueError``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @staticmethod
    def values() -> list[str]:
        """
        Every accepted operation name, in declaration order.

        Returns
        -------
        list[str]
            Canonical names.

        Examples
        --------
        >>> from finstack_quant.features import CrossSectionalOp
        >>> "winsorize" in CrossSectionalOp.values()
        True

        Notes
        -----
        This method does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[CrossSectionalOp], str]]:
        """
        Support ``pickle`` by reconstructing the operation via ``getattr``.

        Returns
        -------
        tuple[object, tuple[type[CrossSectionalOp], str]]
            ``getattr``, followed by ``CrossSectionalOp`` and its constant name.

        Notes
        -----
        This method does not raise.
        """
        ...

class PairwiseOp(_FactoryOnly):
    """
    Pairwise operation selector (rolling cov / corr / beta, EWMA corr).

    Use an ``UPPER_CASE`` class constant (``PairwiseOp.ROLLING_BETA``) or parse
    from its snake_case name via :meth:`from_name`. :meth:`values` lists every
    accepted name; :attr:`param_keys` lists the JSON ``params`` keys the
    operation reads (any other key is rejected).

    Examples
    --------
    >>> from finstack_quant.features import PairwiseOp
    >>> PairwiseOp.ROLLING_BETA.param_keys
    ['window', 'min_periods']
    >>> PairwiseOp.from_name("rolling_beta") == PairwiseOp.ROLLING_BETA
    True
    """

    ROLLING_COV: PairwiseOp
    ROLLING_CORR: PairwiseOp
    ROLLING_BETA: PairwiseOp
    EWMA_CORR: PairwiseOp

    @classmethod
    def from_name(cls, name: str) -> PairwiseOp:
        """
        Parse an operation from its snake_case name.

        Parameters
        ----------
        name : str
            Canonical operation name; see :meth:`values`.

        Returns
        -------
        PairwiseOp
            Matching pairwise operation.

        Raises
        ------
        ValueError
            If ``name`` is not accepted; the message lists every accepted name.

        Examples
        --------
        >>> from finstack_quant.features import PairwiseOp
        >>> PairwiseOp.from_name("rolling_beta").name
        'rolling_beta'
        """
        ...

    @property
    def name(self) -> str:
        """
        Canonical snake_case operation name.

        Returns
        -------
        str
            Wire name such as ``"rolling_beta"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def param_keys(self) -> list[str]:
        """
        JSON ``params`` keys this operation reads.

        Returns
        -------
        list[str]
            Accepted parameter keys; any other key raises ``ValueError``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @staticmethod
    def values() -> list[str]:
        """
        Every accepted operation name, in declaration order.

        Returns
        -------
        list[str]
            Canonical names.

        Examples
        --------
        >>> from finstack_quant.features import PairwiseOp
        >>> "rolling_beta" in PairwiseOp.values()
        True

        Notes
        -----
        This method does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[PairwiseOp], str]]:
        """
        Support ``pickle`` by reconstructing the operation via ``getattr``.

        Returns
        -------
        tuple[object, tuple[type[PairwiseOp], str]]
            ``getattr``, followed by ``PairwiseOp`` and its constant name.

        Notes
        -----
        This method does not raise.
        """
        ...
