"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/monte_carlo.rs``."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements import MonteCarloBreachSpec
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import MonteCarloBreachResultPlots, MonteCarloResultsPlots

class MonteCarloConfig:
    """
    Set reproducible Monte Carlo sampling and retained-output options.

    Parameters
    ----------
    n_paths : int
        Number of stochastic paths to simulate; larger values improve sampling
        precision at greater runtime and memory cost.
    seed : int
        Deterministic random-number seed used to reproduce the simulation.
    metrics : list[str]
        Node identifiers to report; only these are sampled and stored.
    percentiles : list[float] or None
        Requested percentile levels as decimal probabilities, such as ``0.95``;
        ``None`` uses the engine defaults.
    include_path_data : bool
        Whether to retain individual path data in addition to summary outputs.
    undefined_base_as_tail : bool
        Whether ``UndefinedBase`` ratio cells are retained as distressed-tail
        counts instead of marking the simulation run incomplete.

    Examples
    --------
    >>> from finstack_quant.statements import MonteCarloConfig
    >>> config = MonteCarloConfig(4, 7, ["revenue"], [0.5])
    >>> (config.n_paths, config.seed, config.metrics, config.percentiles)
    (4, 7, ['revenue'], [0.5])

    """
    def __init__(
        self,
        n_paths: int,
        seed: int,
        metrics: list[str],
        percentiles: list[float] | None = ...,
        include_path_data: bool = ...,
        undefined_base_as_tail: bool = ...,
    ) -> None:
        """
        Configure a Monte Carlo run over a statement model's forecast periods.

        Parameters
        ----------
        n_paths : int
            Number of simulated paths. Percentile standard error scales as
            ``1 / sqrt(n_paths)``, so tails need proportionally more paths:
            roughly 1 000–2 000 for means/medians, 5 000–10 000 for the 5th
            and 95th percentiles, and 10 000+ for 1st/99th percentiles, CVaR,
            or breach probabilities. No minimum is imposed.
        seed : int
            Base seed from which per-path and per-node seeds are derived. The
            same seed reproduces the run exactly, in serial and in parallel.
        metrics : list[str]
            Node identifiers to report: at least one, each a node of the
            model, none repeated. Only these are sampled and stored, and the
            run holds ``n_paths * len(metrics) * forecast periods`` samples.
        percentiles : list[float] or None, default None
            Percentiles to compute, each a **decimal fraction in [0, 1]** —
            ``0.05`` is the 5th percentile, not ``5``. Stored as given; the
            engine sorts and checks them when
            ``Evaluator.evaluate_monte_carlo`` starts, which raises
            ``ValueError`` for a value that is not finite, lies outside
            [0, 1] or is repeated. ``None`` or an empty list uses the engine
            default ``[0.05, 0.5, 0.95]``.
        include_path_data : bool, default False
            Whether to retain the full per-path table alongside percentiles. Off by default
            because it grows as ``n_paths * metrics * forecast periods``.
        undefined_base_as_tail : bool, default False
            When ``True``, ratio cells that fail with ``UndefinedBase`` (e.g.,
            non-positive EBITDA on a leverage ratio) do not abort percentiles;
            instead finite paths populate percentiles and distressed-tail counts
            are tracked for :meth:`MonteCarloResults.evaluate_breach`.

        Notes
        -----
        Construction does not raise; arguments are stored as supplied.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MonteCarloConfig:
        """
        Deserialize Monte Carlo sampling settings from canonical JSON.

        Parameters
        ----------
        json : str
            JSON payload describing paths, seed, percentile levels, and output
            retention.

        Returns
        -------
        MonteCarloConfig
            Validated configuration reconstructed from canonical JSON.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates the serialized schema.

        Examples
        --------
        >>> from finstack_quant.statements import MonteCarloConfig
        >>> config = MonteCarloConfig(4, 7, ["revenue"], [0.5])
        >>> MonteCarloConfig.from_json(config.to_json()).n_paths
        4

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this configuration to canonical JSON.

        Returns
        -------
        str
            Canonical JSON accepted by :meth:`from_json` and
            :meth:`Evaluator.evaluate_monte_carlo`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def n_paths(self) -> int:
        """
        Number of paths the simulation will draw.

        Returns
        -------
        int
            Configured stochastic path count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def seed(self) -> int:
        """
        Base seed from which per-path and per-node seeds are derived.

        Reusing a seed reproduces the run bit-for-bit; serial and parallel
        execution agree.

        Returns
        -------
        int
            Seed used to reproduce path sampling.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def percentiles(self) -> list[float]:
        """
        Percentiles to compute, as decimal fractions in [0, 1].

        Returns
        -------
        list[float]
            Quantile levels exactly as supplied (not yet normalized) —
            ``0.05`` is the 5th percentile, not ``5``. See
            ``MonteCarloResults.percentiles`` for the sorted, deduplicated
            levels a run computed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def include_path_data(self) -> bool:
        """
        Whether the run retains the full per-path table alongside percentiles.

        Returns
        -------
        bool
            ``True`` when the result includes path-level data, reachable via
            :meth:`MonteCarloResults.to_paths_table`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def undefined_base_as_tail(self) -> bool:
        """
        Whether ``UndefinedBase`` ratio observations are recorded as distressed tails.

        Returns
        -------
        bool
            ``True`` when non-positive ratio denominators are counted rather than
            marking the Monte Carlo run incomplete.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def metrics(self) -> list[str]:
        """
        Node identifiers the run reports, as supplied.

        Returns
        -------
        list[str]
            The requested metrics, in order. The engine requires at least
            one, each a node of the model and none repeated, when
            ``Evaluator.evaluate_monte_carlo`` starts.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class MonteCarloBreachResult(_FactoryOnly):
    """
    Overall and per-period covenant or risk breach probabilities across simulated paths.

    Examples
    --------
    >>> from finstack_quant.statements import MonteCarloBreachResult
    >>> payload = '{"metric":"leverage","overall_probability":0.25,"by_period":{"2025Q1":0.25},"breached_paths":25,"undefined_base_paths":2,"n_paths":100}'
    >>> res = MonteCarloBreachResult.from_json(payload)
    >>> (res.metric, res.overall_probability, res.breached_paths)
    ('leverage', 0.25, 25)

    """

    @staticmethod
    def from_json(json: str) -> MonteCarloBreachResult:
        """
        Deserialize a Monte Carlo breach summary from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON matching ``MonteCarloBreachResult``.

        Returns
        -------
        MonteCarloBreachResult
            Reconstructed breach probability summary.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the schema.

        Examples
        --------
        >>> from finstack_quant.statements import MonteCarloBreachResult
        >>> payload = '{"metric":"leverage","overall_probability":0.1,"by_period":{"2025Q1":0.1},"breached_paths":10,"undefined_base_paths":0,"n_paths":100}'
        >>> MonteCarloBreachResult.from_json(payload).overall_probability
        0.1

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this breach result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Per-period breach probabilities as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row per forecast period in timeline order: ``period`` (period
            id) and ``breach_probability`` (decimal share of paths breaching in
            that period).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Per-period breach probabilities as a ``period``-indexed ``pandas.DataFrame``.

        The any-period probability is :attr:`overall_probability`; the
        per-period shares do not add up to it, because a path can breach in
        several periods.

        Returns
        -------
        pd.DataFrame
            Index ``period``; column ``breach_probability`` (decimal).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.statements import MonteCarloBreachResult
        >>> payload = '{"metric":"ebitda","overall_probability":0.3,"by_period":{"2025":0.1,"2026":0.25},"breached_paths":30,"undefined_base_paths":0,"n_paths":100}'
        >>> MonteCarloBreachResult.from_json(payload).to_pandas()["breach_probability"].to_dict()
        {'2025': 0.1, '2026': 0.25}
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Per-period breach probabilities as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Columns ``period`` and ``breach_probability``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Per-period breach probabilities as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Columns ``period`` and ``breach_probability``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    @property
    def plot(self) -> MonteCarloBreachResultPlots:
        """
        Charts of this result.

        ``breach.plot()`` shows the chance of a breach in each period and over the
        whole horizon.
        See :class:`~finstack_quant.reporting.accessors.MonteCarloBreachResultPlots`.

        Returns
        -------
        MonteCarloBreachResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def metric(self) -> str:
        """
        Metric node identifier tested for breaches.

        Returns
        -------
        str
            Node id from the ``MonteCarloBreachSpec``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def overall_probability(self) -> float:
        """
        Fraction of simulated paths that breached in at least one tested period.

        Returns
        -------
        float
            Decimal probability in ``[0, 1]`` equal to ``breached_paths / n_paths``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_period(self) -> dict[str, float]:
        """
        Per-period marginal breach probability across all simulated paths.

        Returns
        -------
        dict[str, float]
            Period identifier mapped to decimal breach probability in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def breached_paths(self) -> int:
        """
        Count of distinct paths that breached in at least one forecast period.

        Returns
        -------
        int
            Integer path count in ``[0, n_paths]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def undefined_base_paths(self) -> int:
        """
        Count of distinct paths with at least one ``UndefinedBase`` observation.

        Returns
        -------
        int
            Integer path count of distressed-tail undefined-base observations.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def n_paths(self) -> int:
        """
        Total simulated paths evaluated.

        Returns
        -------
        int
            Simulation path count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class MonteCarloResults(_FactoryOnly):
    """
    Hold percentile summaries from statement-model Monte Carlo evaluation.

    Examples
    --------
    >>> from finstack_quant.statements import MonteCarloResults
    >>> payload = '{"provenance":{"model_id":"m","model_content_hash":"0000000000000000000000000000000000000000000000000000000000000000","observation_cutoff":"full_snapshot","run_id":"r1"},"percentile_results":{},"n_paths":2,"seed":"7","stream_version":1,"metrics":[],"percentiles":[0.5],"forecast_periods":[]}'
    >>> MonteCarloResults.from_json(payload).n_paths
    2

    """

    @staticmethod
    def from_json(json: str) -> MonteCarloResults:
        """
        Deserialize Monte Carlo output from canonical JSON.

        Parameters
        ----------
        json : str
            JSON payload returned by :meth:`Evaluator.evaluate_monte_carlo` or a matching
            serialized result.

        Returns
        -------
        MonteCarloResults
            Validated result reconstructed from canonical JSON.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates the serialized schema.

        Examples
        --------
        >>> from finstack_quant.statements import MonteCarloResults
        >>> payload = '{"provenance":{"model_id":"m","model_content_hash":"0000000000000000000000000000000000000000000000000000000000000000","observation_cutoff":"full_snapshot","run_id":"r1"},"percentile_results":{},"n_paths":2,"seed":"7","stream_version":1,"metrics":[],"percentiles":[0.5],"forecast_periods":[]}'
        >>> MonteCarloResults.from_json(payload).forecast_periods
        []

        """
        ...

    def to_json(self) -> str:
        """
        Serialize these results to canonical JSON.

        Returns
        -------
        str
            Canonical JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> MonteCarloResultsPlots:
        """
        Charts of this simulation.

        ``results.plot(metric)`` shows the median forecast with a percentile band.
        See :class:`~finstack_quant.reporting.accessors.MonteCarloResultsPlots`.

        Returns
        -------
        MonteCarloResultsPlots
            Chart helper bound to this simulation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def n_paths(self) -> int:
        """
        Number of paths actually simulated.

        The aggregator fails the run unless this equals the configured
        ``n_paths``, so a partial simulation never reaches a result.

        Returns
        -------
        int
            Path count represented by the summaries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def percentiles(self) -> list[float]:
        """
        Percentiles computed for every metric and period.

        Returns
        -------
        list[float]
            Sorted, deduplicated quantile levels as decimal fractions in
            [0, 1] — ``0.5`` is the median.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def forecast_periods(self) -> list[str]:
        """
        Forecast periods covered by the simulation, in evaluation order.

        Only non-actual periods are simulated, so historical periods are absent
        from this list and from every percentile series.

        Returns
        -------
        list[str]
            Period identifier strings (e.g. ``"2025Q1"``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def metrics(self) -> list[str]:
        """
        Metric (node) identifiers that were requested, in the requested order.

        Returns
        -------
        list[str]
            The run's metrics. Each has a percentile summary when the run is
            complete.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def incomplete(self) -> dict[str, Any] | None:
        """
        Why the run published no statistics, or ``None`` for a complete run.

        A run is complete only when every path has a value for every
        requested metric in every forecast period.

        Returns
        -------
        dict[str, Any] | None
            ``{"metric", "period", "path", "reason", "missing_samples"}``: the
            first sample without a value in metric, period and path order, why
            its cell had none (``"missing"``, ``"masked"`` or an unavailable
            reason such as ``"missing_peer_shock"``), and how many samples
            had none across the run.

        Raises
        ------
        ValueError
            If the stored record cannot be serialized.
        """
        ...

    @property
    def seed(self) -> int:
        """
        The run's exact base seed.

        Returns
        -------
        int
            The seed the run was configured with. With ``stream_version`` it
            replays any path from the result alone.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def stream_version(self) -> int:
        """
        Version of the mapping from seed, path and node to a random stream.

        Returns
        -------
        int
            The stream version the run used.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def warnings(self) -> list[dict[str, Any]]:
        """
        Distinct warnings raised in the simulated forecast periods, in their serde form.

        Each warning is reported once however many paths raised it, in a
        canonical sorted order. Warnings in actual periods are omitted: those
        periods are not simulated and every path repeats the deterministic
        evaluation's.

        One dict per ``EvalWarning`` with a single snake_case variant key
        (``"division_by_zero"``, ``"non_finite_value"``, ...) whose value holds
        the variant fields (periods as ``"2025Q1"``-style ids, non-finite
        numbers as ``"nan"`` / ``"inf"`` / ``"-inf"``), identical to the WASM
        ``Evaluator.evaluateMonteCarlo`` result.

        Returns
        -------
        list[dict[str, Any]]
            One dict per distinct forecast-period warning; empty when every
            path evaluated its forecast periods cleanly.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def breach_probability(self, metric: str, threshold: float | Money) -> float | None:
        """
        Probability that ``metric`` exceeds ``threshold`` in any forecast period.

        A path counts once when any forecast-period value is strictly greater
        than the threshold. For a floor, simulate a derived node that flips
        the sign.

        Parameters
        ----------
        metric : str
            A requested metric.
        threshold : float | Money
            Finite upper threshold in the metric's own units: a ``float`` for
            a scalar metric, ``Money`` in the metric's currency for a monetary
            one.

        Returns
        -------
        float | None
            Fraction of paths in ``[0, 1]`` with at least one breach, or
            ``None`` when no path samples are available: the run is
            incomplete, the metric was not requested, or the result was
            restored without path data (``include_path_data=True``).

        Raises
        ------
        ValueError
            If the threshold is not finite or not in the metric's units, or a
            restored path table does not hold exactly one finite sample for
            every path and forecast period.
        """
        ...

    def evaluate_breach(self, spec: MonteCarloBreachSpec) -> MonteCarloBreachResult | None:
        """
        Evaluate directional, step-down, and distressed-tail breach probabilities.

        Parameters
        ----------
        spec : MonteCarloBreachSpec
            Serialized ``MonteCarloBreachSpec`` with ``metric``, ``direction``
            (``"above"`` or ``"below"``), ``threshold`` (default threshold across
            forecast periods), optional ``period_thresholds`` map of period-specific
            step-downs, and optional ``count_undefined_base_as_breach`` boolean.

        Returns
        -------
        MonteCarloBreachResult | None
            Overall and per-period breach probabilities plus path counts, or
            ``None`` when the run is incomplete, the metric was not requested,
            or ``include_path_data`` was ``False``.

        Raises
        ------
        ValueError
            If ``spec`` is malformed, thresholds have non-finite values or unit
            mismatches, or retained path data is inconsistent.
        """
        ...

    def percentile_by_period(self, metric: str, percentile: float) -> dict[str, float] | None:
        """
        Look up one percentile of one metric as a period-keyed dict.

        Parameters
        ----------
        metric : str
            Node identifier whose simulated distribution to read.
        percentile : float
            Quantile as a decimal fraction in [0, 1] (``0.95`` for the 95th
            percentile). It must equal a configured percentile exactly; nothing
            is interpolated between configured levels.

        Returns
        -------
        dict[str, float] or None
            Period identifier → percentile value, in forecast-period order.
            ``None`` when the metric is unknown or the percentile was not
            configured for this run.

        Notes
        -----
        This method does not raise; unknown metrics or unconfigured percentiles
        return ``None``.
        """
        ...

    def to_arrow(self, metric: str) -> ArrowTable:
        """
        Export one metric's percentile fan as an ``ArrowTable``.

        Rows are the metric's forecast periods (column ``period``, in
        evaluation order); each column holds one configured percentile of the
        simulated distribution, in the metric's own units (currency amounts for
        monetary nodes, unitless otherwise).

        Columns: ``period`` followed by one per configured percentile, named
        ``p<q>`` where ``q`` is the quantile in percent — ``p5``, ``p50``,
        ``p95`` for the default levels. A cell is null when a period is
        missing that percentile.

        Parameters
        ----------
        metric : str
            Node identifier whose fan chart to build.

        Returns
        -------
        ArrowTable
            Percentile-by-period Arrow table with ``period`` column.

        Raises
        ------
        KeyError
            If ``metric`` was not simulated.
        """
        ...

    def to_pandas(self, metric: str) -> pd.DataFrame:
        """
        Export one metric's percentile fan as a pandas ``DataFrame``.

        Rows are the metric's forecast periods (index name ``period``, in
        evaluation order); each column holds one configured percentile of the
        simulated distribution, in the metric's own units (currency amounts for
        monetary nodes, unitless otherwise).

        Columns: one per configured percentile, named ``p<q>`` where ``q`` is
        the quantile in percent — ``p5``, ``p50``, ``p95`` for the default
        levels. A cell is ``NaN`` when a period is missing that
        percentile.

        Parameters
        ----------
        metric : str
            Node identifier whose fan chart to build.

        Returns
        -------
        pandas.DataFrame
            Percentile-by-period frame indexed by period identifier.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        KeyError
            If ``metric`` was not simulated.
        """
        ...

    def to_polars(self, metric: str) -> pl.DataFrame:
        """
        Export one metric's percentile fan as a Polars ``DataFrame``.

        Parameters
        ----------
        metric : str
            Node identifier whose fan chart to build.

        Returns
        -------
        polars.DataFrame
            Percentile-by-period Polars frame with ``period`` column.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        KeyError
            If ``metric`` was not simulated.
        """
        ...

    def to_pyarrow(self, metric: str) -> Any:
        """
        Export one metric's percentile fan as a ``pyarrow.Table``.

        Parameters
        ----------
        metric : str
            Node identifier whose fan chart to build.

        Returns
        -------
        pyarrow.Table
            Percentile-by-period PyArrow table with ``period`` column.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        KeyError
            If ``metric`` was not simulated.
        """
        ...

    def to_paths_table(self) -> ArrowTable:
        """
        Export the retained per-path values as a long-format ``ArrowTable``.

        Populated only when the run was configured with
        ``include_path_data=True``; otherwise the table is empty but still
        carries the documented schema. Rows are ordered canonically by
        ``(path_id, metric, period)`` so serial and parallel runs match.

        Columns: ``path_id`` (0-based path index, uint32), ``period`` (period
        identifier string), ``metric`` (node identifier), ``value`` (float64,
        in the metric's own units).

        Returns
        -------
        ArrowTable
            Long-format per-path Arrow table.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
